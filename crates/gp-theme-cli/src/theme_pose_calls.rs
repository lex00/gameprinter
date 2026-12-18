//! Every finished paid call of a theme's run, held against its poses'
//! candidates files (GitHub issue 177).
//!
//! A call of a pose (`enhance:CELL` of gp theme generate, the pose
//! editor's GENERATE and REMAKE and gp theme pose make; `edit:CELL` of gp
//! theme pose edit) that ended in the run's ledger (an `ended` line: the
//! service had its task, so it was a paid call whatever it cost) leaves a
//! line in `poses/CELL.candidates.jsonl` with its `call` (the ledger's
//! key) and `attempt`: a picture made (`outcome` made), or none, refused
//! by the model or failed, with the service's code and reason. A request
//! the service turned away before it made a task (a `rejected` line) is
//! no paid call and leaves none. A call of a section of a frame
//! (`enhance:CELL#sK`) is a part of the frame's candidate and is not
//! counted on its own.
//!
//! - [`check`]: the ledger's finished calls against the lines: the count
//!   of each, the calls no line names, and the lines that name a call the
//!   ledger has not finished or name none. Such a line made before gp
//!   kept every call ([`CALLS_KEPT_MS`]) is listed apart, as made before
//!   calls were kept, and fails nothing (GitHub issue 289). A candidate
//!   made by hand (uploaded, nudged, back from a pixel editor:
//!   gp_mcp::pose_hand) made no call: it is listed apart too, and fails
//!   nothing.
//! - [`backfill`]: the lines the ledger says were owed and are not there,
//!   from its `downloaded` lines (a made picture's sha256) and its
//!   `ended` lines with no picture. A line that is there and lacks its
//!   call, attempt or outcome is filled. A picture the run no longer has
//!   gets a line marked pruned: its words stay, it can't be picked.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::Result;
use gp_mcp::pose;
use serde::Serialize;
use serde_json::{Value, json};

/// When gp began to keep every paid call of a pose as a line that names
/// it: the landing of GitHub issue 177 (f99803e5, 2026-12-18 05:58 UTC),
/// in ms since the epoch. A line made before it, or with no time, that
/// names no call or a call the ledger never finished, is from before
/// calls were kept.
pub(crate) const CALLS_KEPT_MS: u64 = 1_797_573_490_000;

/// The pose a call of the ledger is of, by its id: `enhance:CELL` or
/// `edit:CELL`, never a section of a frame (`#sK`).
pub(crate) fn pose_of_call(call: &str) -> Option<&str> {
    let cell = call
        .strip_prefix("enhance:")
        .or_else(|| call.strip_prefix("edit:"))?;
    if cell.contains('#') {
        return None;
    }
    // CELL+MODEL is one of a pose's calls on several models at once.
    let cell = cell.split('+').next().unwrap_or(cell);
    (!cell.is_empty()).then_some(cell)
}

/// One paid call of a pose that ended, as the ledger says it.
#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Finished {
    pub(crate) call: String,
    pub(crate) cell: String,
    pub(crate) key: String,
    pub(crate) attempt: u32,
    pub(crate) task: String,
    pub(crate) model: String,
    pub(crate) status: String,
    pub(crate) credits: u32,
    pub(crate) code: String,
    pub(crate) reason: String,
    /// The sha256 of each picture its `downloaded` lines note.
    pub(crate) downloaded: Vec<String>,
}

impl Finished {
    fn made(&self) -> bool {
        self.status == "SUCCEEDED"
    }
}

/// Every paid call of a pose that ended in the run's ledger, in the order
/// they ended. A call is its key and attempt.
pub(crate) fn finished(run: &Path) -> Vec<Finished> {
    let text = pose::ledger_text(run);
    let mut out: Vec<Finished> = Vec::new();
    let mut at: BTreeMap<(String, u32), usize> = BTreeMap::new();
    let mut downloads: Vec<(String, u32, String)> = Vec::new();
    for l in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let call = s("call");
        let Some(cell) = pose_of_call(&call) else {
            continue;
        };
        let key = s("key");
        let attempt = v["attempt"].as_u64().unwrap_or(0) as u32;
        match v["event"].as_str() {
            Some("ended") => {
                at.insert((key.clone(), attempt), out.len());
                out.push(Finished {
                    cell: cell.to_owned(),
                    call: call.clone(),
                    key,
                    attempt,
                    task: s("task"),
                    model: s("model"),
                    status: s("status"),
                    credits: v["credits"].as_u64().unwrap_or(0) as u32,
                    code: s("failure_code"),
                    reason: s("note"),
                    downloaded: Vec::new(),
                });
            }
            Some("downloaded") => {
                let sha = s("note");
                if !sha.is_empty() {
                    downloads.push((key, attempt, sha));
                }
            }
            _ => {}
        }
    }
    for (key, attempt, sha) in downloads {
        if let Some(&i) = at.get(&(key, attempt)) {
            out[i].downloaded.push(sha);
        }
    }
    out
}

