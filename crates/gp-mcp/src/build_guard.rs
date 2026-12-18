//! A gp older than the published one doesn't write the home's shared files
//! (GitHub issue 215's follow-up, in 276): the quest logs, the claims and
//! the cards. A writer on an old build was one of the collisions' causes:
//! it wrote what the newer gp had changed the meaning of.
//!
//! How two builds are ordered is how `gp loop health` orders them
//! (gp-cli's publish::builds_after): a published build is the file
//! `$GP_HOME/bin/gp-COMMIT`, and the publish log (`bin/published.jsonl`)
//! has a line a publish, oldest first. A build is older than the published
//! one when its commit's last line comes before the published one's. The
//! build a process runs is its own file, its link followed when it starts
//! ([`pin`]): one started as `bin/gp` would read as the newest once the
//! link moved. A gp run from a build tree (not a file of the home's
//! `bin/`), or a build the log doesn't name, can't be ordered, and writes.
//! Reads are never refused.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;

static RUNNING: OnceLock<Option<PathBuf>> = OnceLock::new();

thread_local! {
    /// A build this thread runs as in place of its own file, for a test.
    static PRETEND: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Notes the build this process runs, its link followed now. gp's main
/// calls it first; a later call keeps the first.
pub fn pin() {
    RUNNING.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .map(|e| std::fs::canonicalize(&e).unwrap_or(e))
    });
}

/// Runs this thread as build `build` (a file of a home's `bin/`) until
/// `None`: for a test of a refusal, with a made-up older build.
pub fn pretend_running(build: Option<PathBuf>) {
    PRETEND.with(|p| *p.borrow_mut() = build);
}

fn running() -> Option<PathBuf> {
    if let Some(p) = PRETEND.with(|p| p.borrow().clone()) {
        return Some(p);
    }
    pin();
    RUNNING.get().cloned().flatten()
}

/// The commit of a build file `gp-COMMIT`.
fn commit_of(build: &Path) -> Option<&str> {
    build
        .file_name()?
        .to_str()?
        .strip_prefix("gp-")
        .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The index of `commit`'s last line in the publish log.
fn last_line(log: &[Value], commit: &str) -> Option<usize> {
    log.iter().rposition(|l| {
        l["commit"]
            .as_str()
            .is_some_and(|c| c.starts_with(commit) || commit.starts_with(c))
    })
}

/// Why build `build` may not write `home`'s shared files: it is a build of
/// the home's `bin/` published before the one `bin/gp` names. None when it
/// is the published one, newer, or can't be ordered.
pub fn refusal_of(home: &Path, build: &Path) -> Option<String> {
    let bin = std::fs::canonicalize(home.join("bin")).ok()?;
    let build = std::fs::canonicalize(build).unwrap_or_else(|_| build.to_path_buf());
    if build.parent() != Some(bin.as_path()) {
        return None;
    }
    let published = std::fs::canonicalize(bin.join("gp")).ok()?;
    if published == build {
        return None;
    }
    let (ours, theirs) = (commit_of(&build)?, commit_of(&published)?);
    let log: Vec<Value> = std::fs::read_to_string(bin.join("published.jsonl"))
        .ok()?
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let (a, b) = (last_line(&log, ours)?, last_line(&log, theirs)?);
    (a < b).then(|| {
        format!(
            "this gp is build gp-{ours}, older than the published gp-{theirs}: it doesn't write the home's shared files (quest logs, claims, cards). Update: run it again as {} (the published build)",
            home.join("bin").join("gp").display()
        )
    })
}

/// Err with why when this process's gp may not write `home`'s shared
/// files ([`refusal_of`]); every writer of them asks first.
pub fn check(home: &Path) -> Result<(), String> {
    match running() {
        Some(b) => refusal_of(home, &b).map_or(Ok(()), Err),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home with builds `gp-aaaaaaaaaaaa` then `gp-bbbbbbbbbbbb`
    /// published, `bin/gp` naming the second.
    pub(crate) fn home_with_two_builds() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let bin = t.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let (old, new) = (bin.join("gp-aaaaaaaaaaaa"), bin.join("gp-bbbbbbbbbbbb"));
        std::fs::write(&old, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        std::os::unix::fs::symlink("gp-bbbbbbbbbbbb", bin.join("gp")).unwrap();
        std::fs::write(
            bin.join("published.jsonl"),
            "{\"commit\": \"aaaaaaaaaaaa1111\"}\n{\"commit\": \"bbbbbbbbbbbb2222\"}\n",
        )
        .unwrap();
        (t, old, new)
    }

    #[test]
    fn an_older_build_is_refused_naming_both_and_the_published_one_writes() {
        let (t, old, new) = home_with_two_builds();
        let home = t.path();
        let why = refusal_of(home, &old).expect("the older build is refused");
        assert!(why.contains("gp-aaaaaaaaaaaa"), "{why}");
        assert!(why.contains("gp-bbbbbbbbbbbb"), "{why}");
        assert!(why.contains("Update"), "{why}");
        assert_eq!(refusal_of(home, &new), None);
        assert_eq!(refusal_of(home, &home.join("bin").join("gp")), None);
        // A build from a tree, or one the log doesn't name, can't be
        // ordered: it writes.
        assert_eq!(refusal_of(home, Path::new("/tmp/target/debug/gp")), None);
        let odd = home.join("bin").join("gp-cccccccccccc");
        std::fs::write(&odd, "?").unwrap();
        assert_eq!(refusal_of(home, &odd), None);
        // The older build published again is the newest.
        std::fs::write(
            home.join("bin").join("published.jsonl"),
            "{\"commit\": \"aaaaaaaaaaaa\"}\n{\"commit\": \"bbbbbbbbbbbb\"}\n{\"commit\": \"aaaaaaaaaaaa\"}\n",
        )
        .unwrap();
        assert_eq!(refusal_of(home, &old), None);
        // check() goes by the build this thread runs.
        pretend_running(Some(new.clone()));
        assert_eq!(check(home), Ok(()));
        pretend_running(None);
    }

    /// A card is not written by an older build, and is still read.
    #[test]
    fn an_older_build_writes_no_card_and_reads_them() {
        let (t, old, _) = home_with_two_builds();
        let home = t.path();
        let v = serde_json::json!({"id": "t-1", "state": "open", "command": "gp x", "argv": []});
        crate::asks::write(home, &v).unwrap();
        pretend_running(Some(old));
        let err = crate::asks::write(home, &v).unwrap_err();
        let changed = crate::asks::update(home, "t-1", |c| {
            c["state"] = serde_json::json!("done");
            Ok(())
        });
        let read = crate::asks::read(home, "t-1");
        pretend_running(None);
        assert!(
            err.contains("older than the published gp-bbbbbbbbbbbb"),
            "{err}"
        );
        assert!(changed.unwrap_err().contains("gp-aaaaaaaaaaaa"));
        assert_eq!(read.unwrap()["state"], serde_json::json!("open"));
    }
}
