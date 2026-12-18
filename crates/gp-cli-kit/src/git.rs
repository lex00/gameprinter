//! Small git helpers many modules share: a git call with git's own words
//! on failure, the worktree a branch is checked out in, and moving a
//! branch to a commit (GitHub issue 195: they lived in the model gate).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};

/// `git -C DIR ARGS`, its output trimmed; `Err` with git's own words.
pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .with_context(|| format!("git {} in {} didn't run", args.join(" "), dir.display()))?;
    if !o.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// The worktree of `repo` where branch `onto` is checked out, if any.
pub fn checked_out_at(repo: &Path, onto: &str) -> Result<Option<PathBuf>> {
    let porcelain = git(repo, &["worktree", "list", "--porcelain"])?;
    let mut at: Option<PathBuf> = None;
    let mut cur: Option<PathBuf> = None;
    for l in porcelain.lines() {
        if let Some(p) = l.strip_prefix("worktree ") {
            cur = Some(PathBuf::from(p));
        } else if l == format!("branch refs/heads/{onto}") {
            at = cur.clone();
        }
    }
    Ok(at)
}

/// Moves branch `onto` of `repo` from `tip` to `commit`, which must hold
/// `tip`: a fast-forward where the branch is checked out, so that checkout
/// follows (refused by git when its uncommitted changes are in the way),
/// else the ref itself, if it is still at `tip`.
pub fn land(repo: &Path, onto: &str, tip: &str, commit: &str) -> Result<()> {
    match checked_out_at(repo, onto)? {
        Some(w) => git(&w, &["merge", "--ff-only", "-q", commit]).map(|_| ()),
        None => git(
            repo,
            &["update-ref", &format!("refs/heads/{onto}"), commit, tip],
        )
        .map(|_| ()),
    }
}

/// What `git diff` is asked for a patch, so a person's own diff settings
/// (an external diff, a text conversion, other prefixes) cannot change
/// the patch.
pub const DIFF: [&str; 6] = [
    "diff",
    "--binary",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// git's output as the bytes it wrote. A patch is kept so: trimming it
/// takes the last hunk's blank context line, and `git apply` then calls
/// the patch corrupt.
pub fn git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .with_context(|| format!("git {} in {} didn't run", args.join(" "), dir.display()))?;
    if !o.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(o.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A branch checked out in a worktree moves there by a fast-forward;
    /// one checked out nowhere moves by its ref.
    #[test]
    fn land_moves_the_branch_where_it_is_checked_out_or_its_ref() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("r");
        std::fs::create_dir_all(&r).unwrap();
        let g = |args: &[&str]| {
            let mut a = vec!["-c", "user.name=t", "-c", "user.email=t@example.org"];
            a.extend(args);
            git(&r, &a).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        std::fs::write(r.join("a"), "1\n").unwrap();
        g(&["add", "a"]);
        g(&["commit", "-q", "-m", "one"]);
        let tip = g(&["rev-parse", "HEAD"]);
        g(&["checkout", "-q", "-b", "side"]);
        std::fs::write(r.join("a"), "2\n").unwrap();
        g(&["commit", "-q", "-am", "two"]);
        let two = g(&["rev-parse", "HEAD"]);
        // main is checked out nowhere now: its ref moves.
        land(&r, "main", &tip, &two).unwrap();
        assert_eq!(g(&["rev-parse", "main"]), two);
        assert!(checked_out_at(&r, "side").unwrap().is_some());
        // side is checked out in r: a fast-forward there.
        g(&["checkout", "-q", "-b", "three"]);
        std::fs::write(r.join("a"), "3\n").unwrap();
        g(&["commit", "-q", "-am", "three"]);
        let three = g(&["rev-parse", "HEAD"]);
        g(&["checkout", "-q", "side"]);
        land(&r, "side", &two, &three).unwrap();
        assert_eq!(std::fs::read_to_string(r.join("a")).unwrap(), "3\n");
    }
}
