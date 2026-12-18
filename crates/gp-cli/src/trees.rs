//! The workers' branches, and the count of what the workers left (issue
//! 52). Each worker gets a git worktree, `$GP_HOME/work/loop/trees/ID` on
//! branch `loop/ID`, in the games checkout or gameprinter's. Its worktree
//! and its branch go some hours after it ended, its patch files kept
//! (crate::builds::ended_worktrees, by `gp loop clean` and gp serve's
//! sweep). This removes a branch whose tree went another way (by hand, or
//! before the two went together), and counts both for `gp loop health`: on
//! 2026-11-26 the two repos held several hundred `loop/` branches.
//!
//! A branch goes only when no tree of its step is left, its worker isn't
//! at work, and no card of its step is open, holding a yes or running. A
//! worker's log, brief and record are elsewhere (`files/ID`,
//! `workers/ID.json`) and are kept.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::builds::step_id_ok;

/// Where the workers' worktrees are.
pub(crate) fn trees_dir(home: &Path) -> PathBuf {
    gp_mcp::steps::loop_dir(home).join("trees")
}

/// The branch of the worker on step `id`.
pub(crate) fn branch_of(id: &str) -> String {
    format!("loop/{id}")
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    crate::serve::work::git_ok(dir, args).map_err(|e| format!("{e:#}"))
}

/// How many worktrees the workers have left under `home`.
pub(crate) fn trees(home: &Path) -> usize {
    fs::read_dir(trees_dir(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| step_id_ok(&e.file_name().to_string_lossy()) && e.path().is_dir())
        .count()
}

/// The workers' branches (`loop/ID`) in checkout `repo`, by step id. A
/// branch under `loop/` that names no step is no worker's.
pub(crate) fn branches(repo: &Path) -> Vec<String> {
    git(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/loop/",
        ],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|b| b.strip_prefix("loop/"))
    .filter(|id| step_id_ok(id))
    .map(str::to_owned)
    .collect()
}

/// How many commits branch `branch` of checkout `repo` holds that neither
/// main nor the home's in-progress branch (crate::in_progress, when the
/// checkout has it) holds, as crate::builds::unmerged_commits counts a
/// tree's; a commit one of them holds by another hash (a cherry-pick, a
/// rebase) counts as merged (git cherry). Err with git's answer when git
/// can't say (no `main` ref, a damaged repo): the caller keeps the branch
/// then (GitHub issue 283).
pub(crate) fn commits_main_lacks(home: &Path, repo: &Path, branch: &str) -> Result<usize, String> {
    let lacks = |upstream: &str| -> Result<std::collections::BTreeSet<String>, String> {
        let out = git(repo, &["cherry", upstream, branch])
            .map_err(|e| e.lines().next().unwrap_or("").trim().to_owned())?;
        Ok(out
            .lines()
            .filter_map(|l| l.strip_prefix("+ "))
            .map(|c| c.trim().to_owned())
            .collect())
    };
    let mut left = lacks("main")?;
    if let Some(b) =
        crate::in_progress::branch(home).filter(|b| crate::in_progress::has_branch(repo, b))
    {
        let theirs = lacks(&b)?;
        left.retain(|c| theirs.contains(c));
    }
    Ok(left.len())
}

/// What [`prune_branches`] did: the branches deleted (or, dry, to be
/// deleted), each `{"repo", "id"}`, and those kept only because they hold
/// commits main lacks or git couldn't say, each `{"repo", "id", "why"}`.
#[derive(Debug, Default)]
pub(crate) struct Pruned {
    pub gone: Vec<Value>,
    pub kept: Vec<Value>,
}

