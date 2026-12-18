//! A loop step's time spent waiting for a lock (row
//! dry-runs-dont-wait-behind-the-gate-lock). The model gate that wrote
//! these records is gone (GitHub issue 195); the reading stays for a lock
//! that keeps one. A gate a worker
//! starts through gp_run has `GP_STEP` set; while it waits for its lock
//! (`gate.lock`, `tool.lock`) it keeps a record of the wait in
//! `$GP_HOME/work/loop/lock-waits/`, closed when it holds the lock. That
//! time isn't the worker's: the runner's clock for the step
//! (serve/runner.rs) and gp_run's limit for the call (run::run_limited)
//! leave it out, so a dry run that stands two hours in line neither runs
//! out its worker's hour nor its own call's.
//!
//! On 2026-11-30 a day's 44 takings of `gate.lock` waited 729 minutes, the
//! longest 119, and three game rows read "its time ran out (60 minutes)"
//! while their dry runs stood in that line.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// A record older than this is cleared by the next gate that waits.
const KEEP_MS: u64 = 2 * 24 * 3600 * 1000;

/// Where the records are.
pub fn dir(home: &Path) -> PathBuf {
    crate::steps::loop_dir(home).join("lock-waits")
}

/// One gate's wait: there while it waits, closed (`to_ms`) once it holds the
/// lock or gives up.
pub struct Waiting {
    path: PathBuf,
    rec: Value,
}

impl Waiting {
    /// The wait of this process for `lock`, when it runs as a loop step
    /// (`GP_STEP` and `GP_HOME` set); `None` otherwise.
    pub fn from_env(lock: &str) -> Option<Self> {
        let step = std::env::var(crate::steps::STEP_ENV)
            .ok()
            .filter(|s| !s.is_empty())?;
        let home = std::env::var_os("GP_HOME").filter(|h| !h.is_empty())?;
        Self::start(
            Path::new(&home),
            &step,
            std::process::id(),
            lock,
            crate::asks::now_ms(),
        )
    }

    /// Writes the record of `pid`'s wait for `lock` from `from_ms`, as step
    /// `step` of `home`'s loop. `None` when it can't be written: the wait
    /// is then counted as the step's, as before.
    pub fn start(home: &Path, step: &str, pid: u32, lock: &str, from_ms: u64) -> Option<Self> {
        let d = dir(home);
        fs::create_dir_all(&d).ok()?;
        prune(&d, from_ms);
        let path = d.join(format!("{step}.{pid}.{from_ms}.json"));
        let rec = json!({
            "step": step, "pid": pid, "lock": lock,
            "from_ms": from_ms, "to_ms": null,
        });
        write(&path, &rec).ok()?;
        Some(Self { path, rec })
    }

    /// Closes the record at `to_ms`.
    pub fn end_at(mut self, to_ms: u64) {
        self.close(to_ms);
    }

    fn close(&mut self, to_ms: u64) {
        if self.rec["to_ms"].is_null() {
            self.rec["to_ms"] = json!(to_ms);
            let _ = write(&self.path, &self.rec);
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.close(crate::asks::now_ms());
    }
}

fn write(path: &Path, rec: &Value) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, rec.to_string())?;
    fs::rename(&tmp, path)
}

/// Clears the records that ended (or began, if never closed) over
/// [`KEEP_MS`] before `now_ms`.
fn prune(d: &Path, now_ms: u64) {
    for (path, rec) in records(d) {
        let last = rec["to_ms"]
            .as_u64()
            .or(rec["from_ms"].as_u64())
            .unwrap_or(0);
        if now_ms.saturating_sub(last) > KEEP_MS {
            let _ = fs::remove_file(path);
        }
    }
}

fn records(d: &Path) -> Vec<(PathBuf, Value)> {
    fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let v = serde_json::from_slice::<Value>(&fs::read(&p).ok()?).ok()?;
            Some((p, v))
        })
        .collect()
}

/// Which waits count.
#[derive(Debug, Clone, Copy)]
pub enum Whose<'a> {
    /// Every wait of a loop step (the runner's clock for its worker).
    Step(&'a str),
    /// The waits of one process (gp_run's limit for the gate it started).
    Pid(u32),
}