/// The poses with a candidates file in the run, and those the ledger names.
fn cells(run: &Path, calls: &[Finished]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = calls.iter().map(|c| c.cell.clone()).collect();
    for e in fs::read_dir(pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(cell) = e
            .file_name()
            .to_str()
            .and_then(|n| n.strip_suffix(".candidates.jsonl"))
        {
            out.insert(cell.to_owned());
        }
    }
    out
}

/// What [`check`] found.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Count {
    /// The paid calls of poses the ledger has finished.
    pub(crate) finished: usize,
    /// Of those, the calls a made line names, and those a refused or
    /// failed line names.
    pub(crate) candidates: usize,
    pub(crate) refusals: usize,
    /// Each finished call no line names, as `CELL KEY attempt N (status)`.
    pub(crate) unaccounted: Vec<String>,
    /// The lines made after calls were kept that name a call the ledger
    /// has not finished, as `CELL KEY attempt N`.
    pub(crate) strays: Vec<String>,
    /// The lines made after calls were kept that name no call, as `CELL
    /// SHA12`.
    pub(crate) unnamed: Vec<String>,
    /// The lines made before calls were kept ([`CALLS_KEPT_MS`]) that name
    /// no call or one the ledger has not finished: counted apart, no
    /// failure.
    pub(crate) before: Vec<String>,
    /// The candidates made by hand, with no call (gp_mcp::pose_hand), as
    /// `CELL SHA12 (ORIGIN)`: counted apart, no failure.
    pub(crate) by_hand: Vec<String>,
}

impl Count {
    pub(crate) fn holds(&self) -> bool {
        self.finished == self.candidates + self.refusals
            && self.unaccounted.is_empty()
            && self.strays.is_empty()
            && self.unnamed.is_empty()
    }

    pub(crate) fn text(&self) -> String {
        let mut t = format!(
            "{} finished paid call(s) of poses in the ledger; {} with a candidate line, {} with a recorded refusal or failure\n",
            self.finished, self.candidates, self.refusals
        );
        for u in &self.unaccounted {
            t.push_str(&format!("no line: {u}\n"));
        }
        for s in &self.strays {
            t.push_str(&format!(
                "a line of a call the ledger has not finished: {s}\n"
            ));
        }
        for u in &self.unnamed {
            t.push_str(&format!(
                "a line made after calls were kept that names no call: {u}\n"
            ));
        }
        if !self.by_hand.is_empty() {
            t.push_str(&format!(
                "{} candidate(s) made by hand, no call, counted apart:\n",
                self.by_hand.len()
            ));
            for h in &self.by_hand {
                t.push_str(&format!("  {h}\n"));
            }
        }
        if !self.before.is_empty() {
            t.push_str(&format!(
                "{} candidate line(s) before calls were kept, counted apart:\n",
                self.before.len()
            ));
            for b in &self.before {
                t.push_str(&format!("  {b}\n"));
            }
        }
        t.push_str(if self.holds() {
            "the count holds: finished calls = candidates + refusals\n"
        } else {
            "the count does not hold: gp theme pose backfill GAME THEME writes the lines the ledger says are owed\n"
        });
        t
    }
}