/// Deletes, or with `dry_run` lists, each `loop/ID` branch in `repos`
/// whose tree is gone, unless its worker is at work, a card of its step
/// still waits (open, holding a yes or running), or the branch holds
/// commits main lacks or git can't say ([`commits_main_lacks`]): those stay and are
/// named in [`Pruned::kept`] (GitHub issue 283).
pub(crate) fn prune_branches(home: &Path, repos: &[PathBuf], now: u64, dry_run: bool) -> Pruned {
    let workers = gp_mcp::steps::workers(home);
    let asks = gp_mcp::asks::all(home);
    let kept = |id: &str| {
        trees_dir(home).join(id).exists()
            || workers
                .iter()
                .any(|w| w["step"]["id"] == json!(id) && gp_mcp::steps::holds(w))
            || asks.iter().any(|a| {
                a["step"] == json!(id)
                    && (gp_mcp::asks::is_open(a, now)
                        || gp_mcp::asks::is_yes(a, now)
                        || a["state"] == json!("running"))
            })
    };
    let mut out = Pruned::default();
    for repo in repos {
        let mut pruned = false;
        for id in branches(repo) {
            if kept(&id) {
                continue;
            }
            match commits_main_lacks(home, repo, &branch_of(&id)) {
                Ok(0) => {}
                Ok(n) => {
                    out.kept.push(json!({"repo": repo, "id": id,
                        "why": format!("holds {n} commit(s) main lacks")}));
                    continue;
                }
                Err(why) => {
                    out.kept.push(json!({"repo": repo, "id": id,
                        "why": format!("git can't say whether it holds commits main lacks ({why})")}));
                    continue;
                }
            }
            // Git refuses to delete a branch it still lists a worktree
            // for, and a tree whose folder was removed by hand is listed
            // until a prune. A prune drops only records whose folder is
            // gone; one being made is locked against it.
            if !dry_run && !pruned {
                let _ = git(repo, &["worktree", "prune"]);
                pruned = true;
            }
            if dry_run || git(repo, &["branch", "-D", &branch_of(&id)]).is_ok() {
                out.gone.push(json!({"repo": repo, "id": id}));
            }
        }
    }
    out
}

