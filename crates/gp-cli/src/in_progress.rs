//! The home's one in-progress branch of gameprinter (row
//! one-worktree-in-progress; docs/loop.md, "The in-progress branch"). The
//! owner, 2026-11-29: "there should be one worktree in progress even with
//! many workers", and "main is for merging and when there is no work
//! ongoing". While `in_progress` is set in loop.toml (`gp loop set
//! --in-progress BRANCH`):
//!
//! - a tools worker's tree starts from BRANCH ([`onto`]), made from main
//!   when the repo has none;
//! - the published gp is BRANCH's build: a build of another branch is
//!   published beside it and doesn't take the link ([`holds_link`]), so gp
//!   serve and its page stay on the work in progress;
//! - gp loop health says where BRANCH stands, and a commit on main that
//!   BRANCH doesn't hold (a commit on main while it is in progress) is a
//!   problem ([`health_line`]).
//!
//! BRANCH goes into main as any change does, by a commit (docs/landing.md,
//! "A commit lands it"), and `gp loop set --in-progress ""` clears it.

use std::path::Path;

use anyhow::{Result, bail};

use crate::git::git;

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

/// The branch work meant for `onto` starts from in `repo`: the in-progress
/// branch when `onto` is main and one is set, made from main's tip when the
/// repo has none yet; else `onto`.
pub(crate) fn onto(home: &Path, repo: &Path, onto: &str) -> Result<String> {
    let b = branch(home)
        .filter(|_| onto == MAIN)
        .unwrap_or_else(|| onto.to_owned());
    if b == onto {
        return Ok(b);
    }
    if !has_branch(repo, &b) {
        git(repo, &["branch", &b, MAIN])?;
    }
    Ok(b)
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

/// Whether a build of `onto` leaves the published link where it is: an
/// in-progress branch is set and `onto` is another branch. Its line for
/// the publish's output.
pub(crate) fn holds_link(home: &Path, onto: Option<&str>) -> Option<String> {
    let b = branch(home)?;
    let o = onto?;
    (o != b).then(|| {
        format!("the link stays on the in-progress branch {b}'s build until it is merged into main")
    })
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
            "In progress: {b}, made from main when the first tools worker starts on it"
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
            "main has {behind} commit(s) the in-progress branch {b} doesn't: a commit on main while {b} is in progress. Merge main into {b}."
        )));
    }
    Some(Ok(format!(
        "In progress: {b}, {ahead} commit(s) ahead of main; tools workers start from it, and it goes into main by a merge"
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

    /// A made-up home whose in-progress branch is `batch`: work meant for
    /// main starts from it; its build is published and keeps the link when
    /// a main build is published; health says a commit on main while it is
    /// in progress is a problem; cleared, work starts from main again.
    #[test]
    fn an_in_progress_branch_is_where_work_starts_until_it_is_cleared() {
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

        // Work meant for main starts from batch, made from main.
        assert_eq!(onto(&home, &repo, MAIN).unwrap(), "batch");
        assert_eq!(git(&repo, &["rev-parse", "batch"]).unwrap(), base);
        assert_eq!(onto(&home, &repo, "other").unwrap(), "other");
        let landed = commit(&repo, "work.txt", "work");
        crate::git::land(&repo, "batch", &base, &landed).unwrap();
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

        // A commit on main while batch is in progress is a problem.
        let h = health_line(&home, Some(&repo)).unwrap().unwrap_err();
        assert!(h.contains("commit on main while batch"), "{h}");

        // Cleared: work starts from main again.
        set(&home, "").unwrap();
        assert!(branch(&home).is_none());
        assert_eq!(onto(&home, &repo, MAIN).unwrap(), MAIN);
        assert!(health_line(&home, Some(&repo)).is_none());
    }
}
