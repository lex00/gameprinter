//! A one-shot gp command older than the published one makes nothing new in
//! the home's shared files (GitHub issue 215's follow-up, in 276): no new
//! quest-log row, no new claim, no new card. A writer on an old build was
//! one of the collisions' causes: it wrote what the newer gp had changed
//! the meaning of.
//!
//! What it still does on an old build: it changes a card, a row or a claim
//! that is there already (a run's end, a child's pid, a mark, a status, a
//! claim given back), so work it started before a publish still ends and
//! is recorded. A refused end left a yes's card running, and the next gp
//! serve ran the paid call again. Three kinds of process are never
//! refused, whatever build they run: the home's gp serve (the process its
//! serve record names), which moves itself onto the published build once
//! its running yeses end; a gp mcp server ([`long_lived`]), which moves
//! between calls when it can (crate::follow) and whose writes until then
//! go through; and a loop worker and every gp it runs (`GP_STEP` set,
//! crate::steps::STEP_ENV), which stays on the gp its step started on by
//! design (gp-cli's port_run). Refused, they were left refusing until
//! something else restarted them or the run ended. So what is refused is
//! a one-shot command a person or an agent typed, on an older build,
//! making a new row, claim or card. `gp loop health` names a gp mcp on an
//! older build (crate::follow::health).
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

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

static RUNNING: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Set by a gp mcp server ([`long_lived`]).
static LONG_LIVED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// A build this thread runs as in place of its own file, for a test.
    static PRETEND: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Whether this thread runs as a gp mcp server, while [`PRETEND`] is set.
    static PRETEND_LONG: Cell<bool> = const { Cell::new(false) };
    /// Whether this thread runs as a loop worker, while [`PRETEND`] is set.
    static PRETEND_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// Marks this process as a gp mcp server: its writes are never refused
/// (the module's doc says why).
pub fn long_lived() {
    LONG_LIVED.store(true, Ordering::SeqCst);
}

/// Whether [`long_lived`] marked this process.
pub fn is_long_lived() -> bool {
    LONG_LIVED.load(Ordering::SeqCst)
}

/// Runs this thread as a loop worker or not while [`pretend_running`] is
/// set: for a test.
pub fn pretend_worker(yes: bool) {
    PRETEND_WORKER.with(|p| p.set(yes));
}

/// Runs this thread as a gp mcp server or not while [`pretend_running`]
/// is set: for a test.
pub fn pretend_long_lived(yes: bool) {
    PRETEND_LONG.with(|p| p.set(yes));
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

/// The build this process runs, and whether it is a gp mcp server or a
/// loop worker (or a gp one runs).
fn running() -> (Option<PathBuf>, bool) {
    if let Some(p) = PRETEND.with(|p| p.borrow().clone()) {
        let exempt = PRETEND_LONG.with(Cell::get) || PRETEND_WORKER.with(Cell::get);
        return (Some(p), exempt);
    }
    pin();
    let worker = std::env::var_os(crate::steps::STEP_ENV).is_some_and(|v| !v.is_empty());
    (RUNNING.get().cloned().flatten(), is_long_lived() || worker)
}

/// Whether this process is the home's gp serve: the one its serve record
/// names.
fn serves(home: &Path) -> bool {
    crate::asks::served(home)
        .is_some_and(|v| v["pid"].as_u64() == Some(u64::from(std::process::id())))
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

/// Why build `build` may make nothing new in `home`: it is a build of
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
            "this gp is build gp-{ours}, older than the published gp-{theirs}: it makes no new quest-log row, claim or card. Update: run it again as {} (the published build)",
            home.join("bin").join("gp").display()
        )
    })
}

/// Err with why when this process may not make a new row, claim or card
/// in `home` ([`refusal_of`]): it is a one-shot command of an older build.
/// The home's gp serve, a gp mcp server and a loop worker are never
/// refused. Only what makes something new asks; a change to what is there
/// doesn't.
pub fn check(home: &Path) -> Result<(), String> {
    let (Some(build), long) = running() else {
        return Ok(());
    };
    match refusal_of(home, &build) {
        Some(why) if !long && !serves(home) => Err(why),
        _ => Ok(()),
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

    /// An older one-shot build makes no new card, and still reads them and
    /// changes one that is there: a run's end, a child's pid, a mark.
    #[test]
    fn an_older_build_makes_no_card_and_changes_one_there() {
        let (t, old, _) = home_with_two_builds();
        let home = t.path();
        // A yes the runner runs, taken before the publish.
        let ran = serde_json::json!({"by": "runner", "state": "running", "at_ms": 1});
        let v = serde_json::json!({"id": "t-1", "state": "running", "command": "gp x", "argv": [], "ran": ran});
        crate::asks::write(home, &v).unwrap();
        pretend_running(Some(old));
        let new = serde_json::json!({"id": "t-2", "state": "open", "command": "gp x", "argv": []});
        let err = crate::asks::write(home, &new).unwrap_err();
        let child = crate::asks::set_child(home, "t-1", std::process::id());
        let ended = crate::asks::end_run(home, "t-1", "passed", &["done".into()], b"{}");
        let marked = crate::asks::mark(home, "t-1", "seen", serde_json::json!(true));
        let read = crate::asks::read(home, "t-1");
        pretend_running(None);
        assert!(
            err.contains("older than the published gp-bbbbbbbbbbbb"),
            "{err}"
        );
        assert!(crate::asks::read(home, "t-2").is_none());
        assert_eq!(child, Ok(()));
        assert_eq!(ended, Ok("passed"));
        assert_eq!(marked, Ok(()));
        let read = read.unwrap();
        assert_eq!(read["state"], serde_json::json!("used"));
        assert_eq!(read["ran"]["state"], serde_json::json!("passed"));
        assert_eq!(read["ran"]["child"], serde_json::json!(std::process::id()));
    }

    /// The home's gp serve (the process its serve record names) is never
    /// refused, whatever build it runs; it moves itself onto the new one.
    #[test]
    fn the_homes_gp_serve_on_an_older_build_is_not_refused() {
        let (t, old, _) = home_with_two_builds();
        let home = t.path();
        pretend_running(Some(old));
        let before = check(home);
        crate::asks::mark_served(home, 1, None).unwrap();
        let serving = check(home);
        let v = serde_json::json!({"id": "t-1", "state": "open", "command": "gp x", "argv": []});
        let made = crate::asks::write(home, &v);
        pretend_running(None);
        assert!(before.is_err());
        assert_eq!(serving, Ok(()));
        assert_eq!(made, Ok(()));
    }

    /// A port run's worker pinned to an older build still makes a card.
    #[test]
    fn a_worker_on_an_older_build_makes_a_card() {
        let (t, old, _) = home_with_two_builds();
        let home = t.path();
        pretend_running(Some(old));
        pretend_worker(true);
        let v = serde_json::json!({"id": "t-1", "state": "open", "command": "gp x", "argv": []});
        let made = crate::asks::write(home, &v);
        pretend_worker(false);
        pretend_running(None);
        assert_eq!(made, Ok(()));
    }

    /// A gp mcp server on an older build is never left refusing: its
    /// writes go through until it moves onto the published build.
    #[test]
    fn a_gp_mcp_server_on_an_older_build_is_not_refused() {
        let (t, old, _) = home_with_two_builds();
        let home = t.path();
        pretend_running(Some(old));
        pretend_long_lived(true);
        let mcp = check(home);
        pretend_long_lived(false);
        let one_shot = check(home);
        pretend_running(None);
        assert_eq!(mcp, Ok(()));
        assert!(one_shot.is_err());
    }
}
