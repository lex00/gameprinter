//! Claims on assets (GitHub issue 215): a writer takes a claim on what it
//! works on before it starts, so two writers don't take the same asset. A
//! loop worker claims its quest-log row (`row:GAME/ROW`) for gp serve's
//! process that watches it; a session that works a row by hand claims it
//! for a time ([`SESSION_FOR_MS`]). A second writer's claim on an asset
//! held is refused, naming the holder. A claim of a process that has ended,
//! or one past its time, is stale: it is released when it is read.
//!
//! One file a claim in `$GP_HOME/claims/`, made whole in one step (a
//! hard link of a written file), so two writers taking one asset at once
//! can't both have it. `gp loop health` lists the claims held, and a row
//! of the quest log shows its claim (`claimed_by`).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How long a session's claim holds when it isn't taken again: a session
/// has no process gp can watch.
pub(crate) const SESSION_FOR_MS: u64 = 2 * 60 * 60 * 1000;

/// One claim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Claim {
    /// What is claimed, such as `row:GAME/ROW`.
    pub asset: String,
    /// Who holds it: a loop worker (`loop-ID`), a session's worker name,
    /// or `page`.
    pub holder: String,
    /// The process whose end releases it; 0 for none (then `until_ms`).
    #[serde(default)]
    pub pid: u64,
    /// When it runs out, in ms; 0 for never (then `pid`).
    #[serde(default)]
    pub until_ms: u64,
    /// The gp build that took it.
    #[serde(default)]
    pub build: String,
    /// When it was taken, in ms.
    pub at_ms: u64,
}

impl Claim {
    /// A claim of `asset` by `holder`, for process `pid` (0 for none) or
    /// until `until_ms` (0 for never), taken at `now`.
    pub(crate) fn new(asset: &str, holder: &str, pid: u64, until_ms: u64, now: u64) -> Claim {
        Claim {
            asset: asset.to_owned(),
            holder: holder.to_owned(),
            pid,
            until_ms,
            build: env!("GP_VERSION_LINE").to_owned(),
            at_ms: now,
        }
    }

    /// Whether it still holds at `now`: its process runs and its time
    /// hasn't run out. A claim with neither a process nor a time holds
    /// until it is released.
    pub(crate) fn holds(&self, now: u64) -> bool {
        let process = self.pid == 0 || gp_mcp::proc::alive(self.pid);
        let time = self.until_ms == 0 || now < self.until_ms;
        process && time
    }

    /// The claim in words: "loop-s1 holds row:g/r (pid 12, since 10:00)".
    pub(crate) fn words(&self) -> String {
        let by = if self.pid != 0 {
            format!("pid {}", self.pid)
        } else {
            format!("until {}", utc_minute(self.until_ms))
        };
        format!("{} holds {} ({by})", self.holder, self.asset)
    }
}

/// A time in ms as `YYYY-MM-DD HH:MM UTC`.
fn utc_minute(ms: u64) -> String {
    let secs = ms / 1000;
    let day = secs % 86_400;
    let date = crate::game_new::date_of_days((secs / 86_400) as i64);
    format!("{date} {:02}:{:02} UTC", day / 3600, day / 60 % 60)
}

/// The asset a quest-log row is: `row:GAME/ROW`, as a step touches it.
pub(crate) fn row_asset(game: &str, row: &str) -> String {
    format!("row:{game}/{row}")
}

/// The folder of the home's claims.
pub(crate) fn dir(home: &Path) -> PathBuf {
    home.join("claims")
}

/// The file of `asset`'s claim: its name made safe, and a hash of the
/// whole, so two assets never share one.
fn file_of(home: &Path, asset: &str) -> PathBuf {
    let safe: String = asset
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let h = blake3::hash(asset.as_bytes()).to_hex();
    dir(home).join(format!("{safe}-{}.json", &h[..12]))
}

