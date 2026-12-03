//! The gates' queues (docs/gate.md, "Batches"): the game gate's, and the
//! tool gate's, whose tickets batch only with each other. Gates of one kind
//! on one home run one at a time, holding their kind's lock
//! (crate::gate_hold::Lane: `gate.lock`, `tool.lock`). A gate that waits
//! leaves a ticket in its kind's `queue/` (the home's for the model gate,
//! `tool/queue/` for the tool gate): what it asks and a copy of its patch.
//! The gate whose
//! turn comes takes the waiting tickets that agree with it on the repo, the
//! game, the branch and the run into its batch (a `.claim` with its pid),
//! gates them together, and writes each one's outcome beside its ticket
//! (`.result`) before it lets go of the lock. A waiting gate that gets the
//! lock reads its result and ends; one whose claimer died with no result
//! gates its patch itself. A ticket whose process is gone is cleared.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use crate::Outcome;

/// The most patches one gate takes into its batch.
pub(crate) const BATCH_MAX: usize = 8;

/// The longest a gate waits for others before it takes its batch, counted
/// from its own ticket (`GP_GATE_GATHER_MS`).
const GATHER: Duration = Duration::from_secs(8);

/// How long no ticket may have come into the queue for a gate to take its
/// batch: the gates the runner starts in one pass take their tickets within
/// a moment of each other, each as it starts and before it waits for the
/// lock.
const QUIET: Duration = Duration::from_secs(2);

/// How long a gate about to take its batch waits before it looks at the
/// queue again, zero when it takes the batch now. `now`, `mine` (its own
/// ticket) and `newest` (the newest ticket it could take) are times as a
/// ticket's name has them ([`time_of`]). It waits until the queue has been
/// still for `quiet`, its own ticket counted, and never past `most` after
/// its own ticket. So a gate that waited for the lock, or spent `quiet`
/// on its way to its batch, waits for nothing: whatever started with it has
/// its ticket by then. A clock set back reads as no time gone.
fn gather_wait(now: u128, mine: u128, newest: u128, quiet: Duration, most: Duration) -> Duration {
    let since =
        |t: u128| Duration::from_nanos(u64::try_from(now.saturating_sub(t)).unwrap_or(u64::MAX));
    quiet
        .saturating_sub(since(newest.max(mine)))
        .min(most.saturating_sub(since(mine)))
}

/// When a ticket was taken: the time at the start of its name.
fn time_of(name: &str) -> Option<u128> {
    name.split('-').next()?.parse().ok()
}

/// What a waiting gate asks, written into its ticket.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Request {
    /// The patch's copy in the queue, so the asker's file can change.
    pub patch: PathBuf,
    /// The patch as the asker named it, for the batch's lines.
    pub shown: String,
    pub message: Option<String>,
    /// The repo's git folder (shared by its worktrees), the game's folder
    /// in it, the branch and the run: gates that agree on all four can
    /// share a batch.
    pub repo: PathBuf,
    pub game: String,
    pub onto: String,
    pub run: String,
    /// The clips the patch removes on purpose (`--removes`).
    #[serde(default)]
    pub removes: Vec<String>,
    /// The clips already in the corpus the patch changes on purpose
    /// (`--replaces`).
    #[serde(default)]
    pub replaces: Vec<String>,
    /// The kinds the patch leaves with no picture on purpose (`--unseen`).
    #[serde(default)]
    pub unseen: Vec<String>,
    /// Where the patch came from (crate::gate_hold::landing_from): the
    /// gate that takes it into its batch names it in its landed line.
    /// Empty from a gp before this.
    #[serde(default)]
    pub from: String,
}

impl Request {
    /// Whether a gate asked as `self` can take `other` into its batch.
    pub(crate) fn batches_with(&self, other: &Request) -> bool {
        self.repo == other.repo
            && self.game == other.game
            && self.onto == other.onto
            && self.run == other.run
    }
}

/// This gate's place in the queue: removed when dropped, with its files.
pub(crate) struct Ticket {
    queue: PathBuf,
    name: String,
    pub req: Request,
}

fn alive(pid: u32) -> bool {
    gp_mcp::proc::alive(u64::from(pid))
}

/// The pid at the end of a ticket's name, or in a claim's text.
fn pid_of(text: &str) -> Option<u32> {
    text.trim().rsplit('-').next()?.parse().ok()
}