/// Holds the run's ledger to its poses' candidates files: each finished
/// paid call of a pose must be named by a line, made or not. Reads only.
pub(crate) fn check(run: &Path) -> Count {
    let calls = finished(run);
    let mut named: BTreeMap<(String, u32), bool> = BTreeMap::new();
    let mut c = Count {
        finished: calls.len(),
        ..Count::default()
    };
    let ended: BTreeSet<(String, u32)> = calls.iter().map(|f| (f.key.clone(), f.attempt)).collect();
    for cell in cells(run, &calls) {
        for l in pose::call_lines(run, &cell) {
            let old = l.made_ms < CALLS_KEPT_MS;
            let sha = if l.sha256.is_empty() {
                "(no picture)".to_owned()
            } else {
                pose::sha12(&l.sha256).to_owned()
            };
            // Made by hand: no call, whatever call it took its recipe from.
            if gp_mcp::pose_hand::by_hand(&l) {
                c.by_hand.push(format!("{cell} {sha} ({})", l.origin));
                continue;
            }
            if l.call.is_empty() {
                if old {
                    c.before.push(format!("{cell} {sha}: names no call"));
                } else {
                    c.unnamed.push(format!("{cell} {sha}"));
                }
                continue;
            }
            let k = (l.call.clone(), l.attempt);
            if !ended.contains(&k) {
                let s = format!("{cell} {} attempt {}", l.call, l.attempt);
                if old {
                    c.before.push(format!(
                        "{cell} {sha}: names {} attempt {}, which the ledger never finished",
                        l.call, l.attempt
                    ));
                } else if !c.strays.contains(&s) {
                    c.strays.push(s);
                }
                continue;
            }
            let made = l.is_made();
            named.entry(k).and_modify(|m| *m |= made).or_insert(made);
        }
    }
    for f in &calls {
        match named.get(&(f.key.clone(), f.attempt)) {
            Some(true) => c.candidates += 1,
            Some(false) => c.refusals += 1,
            None => c.unaccounted.push(format!(
                "{} {} attempt {} ({})",
                f.cell, f.key, f.attempt, f.status
            )),
        }
    }
    c
}

/// What [`backfill`] wrote, or would.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Backfill {
    /// Lines there that got their call, attempt or outcome, as `CELL SHA12`.
    pub(crate) filled: Vec<String>,
    /// Made lines written, as `CELL SHA12` (pruned: the run lacks the picture).
    pub(crate) added: Vec<String>,
    /// Refused or failed lines written, as `CELL KEY attempt N`.
    pub(crate) unmade: Vec<String>,
    pub(crate) written: bool,
}

impl Backfill {
    pub(crate) fn text(&self) -> String {
        let mut t = String::new();
        let verb = if self.written { "" } else { "would be " };
        for f in &self.filled {
            t.push_str(&format!("{verb}filled: {f}\n"));
        }
        for a in &self.added {
            t.push_str(&format!("{verb}added: {a}\n"));
        }
        for u in &self.unmade {
            t.push_str(&format!("{verb}added, no picture: {u}\n"));
        }
        t.push_str(&format!(
            "{} line(s) {}filled, {} made line(s) and {} refused or failed line(s) {}added{}\n",
            self.filled.len(),
            verb,
            self.added.len(),
            self.unmade.len(),
            verb,
            if self.written || self.filled.len() + self.added.len() + self.unmade.len() == 0 {
                ""
            } else {
                "; nothing was written: give --write"
            }
        ));
        t
    }
}

