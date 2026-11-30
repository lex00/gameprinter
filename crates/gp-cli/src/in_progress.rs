//! The home's one in-progress branch of gameprinter (row
//! one-worktree-in-progress; docs/loop.md, "The in-progress branch"). The
//! owner, 2026-11-29: "there should be one worktree in progress even with
//! many workers", and "main is for merging and when there is no work
//! ongoing". While `in_progress` is set in loop.toml (`gp loop set
//! --in-progress BRANCH`):
//!
//! - the tool gate lands what is meant for main on BRANCH ([`onto`]), made
//!   from main when the repo has none;
//! - the published gp is BRANCH's build: a build landed on another branch
//!   is published beside it and doesn't take the link ([`holds_link`]), so
//!   gp serve and its page stay on the work in progress;
//! - gp loop train fast-forwards main to BRANCH once nothing is in flight
//!   (no tools hand-in waits for the train) and clears the setting
//!   ([`merge`]);
//! - gp loop health says where BRANCH stands, and a commit on main that
//!   BRANCH doesn't hold (a landing on main while it is in progress) is a
//!   problem ([`health_line`]).

use std::path::Path;

use anyhow::{Result, bail};

use crate::gate::git;

/// The branch everything lands on when no work is in progress.
pub(crate) const MAIN: &str = "main";

/// The home's in-progress branch, None when none is set.
pub(crate) fn branch(home: &Path) -> Option<String> {
    let b = gp_mcp::steps::settings(home).in_progress;
    let b = b.trim();
    (!b.is_empty()).then(|| b.to_owned())
}

/// Sets the home's in-progress branch; "" (or "none") clears it. Refuses
/// main itself and a name git wouldn't take as a branch.
pub(crate) fn set(home: &Path, name: &str) -> Result<()> {
    let name = name.trim();
    let name = if name == "none" { "" } else { name };
    if name == MAIN {
        bail!("main is for merging: name the branch the work goes on, or \"\" for none");
    }
    if !name.is_empty() {
        let ok = std::process::Command::new("git")
            .args(["check-ref-format", "--branch", name])
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            bail!("{name} isn't a name git takes for a branch");
        }
    }
    let mut s = gp_mcp::steps::settings(home);
    s.in_progress = name.to_owned();
    gp_mcp::steps::save(home, &s).map_err(anyhow::Error::msg)
}

/// The branch a landing meant for `onto` goes on in `repo`: the in-progress
/// branch when `onto` is main and one is set, made from main's tip when the
/// repo has none yet; else `onto`.
pub(crate) fn onto(home: &Path, repo: &Path, onto: &str) -> Result<String> {
    let b = lands_on(home, onto);
    if b == onto {
        return Ok(b);
    }
    if !has_branch(repo, &b) {
        git(repo, &["branch", &b, MAIN])?;
    }
    Ok(b)
}

/// The branch a landing meant for `onto` goes on, as [`onto`] picks it,
/// without making it: gp loop train stacks the tools' hand-ins on its tip
/// (row train-stacks-on-the-in-progress-branch).
pub(crate) fn lands_on(home: &Path, onto: &str) -> String {
    branch(home)
        .filter(|_| onto == MAIN)
        .unwrap_or_else(|| onto.to_owned())
}

pub(crate) fn has_branch(repo: &Path, b: &str) -> bool {
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{b}"),
        ],
    )
    .is_ok()
}

/// Whether a build landed on `onto` leaves the published link where it
/// is: an in-progress branch is set and `onto` is another branch. Its line
/// for the publish's output.
pub(crate) fn holds_link(home: &Path, onto: Option<&str>) -> Option<String> {
    let b = branch(home)?;
    let o = onto?;
    (o != b).then(|| {
        format!("the link stays on the in-progress branch {b}'s build until gp loop train merges it into main")
    })
}

/// gp loop train's merge: once nothing is in flight (`in_flight` empty),
/// main is fast-forwarded to the in-progress branch in `repo` and the
/// setting cleared. The line saying what it did, None when no branch is in
/// progress.
pub(crate) fn merge(home: &Path, repo: &Path, in_flight: &[String]) -> Option<String> {
    let b = branch(home)?;
    if !in_flight.is_empty() {
        return Some(format!(
            "the in-progress branch {b} isn't merged into main: {} still in flight",
            in_flight.join(", ")
        ));
    }
    if !has_branch(repo, &b) {
        let _ = set(home, "");
        return Some(format!(
            "the in-progress branch {b} took no landing; nothing to merge, and it is no longer in progress"
        ));
    }
    let main = match git(repo, &["rev-parse", MAIN]) {
        Ok(m) => m,
        Err(e) => return Some(format!("couldn't read main to merge {b}: {e:#}")),
    };
    let tip = match git(repo, &["rev-parse", &b]) {
        Ok(t) => t,
        Err(e) => return Some(format!("couldn't read {b} to merge it: {e:#}")),
    };
    if git(repo, &["merge-base", "--is-ancestor", &main, &tip]).is_err() {
        return Some(format!(
            "the in-progress branch {b} isn't merged: main has commits it doesn't hold (a landing on main while it was in progress), so main can't fast-forward; merge main into {b} and run gp loop train again"
        ));
    }
    if main != tip
        && let Err((why, _)) = crate::gate::land(repo, MAIN, &main, &tip)
    {
        return Some(format!("couldn't fast-forward main to {b}: {why}"));
    }
    if let Err(e) = set(home, "") {
        return Some(format!(
            "main is at {b} ({}), but the setting stays: {e:#}",
            short(&tip)
        ));
    }
    Some(format!(
        "nothing in flight: main fast-forwarded to the in-progress branch {b} ({}), and no branch is in progress now",
        short(&tip)
    ))
}