fn side(queue: &Path, name: &str, ext: &str) -> PathBuf {
    queue.join(format!("{name}.{ext}"))
}

/// Writes `bytes` whole or not at all.
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// The tickets in the queue, in the order they were taken, with those of
/// processes that are gone cleared.
fn tickets(queue: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(queue)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".json")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    names.retain(|n| {
        let keep = pid_of(n).is_some_and(alive);
        if !keep {
            for ext in SIDES {
                let _ = fs::remove_file(side(queue, n, ext));
            }
        }
        keep
    });
    names
}

/// A ticket's files: what it asks, its patch, the claim of the batch that
/// took it, that batch's outcome, and its mark while its gate waits.
const SIDES: [&str; 5] = ["json", "patch", "claim", "result", "waits"];

impl Ticket {
    /// Takes a ticket for `req` in `home`'s queue, with a copy of `patch`.
    pub(crate) fn enter(home: &Path, mut req: Request, patch: &Path) -> Result<Self> {
        let queue = home.join("queue");
        fs::create_dir_all(&queue)?;
        let name = format!("{:024}-{}", now_ns(), std::process::id());
        let copy = side(&queue, &name, "patch");
        fs::copy(patch, &copy)?;
        req.patch = copy;
        write_new(&side(&queue, &name, "json"), &serde_json::to_vec(&req)?)?;
        Ok(Self { queue, name, req })
    }