/// Writes the lines the ledger says each pose's candidates file owes
/// (module doc). With `write` false it writes nothing. A pose's file is
/// written whole, every line it had kept with its words, by a rename.
pub(crate) fn backfill(run: &Path, write: bool) -> Result<Backfill> {
    let calls = finished(run);
    let mut b = Backfill::default();
    let mut by_cell: BTreeMap<String, Vec<&Finished>> = BTreeMap::new();
    for f in &calls {
        by_cell.entry(f.cell.clone()).or_default().push(f);
    }
    for (cell, calls) in by_cell {
        let file = pose::candidates_path(run, &cell);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let mut lines: Vec<Value> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap_or(Value::String(l.to_owned())))
            .collect();
        let before = lines.clone();
        let named = |lines: &[Value], key: &str, attempt: u32| {
            lines.iter().any(|v| {
                v["call"].as_str() == Some(key)
                    && v["attempt"].as_u64().unwrap_or(0) as u32 == attempt
            })
        };
        for f in calls {
            // A call that made pictures is found by them, not by its
            // name: an older line names the call with no attempt.
            if !f.made() {
                // Only a line with no picture can be this call's: an
                // older made line names a later attempt with none.
                let unmade_named = lines.iter().any(|v| {
                    v["sha256"].as_str().is_none_or(str::is_empty)
                        && v["call"].as_str() == Some(f.key.as_str())
                        && v["attempt"].as_u64().unwrap_or(0) as u32 == f.attempt
                });
                if unmade_named {
                    continue;
                }
                let mut v = json!({
                    "sha256": "",
                    "round": 0,
                    "model": f.model,
                    "credits": f.credits,
                    "call": f.key,
                    "task": f.task,
                    "origin": "backfill",
                    "outcome": pose::unmade_outcome(&f.code),
                    "code": f.code,
                    "reason": f.reason,
                });
                if f.attempt > 0 {
                    v["attempt"] = json!(f.attempt);
                }
                lines.push(v);
                b.unmade
                    .push(format!("{cell} {} attempt {}", f.key, f.attempt));
                continue;
            }
            // The line of each picture it made: by its sha256, or for an
            // edit (whose picture is pasted back, so its own) by its task.
            let mut any = false;
            for sha in &f.downloaded {
                let at = lines
                    .iter()
                    .position(|v| v["sha256"].as_str() == Some(sha.as_str()));
                let at = at.or_else(|| {
                    (f.call.starts_with("edit:") && !f.task.is_empty())
                        .then(|| {
                            lines.iter().position(|v| {
                                v["task"].as_str() == Some(f.task.as_str())
                                    && v["call"].as_str().is_none_or(str::is_empty)
                            })
                        })
                        .flatten()
                });
                match at {
                    Some(i) => {
                        let v = &mut lines[i];
                        let had = v.clone();
                        if v["call"].as_str().is_none_or(str::is_empty) {
                            v["call"] = json!(f.key);
                        }
                        if v["call"].as_str() == Some(f.key.as_str())
                            && f.attempt > 0
                            && v["attempt"].as_u64().unwrap_or(0) == 0
                        {
                            v["attempt"] = json!(f.attempt);
                        }
                        if v["task"].as_str().is_none_or(str::is_empty) && !f.task.is_empty() {
                            v["task"] = json!(f.task);
                        }
                        if v["origin"].as_str().is_none_or(str::is_empty) {
                            v["origin"] = json!(pose::origin_of_call(&f.call));
                        }
                        if v["outcome"].as_str().is_none_or(str::is_empty) {
                            v["outcome"] = json!(pose::OUTCOME_MADE);
                        }
                        if *v != had {
                            b.filled.push(format!("{cell} {}", pose::sha12(sha)));
                        }
                    }
                    None => {
                        let round = lines
                            .iter()
                            .filter_map(|v| v["round"].as_u64())
                            .max()
                            .unwrap_or(0)
                            + 1;
                        let mut v = json!({
                            "sha256": sha,
                            "round": round,
                            "model": f.model,
                            "credits": f.credits,
                            "call": f.key,
                            "task": f.task,
                            "origin": "backfill",
                            "outcome": pose::OUTCOME_MADE,
                        });
                        if f.attempt > 0 {
                            v["attempt"] = json!(f.attempt);
                        }
                        let have = pose::picture(run, &cell, sha).is_file()
                            || run.join("kept").join(format!("{sha}.png")).is_file();
                        if !have {
                            v["pruned"] = json!(true);
                        }
                        lines.push(v);
                        b.added.push(format!(
                            "{cell} {}{}",
                            pose::sha12(sha),
                            if have {
                                ""
                            } else {
                                " (pruned: the run lacks its picture)"
                            }
                        ));
                    }
                }
                any = true;
            }
            // Succeeded with no picture downloaded: failed to fetch.
            if !any && !named(&lines, &f.key, f.attempt) {
                let mut v = json!({
                    "sha256": "",
                    "round": 0,
                    "model": f.model,
                    "credits": f.credits,
                    "call": f.key,
                    "task": f.task,
                    "origin": "backfill",
                    "outcome": pose::OUTCOME_FAILED,
                    "code": "NOT_DOWNLOADED",
                    "reason": "the task succeeded and its picture was never downloaded",
                });
                if f.attempt > 0 {
                    v["attempt"] = json!(f.attempt);
                }
                lines.push(v);
                b.unmade
                    .push(format!("{cell} {} attempt {}", f.key, f.attempt));
            }
        }
        // Every line with a picture is a made one, whatever the ledger
        // still has of its call.
        for v in lines.iter_mut() {
            if v["sha256"].as_str().is_none_or(str::is_empty)
                || !v["outcome"].as_str().is_none_or(str::is_empty)
            {
                continue;
            }
            let call = v["call"].as_str().unwrap_or("").to_owned();
            v["outcome"] = json!(pose::OUTCOME_MADE);
            if v["origin"].as_str().is_none_or(str::is_empty) {
                v["origin"] = json!(pose::origin_of_call(&call));
            }
            b.filled.push(format!(
                "{cell} {}",
                pose::sha12(v["sha256"].as_str().unwrap_or(""))
            ));
        }
        if write && lines != before {
            let mut out = String::new();
            for v in &lines {
                match v {
                    Value::String(raw) => out.push_str(raw),
                    v => out.push_str(&v.to_string()),
                }
                out.push('\n');
            }
            if let Some(d) = file.parent() {
                fs::create_dir_all(d)?;
            }
            let tmp = file.with_extension("jsonl.backfill");
            fs::write(&tmp, out)?;
            fs::rename(&tmp, &file)?;
        }
    }
    b.written = write;
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(v: Value) -> String {
        format!("{v}\n")
    }

    /// A run with one made call (its line has no call yet), one made
    /// call with no line, one refused call and a rejected request.
    fn run_with_ledger() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        let ended = |key: &str, task: &str, status: &str, code: Option<&str>| {
            // The ledger's call is the call's id, its key's words before
            // the @: a section of a frame is `enhance:CELL#sK`.
            let call = key.split('@').next().unwrap_or(key);
            let mut v = json!({"event": "ended", "call": call, "key": key, "attempt": 0, "model": "seedream5.5", "task": task, "status": status, "credits": 2});
            if let Some(c) = code {
                v["failure_code"] = json!(c);
                v["note"] = json!("Text prompt did not pass moderation check");
                v["credits"] = json!(0);
            }
            line(v)
        };
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let ledger = [
            ended("enhance:R01@1", "t1", "SUCCEEDED", None),
            line(json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 0, "note": a})),
            ended("enhance:R01@2", "t2", "SUCCEEDED", None),
            line(json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@2", "attempt": 0, "note": b})),
            ended("enhance:R01@3", "t3", "FAILED", Some("INPUT_PREPROCESSING.SAFETY.TEXT")),
            line(json!({"event": "rejected", "call": "enhance:R01", "key": "enhance:R01@4", "attempt": 0, "status": "HTTP 400"})),
            ended("enhance:R01#s0@5", "t5", "SUCCEEDED", None),
        ]
        .concat();
        fs::write(run.join("ledger.jsonl"), ledger).unwrap();
        fs::write(run.join(format!("poses/R01/{a}.png")), b"png").unwrap();
        fs::write(
            run.join("poses/R01.candidates.jsonl"),
            line(json!({"sha256": a, "round": 1, "model": "seedream5.5", "credits": 2, "prompt": "Draw him."})),
        )
        .unwrap();
        d
    }

    /// An older line names its call with no attempt: the call's failed
    /// first attempt still gets its own line, the line its picture is
    /// gets the attempt that made it, and a call on several models at once
    /// (`CELL+MODEL`) is the pose's.
    #[test]
    fn backfill_finds_a_made_call_by_its_picture_not_its_name() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        let a = "a".repeat(64);
        let c = "c".repeat(64);
        let ledger = [
            line(json!({"event": "ended", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 0, "task": "t1", "status": "FAILED", "failure_code": "SAFETY.OUTPUT", "note": "refused", "credits": 0})),
            line(json!({"event": "ended", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 1, "task": "t2", "status": "SUCCEEDED", "credits": 2})),
            line(json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 1, "note": a})),
            line(json!({"event": "ended", "call": "enhance:R01+other", "key": "enhance:R01+other@2", "attempt": 0, "task": "t3", "status": "SUCCEEDED", "credits": 2})),
            line(json!({"event": "downloaded", "call": "enhance:R01+other", "key": "enhance:R01+other@2", "attempt": 0, "note": c})),
        ]
        .concat();
        fs::write(run.join("ledger.jsonl"), ledger).unwrap();
        fs::write(run.join(format!("poses/R01/{a}.png")), b"png").unwrap();
        fs::write(
            run.join("poses/R01.candidates.jsonl"),
            line(json!({"sha256": a, "round": 1, "model": "seedream5.5", "credits": 2, "call": "enhance:R01@1", "prompt": "Draw him."})),
        )
        .unwrap();
        let done = backfill(run, true).unwrap();
        assert_eq!(
            (done.filled.len(), done.added.len(), done.unmade.len()),
            (1, 1, 1)
        );
        let lines = pose::call_lines(run, "R01");
        assert_eq!((lines[0].attempt, lines[0].outcome.as_str()), (1, "made"));
        assert!(
            lines
                .iter()
                .any(|l| l.call == "enhance:R01@1" && l.attempt == 0 && l.outcome == "refused")
        );
        assert!(lines.iter().any(|l| l.call == "enhance:R01+other@2"));
        assert!(!run.join("poses/R01+other.candidates.jsonl").exists());
        assert!(check(run).holds());
    }

    #[test]
    fn the_check_counts_finished_calls_against_candidates_and_refusals() {
        let d = run_with_ledger();
        let c = check(d.path());
        // Three finished calls of the pose; the rejected request and the
        // section's call are not counted.
        assert_eq!(c.finished, 3);
        assert_eq!((c.candidates, c.refusals), (0, 0));
        assert_eq!(c.unaccounted.len(), 3);
        // Its line with no call and no time is from before calls were kept.
        assert!(c.unnamed.is_empty());
        assert_eq!(c.before, [format!("R01 {}: names no call", "a".repeat(12))]);
        assert!(!c.holds());
    }

    /// GitHub issue 289: an old edit's line whose call the ledger never
    /// finished and an old line that names no call are listed as before
    /// calls were kept and fail nothing; the same lines made after calls
    /// were kept fail.
    #[test]
    fn lines_from_before_calls_were_kept_are_counted_apart() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        fs::create_dir_all(run.join("poses")).unwrap();
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let c = "c".repeat(64);
        let ledger = [
            line(json!({"event": "ended", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 0, "task": "t1", "status": "SUCCEEDED", "credits": 2})),
            line(json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 0, "note": c})),
        ]
        .concat();
        fs::write(run.join("ledger.jsonl"), ledger).unwrap();
        let lines = |at: u64| {
            [
                line(json!({"sha256": a, "round": 1, "model": "seedream5.5", "credits": 2, "made_ms": at})),
                line(json!({"sha256": b, "round": 2, "model": "seedream5.5", "credits": 2, "made_ms": at, "call": "edit:R01@9", "task": "t9", "origin": "edit"})),
                line(json!({"sha256": c, "round": 3, "model": "seedream5.5", "credits": 2, "made_ms": CALLS_KEPT_MS + 5, "call": "enhance:R01@1", "outcome": "made"})),
            ]
            .concat()
        };
        let file = run.join("poses/R01.candidates.jsonl");
        fs::write(&file, lines(CALLS_KEPT_MS - 1)).unwrap();
        let n = check(run);
        assert_eq!((n.finished, n.candidates, n.refusals), (1, 1, 0));
        assert!(n.strays.is_empty() && n.unnamed.is_empty(), "{n:?}");
        assert_eq!(
            n.before,
            [
                "R01 aaaaaaaaaaaa: names no call".to_owned(),
                "R01 bbbbbbbbbbbb: names edit:R01@9 attempt 0, which the ledger never finished"
                    .to_owned()
            ]
        );
        assert!(n.holds(), "{}", n.text());
        assert!(
            n.text()
                .contains("2 candidate line(s) before calls were kept, counted apart:\n"),
            "{}",
            n.text()
        );

        // Made after calls were kept, the same lines fail.
        fs::write(&file, lines(CALLS_KEPT_MS + 1)).unwrap();
        let n = check(run);
        assert!(n.before.is_empty(), "{n:?}");
        assert_eq!(n.unnamed, ["R01 aaaaaaaaaaaa"]);
        assert_eq!(n.strays, ["R01 edit:R01@9 attempt 0"]);
        assert!(!n.holds());
    }

    /// GitHub issue 289: an uploaded candidate and a nudged one made
    /// after calls were kept made no call: counted apart as made by hand,
    /// no failure. A model's line made then that names no call still fails.
    #[test]
    fn a_candidate_made_by_hand_is_counted_apart() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        let a = "a".repeat(64);
        let ledger = [
            line(json!({"event": "ended", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 1, "task": "t1", "status": "SUCCEEDED", "credits": 2})),
            line(json!({"event": "downloaded", "call": "enhance:R01", "key": "enhance:R01@1", "attempt": 1, "note": a})),
        ]
        .concat();
        fs::write(run.join("ledger.jsonl"), ledger).unwrap();
        fs::write(
            run.join("poses/R01.candidates.jsonl"),
            line(json!({"sha256": a, "round": 1, "model": "seedream5.5", "credits": 2, "made_ms": CALLS_KEPT_MS + 1, "call": "enhance:R01@1", "attempt": 1, "outcome": "made"})),
        )
        .unwrap();
        let from = pose::call_lines(run, "R01").remove(0);
        let up = gp_mcp::pose_hand::Hand {
            origin: gp_mcp::pose_hand::ORIGIN_UPLOADED.into(),
            file: "mine.png".into(),
            ..Default::default()
        };
        gp_mcp::pose_hand::add(run, "R01", b"uploaded", &up).unwrap();
        let nudge = gp_mcp::pose_hand::Hand {
            origin: gp_mcp::pose_hand::ORIGIN_NUDGE.into(),
            from: Some(from),
            ..Default::default()
        };
        gp_mcp::pose_hand::add(run, "R01", b"nudged", &nudge).unwrap();
        let n = check(run);
        assert!(n.holds(), "{}", n.text());
        assert_eq!((n.finished, n.candidates), (1, 1));
        assert_eq!(n.by_hand.len(), 2, "{n:?}");
        assert!(n.by_hand[0].ends_with("(uploaded)"), "{n:?}");
        assert!(n.by_hand[1].ends_with("(nudge)"), "{n:?}");
        assert!(
            n.text().contains("2 candidate(s) made by hand, no call"),
            "{}",
            n.text()
        );
        // A model's line made after calls were kept naming no call fails.
        let b = "b".repeat(64);
        gp_evidence::jsonl::append(
            &run.join("poses/R01.candidates.jsonl"),
            &line(json!({"sha256": b, "round": 4, "model": "seedream5.5", "credits": 2, "made_ms": CALLS_KEPT_MS + 9, "outcome": "made"})),
        )
        .unwrap();
        let n = check(run);
        assert_eq!(n.unnamed, ["R01 bbbbbbbbbbbb"]);
        assert!(!n.holds());
    }

    #[test]
    fn backfill_writes_what_the_ledger_owes_and_then_the_count_holds() {
        let d = run_with_ledger();
        let run = d.path();
        let before = fs::read_to_string(run.join("poses/R01.candidates.jsonl")).unwrap();
        let dry = backfill(run, false).unwrap();
        assert_eq!(
            (dry.filled.len(), dry.added.len(), dry.unmade.len()),
            (1, 1, 1)
        );
        assert_eq!(
            fs::read_to_string(run.join("poses/R01.candidates.jsonl")).unwrap(),
            before,
            "a dry run writes nothing"
        );
        backfill(run, true).unwrap();
        let lines = pose::call_lines(run, "R01");
        assert_eq!(lines.len(), 3);
        // The line there keeps its words and gets its call.
        assert_eq!(lines[0].prompt, "Draw him.");
        assert_eq!(lines[0].call, "enhance:R01@1");
        assert_eq!(lines[0].outcome, "made");
        // The picture the run lacks is a pruned line.
        assert!(lines.iter().any(|l| l.call == "enhance:R01@2" && l.pruned));
        let refused = lines.iter().find(|l| l.call == "enhance:R01@3").unwrap();
        assert_eq!(refused.outcome, "refused");
        assert_eq!(refused.code, "INPUT_PREPROCESSING.SAFETY.TEXT");
        assert!(refused.reason.contains("moderation"));
        // The refusal is no candidate to pick.
        assert_eq!(pose::candidates(run, "R01").len(), 2);
        assert!(check(run).holds());
        // Run again, it writes nothing more.
        let again = backfill(run, true).unwrap();
        assert!(again.filled.is_empty() && again.added.is_empty() && again.unmade.is_empty());
    }
}