/// Milliseconds between `since_ms` and `now_ms` that `whose` spent waiting
/// for a gate's lock, each moment once (two calls of a step waiting at once
/// count as one wait). A wait not closed counts up to `now_ms` while its
/// process is there, and not at all once it is gone with no close.
pub fn waited_ms(home: &Path, whose: Whose, since_ms: u64, now_ms: u64) -> u64 {
    let mut spans: Vec<(u64, u64)> = records(&dir(home))
        .into_iter()
        .filter_map(|(_, r)| {
            let pid = r["pid"].as_u64()?;
            let mine = match whose {
                Whose::Step(s) => r["step"].as_str() == Some(s),
                Whose::Pid(p) => pid == u64::from(p),
            };
            if !mine {
                return None;
            }
            let from = r["from_ms"].as_u64()?;
            let to = match r["to_ms"].as_u64() {
                Some(t) => t,
                None if crate::proc::alive(pid) => now_ms,
                None => from,
            };
            let (from, to) = (from.max(since_ms), to.min(now_ms));
            (to > from).then_some((from, to))
        })
        .collect();
    spans.sort_unstable();
    let mut total = 0;
    let mut end = 0;
    for (from, to) in spans {
        let from = from.max(end);
        if to > from {
            total += to - from;
            end = to;
        }
    }
    total
}

/// Whether a run that began at `since_ms`, with `limit_ms` to work, is out
/// of time at `now_ms` once `waited_ms` of it, spent waiting for a gate's
/// lock, is left out.
pub fn out_of_time(since_ms: u64, now_ms: u64, waited_ms: u64, limit_ms: u64) -> bool {
    now_ms.saturating_sub(since_ms).saturating_sub(waited_ms) >= limit_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    /// The row's measure: a worker's step whose gate stood 40 minutes in
    /// line for its lock isn't out of its hour 70 minutes after it started,
    /// and one that never waited is; a second call waiting at the same time
    /// adds nothing, and another step's or process's waits count for none.
    #[test]
    fn time_waiting_for_the_gate_lock_is_not_the_steps() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let start = 1_000 * MIN;
        let me = std::process::id();
        // Two dry runs of the step stood in line, one 40 minutes, the other
        // 30 minutes of the same time; another step's gate waited too.
        Waiting::start(home, "s000000000001", me, "gate.lock", start + 5 * MIN)
            .unwrap()
            .end_at(start + 45 * MIN);
        Waiting::start(home, "s000000000001", me, "gate.lock", start + 10 * MIN)
            .unwrap()
            .end_at(start + 40 * MIN);
        Waiting::start(home, "s000000000002", 1, "tool.lock", start)
            .unwrap()
            .end_at(start + 60 * MIN);
        let now = start + 70 * MIN;
        let waited = waited_ms(home, Whose::Step("s000000000001"), start, now);
        assert_eq!(waited, 40 * MIN);
        assert!(!out_of_time(start, now, waited, 60 * MIN));
        // At 100 minutes it has worked 60 of them.
        assert!(out_of_time(start, start + 100 * MIN, waited, 60 * MIN));
        // A step with no wait runs out at 60 as before.
        let none = waited_ms(home, Whose::Step("s000000000003"), start, now);
        assert_eq!(none, 0);
        assert!(out_of_time(start, start + 60 * MIN, none, 60 * MIN));
        // By process: gp_run's call counts only its own gate's waits.
        assert_eq!(waited_ms(home, Whose::Pid(1), start, now), 60 * MIN);
        // A wait before the run began isn't its.
        assert_eq!(
            waited_ms(home, Whose::Pid(1), start + 50 * MIN, now),
            10 * MIN
        );
    }

    /// A wait still going counts up to now while its gate is there; one
    /// whose gate is gone with no close counts nothing, and the drop of a
    /// wait closes it.
    #[test]
    fn an_open_wait_counts_while_its_gate_is_there() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let start = 1_000 * MIN;
        let live = Waiting::start(home, "s1", std::process::id(), "gate.lock", start).unwrap();
        // A pid no process has.
        let gone = Waiting::start(home, "s1", u32::MAX - 7, "gate.lock", start).unwrap();
        std::mem::forget(gone);
        assert_eq!(
            waited_ms(home, Whose::Step("s1"), start, start + 7 * MIN),
            7 * MIN
        );
        drop(live);
        let rec = records(&dir(home));
        assert!(rec.iter().any(|(_, r)| r["to_ms"].is_u64()));
    }

    /// Records two days old go when the next wait starts.
    #[test]
    fn old_waits_are_cleared() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        Waiting::start(home, "s1", 1, "gate.lock", MIN)
            .unwrap()
            .end_at(2 * MIN);
        Waiting::start(home, "s2", 1, "gate.lock", 3 * 24 * 60 * MIN)
            .unwrap()
            .end_at(3 * 24 * 60 * MIN + 1);
        let left: Vec<String> = records(&dir(home))
            .into_iter()
            .map(|(_, r)| r["step"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(left, ["s2"]);
    }
}