fn read_file(f: &Path) -> Option<Claim> {
    serde_json::from_slice(&fs::read(f).ok()?).ok()
}

/// The claim on `asset` that holds at `now`, releasing a stale one.
pub(crate) fn of(home: &Path, asset: &str, now: u64) -> Option<Claim> {
    let f = file_of(home, asset);
    let c = read_file(&f)?;
    if c.holds(now) {
        return Some(c);
    }
    release_stale(&f, &c);
    None
}

/// Why a claim wasn't taken: another holder's claim holds the asset, or
/// the claim could not be written (a full disk, a folder that can't be
/// written, a file system with no hard links). Either way the caller
/// doesn't hold the asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotTaken {
    /// Another holder's claim holds it.
    Held(Claim),
    /// The claim could not be written, and why.
    Unwritten(String),
}

impl NotTaken {
    /// Why, in words: "loop-s1 holds row:g/r (...)" or "its claim could
    /// not be written: ...".
    pub(crate) fn words(&self) -> String {
        match self {
            NotTaken::Held(c) => c.words(),
            NotTaken::Unwritten(why) => format!("its claim could not be written: {why}"),
        }
    }
}

/// Takes `claim`: Ok when its asset was free, held by a stale claim, or
/// held by the same holder already (then it is taken again, with this
/// process and time); Err [`NotTaken::Held`] with the claim that holds it
/// when another holder's does, and [`NotTaken::Unwritten`] when the claim
/// could not be written.
pub(crate) fn take(home: &Path, claim: &Claim) -> Result<(), NotTaken> {
    let f = file_of(home, &claim.asset);
    let unwritten = |what: &str, e: std::io::Error| {
        NotTaken::Unwritten(format!("{what} {}: {e}", dir(home).display()))
    };
    gp_mcp::build_guard::check(home).map_err(NotTaken::Unwritten)?;
    fs::create_dir_all(dir(home)).map_err(|e| unwritten("making", e))?;
    let text = serde_json::to_string(claim).expect("a claim serializes");
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dir(home).join(format!(
        ".{}.{}-{}.tmp",
        f.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default(),
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if let Err(e) = fs::write(&tmp, &text) {
        let _ = fs::remove_file(&tmp);
        return Err(unwritten("writing in", e));
    }
    let out = (|| {
        // Twice at most: once over a stale claim taken away.
        for _ in 0..2 {
            // A link fails when the file is there, so of two writers at
            // once, one has it.
            match fs::hard_link(&tmp, &f) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(unwritten("linking in", e)),
            }
            match read_file(&f) {
                Some(c) if c.holder == claim.holder => {
                    // Its own claim, taken again: a write over it.
                    return fs::rename(&tmp, &f).map_err(|e| unwritten("renaming in", e));
                }
                Some(c) if c.holds(claim.at_ms) => return Err(NotTaken::Held(c)),
                Some(c) => release_stale(&f, &c),
                // A claim is made whole by its link, so one that doesn't
                // read is damaged: taken away.
                None => {
                    let _ = fs::remove_file(&f);
                }
            }
        }
        Err(NotTaken::Held(read_file(&f).unwrap_or_else(|| {
            Claim::new(&claim.asset, "another writer", 0, 0, claim.at_ms)
        })))
    })();
    let _ = fs::remove_file(&tmp);
    out
}

/// Releases `holder`'s claim on `asset`; another holder's stays. Whether
/// one was released. A gp of any build gives back its own claim
/// (gp_mcp::build_guard refuses only new ones).
pub(crate) fn release(home: &Path, asset: &str, holder: &str) -> bool {
    let f = file_of(home, asset);
    match read_file(&f) {
        Some(c) if c.holder == holder => fs::remove_file(&f).is_ok(),
        _ => false,
    }
}

/// Takes the stale claim `c` in file `f` away, when the file still holds
/// that claim.
fn release_stale(f: &Path, c: &Claim) {
    if read_file(f).as_ref() == Some(c) {
        let _ = fs::remove_file(f);
    }
}

/// Every claim that holds at `now`, oldest first, and how many stale ones
/// were released.
pub(crate) fn all(home: &Path, now: u64) -> (Vec<Claim>, usize) {
    let mut held = Vec::new();
    let mut stale = 0;
    for e in fs::read_dir(dir(home)).into_iter().flatten().flatten() {
        let f = e.path();
        if f.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(c) = read_file(&f) else { continue };
        if c.holds(now) {
            held.push(c);
        } else {
            release_stale(&f, &c);
            stale += 1;
        }
    }
    held.sort_by(|a, b| (a.at_ms, &a.asset).cmp(&(b.at_ms, &b.asset)));
    (held, stale)
}

/// `gp loop health`'s line of the claims: those held, and the stale ones
/// released.
pub(crate) fn health_line(home: &Path, now: u64) -> (String, Value) {
    let (held, stale) = all(home, now);
    let released = if stale == 0 {
        String::new()
    } else {
        format!("; released {stale} stale claim(s) of ended processes")
    };
    let line = if held.is_empty() {
        format!("OK       No asset is claimed{released}")
    } else {
        format!(
            "OK       {} asset(s) claimed: {}{released}",
            held.len(),
            held.iter().map(Claim::words).collect::<Vec<_>>().join("; ")
        )
    };
    let v = serde_json::json!({"held": held, "released": stale});
    (line, v)
}

/// Puts each row's claim, when one holds, on it as `claimed_by` (its
/// holder) and `claim` (the claim).
pub(crate) fn mark_rows(home: &Path, game: &str, rows: &mut [Value], now: u64) {
    if !dir(home).is_dir() {
        return;
    }
    for r in rows {
        let Some(m) = r["mechanic"].as_str() else {
            continue;
        };
        if let Some(c) = of(home, &row_asset(game, m), now) {
            r["claimed_by"] = Value::String(c.holder.clone());
            r["claim"] = serde_json::to_value(&c).unwrap_or(Value::Null);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn mine(asset: &str, holder: &str) -> Claim {
        Claim::new(asset, holder, u64::from(std::process::id()), 0, NOW)
    }

    /// A second writer's claim on an asset held is refused, naming the
    /// holder; the holder takes it again; once released, the second has it.
    #[test]
    fn a_second_claim_on_an_asset_held_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let a = row_asset("moss-hop", "jump");
        assert_eq!(take(home, &mine(&a, "loop-s1")), Ok(()));
        let Err(NotTaken::Held(refused)) = take(home, &mine(&a, "a-session")) else {
            panic!("another holder's claim is refused");
        };
        assert_eq!(refused.holder, "loop-s1");
        assert!(
            refused
                .words()
                .starts_with("loop-s1 holds row:moss-hop/jump")
        );
        // The holder takes it again; another asset is free.
        assert_eq!(take(home, &mine(&a, "loop-s1")), Ok(()));
        assert_eq!(take(home, &mine("row:moss-hop/run", "a-session")), Ok(()));
        // Only its holder releases it.
        assert!(!release(home, &a, "a-session"));
        assert_eq!(of(home, &a, NOW).unwrap().holder, "loop-s1");
        assert!(release(home, &a, "loop-s1"));
        assert_eq!(take(home, &mine(&a, "a-session")), Ok(()));
        let (held, stale) = all(home, NOW);
        assert_eq!((held.len(), stale), (2, 0));
    }

    /// A claim of a process that has ended, or one past its time, is
    /// stale: released when read, and the asset is free to take.
    #[test]
    fn a_stale_claim_is_released() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        // A process that ran and ended.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let dead = u64::from(child.id());
        child.wait().unwrap();
        let a = row_asset("moss-hop", "jump");
        take(home, &Claim::new(&a, "loop-s1", dead, 0, NOW)).unwrap();
        assert_eq!(take(home, &mine(&a, "a-session")), Ok(()));
        assert_eq!(of(home, &a, NOW).unwrap().holder, "a-session");
        // A session's claim past its time.
        let b = row_asset("moss-hop", "run");
        take(home, &Claim::new(&b, "a-session", 0, NOW + 10, NOW)).unwrap();
        assert!(of(home, &b, NOW + 5).is_some());
        let (held, stale) = all(home, NOW + 20);
        assert_eq!((held.len(), stale), (1, 1));
        assert!(of(home, &b, NOW + 20).is_none());
        let (line, _) = health_line(home, NOW + 20);
        assert!(line.contains("1 asset(s) claimed: a-session holds row:moss-hop/jump"));
    }

    /// Two writers taking one asset at once: exactly one has it.
    #[test]
    fn of_writers_taking_one_asset_at_once_one_has_it() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().to_path_buf();
        let a = row_asset("moss-hop", "jump");
        let won: usize = (0..8)
            .map(|i| {
                let (home, a) = (home.clone(), a.clone());
                std::thread::spawn(move || take(&home, &mine(&a, &format!("w{i}"))).is_ok())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| usize::from(t.join().unwrap()))
            .sum();
        assert_eq!(won, 1);
    }

    /// A claim that could not be written is not taken: the caller sees
    /// an error of its own, apart from another holder's claim (GitHub
    /// issue 282).
    #[test]
    fn a_claim_that_could_not_be_written_is_not_taken() {
        let d = tempfile::tempdir().unwrap();
        let a = row_asset("moss-hop", "jump");
        // A file where the claims folder goes: no folder can be made.
        let home = d.path().join("file-home");
        fs::create_dir_all(&home).unwrap();
        fs::write(dir(&home), "not a folder").unwrap();
        let out = take(&home, &mine(&a, "loop-s1"));
        let Err(NotTaken::Unwritten(why)) = &out else {
            panic!("a claims path that can't be written is an error: {out:?}");
        };
        assert!(why.contains("claims"), "{why}");
        assert!(
            out.unwrap_err()
                .words()
                .starts_with("its claim could not be written")
        );
        // A claims folder that can't be written to.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let home = d.path().join("read-only");
            fs::create_dir_all(dir(&home)).unwrap();
            fs::set_permissions(dir(&home), fs::Permissions::from_mode(0o555)).unwrap();
            let out = take(&home, &mine(&a, "loop-s1"));
            fs::set_permissions(dir(&home), fs::Permissions::from_mode(0o755)).unwrap();
            assert!(matches!(out, Err(NotTaken::Unwritten(_))), "{out:?}");
            assert!(of(&home, &a, NOW).is_none());
        }
    }

    /// A row shows its claim.
    #[test]
    fn a_row_shows_its_claim() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        take(home, &mine(&row_asset("moss-hop", "jump"), "loop-s1")).unwrap();
        let mut rows = vec![
            serde_json::json!({"mechanic": "jump"}),
            serde_json::json!({"mechanic": "run"}),
        ];
        mark_rows(home, "moss-hop", &mut rows, NOW);
        assert_eq!(rows[0]["claimed_by"], "loop-s1");
        assert!(rows[1].get("claimed_by").is_none());
    }

    /// Issue 276: a port run's worker stays on the gp its run started on
    /// while newer ones are published; pinned to the older build it still
    /// takes a claim and adds and changes its row.
    #[test]
    fn a_worker_on_an_older_build_takes_a_claim_and_changes_its_row() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let old = bin.join("gp-aaaaaaaaaaaa");
        fs::write(&old, "old").unwrap();
        fs::write(bin.join("gp-bbbbbbbbbbbb"), "new").unwrap();
        std::os::unix::fs::symlink("gp-bbbbbbbbbbbb", bin.join("gp")).unwrap();
        fs::write(
            bin.join("published.jsonl"),
            "{\"commit\": \"aaaaaaaaaaaa\"}\n{\"commit\": \"bbbbbbbbbbbb\"}\n",
        )
        .unwrap();
        let q = home.join("mechanics").join("moss-hop").join("queue.json");
        gp_mcp::build_guard::pretend_running(Some(old));
        gp_mcp::build_guard::pretend_worker(true);
        let claim = take(home, &mine("row:moss-hop/jump", "loop-s1"));
        let added = crate::mechanic::session::update_queue(&q, |rows| {
            rows.push(serde_json::json!({"mechanic": "jump", "status": "next"}));
            Ok(())
        });
        let changed = crate::mechanic::session::update_queue(&q, |rows| {
            rows[0]["status"] = serde_json::json!("done");
            Ok(())
        });
        let released = release(home, "row:moss-hop/jump", "loop-s1");
        gp_mcp::build_guard::pretend_worker(false);
        gp_mcp::build_guard::pretend_running(None);
        assert!(claim.is_ok(), "{claim:?}");
        assert!(added.is_ok() && changed.is_ok());
        assert!(released);
        assert_eq!(
            crate::mechanic::session::read_queue(&q)[0]["status"],
            "done"
        );
    }

    /// Issue 276 (from 215): a one-shot gp whose build is older than the
    /// home's published one takes no new claim and adds no row to a quest
    /// log, saying both builds and to update; it still changes a row that
    /// is there and gives back its own claim, and reads work. The older build is made up:
    /// two build files, a publish log naming them in order, bin/gp the
    /// newer.
    #[test]
    fn an_older_build_takes_no_new_claim_and_adds_no_row() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let old = bin.join("gp-aaaaaaaaaaaa");
        fs::write(&old, "old").unwrap();
        fs::write(bin.join("gp-bbbbbbbbbbbb"), "new").unwrap();
        std::os::unix::fs::symlink("gp-bbbbbbbbbbbb", bin.join("gp")).unwrap();
        fs::write(
            bin.join("published.jsonl"),
            "{\"commit\": \"aaaaaaaaaaaa\"}\n{\"commit\": \"bbbbbbbbbbbb\"}\n",
        )
        .unwrap();
        let q = home.join("mechanics").join("moss-hop").join("queue.json");
        crate::mechanic::session::update_queue(&q, |rows| {
            rows.push(serde_json::json!({"mechanic": "jump", "status": "next"}));
            Ok(())
        })
        .unwrap();
        take(home, &mine("row:moss-hop/jump", "loop-s1")).unwrap();

        gp_mcp::build_guard::pretend_running(Some(old));
        let claim = take(home, &mine("row:moss-hop/run", "loop-s2"));
        let released = release(home, "row:moss-hop/jump", "loop-s1");
        let row = crate::mechanic::session::update_queue(&q, |rows| {
            rows.push(serde_json::json!({"mechanic": "run", "status": "next"}));
            Ok(())
        });
        let changed = crate::mechanic::session::update_queue(&q, |rows| {
            rows[0]["status"] = serde_json::json!("done");
            Ok(())
        });
        let rows = crate::mechanic::session::read_queue(&q);
        let held = of(home, "row:moss-hop/jump", NOW);
        gp_mcp::build_guard::pretend_running(None);

        let words = match claim {
            Err(NotTaken::Unwritten(w)) => w,
            other => panic!("{other:?}"),
        };
        for w in [words, format!("{:#}", row.unwrap_err())] {
            assert!(w.contains("gp-aaaaaaaaaaaa"), "{w}");
            assert!(
                w.contains("older than the published gp-bbbbbbbbbbbb"),
                "{w}"
            );
            assert!(w.contains("Update"), "{w}");
        }
        assert!(released);
        assert!(changed.is_ok());
        // Reads still work; the new row isn't there, the old one changed.
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["status"], "done");
        assert!(held.is_none());
    }
}