    /// The outcome a batch reached for this ticket, once this gate holds
    /// the lock: `None` when no batch took it, or the one that did died
    /// before it said.
    pub(crate) fn result(&self) -> Option<Outcome> {
        let claim = side(&self.queue, &self.name, "claim");
        let got = fs::read(side(&self.queue, &self.name, "result"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let _ = fs::remove_file(&claim);
        let v = got?;
        Some(Outcome {
            json: v["json"].clone(),
            text: v["text"].as_str().unwrap_or("").to_owned(),
            exit: v["exit"].as_u64().map_or(1, |e| e as u8),
        })
    }

    /// The waiting tickets this gate can take into its batch, in queue
    /// order: not its own, not claimed, and agreeing with it
    /// ([`Request::batches_with`]).
    fn takeable(&self) -> Vec<(String, Request)> {
        tickets(&self.queue)
            .into_iter()
            .filter(|n| *n != self.name && !side(&self.queue, n, "claim").exists())
            .filter_map(|n| {
                let r = fs::read(side(&self.queue, &n, "json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Request>(&b).ok())?;
                self.req.batches_with(&r).then_some((n, r))
            })
            .collect()
    }

    /// Waits while gates that could share this gate's batch may still be
    /// taking their tickets, and says how long it waited: until no ticket
    /// it could take, nor its own, is newer than `quiet`, and at the latest
    /// `most` after its own ticket ([`gather_wait`]); not at all once the
    /// batch is full. `now` is the clock the tickets are named by and
    /// `sleep` the wait, so a test passes its own and waits for nothing. The
    /// time it waits is never more than `most`, whatever the clock says.
    fn gather(
        &self,
        quiet: Duration,
        most: Duration,
        now: &dyn Fn() -> u128,
        sleep: &dyn Fn(Duration),
    ) -> Duration {
        let mine = time_of(&self.name).unwrap_or(0);
        let mut waited = Duration::ZERO;
        loop {
            let waiting = self.takeable();
            let newest = waiting
                .iter()
                .filter_map(|(n, _)| time_of(n))
                .max()
                .unwrap_or(mine);
            let wait =
                gather_wait(now(), mine, newest, quiet, most).min(most.saturating_sub(waited));
            if wait.is_zero() || waiting.len() + 1 >= BATCH_MAX {
                return waited;
            }
            sleep(wait);
            waited += wait;
        }
    }

    /// Claims the waiting tickets that can share this gate's batch, in
    /// queue order, at most [`BATCH_MAX`] with this one: their names and
    /// requests.
    pub(crate) fn claim(&self) -> Vec<(String, Request)> {
        // The runner starts every approved card's gate in one pass, and the
        // first to the lock used to start alone, with the rest each scoring
        // the corpus again behind it. So a gate waits for the others before
        // it takes its batch, but only while one may still be coming
        // ([`Ticket::gather`]): it waited 8 s every time, and 3 s more in
        // the tool gate, with nothing in the queue and nothing on its way
        // (GitHub issue 117). GP_GATE_GATHER_MS sets the longest wait; a
        // test waits for nothing.
        let most = std::env::var("GP_GATE_GATHER_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map_or(
                if cfg!(test) { Duration::ZERO } else { GATHER },
                Duration::from_millis,
            );
        self.gather(QUIET, most, &now_ns, &std::thread::sleep);
        let mut out = Vec::new();
        for (n, r) in self.takeable() {
            if out.len() + 1 >= BATCH_MAX {
                break;
            }
            if fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(side(&self.queue, &n, "claim"))
                .and_then(|mut f| write!(f, "{}", std::process::id()))
                .is_ok()
            {
                out.push((n, r));
            }
        }
        out
    }

    /// Gives back the claimed ticket `name` with no outcome: its own gate
    /// runs its patch itself when its turn comes.
    pub(crate) fn release(&self, name: &str) {
        let _ = fs::remove_file(side(&self.queue, name, "claim"));
    }

    /// Writes `o` as the outcome of the claimed ticket `name`.
    pub(crate) fn answer(&self, name: &str, o: &Outcome) {
        let v = json!({"json": o.json, "text": o.text, "exit": o.exit});
        let _ = write_new(&side(&self.queue, name, "result"), v.to_string().as_bytes());
    }
}

/// How many of a gate's turns one run ahead of it may hold it back: a run
/// blocked on the lock takes it in the gate's first pause, so one still
/// there after this many is not waiting for the lock (a process that
/// reused its pid, a gate stopped by hand, a landing still checking its
/// patch before its wait) and the gate goes on.
const YIELDS_MAX: u32 = 30;

/// Who comes to a lock (docs/gate.md, "Who goes first").
pub(crate) enum Comer<'a> {
    /// A landing with its ticket: it goes after the older tickets.
    Landing(&'a Ticket),
    /// A dry run (no ticket): after every landing, and after the dry runs
    /// that came before it.
    DryRun,
}

/// How a gate came to hold its lock, for the lock line of its steps file.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Turn {
    /// Seconds from coming to the lock to holding it.
    pub waited_s: f64,
    /// How many runs were ahead of it when it came.
    pub ahead: usize,
    /// How many times it got the lock and gave it back to one ahead.
    pub yields: u32,
}

impl Turn {
    /// The fields the lock line takes.
    pub(crate) fn json(&self) -> Value {
        json!({
            "waited_s": (self.waited_s * 10.0).round() / 10.0,
            "ahead": self.ahead,
            "yields": self.yields,
        })
    }
}

/// The dry runs waiting for the lock, in the order they came: a file each
/// in `queue/dry/` named as tickets are (time, pid), with those of
/// processes that are gone cleared.
fn dry_waiting(queue: &Path) -> Vec<String> {
    let dir = queue.join("dry");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| !n.ends_with(".tmp"))
        .collect();
    names.sort();
    names.retain(|n| {
        let keep = pid_of(n).is_some_and(alive);
        if !keep {
            let _ = fs::remove_file(dir.join(n));
        }
        keep
    });
    names
}

fn now_ns() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// The runs ahead of `me` (named `mine`, its ticket's or dry place's name)
/// in `queue`: every landing's ticket older than a landing's, and for a dry
/// run every ticket and every dry run that came before it. The flock itself
/// is first come first served by luck: on 2026-11-23 two landings waited
/// behind three fresh dry runs, and two dry runs of 18:20 and 18:27 still
/// waited at 19:14 behind one that came at 18:45.
/// A ticket counts once its gate waits for the lock (its `.waits`): one
/// still checking its patch, or whose gate never comes to the lock, holds
/// no one back.
fn ahead_of(queue: &Path, me: &Comer, mine: &str) -> Vec<String> {
    let older = |n: &String| n.as_str() < mine;
    let landings = tickets(queue)
        .into_iter()
        .filter(|n| side(queue, n, "waits").exists());
    match me {
        Comer::Landing(_) => landings.filter(older).collect(),
        Comer::DryRun => landings
            .chain(dry_waiting(queue).into_iter().filter(older))
            .collect(),
    }
}

/// The dry runs waiting in `queue_home`'s line, each its place's text: its
/// pid, its caller (crate::gate_hold::Caller), since when it waits and its
/// command; an empty object for a place a gp before this left empty.
pub(crate) fn dry_places(queue_home: &Path) -> Vec<(u64, Value)> {
    let dir = queue_home.join("queue").join("dry");
    dry_waiting(&queue_home.join("queue"))
        .into_iter()
        .filter_map(|n| {
            let pid = u64::from(pid_of(&n)?);
            let v = fs::read(dir.join(&n))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or_else(|| json!({}));
            Some((pid, v))
        })
        .collect()
}

/// This process's place among the dry runs waiting, while it waits.
static DRY_PLACE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Takes this process's dry run out of the line (its place's file), for a
/// dry run that ends while it waits (crate::gate_hold::Waiter).
pub(crate) fn leave_line() {
    if let Some(p) = DRY_PLACE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = fs::remove_file(p);
    }
}

