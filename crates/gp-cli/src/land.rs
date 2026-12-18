//! A change to a game lands as a commit, and the after-commit play check
//! holds it (GitHub issue 195; docs/loop.md, "The screen check after a
//! commit"). This replaces the model gate.
//!
//! A commit lands a change: on the games checkout's main, made in a tree
//! of its own (a loop worker's worktree, or a detached worktree the runner
//! makes for a change of its own: a corpus import, a look's lock, an old
//! card's patch) and moved onto main by a fast-forward ([`crate::git::land`]).
//! The games repo's own hooks run on the commit. Then `gp clip check GAME
//! --since OLD` measures the screens of the clips the commit can move
//! against the scoreboard, keeps every clip that didn't fall as its new
//! measure in the scoreboard's cache (the score record), holds the game's
//! locked looks (approved.toml), and exits 1 when a clip fell. A fall is
//! said on the row whose change it was; the commit stays (it is the
//! landing), and the board keeps the number the next commit must get back
//! to.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

use crate::git::git;

/// A landing: main moved from `from` to `to`, by `commits` commits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Landed {
    pub from: String,
    pub to: String,
    pub commits: usize,
}

impl Landed {
    pub(crate) fn words(&self) -> String {
        format!(
            "{} commit(s) landed on main: {}..{}",
            self.commits,
            short(&self.from),
            short(&self.to)
        )
    }
}

fn short(s: &str) -> &str {
    &s[..s.len().min(10)]
}

/// How many times a landing is made again on a tip that moved under it.
const TIP_TRIES: usize = 3;

/// The commit branch `onto` of `repo` is at.
fn tip_of(repo: &Path, onto: &str) -> Result<String> {
    git(repo, &["rev-parse", &format!("refs/heads/{onto}")])
}

/// Removes the worktree `tree` of `repo`, if any.
fn clear(repo: &Path, tree: &Path) {
    let w = tree.to_string_lossy();
    let _ = git(repo, &["worktree", "remove", "--force", &w]);
    let _ = std::fs::remove_dir_all(tree);
    let _ = git(repo, &["worktree", "prune"]);
}

/// Makes a change in a detached worktree `tree` of `repo` at `onto`'s tip
/// with `change`, commits what it changed under `folder` (the game's
/// folder; nothing else of the tree) with `message`, and lands the commit
/// on `onto`. None when the change changed nothing. The tree is removed
/// afterwards, whatever happened.
pub(crate) fn commit_in_tree(
    repo: &Path,
    onto: &str,
    tree: &Path,
    folder: &str,
    message: &str,
    change: impl FnOnce(&Path) -> Result<()>,
) -> Result<Option<Landed>> {
    clear(repo, tree);
    if let Some(d) = tree.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tip = tip_of(repo, onto)?;
    let out = (|| -> Result<Option<Landed>> {
        git(
            repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &tree.to_string_lossy(),
                &tip,
            ],
        )?;
        change(tree)?;
        git(tree, &["add", "-A", "--", folder])?;
        let staged = git(tree, &["diff", "--cached", "--name-only", "--", folder])?;
        if staged.is_empty() {
            return Ok(None);
        }
        git(tree, &["commit", "-q", "-m", message])?;
        land_tree(repo, onto, tree, &tip).map(Some)
    })();
    clear(repo, tree);
    out
}

/// Lands the commits the worktree `tree` of `repo` has on top of `base`
/// onto branch `onto`: put on `onto`'s tip first when it moved past
/// `base` (a rebase, given up when it conflicts), then a fast-forward.
fn land_tree(repo: &Path, onto: &str, tree: &Path, base: &str) -> Result<Landed> {
    let commits: usize = git(tree, &["rev-list", "--count", &format!("{base}..HEAD")])?
        .parse()
        .unwrap_or(0);
    let mut last = String::new();
    for _ in 0..TIP_TRIES {
        let tip = tip_of(repo, onto)?;
        if git(tree, &["merge-base", "--is-ancestor", &tip, "HEAD"]).is_err()
            && let Err(e) = git(tree, &["rebase", "-q", &tip])
        {
            let _ = git(tree, &["rebase", "--abort"]);
            bail!(
                "the change doesn't go onto {onto}'s tip {}: {e:#}",
                short(&tip)
            );
        }
        let to = git(tree, &["rev-parse", "HEAD"])?;
        match crate::git::land(repo, onto, &tip, &to) {
            Ok(()) => {
                return Ok(Landed {
                    from: tip,
                    to,
                    commits,
                });
            }
            Err(e) => last = format!("{e:#}"),
        }
        if tip_of(repo, onto)? == tip {
            break;
        }
    }
    bail!("it couldn't land on {onto}: {last}")
}

