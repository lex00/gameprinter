//! The release worktree, `$GP_HOME/work/release-main` (GitHub issue 270):
//! a worktree of the person's gameprinter checkout on main, kept for
//! `just release` alone (docs/release.md). A loop worker never takes it as
//! its checkout ([`away`]), and a worker's commit or publish there is
//! refused ([`refuse_worker`]; `.githooks/release-tree-guard` for a
//! commit): on 2026-12-17 three workers committed on its main and
//! published gp from it, which blocked the next release.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

/// The release worktree of `home`.
pub(crate) fn dir(home: &Path) -> PathBuf {
    home.join("work").join("release-main")
}

/// Whether `path` is the release worktree of `home` or a folder in it.
pub(crate) fn holds(home: &Path, path: &Path) -> bool {
    let Ok(release) = dir(home).canonicalize() else {
        return false;
    };
    path.canonicalize()
        .is_ok_and(|p| p.ancestors().any(|a| a == release))
}

/// The loop worker this process is, from its environment: `GP_WORKER`
/// (`loop-ID`), else `GP_STEP` (its step). None for a person's process.
pub(crate) fn worker() -> Option<String> {
    ["GP_WORKER", gp_mcp::steps::STEP_ENV]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(|v| v.trim().to_owned())
        .find(|v| !v.is_empty() && v != "0")
}

/// A worker's checkout for `repo`: the person's own checkout the release
/// worktree belongs to (crate::serve::runner::tools_checkout) when `repo`
/// is the release worktree, else `repo`.
pub(crate) fn away(home: &Path, repo: &Path) -> PathBuf {
    if !holds(home, repo) {
        return repo.to_path_buf();
    }
    crate::serve::runner::tools_checkout(repo)
}

/// Refuses `what` (a commit, a publish) at `top` when a loop worker runs
/// it in the release worktree; a person's runs on.
pub(crate) fn refuse_worker(home: &Path, top: &Path, what: &str) -> Result<()> {
    let Some(w) = worker() else {
        return Ok(());
    };
    if holds(home, top) {
        bail!(
            "refused: {w} is a loop worker, and {} is the release worktree, kept for `just release` alone. A worker's {what} is made in its own worktree, on its own branch (GitHub issue 270).",
            top.display()
        );
    }
    Ok(())
}