/// A file that is there while its gate waits for the lock.
struct Waiting(PathBuf);

impl Waiting {
    fn enter(path: PathBuf, text: &[u8]) -> std::io::Result<Self> {
        fs::write(&path, text)?;
        Ok(Self(path))
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut place = DRY_PLACE.lock().unwrap_or_else(|e| e.into_inner());
        if place.as_ref() == Some(&self.0) {
            *place = None;
        }
        let _ = fs::remove_file(&self.0);
    }
}

/// Takes `lock` in `queue_home`'s order (docs/gate.md, "Who goes first"):
/// landings before dry runs, and among each the one that has waited
/// longest. A gate that gets the lock while one ahead of it still waits
/// gives it back and pauses (`GP_GATE_YIELD_MS`, 2 s), so the one blocked on
/// it goes first. A landing whose batch already gave it its outcome goes at
/// once: it only reads it. Returns how it came to hold the lock.
pub(crate) fn take_turn(lock: &fs::File, queue_home: &Path, me: Comer) -> std::io::Result<Turn> {
    take_turn_then(lock, queue_home, me, || ())
}

/// [`take_turn`], with `came` called once when this gate has come to the
/// lock: its place in the line is written and those ahead of it are counted
/// ([`Turn::ahead`]), and it has not yet waited for the lock. A gate that
/// comes after `came` returned finds this one in the line. The queue's test
/// holds its gates' order by it; a gate passes nothing.
fn take_turn_then(
    lock: &fs::File,
    queue_home: &Path,
    me: Comer,
    came: impl FnOnce(),
) -> std::io::Result<Turn> {
    // A loop step's gate keeps a record of its wait, so the runner's clock
    // for the step and gp_run's for the call leave it out
    // (gp_mcp::lock_wait); closed when it returns, holding the lock or not.
    // A test's gates (run from a worker's shell, GP_STEP set) keep none.
    let _clock = (!cfg!(test))
        .then(|| gp_mcp::lock_wait::Waiting::from_env(&queue_home.display().to_string()))
        .flatten();
    let pause = std::env::var("GP_GATE_YIELD_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(if cfg!(test) { 20 } else { 2000 });
    let started = std::time::Instant::now();
    let queue = queue_home.join("queue");
    // Its place among those waiting, there until it holds the lock.
    let (_place, mine) = match &me {
        Comer::Landing(t) => (
            Waiting::enter(side(&t.queue, &t.name, "waits"), b"")?,
            t.name.clone(),
        ),
        Comer::DryRun => {
            let dir = queue.join("dry");
            fs::create_dir_all(&dir)?;
            let name = format!("{:024}-{}", now_ns(), std::process::id());
            // Who asked for it, so gp loop health can name a dry run in
            // the line whose caller is gone.
            let mut text = crate::gate_hold::Caller::this().json();
            text["since_ms"] = json!(gp_mcp::asks::now_ms());
            text["command"] = json!(crate::gate_hold::this_command());
            let place = Waiting::enter(dir.join(&name), text.to_string().as_bytes())?;
            *DRY_PLACE.lock().unwrap_or_else(|e| e.into_inner()) = Some(place.0.clone());
            (place, name)
        }
    };
    let mut turn = Turn {
        ahead: ahead_of(&queue, &me, &mine).len(),
        ..Turn::default()
    };
    came();
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    loop {
        lock.lock()?;
        let answered =
            matches!(&me, Comer::Landing(t) if side(&t.queue, &t.name, "result").exists());
        let waiting: Vec<String> = if answered {
            Vec::new()
        } else {
            ahead_of(&queue, &me, &mine)
                .into_iter()
                .filter(|n| {
                    let k = seen.entry(n.clone()).or_default();
                    *k += 1;
                    *k <= YIELDS_MAX
                })
                .collect()
        };
        if waiting.is_empty() {
            turn.waited_s = started.elapsed().as_secs_f64();
            return Ok(turn);
        }
        lock.unlock()?;
        if turn.yields == 0 {
            let _ = writeln!(
                std::io::stderr(),
                "gate: {} run(s) came to the lock before this one: it goes after them",
                waiting.len()
            );
        }
        turn.yields += 1;
        std::thread::sleep(std::time::Duration::from_millis(pause));
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        for ext in SIDES {
            let _ = fs::remove_file(side(&self.queue, &self.name, ext));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(home: &Path, game: &str, onto: &str, run: &str) -> Request {
        Request {
            patch: PathBuf::new(),
            shown: format!("{game}.patch"),
            message: None,
            repo: home.join("repo/.git"),
            game: game.into(),
            onto: onto.into(),
            run: run.into(),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            from: String::new(),
        }
    }

    /// Who gets the lock when the gate holding it lets go: every landing
    /// waiting (a ticket: a patch's landing or a corpus import's) before
    /// any dry run, and among each kind the one that came first, whatever
    /// order the flock wakes them in. A ticket that never takes the lock
    /// holds no one back. Each gate
    /// says how many were ahead of it when it came.
    ///
    /// The order the gates come in is held by a signal and not by time: a
    /// gate says when its place is in the line and it has counted those
    /// ahead ([`take_turn_then`]), and the next comes only then. With 30 ms
    /// between them a landing on a busy machine once came before the one
    /// started ahead of it had its place, and counted no one ahead (GitHub
    /// issue 121), which is the row of a ticket whose gate has not come.
    #[test]
    fn the_lock_goes_to_landings_then_dry_runs_each_oldest_first() {
        // Each row: the gates in the order they came to the held lock
        // ('d' a dry run, 'l' a landing, 'i' a corpus import of another
        // game, 's' a ticket whose gate never takes the lock), and the
        // order they ran in, each as its kind, the place it came in and
        // how many were ahead of it then.
        let table = [
            ("dl", "l1:0 d0:0"),
            ("ddl", "l2:0 d0:0 d1:1"),
            ("dddll", "l3:0 l4:1 d0:0 d1:1 d2:2"),
            ("ld", "l0:0 d1:1"),
            ("dd", "d0:0 d1:1"),
            ("dddd", "d0:0 d1:1 d2:2 d3:3"),
            ("sd", "d1:0"),
            ("dsl", "l2:0 d0:0"),
            // 2026-11-23: dry runs of 18:20 and 18:27 waited behind a
            // corpus import and a dry run of 18:45.
            ("ddid", "i2:0 d0:0 d1:1 d3:3"),
            ("lidli", "l0:0 i1:1 l3:2 i4:3 d2:2"),
        ];
        for (came, want) in table {
            let t = tempfile::tempdir().unwrap();
            let home = t.path().to_owned();
            let patch = home.join("p.patch");
            fs::write(&patch, "diff").unwrap();
            let held = crate::gate_hold::open_lock(&home, crate::gate_hold::Lane::Model).unwrap();
            held.lock().unwrap();
            let ran = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
            let mut kept = Vec::new();
            let mut gates = Vec::new();
            for (k, g) in came.chars().enumerate() {
                let (home, ran) = (home.clone(), ran.clone());
                let lock =
                    crate::gate_hold::open_lock(&home, crate::gate_hold::Lane::Model).unwrap();
                // A landing's ticket is in the queue before it waits.
                let game = if g == 'i' { "hilltop" } else { "mosshop" };
                let ticket = (g != 'd').then(|| {
                    Ticket::enter(&home, req(&home, game, "main", "gate"), &patch).unwrap()
                });
                if g == 's' {
                    kept.push(ticket);
                    continue;
                }
                let (came, has_come) = std::sync::mpsc::channel::<()>();
                gates.push(std::thread::spawn(move || {
                    let me = match &ticket {
                        Some(t) => Comer::Landing(t),
                        None => Comer::DryRun,
                    };
                    let turn = take_turn_then(&lock, &home, me, || came.send(()).unwrap()).unwrap();
                    // Said while it holds the lock, so in the order they ran.
                    ran.lock().unwrap().push(format!("{g}{k}:{}", turn.ahead));
                    drop(ticket);
                    drop(lock);
                }));
                // Each gate has its place in the line before the next comes.
                has_come.recv().unwrap();
            }
            held.unlock().unwrap();
            for g in gates {
                g.join().unwrap();
            }
            assert_eq!(ran.lock().unwrap().join(" "), want, "came {came}");
            // A dry run's place goes with it.
            assert_eq!(dry_waiting(&home.join("queue")), Vec::<String>::new());
        }
    }

    /// A ticket in `home`'s queue taken at `at` (a ticket's name is its
    /// time and its pid), by this process so that it reads as alive.
    fn put(home: &Path, at: u128, r: &Request) -> String {
        let name = format!("{at:024}-{}", std::process::id());
        let queue = home.join("queue");
        fs::write(side(&queue, &name, "patch"), "diff").unwrap();
        fs::write(side(&queue, &name, "json"), serde_json::to_vec(r).unwrap()).unwrap();
        name
    }

    /// How long a gate waits before it looks at the queue again: until no
    /// ticket has come for the quiet time, and never past the longest wait
    /// after its own ticket.
    #[test]
    fn a_gate_waits_only_while_the_queue_is_not_still() {
        let s = Duration::from_millis;
        let at = |ms: u128| 1_000_000_000_000 + ms * 1_000_000;
        // Each row: now, the newest ticket it could take, the quiet time
        // and the longest wait, all in ms after its own ticket, and the
        // wait.
        for (now, newest, quiet, most, want) in [
            // Nothing else in the queue: only its own ticket's age counts.
            (0, 0, 2000, 8000, 2000),
            (500, 0, 2000, 8000, 1500),
            (2000, 0, 2000, 8000, 0),
            (300_000, 0, 2000, 8000, 0),
            // A ticket that came after its own.
            (2500, 1000, 2000, 8000, 500),
            (3000, 1000, 2000, 8000, 0),
            // Tickets that keep coming hold it to the longest wait.
            (7500, 7400, 2000, 8000, 500),
            (8000, 7900, 2000, 8000, 0),
            (9000, 8900, 2000, 8000, 0),
            // No longest wait is no wait.
            (0, 0, 2000, 0, 0),
            (100, 50, 2000, 1000, 900),
        ] {
            assert_eq!(
                gather_wait(at(now), at(0), at(newest), s(quiet), s(most)),
                s(want),
                "now {now}, newest {newest}, quiet {quiet}, most {most}"
            );
        }
        // A ticket older than its own (it waited before this gate came)
        // never makes it wait longer than its own does.
        assert_eq!(
            gather_wait(at(500), at(400), at(0), s(2000), s(8000)),
            s(1900)
        );
        // A clock set back: no time gone, so the whole quiet time, which
        // the gate's own count of its waits ends (the next test).
        assert_eq!(
            gather_wait(at(0), at(900), at(900), s(2000), s(8000)),
            s(2000)
        );
        assert_eq!(time_of("000000000000000000001234-77"), Some(1234));
        assert_eq!(time_of("x-77"), None);
    }

    /// A gate about to take its batch waits for nothing when the queue is
    /// still, waits on while tickets it could take keep coming, and takes
    /// its batch at the longest wait whatever comes. The clock and the wait
    /// are the test's own: nothing here sleeps.
    #[test]
    fn a_gate_takes_its_batch_at_once_unless_a_ticket_just_came() {
        use std::cell::{Cell, RefCell};
        let s = Duration::from_millis;
        let ms = |n: u128| n * 1_000_000;
        // One gate that comes to its batch `first` ms after its ticket,
        // with a quiet time of 2 s and the longest wait `most`. `comes` are
        // the tickets that come while it waits and `before` those that
        // waited before it came, each as ms from its ticket and a game.
        // Says each wait, in ms, and how many tickets it then takes.
        let run = |first: u128, most: u64, comes: &[(u128, &str)], before: &[(u128, &str)]| {
            let t = tempfile::tempdir().unwrap();
            let home = t.path().to_owned();
            let patch = home.join("p.patch");
            fs::write(&patch, "diff").unwrap();
            let me = Ticket::enter(&home, req(&home, "mosshop", "main", "gate"), &patch).unwrap();
            let mine = time_of(&me.name).unwrap();
            for (at, game) in before {
                put(&home, mine - ms(*at), &req(&home, game, "main", "gate"));
            }
            let clock = Cell::new(mine + ms(first));
            let waits = RefCell::new(Vec::<u128>::new());
            let left = RefCell::new(comes.to_vec());
            let waited = me.gather(s(2000), s(most), &|| clock.get(), &|d| {
                waits.borrow_mut().push(d.as_millis());
                clock.set(clock.get() + d.as_nanos());
                // The tickets that came by now.
                left.borrow_mut().retain(|(at, game)| {
                    let came = mine + ms(*at) <= clock.get();
                    if came {
                        put(&home, mine + ms(*at), &req(&home, game, "main", "gate"));
                    }
                    !came
                });
            });
            let waits = waits.into_inner();
            assert_eq!(waited.as_millis(), waits.iter().sum::<u128>());
            // What it takes then: claim's own longest wait is none in a
            // test.
            (waits, me.claim().len())
        };
        // Nothing waiting and its own ticket two seconds old or more (it
        // waited for the lock, or was that long on its way): no wait.
        assert_eq!(run(2000, 8000, &[], &[]), (vec![], 0));
        assert_eq!(run(600_000, 8000, &[], &[]), (vec![], 0));
        // Tickets that waited since before it came: taken with no wait.
        assert_eq!(
            run(5000, 8000, &[], &[(90_000, "mosshop"), (100, "mosshop")]),
            (vec![], 2)
        );
        // Straight from its ticket to its batch: the rest of the quiet time.
        assert_eq!(run(300, 8000, &[], &[]), (vec![1700], 0));
        // One that comes in that time is waited for, the quiet time counted
        // from its ticket, and taken.
        assert_eq!(
            run(300, 8000, &[(1500, "mosshop")], &[]),
            (vec![1700, 1500], 1)
        );
        // A ticket it could not take (another game) holds it for nothing.
        assert_eq!(run(300, 8000, &[(1500, "hilltop")], &[]), (vec![1700], 0));
        assert_eq!(run(2500, 8000, &[], &[(100, "hilltop")]), (vec![], 0));
        // Tickets that keep coming: the batch is taken at the longest wait
        // after its own ticket, with those that came by then.
        let coming: Vec<(u128, &str)> = (1..=12).map(|k| (k * 1500, "mosshop")).collect();
        let (waits, took) = run(0, 8000, &coming, &[]);
        assert_eq!(waits.iter().sum::<u128>(), 8000, "{waits:?}");
        assert_eq!(took, 5, "those of 1.5 to 7.5 s");
        // A full batch waits for no more.
        let full: Vec<(u128, &str)> = (1..=7).map(|k| (k, "mosshop")).collect();
        assert_eq!(run(0, 8000, &[], &full), (vec![], BATCH_MAX - 1));
        assert_eq!(run(0, 8000, &full, &[]), (vec![2000], BATCH_MAX - 1));
        // No longest wait (GP_GATE_GATHER_MS=0, and every test): none.
        assert_eq!(run(0, 0, &[(1, "mosshop")], &[(1, "mosshop")]), (vec![], 1));
        // A clock set back an hour: it still waits no more than the longest
        // wait in all.
        let t = tempfile::tempdir().unwrap();
        let patch = t.path().join("p.patch");
        fs::write(&patch, "diff").unwrap();
        let me = Ticket::enter(t.path(), req(t.path(), "mosshop", "main", "gate"), &patch).unwrap();
        let back = time_of(&me.name).unwrap() - ms(3_600_000);
        let slept = Cell::new(Duration::ZERO);
        let waited = me.gather(s(2000), s(8000), &|| back, &|d| slept.set(slept.get() + d));
        assert_eq!((waited, slept.get()), (s(8000), s(8000)));
    }

    /// The gate's own wait is the one above with the real clock and the
    /// real sleep, 2 s of quiet and 8 s at most, and the tool gate has no
    /// wait of its own before its batch: its 3 s for the gates started with
    /// it is the quiet time here.
    #[test]
    fn the_gates_wait_for_a_batch_only_in_claim() {
        let src = include_str!("gate_queue.rs");
        let claim = &src[src.find("    pub(crate) fn claim(").unwrap()..];
        let claim = &claim[..claim.find("\n    }\n").unwrap()];
        assert!(claim.contains("self.gather(QUIET, most, &now_ns, &std::thread::sleep);"));
        assert!(claim.contains("if cfg!(test) { Duration::ZERO } else { GATHER }"));
        assert_eq!(
            (QUIET, GATHER),
            (Duration::from_secs(2), Duration::from_secs(8))
        );
        let tool = include_str!("tool_gate.rs");
        let run = &tool[tool.find("\npub(crate) fn run(a: &ToolGateArgs").unwrap()..];
        let run = &run[..run.find("\n}\n").unwrap()];
        assert!(run.contains(".claim()"));
        assert!(
            !run.contains("sleep("),
            "the tool gate sleeps on its way to its batch"
        );
    }

    /// The lock line says how a gate came to hold the lock.
    #[test]
    fn a_turn_says_how_long_it_waited_and_how_many_were_ahead() {
        let t = Turn {
            waited_s: 1514.04,
            ahead: 3,
            yields: 2,
        };
        assert_eq!(
            t.json(),
            json!({"waited_s": 1514.0, "ahead": 3, "yields": 2})
        );
    }

    /// A gate takes into its batch only the waiting gates on the same
    /// repo, game, branch and run; a claimed gate reads the batch's
    /// outcome, and its ticket and files go when it ends.
    #[test]
    fn a_waiting_gate_batches_only_with_the_same_game_branch_and_run() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let patch = home.join("p.patch");
        fs::write(&patch, "diff").unwrap();
        let me = Ticket::enter(home, req(home, "mosshop", "main", "gate"), &patch).unwrap();
        let same = Ticket::enter(home, req(home, "mosshop", "main", "gate"), &patch).unwrap();
        let game = Ticket::enter(home, req(home, "other", "main", "gate"), &patch).unwrap();
        let branch = Ticket::enter(home, req(home, "mosshop", "dev", "gate"), &patch).unwrap();
        let run = Ticket::enter(home, req(home, "mosshop", "main", "trial"), &patch).unwrap();
        // A ticket left by a process that is gone is cleared, not taken.
        let dead = home.join("queue/000000000000000000000001-999999999.json");
        fs::write(
            &dead,
            serde_json::to_vec(&req(home, "mosshop", "main", "gate")).unwrap(),
        )
        .unwrap();

        let claimed = me.claim();
        assert_eq!(
            claimed.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            [same.name.as_str()]
        );
        assert!(!dead.exists());
        assert_eq!(fs::read(&claimed[0].1.patch).unwrap(), b"diff");
        // A second claim takes nothing: it is claimed already.
        assert!(me.claim().is_empty());

        me.answer(
            &same.name,
            &Outcome::ok(json!({"verdict": "PASS"}), "PASS".into()),
        );
        let o = same.result().unwrap();
        assert_eq!(
            (o.json["verdict"].as_str(), o.text.as_str(), o.exit),
            (Some("PASS"), "PASS", 0)
        );
        // With no result, a claim is no outcome: the gate runs its own.
        assert!(game.result().is_none());
        let files = |t: &Ticket| {
            fs::read_dir(&t.queue)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(&t.name))
                .count()
        };
        assert_eq!(files(&same), 3);
        let q = same.queue.clone();
        let name = same.name.clone();
        drop(same);
        assert!(!side(&q, &name, "json").exists() && !side(&q, &name, "patch").exists());
        drop((game, branch, run));

        // A claim given back can be taken again.
        let again = Ticket::enter(home, req(home, "mosshop", "main", "gate"), &patch).unwrap();
        let taken = me.claim();
        assert_eq!(taken.len(), 1);
        me.release(&taken[0].0);
        assert_eq!(me.claim().len(), 1);
        drop(again);
    }
}