/// Lands a loop worker's branch: the commits its worktree `wt` (of the
/// games checkout `repo`) has that `onto` doesn't, put on `onto`'s tip.
/// None when it has none.
pub(crate) fn land_branch(repo: &Path, wt: &Path, onto: &str) -> Result<Option<Landed>> {
    let tip = tip_of(repo, onto)?;
    let ahead: usize = git(wt, &["rev-list", "--count", &format!("{tip}..HEAD")])?
        .parse()
        .unwrap_or(0);
    if ahead == 0 {
        return Ok(None);
    }
    // Uncommitted work stays in the tree: only commits land.
    let base = git(wt, &["merge-base", &tip, "HEAD"])?;
    land_tree(repo, onto, wt, &base).map(Some)
}

/// The files the commits of the worktree `wt` change against `onto`'s tip
/// in `repo`, paths from the top of the checkout.
pub(crate) fn branch_files(repo: &Path, wt: &Path, onto: &str) -> Result<Vec<String>> {
    let tip = tip_of(repo, onto)?;
    let base = git(wt, &["merge-base", &tip, "HEAD"])?;
    Ok(git(wt, &["diff", "--name-only", &base, "HEAD"])?
        .lines()
        .map(str::to_owned)
        .filter(|l| !l.is_empty())
        .collect())
}

/// What the after-commit play check said.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Checked {
    /// A clip's screen fell, a locked look moved, or the check couldn't run.
    pub fell: bool,
    /// Its words, the last lines.
    pub lines: Vec<String>,
}

/// `gp clip check GAME --since FROM` with the gp `gp`, in the games
/// checkout `games` (the home `home`): the screens of the clips the
/// landing from `from` can move, held to the scoreboard.
pub(crate) fn play_check(gp: &Path, home: &Path, games: &Path, game: &str, from: &str) -> Checked {
    let dir: PathBuf = crate::labels::game_folder(games, game).unwrap_or_else(|| games.join(game));
    let out = Command::new(gp)
        .args(["clip", "check"])
        .arg(&dir)
        .args(["--since", from])
        .current_dir(games)
        .env("GP_HOME", home)
        .env("GP_GAMES_DIR", games)
        .env("GP_NO_HINTS", "1")
        .stdin(Stdio::null())
        .output()
        .context("gp clip check didn't run");
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            let err = String::from_utf8_lossy(&o.stderr);
            let mut lines: Vec<String> = text
                .lines()
                .chain(err.lines())
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();
            let keep = lines.len().saturating_sub(8);
            lines.drain(..keep);
            Checked {
                fell: !o.status.success(),
                lines,
            }
        }
        Err(e) => Checked {
            fell: true,
            lines: vec![format!("{e:#}")],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("games");
        std::fs::create_dir_all(r.join("hilltop")).unwrap();
        let g = |args: &[&str]| git(&r, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "user.email", "t@example.org"]);
        std::fs::write(r.join("hilltop/model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "start"]);
        (d, r)
    }

    /// A change made in a tree of its own lands on main as one commit,
    /// the person's checkout following; a change of nothing lands nothing.
    #[test]
    fn a_change_in_a_tree_lands_on_main_as_a_commit() {
        let (d, r) = repo();
        let tree = d.path().join("trees/one");
        let landed = commit_in_tree(&r, "main", &tree, "hilltop", "hilltop: b", |t| {
            std::fs::write(t.join("hilltop/model.toml"), "a = 2\n")?;
            Ok(())
        })
        .unwrap()
        .expect("landed");
        assert_eq!(landed.commits, 1);
        assert_eq!(git(&r, &["rev-parse", "HEAD"]).unwrap(), landed.to);
        assert_eq!(
            std::fs::read_to_string(r.join("hilltop/model.toml")).unwrap(),
            "a = 2\n"
        );
        assert!(!tree.exists());
        let none = commit_in_tree(&r, "main", &tree, "hilltop", "nothing", |_| Ok(())).unwrap();
        assert_eq!(none, None);
    }

    /// A worker's branch lands its commits on main, put on main's tip when
    /// main moved since the branch began; a branch with none lands nothing.
    #[test]
    fn a_workers_branch_lands_on_mains_tip() {
        let (d, r) = repo();
        let wt = d.path().join("wt");
        git(
            &r,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "loop/s1",
                &wt.to_string_lossy(),
                "main",
            ],
        )
        .unwrap();
        assert_eq!(land_branch(&r, &wt, "main").unwrap(), None);
        std::fs::write(wt.join("hilltop/notes.md"), "x\n").unwrap();
        git(&wt, &["add", "-A"]).unwrap();
        git(&wt, &["commit", "-q", "-m", "hilltop: notes"]).unwrap();
        // main moves meanwhile.
        std::fs::write(r.join("hilltop/model.toml"), "a = 3\n").unwrap();
        git(&r, &["commit", "-q", "-am", "hilltop: a"]).unwrap();
        let landed = land_branch(&r, &wt, "main").unwrap().expect("landed");
        assert_eq!(landed.commits, 1);
        assert!(r.join("hilltop/notes.md").is_file());
        assert_eq!(
            std::fs::read_to_string(r.join("hilltop/model.toml")).unwrap(),
            "a = 3\n"
        );
    }
}
