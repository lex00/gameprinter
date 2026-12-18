//! A loop worker's commit or publish in the release worktree,
//! `$GP_HOME/work/release-main`, is refused (GitHub issue 270); a
//! person's goes on. The commit through the repo's own hooks
//! (`.githooks/pre-commit`, which runs `.githooks/release-tree-guard`),
//! the publish through `gp self publish`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn hooks() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.githooks")
}

fn git(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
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
        .env_remove("GP_WORKER")
        .env_remove("GP_STEP")
        .output()
        .unwrap()
}

fn ok(dir: &Path, args: &[&str]) {
    let o = git(dir, args);
    assert!(o.status.success(), "{args:?}: {o:?}");
}

/// A home with a checkout (on `work`) and its release worktree on main.
fn rig(t: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let (home, repo) = (t.join("home"), t.join("repo"));
    fs::create_dir_all(&repo).unwrap();
    ok(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("a.txt"), "a\n").unwrap();
    ok(&repo, &["add", "."]);
    ok(&repo, &["commit", "-q", "--no-verify", "-m", "first"]);
    ok(&repo, &["checkout", "-q", "-b", "work"]);
    let release = home.join("work").join("release-main");
    fs::create_dir_all(release.parent().unwrap()).unwrap();
    ok(
        &repo,
        &["worktree", "add", "-q", &release.to_string_lossy(), "main"],
    );
    (home, repo, release)
}

/// `git commit` in `dir` with the hooks of `hooks_dir`, as `who` (a
/// worker's GP_WORKER, or None for a person).
fn commit(home: &Path, dir: &Path, hooks_dir: &Path, who: Option<&str>) -> Output {
    fs::write(dir.join("b.txt"), format!("{who:?}\n")).unwrap();
    ok(dir, &["add", "b.txt"]);
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(["-c", "commit.gpgsign=false", "-c"])
        .arg(format!("core.hooksPath={}", hooks_dir.display()))
        .args(["commit", "-q", "-m", "b (#270)"])
        .env("GP_HOME", home)
        .env_remove("GP_WORKER")
        .env_remove("GP_STEP");
    if let Some(w) = who {
        c.env("GP_WORKER", w);
    }
    c.output().unwrap()
}

#[test]
fn a_workers_commit_in_the_release_worktree_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (home, repo, release) = rig(t.path());
    let head = |d: &Path| String::from_utf8(git(d, &["rev-parse", "HEAD"]).stdout).unwrap();
    let before = head(&release);
    // The repo's own pre-commit refuses it before anything else.
    let o = commit(&home, &release, &hooks(), Some("loop-s0000000000e1"));
    assert!(!o.status.success(), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("release worktree"), "{err}");
    assert_eq!(head(&release), before, "nothing was committed");

    // Only the guard, for the commits that go on: the rest of the hook
    // (the ROM checks) is no part of this.
    let guard_only = t.path().join("hooks");
    fs::create_dir_all(&guard_only).unwrap();
    let pre = guard_only.join("pre-commit");
    fs::write(
        &pre,
        format!(
            "#!/bin/bash\nexec {}\n",
            hooks().join("release-tree-guard").display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&pre, fs::Permissions::from_mode(0o755)).unwrap();
    }
    ok(&release, &["reset", "-q", "--hard"]);
    let o = commit(&home, &release, &guard_only, Some("loop-s0000000000e1"));
    assert!(!o.status.success(), "the guard alone refuses it too: {o:?}");
    ok(&release, &["reset", "-q", "--hard"]);
    // A person commits there (as `just release` may).
    let o = commit(&home, &release, &guard_only, None);
    assert!(o.status.success(), "{o:?}");
    // A worker commits in any other checkout.
    let o = commit(&home, &repo, &guard_only, Some("loop-s0000000000e1"));
    assert!(o.status.success(), "{o:?}");
}

#[test]
fn a_workers_publish_from_the_release_worktree_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (home, _repo, release) = rig(t.path());
    let publish = |who: Option<&str>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_gp"));
        c.args(["self", "publish"])
            .current_dir(&release)
            .env("GP_HOME", &home)
            .env("GP_NO_HINTS", "1")
            .env_remove("GP_WORKER")
            .env_remove("GP_STEP");
        if let Some(w) = who {
            c.env("GP_STEP", w);
        }
        c.output().unwrap()
    };
    let o = publish(Some("s0000000000e2"));
    assert!(!o.status.success(), "{o:?}");
    let said =
        String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
    assert!(said.contains("release worktree"), "{said}");
    assert!(!home.join("bin").join("gp").exists(), "nothing published");
    // A person's publish there isn't refused for it.
    let o = publish(None);
    let said =
        String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
    assert!(!said.contains("release worktree"), "{said}");
}