fn short(c: &str) -> &str {
    &c[..c.len().min(12)]
}

/// gp loop health's line on the in-progress branch, with no OK or PROBLEM
/// prefix: Ok with where it stands, Err (a problem) when main holds
/// commits it doesn't. None when
/// no branch is in progress.
pub(crate) fn health_line(
    home: &Path,
    repo: Option<&Path>,
) -> Option<std::result::Result<String, String>> {
    let b = branch(home)?;
    let Some(repo) = repo else {
        return Some(Ok(format!(
            "In progress: {b} (no gameprinter checkout here to read it in)"
        )));
    };
    if !has_branch(repo, &b) {
        return Some(Ok(format!(
            "In progress: {b}, made from main at the tool gate's first landing"
        )));
    }
    let count = |range: &str| {
        git(repo, &["rev-list", "--count", range])
            .ok()
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let behind = count(&format!("{b}..{MAIN}"));
    let ahead = count(&format!("{MAIN}..{b}"));
    if behind > 0 {
        return Some(Err(format!(
            "main has {behind} commit(s) the in-progress branch {b} doesn't: a landing on main while {b} is in progress. Merge main into {b}; landings go to {b} until gp loop train merges it."
        )));
    }
    Some(Ok(format!(
        "In progress: {b}, {ahead} commit(s) ahead of main; the tool gate lands there and gp loop train merges it into main once nothing is in flight"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn commit(repo: &Path, file: &str, body: &str) -> String {
        fs::write(repo.join(file), body).unwrap();
        git(repo, &["add", "-A"]).unwrap();
        git(
            repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                file,
            ],
        )
        .unwrap();
        git(repo, &["rev-parse", "HEAD"]).unwrap()
    }

    /// A made-up home whose in-progress branch is `batch`: a landing meant
    /// for main goes to it; its build is published and keeps the link when
    /// a main build is published; health says a commit on main while it is
    /// in progress is a problem; the train doesn't merge it while a hand-in
    /// is in flight, and with none main fast-forwards to it and landings go
    /// to main again.
    #[test]
    fn an_in_progress_branch_takes_the_landings_until_the_merge() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let repo = d.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        // Bare of a checkout: main isn't checked out, so landings move refs.
        git(&repo, &["init", "-q", "-b", "trunk"]).unwrap();
        let base = commit(&repo, "base.txt", "base");
        git(&repo, &["branch", MAIN, &base]).unwrap();

        assert_eq!(onto(&home, &repo, MAIN).unwrap(), MAIN, "none in progress");
        assert!(health_line(&home, Some(&repo)).is_none());
        assert!(set(&home, "main").is_err(), "main is for merging");
        set(&home, "batch").unwrap();
        assert_eq!(branch(&home).as_deref(), Some("batch"));

        // A landing meant for main goes to batch, made from main.
        assert_eq!(onto(&home, &repo, MAIN).unwrap(), "batch");
        assert_eq!(git(&repo, &["rev-parse", "batch"]).unwrap(), base);
        assert_eq!(onto(&home, &repo, "other").unwrap(), "other");
        let landed = commit(&repo, "work.txt", "work");
        crate::gate::land(&repo, "batch", &base, &landed).unwrap();
        assert_eq!(git(&repo, &["rev-parse", MAIN]).unwrap(), base);
        assert!(
            health_line(&home, Some(&repo))
                .unwrap()
                .unwrap()
                .contains("1 commit(s) ahead of main")
        );

        // Its build is published and linked; a main build isn't.
        let exe = d.path().join("exe");
        fs::write(&exe, b"binary").unwrap();
        let linked = || fs::canonicalize(home.join("bin/gp")).unwrap();
        let build = |c: &str| fs::canonicalize(home.join(format!("bin/gp-{}", &c[..12]))).unwrap();
        let mut lines = Vec::new();
        crate::publish::publish(
            &home,
            &exe,
            &landed,
            &repo,
            &repo,
            Some("batch"),
            &mut lines,
        )
        .unwrap();
        assert_eq!(linked(), build(&landed));
        git(&repo, &["checkout", "-q", MAIN]).unwrap();
        let on_main = commit(&repo, "main.txt", "on main");
        git(&repo, &["checkout", "-q", "trunk"]).unwrap();
        let said =
            crate::publish::publish(&home, &exe, &on_main, &repo, &repo, Some(MAIN), &mut lines)
                .unwrap();
        assert!(said.contains("in-progress branch batch"), "{said}");
        assert_eq!(linked(), build(&landed), "batch's build keeps the link");

        // A landing on main while batch is in progress is a problem, and
        // main can't fast-forward past it.
        let h = health_line(&home, Some(&repo)).unwrap().unwrap_err();
        assert!(h.contains("landing on main while batch"), "{h}");
        let m = merge(&home, &repo, &[]).unwrap();
        assert!(m.contains("can't fast-forward"), "{m}");
        assert_eq!(branch(&home).as_deref(), Some("batch"));
        git(&repo, &["update-ref", "refs/heads/main", &base]).unwrap();

        // Not merged while a hand-in is in flight.
        let m = merge(&home, &repo, &["rooftop/one".into()]).unwrap();
        assert!(m.contains("rooftop/one"), "{m}");
        assert_eq!(git(&repo, &["rev-parse", MAIN]).unwrap(), base);

        // Nothing in flight: main fast-forwards and landings go to main.
        let m = merge(&home, &repo, &[]).unwrap();
        assert!(m.contains("fast-forwarded"), "{m}");
        assert_eq!(git(&repo, &["rev-parse", MAIN]).unwrap(), landed);
        assert!(branch(&home).is_none());
        assert_eq!(onto(&home, &repo, MAIN).unwrap(), MAIN);
        assert!(merge(&home, &repo, &[]).is_none());
    }
}