/// [`prune_branches`]' outcome as lines a person reads: how many went, and
/// each branch kept for its commits; None when nothing went or was kept.
pub(crate) fn words(p: &Pruned, dry_run: bool) -> Option<String> {
    let mut lines = Vec::new();
    if !p.gone.is_empty() {
        lines.push(format!(
            "{} {} worker branch(es) (loop/STEP) whose worktree is gone",
            if dry_run { "Would delete" } else { "Deleted" },
            p.gone.len()
        ));
    }
    for k in &p.kept {
        lines.push(format!(
            "Kept loop/{} in {}: its worktree is gone, but it {}",
            k["id"].as_str().unwrap_or(""),
            k["repo"].as_str().unwrap_or(""),
            k["why"].as_str().unwrap_or("")
        ));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The workers' branches in checkout `repo` that hold commits `main`
/// lacks, with how many, by step id; a branch whose worker `at_work` says
/// is still at work is left out. A commit main holds by another hash (a
/// cherry-pick, a rebase) counts as merged (git cherry). Nothing merges a
/// tools worker's branch into main by itself since the tool gate went
/// (issue 202): the person's session does, so health names each.
pub(crate) fn unmerged(
    home: &Path,
    repo: &Path,
    at_work: impl Fn(&str) -> bool,
) -> Vec<(String, usize)> {
    branches(repo)
        .into_iter()
        .filter(|id| !at_work(id))
        .filter_map(|id| {
            let n = commits_main_lacks(home, repo, &branch_of(&id)).ok()?;
            (n > 0).then_some((id, n))
        })
        .collect()
}

/// [`unmerged`] as gp loop health's lines, one a branch, each telling the
/// person's agent to merge it into main or drop it.
pub(crate) fn unmerged_lines(repo: &Path, branches: &[(String, usize)]) -> Vec<String> {
    branches
        .iter()
        .map(|(id, n)| {
            format!(
                "{} in {} holds {n} commit(s) main lacks, and nothing merges it by itself: merge it into main (land it, with its tests) or drop it (git branch -D {})",
                branch_of(id),
                repo.display(),
                branch_of(id)
            )
        })
        .collect()
}

/// Past this many trees or branches that the cleaning should have removed
/// already, gp loop health says PROBLEM. All the trees and branches left
/// are no measure: a tree is kept some hours after its worker ended, so
/// their count is those hours' workers (trouble-worker-trees-and-loop-branches-are-left-f27083:
/// 201 of each with 190 workers ended that day, and 5 trees overdue).
/// Nor are the trees due: the sweep removes a few a pass, so a backlog is
/// due for a while with nothing wrong. The measure is the trees still
/// there a day after their worker ended (crate::builds::TREE_LATE), which
/// the sweep should have reached many passes ago.
pub(crate) const OVERDUE: usize = 50;

/// gp loop health's line on the trees and branches left: how many of each
/// (branches counted over `repos`), how many of them `gp loop clean`
/// would remove now, and a problem past [`OVERDUE`] branches due or trees
/// due for so long that the sweep can't be removing them.
pub(crate) fn health_line(home: &Path, repos: &[PathBuf]) -> Result<String, String> {
    let branches: usize = repos.iter().map(|r| branches(r).len()).sum();
    let none = Default::default();
    let due_trees = crate::builds::ended_worktrees(home, &none).len();
    let late_trees =
        crate::builds::ended_worktrees_after(home, &none, crate::builds::TREE_LATE).len();
    let late_branches = prune_branches(home, repos, gp_mcp::asks::now_ms(), true)
        .gone
        .len();
    health_words(trees(home), branches, due_trees, late_trees, late_branches)
}

fn health_words(
    trees: usize,
    branches: usize,
    due_trees: usize,
    late_trees: usize,
    late_branches: usize,
) -> Result<String, String> {
    if late_trees > OVERDUE || late_branches > OVERDUE {
        return Err(format!(
            "{late_trees} worker trees of workers that ended over a day ago and {late_branches} loop/ branches whose tree is gone are left (over {OVERDUE}; {trees} trees and {branches} branches in all): gp serve's sweep isn't removing them. gp loop clean removes them, their patch files, logs and records kept (--dry-run lists them)."
        ));
    }
    Ok(format!(
        "{trees} worker tree(s) and {branches} loop/ branch(es) left, {due_trees} tree(s) and {late_branches} branch(es) of them due to be cleaned"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git_t(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    /// Issue 52: a worker's branch goes once its tree is gone, unless its
    /// worker is at work or a card of its step waits; a branch that is no
    /// worker's is never touched, and a dry run deletes nothing.
    #[test]
    fn a_branch_whose_tree_is_gone_goes_unless_a_card_waits() {
        let t = tempfile::tempdir().unwrap();
        let (home, repo) = (t.path().join("home"), t.path().join("repo"));
        fs::create_dir_all(&repo).unwrap();
        git_t(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        git_t(&repo, &["add", "."]);
        git_t(&repo, &["commit", "-qm", "first"]);
        let now = 1_000 * 3_600_000;
        let (gone, tree, waits, live) = (
            "s00000000aa01",
            "s00000000aa02",
            "s00000000aa03",
            "s00000000aa04",
        );
        for id in [gone, tree, waits, live] {
            git_t(&repo, &["branch", &branch_of(id), "main"]);
        }
        git_t(&repo, &["branch", "loop/not-a-step", "main"]);
        // One still has its tree, one a card that waits, one a live worker.
        fs::create_dir_all(trees_dir(&home).join(tree)).unwrap();
        fs::create_dir_all(gp_mcp::asks::dir(&home)).unwrap();
        fs::write(
            gp_mcp::asks::dir(&home).join("k-1.json"),
            json!({"id": "k-1", "step": waits, "state": "open", "made_ms": now - 1000}).to_string(),
        )
        .unwrap();
        fs::create_dir_all(gp_mcp::steps::workers_dir(&home)).unwrap();
        fs::write(
            gp_mcp::steps::workers_dir(&home).join(format!("{live}.json")),
            json!({"step": {"id": live}, "state": "working", "pid": std::process::id()})
                .to_string(),
        )
        .unwrap();
        let repos = std::slice::from_ref(&repo);
        let dry = prune_branches(&home, repos, now, true).gone;
        assert_eq!(dry.len(), 1);
        assert_eq!(branches(&repo).len(), 4, "a dry run deletes nothing");
        let p = prune_branches(&home, repos, now, false);
        assert!(p.kept.is_empty(), "{:?}", p.kept);
        let v = &p.gone;
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["id"], gone);
        let mut left = branches(&repo);
        left.sort();
        assert_eq!(left, [tree, waits, live]);
        assert!(git(&repo, &["rev-parse", "--verify", "loop/not-a-step"]).is_ok());
        assert_eq!(
            words(&p, false).unwrap(),
            "Deleted 1 worker branch(es) (loop/STEP) whose worktree is gone"
        );
        assert_eq!(words(&Pruned::default(), false), None);
    }

    /// GitHub issue 283: a branch whose tree is gone but which holds a
    /// commit main lacks stays and is named; so does one git can't answer
    /// for (no `main` ref). A branch at main's tip still goes.
    #[test]
    fn a_branch_with_commits_main_lacks_or_no_answer_stays() {
        let t = tempfile::tempdir().unwrap();
        let (home, repo) = (t.path().join("home"), t.path().join("repo"));
        fs::create_dir_all(&repo).unwrap();
        git_t(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        git_t(&repo, &["add", "."]);
        git_t(&repo, &["commit", "-qm", "first"]);
        let (ahead, even) = ("s00000000ee01", "s00000000ee02");
        git_t(&repo, &["branch", &branch_of(even), "main"]);
        git_t(&repo, &["checkout", "-q", "-b", &branch_of(ahead)]);
        fs::write(repo.join("b.txt"), "b\n").unwrap();
        git_t(&repo, &["add", "."]);
        git_t(&repo, &["commit", "-qm", "unmerged"]);
        git_t(&repo, &["checkout", "-q", "main"]);
        let repos = std::slice::from_ref(&repo);
        let now = gp_mcp::asks::now_ms();
        let p = prune_branches(&home, repos, now, false);
        assert_eq!(p.gone.len(), 1);
        assert_eq!(p.gone[0]["id"], even);
        assert_eq!(p.kept.len(), 1);
        assert_eq!(p.kept[0]["id"], ahead);
        assert_eq!(branches(&repo), [ahead]);
        let w = words(&p, false).unwrap();
        assert!(
            w.contains(&format!("Kept loop/{ahead}")) && w.contains("holds 1 commit(s) main lacks"),
            "{w}"
        );

        // With no main ref git can't say: the branch stays, named.
        git_t(&repo, &["checkout", "-q", "--detach"]);
        git_t(&repo, &["branch", "-D", "main"]);
        let p = prune_branches(&home, repos, now, false);
        assert!(p.gone.is_empty(), "{:?}", p.gone);
        assert_eq!(p.kept.len(), 1);
        assert!(
            p.kept[0]["why"].as_str().unwrap().contains("git can't say"),
            "{:?}",
            p.kept
        );
        assert_eq!(branches(&repo), [ahead]);
    }

    /// Issue 52: gp loop health counts the trees and branches left, a
    /// problem only past the threshold of those overdue for cleaning
    /// (trouble-worker-trees-and-loop-branches-are-left-f27083): a day's
    /// workers leave over 200 trees that aren't due yet.
    #[test]
    fn health_counts_the_trees_and_branches_left() {
        assert_eq!(
            health_words(3, 5, 1, 0, 0).unwrap(),
            "3 worker tree(s) and 5 loop/ branch(es) left, 1 tree(s) and 0 branch(es) of them due to be cleaned"
        );
        assert!(
            health_words(201, 201, 150, 5, 0).is_ok(),
            "a backlog due, few of them a day late, is no problem"
        );
        let p = health_words(260, 270, 80, OVERDUE + 1, 2).unwrap_err();
        assert!(
            p.contains("51 worker trees of workers that ended over a day ago")
                && p.contains("gp loop clean"),
            "{p}"
        );
        assert!(health_words(0, 300, 0, 0, OVERDUE + 1).is_err());
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(trees_dir(t.path()).join("s00000000cc01")).unwrap();
        fs::create_dir_all(trees_dir(t.path()).join("not-a-step")).unwrap();
        assert_eq!(
            health_line(t.path(), &[]).unwrap(),
            "1 worker tree(s) and 0 loop/ branch(es) left, 0 tree(s) and 0 branch(es) of them due to be cleaned"
        );
    }

    /// trouble-worker-trees-and-loop-branches-are-left-f27083: a tree is
    /// due some hours after its worker ended (crate::builds::TREE_IDLE); a
    /// fresh one isn't.
    #[test]
    fn health_counts_a_tree_due_some_hours_after_its_worker_ended() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let now = gp_mcp::asks::now_ms();
        let hour = 3_600_000;
        fs::create_dir_all(gp_mcp::steps::workers_dir(home)).unwrap();
        for (id, last) in [
            ("s00000000dd01", now - 48 * hour),
            ("s00000000dd02", now - 60_000),
            ("s00000000dd03", now - 7 * hour),
        ] {
            fs::create_dir_all(trees_dir(home).join(id)).unwrap();
            fs::write(
                gp_mcp::steps::workers_dir(home).join(format!("{id}.json")),
                json!({"step": {"id": id}, "state": "done", "last_ms": last}).to_string(),
            )
            .unwrap();
        }
        assert_eq!(
            health_line(home, &[]).unwrap(),
            "3 worker tree(s) and 0 loop/ branch(es) left, 2 tree(s) and 0 branch(es) of them due to be cleaned"
        );
    }

    /// Issue 276: health names each worker branch holding commits main
    /// lacks, with how many; a merged one, a cherry-picked one and one
    /// whose worker is at work are not named.
    #[test]
    fn a_worker_branch_main_lacks_is_named_with_its_count() {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        git_t(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        git_t(&repo, &["add", "."]);
        git_t(&repo, &["commit", "-qm", "a"]);
        let ids = [
            "saaaaaaaaaaaa",
            "sbbbbbbbbbbbb",
            "scccccccccccc",
            "sdddddddddddd",
        ];
        for (i, id) in ids.iter().enumerate() {
            assert!(step_id_ok(id), "{id}");
            git_t(&repo, &["checkout", "-q", "-b", &branch_of(id), "main"]);
            for k in 0..=i {
                fs::write(repo.join(format!("{id}-{k}.txt")), "x\n").unwrap();
                git_t(&repo, &["add", "."]);
                git_t(&repo, &["commit", "-qm", &format!("{id} {k}")]);
            }
        }
        git_t(&repo, &["checkout", "-q", "main"]);
        // aaaaaa is merged, bbbbbb's two commits are cherry-picked.
        git_t(&repo, &["merge", "-q", "--no-edit", &branch_of(ids[0])]);
        git_t(&repo, &["cherry-pick", "main..loop/sbbbbbbbbbbbb"]);
        let home = t.path().join("home");
        let got = unmerged(&home, &repo, |id| id == ids[3]);
        assert_eq!(got, vec![(ids[2].to_owned(), 3)]);
        let lines = unmerged_lines(&repo, &got);
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].starts_with("loop/scccccccccccc in "),
            "{}",
            lines[0]
        );
        assert!(
            lines[0].contains("holds 3 commit(s) main lacks"),
            "{}",
            lines[0]
        );
        assert!(lines[0].contains("merge it into main"), "{}", lines[0]);
        assert!(lines[0].contains("or drop it"), "{}", lines[0]);
        // At rest, the fourth is named too.
        assert_eq!(unmerged(&home, &repo, |_| false).len(), 2);
    }

    /// GitHub issue 283: a branch whose commits are all on the home's
    /// in-progress branch counts as merged, as a tree's does
    /// (crate::builds::unmerged_commits): it is not named, and with its
    /// tree gone it is deleted. One with a commit neither holds stays.
    #[test]
    fn a_branch_merged_into_the_in_progress_branch_is_merged() {
        let t = tempfile::tempdir().unwrap();
        let (home, repo) = (t.path().join("home"), t.path().join("repo"));
        fs::create_dir_all(&repo).unwrap();
        git_t(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        git_t(&repo, &["add", "."]);
        git_t(&repo, &["commit", "-qm", "a"]);
        let (merged, ahead) = ("s00000000ff01", "s00000000ff02");
        for id in [merged, ahead] {
            git_t(&repo, &["checkout", "-q", "-b", &branch_of(id), "main"]);
            fs::write(repo.join(format!("{id}.txt")), "x\n").unwrap();
            git_t(&repo, &["add", "."]);
            git_t(&repo, &["commit", "-qm", id]);
        }
        git_t(&repo, &["checkout", "-q", "-b", "work", "main"]);
        git_t(&repo, &["merge", "-q", "--no-edit", &branch_of(merged)]);
        git_t(&repo, &["checkout", "-q", "main"]);
        crate::in_progress::set(&home, "work").unwrap();
        assert_eq!(commits_main_lacks(&home, &repo, &branch_of(merged)), Ok(0));
        assert_eq!(
            unmerged(&home, &repo, |_| false),
            vec![(ahead.to_owned(), 1)]
        );
        let p = prune_branches(
            &home,
            std::slice::from_ref(&repo),
            gp_mcp::asks::now_ms(),
            false,
        );
        assert_eq!(p.gone.len(), 1, "{:?}", p.gone);
        assert_eq!(p.gone[0]["id"], merged);
        assert_eq!(branches(&repo), [ahead]);
    }
}
