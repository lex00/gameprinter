//! Who holds a gate home's locks, and the watch that makes an orphaned gate
//! run let go of one (docs/gate.md, "The locks").
//!
//! The two gates land in different repos, so each has its own lock
//! ([`Lane`]): the model gate `gate.lock`, the tool gate `tool.lock`. A
//! model gate and a tool gate run at the same time; two of one kind run in
//! turn.
//!
//! The gate that takes a lock writes its holder file beside it: its
//! pid, its parent's, when it took the lock, what it is and the steps file
//! it logs to. While it holds the lock a thread watches it:
//!
//! - a dry run whose caller is gone ([`Caller`]: its parent pid changed,
//!   or the runner's record of the loop worker it runs for says the worker
//!   or its try ended) stops, since no one reads its verdict;
//! - a run that logs no step to its steps file for [`IDLE`] (15 minutes;
//!   `GP_GATE_IDLE_S` sets it in seconds) stops.
//!
//! Stopping sets a flag the gate's lanes and its patches' hook and commit
//! read ([`stopping`]), which ends their process groups, so the gate ends
//! with a FAIL that says why and leaves nothing running in its tree; if it
//! hasn't ended [`GRACE`] later, the process exits, which frees the lock.
//! A landing run the runner started outlives its server on purpose, so the
//! caller rule is for dry runs only. `gp loop health` reads the holder file
//! ([`health_line`]) and says PROBLEM naming the pid when the holder looks
//! stuck, or when the lock is held by a gate that names no holder (an
//! older gp).
//!
//! A dry run still waiting for the lock watches its caller too ([`Waiter`]):
//! once it is gone, the dry run leaves the line and exits, and gp loop
//! health names one still in the line ([`line_problems`]).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

/// How long a gate may log no step before it gives up the lock.
/// Fifteen minutes: it was thirty, and a hung gate held tool.lock for two
/// hours on 2026-11-22 with seven runs behind it. The longest honest gap
/// (a cold build on a busy machine) was nine and a half.
pub(crate) const IDLE: Duration = Duration::from_secs(15 * 60);
/// How long a gate that was told to stop has to end on its own.
const GRACE: Duration = Duration::from_secs(30);
/// How long a gate with no steps file (the model gate) may hold the lock
/// before gp loop health calls it stuck.
const HELD_LONG: Duration = Duration::from_secs(30 * 60);
/// How long past its idle limit and [`GRACE`] a quiet holder may still be
/// running before a gate waiting for its lock ends it: its own watch should
/// have ended it by then, so the watch itself is stuck (gate-lock-held-silent).
const PAST_ITS_WATCH: Duration = Duration::from_secs(2 * 60);
/// How often a waiting gate looks at the holder of the lock it waits for.
const WAITER_EVERY: Duration = Duration::from_secs(30);

static STOP: AtomicBool = AtomicBool::new(false);
/// Set once this gate holds its lock: its [`Waiter`] then leaves its caller
/// to the holder's watch, which stops the gate's lanes before it exits.
static HOLDING: AtomicBool = AtomicBool::new(false);
static WHY: Mutex<String> = Mutex::new(String::new());
/// The steps file of the gate this process is, once it holds its lock.
static STEPS: Mutex<Option<PathBuf>> = Mutex::new(None);
/// When this gate last wrote a beat, so a beat is written at most every
/// [`BEAT_EVERY_MS`].
static BEAT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const BEAT_EVERY_MS: u64 = 15_000;

fn steps_line(line: &Value) {
    use std::io::Write as _;
    let file = STEPS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(file) = file
        && let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file)
    {
        let _ = f.write_all(format!("{line}\n").as_bytes());
    }
}

/// The variable that says where a gate's patch came from: gp serve's
/// runner sets it when it runs a card's yes (`worker loop-STEP` for a card
/// a worker raised, `card ID` for any other).
pub(crate) const LANDING_FROM_ENV: &str = "GP_LANDING_FROM";

/// Where this gate's patch came from ([`LANDING_FROM_ENV`]); `hand` for a
/// gate run with no card, from a terminal.
pub(crate) fn landing_from() -> String {
    std::env::var(LANDING_FROM_ENV)
        .ok()
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| "hand".to_owned())
}

/// The gate log's line for a landing: the commit and where each patch of
/// it came from, so the cost of a landing and the share of landings made
/// by workers can be counted (issue 50, crate::worker_runs).
pub(crate) fn landed_line(commit: &str, from: &[String], at_ms: u64) -> Value {
    json!({
        "at": crate::open::now_rfc3339(),
        "at_ms": at_ms,
        "run": std::process::id(),
        "landed": commit,
        "from": from,
    })
}

/// Writes [`landed_line`] to the steps file of the gate this process is.
pub(crate) fn landed(commit: &str, from: &[String]) {
    steps_line(&landed_line(commit, from, gp_mcp::asks::now_ms()));
}

/// Where the patches of this gate's batch came from, when it took other
/// gates' patches in ([`set_batch_from`]).
static BATCH_FROM: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Says where each patch of this gate's batch came from, its own first.
pub(crate) fn set_batch_from(from: Vec<String>) {
    *BATCH_FROM.lock().unwrap_or_else(|e| e.into_inner()) = from;
}

/// [`landed`] for this gate's batch as [`set_batch_from`] named it; a gate
/// that named none landed its own patch alone.
pub(crate) fn landed_batch(commit: &str) {
    let mut from = BATCH_FROM.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if from.is_empty() {
        from.push(landing_from());
    }
    landed(commit, &from);
}

/// Logs a step of the gate this process is: what it was, how long it took
/// and whether it passed, with numbers of its own (`more`: clips scored,
/// what was reused). The watch reads the file's time, so a gate that logs
/// keeps its lock and one that stops logging gives it up after [`IDLE`];
/// gp loop health reads the same lines.
pub(crate) fn step(name: &str, secs: f64, ok: bool, more: Value) {
    let mut line = json!({
        "at": crate::open::now_rfc3339(),
        "run": std::process::id(),
        "step": name,
        "secs": (secs * 10.0).round() / 10.0,
        "ok": ok,
    });
    if let (Some(l), Some(m)) = (line.as_object_mut(), more.as_object()) {
        for (k, v) in m {
            l.insert(k.clone(), v.clone());
        }
    }
    if let Some(c) = COVERED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.add(secs);
    }
    steps_line(&line);
}

/// Runs `f` as the step `name`, logged with its time.
pub(crate) fn timed<T, E>(
    name: &str,
    f: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    timed_by(name, |r| r.is_ok(), f)
}

/// [`timed`] for a piece whose result is no `Result`: `ok` says whether it
/// passed (a list of problems that is empty, say).
pub(crate) fn timed_by<T>(name: &str, ok: impl FnOnce(&T) -> bool, f: impl FnOnce() -> T) -> T {
    let t = std::time::Instant::now();
    let r = f();
    step(name, t.elapsed().as_secs_f64(), ok(&r), json!({}));
    r
}

/// How much of a gate's run its steps cover: the clock since the gate took
/// its lock and the seconds its steps logged. What is left is time no step
/// names. On 2026-12-01 a model gate landing of 441 s had about 220 s of
/// it, two package scans the steps file had no line for, and they were
/// taken for a build of the game's module (GitHub issue 12). Steps must
/// not be nested: one inside another is counted twice and hides as much
/// untimed time.
pub(crate) struct Covered {
    since: std::time::Instant,
    stepped: f64,
}

impl Covered {
    pub(crate) fn start() -> Self {
        Covered {
            since: std::time::Instant::now(),
            stepped: 0.0,
        }
    }

    /// A step of `secs` seconds was logged.
    pub(crate) fn add(&mut self, secs: f64) {
        self.stepped += secs.max(0.0);
    }

    /// The seconds since the start, and those of them no step covers.
    pub(crate) fn whole_and_untimed(&self) -> (f64, f64) {
        let whole = self.since.elapsed().as_secs_f64();
        (whole, whole - self.stepped)
    }
}

/// The cover of the gate this process is, from when it took its lock
/// ([`Hold::take`]); every [`step`] adds to it.
static COVERED: Mutex<Option<Covered>> = Mutex::new(None);

/// The seconds since this gate took its lock and those no step covers, to
/// a tenth, for its last record; `None` for a gate that holds no lock.
/// Read before the last record is logged, which covers the whole itself.
pub(crate) fn whole_and_untimed() -> Option<(f64, f64)> {
    let r = |s: f64| (s * 10.0).round() / 10.0;
    COVERED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(Covered::whole_and_untimed)
        .map(|(w, u)| (r(w), r(u)))
}

/// A sign of work inside a long step (a clip scored): at most one line
/// every [`BEAT_EVERY_MS`]. A step that hangs writes none, and the watch
/// then ends the gate; one that only runs long keeps its lock.
pub(crate) fn beat() {
    let now = gp_mcp::asks::now_ms();
    let last = BEAT_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < BEAT_EVERY_MS
        || BEAT_MS
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    if STEPS.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        steps_line(
            &json!({"at": crate::open::now_rfc3339(), "run": std::process::id(), "beat": true}),
        );
    }
}

/// Whether this gate was told to stop by its watch.
pub(crate) fn stopping() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Why this gate was told to stop, once it was.
pub(crate) fn why() -> String {
    WHY.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The idle limit: `GP_GATE_IDLE_S` seconds, else [`IDLE`].
fn idle() -> Duration {
    std::env::var("GP_GATE_IDLE_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(IDLE, Duration::from_secs)
}

/// Which gate a lock is for: each kind has its own lock, holder file and
/// queue in the gate's home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    /// gp model gate: lands in the games checkout.
    Model,
    /// gp tool gate: lands in gameprinter and publishes gp.
    Tool,
}

impl Lane {
    pub(crate) const ALL: [Lane; 2] = [Lane::Model, Lane::Tool];

    fn lock_name(self) -> &'static str {
        match self {
            Lane::Model => "gate.lock",
            Lane::Tool => "tool.lock",
        }
    }

    fn holder_name(self) -> &'static str {
        match self {
            Lane::Model => "gate.holder.json",
            Lane::Tool => "tool.holder.json",
        }
    }

    /// The folder whose `queue/` holds this kind's tickets
    /// (crate::gate_queue): the home itself for the model gate, its
    /// `tool/` for the tool gate.
    pub(crate) fn queue_home(self, home: &Path) -> PathBuf {
        match self {
            Lane::Model => home.to_owned(),
            Lane::Tool => home.join("tool"),
        }
    }
}

/// The lock file of `lane` in `home`.
pub(crate) fn lock_file(home: &Path, lane: Lane) -> PathBuf {
    home.join(lane.lock_name())
}

/// `lane`'s lock in `home`, opened without emptying it.
pub(crate) fn open_lock(home: &Path, lane: Lane) -> std::io::Result<fs::File> {
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_file(home, lane))
}

pub(crate) fn holder_file(home: &Path, lane: Lane) -> PathBuf {
    home.join(lane.holder_name())
}

/// A tool gate of a gp from before the two locks holds `gate.lock` and
/// works in the same `tool/` folders: a tool gate that holds `tool.lock`
/// waits for it to end. Its holder file names it (`what` a tool gate).
/// The lock it returns is held while this gate runs, or `None` when no
/// such gate holds `gate.lock`.
pub(crate) fn wait_for_an_older_tool_gate(home: &Path) -> Option<fs::File> {
    let h = older_tool_gate(home)?;
    let lock = open_lock(home, Lane::Model).ok()?;
    say(&format!(
        "tool gate: an older gp's tool gate (pid {}) holds gate.lock: waiting for it",
        h["pid"]
    ));
    lock.lock().ok()?;
    Some(lock)
}

/// The holder of `gate.lock` when it is a tool gate (an older gp's).
fn older_tool_gate(home: &Path) -> Option<Value> {
    live_holder(home, Lane::Model).filter(|h| {
        h["what"]
            .as_str()
            .is_some_and(|w| w.starts_with("tool gate"))
    })
}

/// Whether a tool gate of an older gp runs now, holding `gate.lock`.
pub(crate) fn older_tool_gate_runs(home: &Path) -> bool {
    older_tool_gate(home).is_some()
}

fn parent() -> u32 {
    #[cfg(unix)]
    {
        std::os::unix::process::parent_id()
    }
    #[cfg(not(unix))]
    {
        0
    }
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

/// Who asked for a gate (orphaned-dry-runs-leave-the-gate-line): its
/// parent's pid and, for a loop worker's call, the runner's record of that
/// worker and the pid it named when the gate started. A gate runs in a
/// process group of its own (gp mcp starts each command so), so the
/// runner's stop of a worker's group doesn't reach it: the gate reads the
/// worker's record instead, which the runner sets to an ended state, or to
/// a new try's pid, when it ends or fails the worker.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Caller {
    pub ppid: u32,
    /// `work/loop/workers/ID.json` in GP_HOME, from GP_WORKER `loop-ID`.
    pub worker: Option<PathBuf>,
    /// The worker's pid in that record when the gate started.
    pub worker_pid: Option<u64>,
}

impl Caller {
    /// This process's caller.
    pub(crate) fn this() -> Self {
        let worker = std::env::var("GP_WORKER")
            .ok()
            .and_then(|w| w.trim().strip_prefix("loop-").map(str::to_owned))
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
            .and_then(|id| {
                let home = gp_evidence::Paths::from_env().ok()?.home;
                Some(gp_mcp::steps::workers_dir(&home).join(format!("{id}.json")))
            });
        Self::with(parent(), worker)
    }

    /// The caller `ppid` with the worker whose record is `worker`, its pid
    /// read from the record now.
    pub(crate) fn with(ppid: u32, worker: Option<PathBuf>) -> Self {
        let worker_pid = worker
            .as_deref()
            .and_then(read_json)
            .and_then(|r| r["pid"].as_u64());
        Caller {
            ppid,
            worker,
            worker_pid,
        }
    }

    /// Its fields for a holder file or a place in the line.
    pub(crate) fn json(&self) -> Value {
        json!({
            "ppid": self.ppid,
            "worker_record": self.worker.as_ref().map(|p| p.display().to_string()),
            "worker_pid": self.worker_pid,
        })
    }

    /// The caller a holder file or a place in the line names.
    pub(crate) fn of(h: &Value) -> Self {
        Caller {
            ppid: h["ppid"].as_u64().unwrap_or(0) as u32,
            worker: h["worker_record"].as_str().map(PathBuf::from),
            worker_pid: h["worker_pid"].as_u64(),
        }
    }

    /// Why the caller is gone, if it is: `parent_here` says whether the
    /// gate's parent is still the one it started under (for this process,
    /// its parent pid unchanged; for another, that pid still running).
    pub(crate) fn gone(&self, parent_here: bool) -> Option<String> {
        if self.ppid != 0 && !parent_here {
            return Some(format!("its caller (pid {}) is gone", self.ppid));
        }
        let file = self.worker.as_deref()?;
        let rec = read_json(file)?;
        let name = file
            .file_stem()
            .map(|s| format!("loop-{}", s.to_string_lossy()))
            .unwrap_or_default();
        let state = rec["state"].as_str().unwrap_or("");
        if !gp_mcp::steps::LIVE.contains(&state) {
            return Some(format!("its worker {name} ended ({state})"));
        }
        let was = self.worker_pid?;
        if rec["pid"].as_u64() != Some(was) || !gp_mcp::proc::alive(was) {
            return Some(format!("its worker {name}'s try (pid {was}) ended"));
        }
        None
    }
}

/// When `p` was last written, in ms since the epoch.
fn modified_ms(p: &Path) -> Option<u64> {
    let t = fs::metadata(p).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// The holder's last sign of work: its steps file's last write, or when it
/// took the lock.
fn last_ms(h: &Value) -> u64 {
    let since = h["since_ms"].as_u64().unwrap_or(0);
    h["steps"]
        .as_str()
        .and_then(|s| modified_ms(Path::new(s)))
        .map_or(since, |m| m.max(since))
}

/// Why the holder `h` should stop now, if it should: `parent_now` is its
/// parent pid as it stands.
fn why_stop(h: &Value, now_ms: u64, parent_now: u32, idle: Duration) -> Option<String> {
    let caller = Caller::of(h);
    if h["dry_run"] == json!(true)
        && let Some(why) = caller.gone(parent_now == caller.ppid)
    {
        return Some(format!("{why}, and no one reads a dry run's verdict"));
    }
    if h["steps"].is_string() {
        let quiet = now_ms.saturating_sub(last_ms(h));
        if quiet >= idle.as_millis() as u64 {
            return Some(format!("it logged no step for {} min", quiet / 60_000));
        }
    }
    None
}

/// This gate's hold on the lock: its holder file, removed when dropped.
pub(crate) struct Hold {
    file: PathBuf,
    /// Set when the hold ends, which ends its watch.
    done: Arc<AtomicBool>,
}

impl Hold {
    /// Writes the holder file for the gate that just took `home`'s lock of
    /// `lane` and starts its watch. `what` names the gate ("tool gate dry
    /// run"), `steps` is the file it logs its steps to, and `turn` how it
    /// came to hold the lock (crate::gate_queue::take_turn): its lock line
    /// says how long it waited, how many were ahead of it when it came and
    /// how often it gave the lock back to one of them.
    pub(crate) fn take(
        home: &Path,
        lane: Lane,
        what: &str,
        steps: Option<&Path>,
        dry_run: bool,
        turn: &crate::gate_queue::Turn,
    ) -> Self {
        HOLDING.store(true, Ordering::SeqCst);
        let mut h = json!({
            "pid": std::process::id(),
            "since_ms": gp_mcp::asks::now_ms(),
            "what": what,
            "command": this_command(),
            "steps": steps.map(|p| p.display().to_string()),
            "dry_run": dry_run,
        });
        if let (Some(h), Value::Object(c)) = (h.as_object_mut(), Caller::this().json()) {
            h.extend(c);
        }
        if let Some(s) = steps {
            *STEPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.to_owned());
            *COVERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Covered::start());
            let mut more = turn.json();
            more["what"] = json!(what);
            step("lock", 0.0, true, more);
        }
        let file = holder_file(home, lane);
        let tmp = file.with_extension("tmp");
        if fs::write(&tmp, h.to_string()).is_ok() {
            let _ = fs::rename(&tmp, &file);
        }
        let done = Arc::new(AtomicBool::new(false));
        let (label, watched, ended) = (what.to_owned(), file.clone(), done.clone());
        let lock = lane.lock_name();
        std::thread::spawn(move || watch(&h, &label, lock, &watched, &ended));
        Hold { file, done }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        let mine = fs::read(&self.file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|h| h["pid"].as_u64() == Some(u64::from(std::process::id())));
        if mine {
            let _ = fs::remove_file(&self.file);
        }
    }
}

/// The watch: every few seconds, whether the gate should stop; when it
/// should, the flag, a note in its steps file, and after [`GRACE`] the
/// process's end.
fn watch(h: &Value, what: &str, lock: &str, file: &Path, done: &AtomicBool) {
    let idle = idle();
    loop {
        std::thread::sleep(Duration::from_secs(5));
        if done.load(Ordering::SeqCst) {
            return;
        }
        let Some(why) = why_stop(h, gp_mcp::asks::now_ms(), parent(), idle) else {
            continue;
        };
        let says = give_up_line(what, lock, &why, h);
        // The flag and the exit timer come before any writing: an orphaned
        // dry run's stderr is closed (eprintln! panics there) or full (a
        // write blocks), and either kept this watch from stopping the gate.
        *WHY.lock().unwrap_or_else(|e| e.into_inner()) = says.clone();
        STOP.store(true, Ordering::SeqCst);
        let gone = file.to_owned();
        std::thread::spawn(move || {
            std::thread::sleep(GRACE);
            let _ = fs::remove_file(&gone);
            std::process::exit(2);
        });
        note(h, &says);
        say(&format!("gate: {says}"));
        return;
    }
}

/// This process's command line, cut to 300 characters, for its holder file.
pub(crate) fn this_command() -> String {
    let c = std::env::args().collect::<Vec<_>>().join(" ");
    match c.char_indices().nth(300) {
        Some((i, _)) => format!("{}...", &c[..i]),
        None => c,
    }
}

/// `ms` since the epoch as UTC to the second (2026-11-29T14:02:11Z).
fn utc_of_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let day = secs % 86_400;
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        crate::game_new::date_of_days((secs / 86_400) as i64),
        day / 3600,
        day / 60 % 60,
        day % 60
    )
}

/// The last step the holder `h` logged to its steps file, and when: the
/// last line of its run that names a step. Only the file's end is read.
fn last_step(h: &Value) -> Option<(String, String)> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let pid = h["pid"].as_u64()?;
    let mut f = fs::File::open(h["steps"].as_str()?).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(256 * 1024)))
        .ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    String::from_utf8_lossy(&bytes).lines().rev().find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        (v["run"].as_u64() == Some(pid)).then_some(())?;
        Some((
            v["step"].as_str()?.to_owned(),
            v["at"].as_str().unwrap_or("?").to_owned(),
        ))
    })
}

/// Who the holder `h` is, for a line that names it: its pid, its command,
/// since when it holds the lock and its last step.
pub(crate) fn holder_says(h: &Value) -> String {
    let pid = h["pid"].as_u64().unwrap_or(0);
    let command = h["command"]
        .as_str()
        .filter(|c| !c.is_empty())
        .or(h["what"].as_str())
        .unwrap_or("a gate");
    let since = utc_of_ms(h["since_ms"].as_u64().unwrap_or(0));
    let step = match last_step(h) {
        Some((step, at)) => format!("its last step {step} at {at}"),
        None if h["steps"].is_string() => "no step logged".to_owned(),
        None => "it logs no steps".to_owned(),
    };
    format!("pid {pid}, {command}, holding since {since}, {step}")
}

/// Ends process `pid` (unix kill -KILL, Windows taskkill /F); whether it
/// could.
fn end_pid(pid: u64) -> bool {
    #[cfg(unix)]
    let o = std::process::Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    #[cfg(windows)]
    let o = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    #[cfg(not(any(unix, windows)))]
    let o: std::io::Result<std::process::ExitStatus> = Err(std::io::ErrorKind::Unsupported.into());
    o.is_ok_and(|s| s.success())
}

/// Removes `home`'s holder file of `lane` if it still holds `h`: a gate
/// that took the lock since wrote its own.
fn remove_holder_if(home: &Path, lane: Lane, h: &Value) {
    let file = holder_file(home, lane);
    let same = fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|now| now == *h);
    if same {
        let _ = fs::remove_file(file);
    }
}

/// What a gate waiting for `home`'s lock of `lane` does about its holder,
/// at `now_ms` (gate-lock-held-silent): a holder file whose process is
/// gone is cleared, and a holder still running that logged no step for
/// `idle`, its [`GRACE`] and [`PAST_ITS_WATCH`] is ended with `end` (its
/// own watch should have ended it), so the lock is free for the next gate.
/// Returns the line that says what it did, naming the holder.
fn clear_stuck(
    home: &Path,
    lane: Lane,
    now_ms: u64,
    idle: Duration,
    end: &dyn Fn(u64) -> bool,
) -> Option<String> {
    let h: Value = serde_json::from_slice(&fs::read(holder_file(home, lane)).ok()?).ok()?;
    let pid = h["pid"].as_u64()?;
    if pid == u64::from(std::process::id()) {
        return None;
    }
    let lock = lane.lock_name();
    let who = holder_says(&h);
    if !gp_mcp::proc::alive_since(pid, h["since_ms"].as_u64().unwrap_or(0)) {
        remove_holder_if(home, lane, &h);
        return Some(format!(
            "gate: cleared the holder of {lock} whose process is gone ({who})"
        ));
    }
    if !h["steps"].is_string() {
        return None;
    }
    let quiet = now_ms.saturating_sub(last_ms(&h));
    let limit = (idle + GRACE + PAST_ITS_WATCH).as_millis() as u64;
    if quiet < limit || !end(pid) {
        return None;
    }
    let says = format!(
        "gate: ended the holder of {lock}, which logged no step for {} min and wasn't ended by its own watch ({who}): the lock is free for the next gate",
        quiet / 60_000
    );
    note(&h, &says);
    remove_holder_if(home, lane, &h);
    Some(says)
}

/// How often a dry run waiting in the line looks at its caller.
const CALLER_EVERY: Duration = Duration::from_secs(5);

/// The line a dry run waiting for `lock` leaves the line with when its
/// caller is gone (orphaned-dry-runs-leave-the-gate-line), or `None` while
/// it is there, or once this gate holds the lock (`holding`: the holder's
/// watch stops it then, ending its lanes first).
fn leaves_line(caller: &Caller, parent_now: u32, holding: bool, lock: &str) -> Option<String> {
    if holding {
        return None;
    }
    let why = caller.gone(parent_now == caller.ppid)?;
    Some(format!(
        "gate: dry run {} leaves the line for {lock}: {why}, and no one reads a dry run's verdict",
        std::process::id()
    ))
}

/// The watch a gate keeps while it waits for its lock: on the holder of
/// the lock ([`clear_stuck`]), and for a dry run on its own caller
/// ([`leaves_line`]): a dry run whose caller is gone leaves the line and
/// ends, so it doesn't take the lock later for a run no one reads. It ends
/// when dropped.
pub(crate) struct Waiter(Arc<AtomicBool>);

impl Waiter {
    pub(crate) fn start(home: &Path, lane: Lane, dry_run: bool) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let (ended, home) = (done.clone(), home.to_owned());
        let caller = dry_run.then(Caller::this);
        std::thread::spawn(move || {
            let idle = idle();
            let mut holder_looked: Option<std::time::Instant> = None;
            while !ended.load(Ordering::SeqCst) {
                if let Some(c) = &caller
                    && let Some(line) = leaves_line(
                        c,
                        parent(),
                        HOLDING.load(Ordering::SeqCst),
                        lane.lock_name(),
                    )
                {
                    // Nothing runs yet but this wait: its place goes, and
                    // the process with it.
                    crate::gate_queue::leave_line();
                    say(&line);
                    std::process::exit(2);
                }
                if holder_looked.is_none_or(|t| t.elapsed() >= WAITER_EVERY) {
                    holder_looked = Some(std::time::Instant::now());
                    if let Some(line) =
                        clear_stuck(&home, lane, gp_mcp::asks::now_ms(), idle, &end_pid)
                    {
                        say(&line);
                    }
                }
                std::thread::sleep(CALLER_EVERY);
            }
        });
        Waiter(done)
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// The line of the gate `what` holding `lock` as `h` that gives it up for
/// `why`, naming itself as [`holder_says`] does: the error its run ends with.
fn give_up_line(what: &str, lock: &str, why: &str, h: &Value) -> String {
    format!(
        "{what} {} gives up {lock}: {why} ({})",
        h["pid"].as_u64().unwrap_or(0),
        holder_says(h)
    )
}

/// A note in the holder's steps file, when it has one.
fn note(h: &Value, says: &str) {
    use std::io::Write as _;
    if let Some(s) = h["steps"].as_str()
        && let Ok(mut f) = fs::OpenOptions::new().append(true).open(s)
    {
        let line = json!({"at": crate::open::now_rfc3339(), "note": says});
        let _ = f.write_all(format!("{line}\n").as_bytes());
    }
}

/// A line on stderr that can't panic.
fn say(line: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The live holder of `home`'s lock of `lane`, from its holder file.
fn live_holder(home: &Path, lane: Lane) -> Option<Value> {
    let h: Value = serde_json::from_slice(&fs::read(holder_file(home, lane)).ok()?).ok()?;
    let pid = h["pid"].as_u64()?;
    gp_mcp::proc::alive_since(pid, h["since_ms"].as_u64().unwrap_or(0)).then_some(h)
}

/// Whether some process holds `home`'s lock of `lane` now.
pub(crate) fn lock_held(home: &Path, lane: Lane) -> bool {
    if !lock_file(home, lane).is_file() {
        return false;
    }
    match open_lock(home, lane) {
        Ok(f) => f.try_lock().is_err(),
        Err(_) => false,
    }
}

/// The parent pid of process `pid` as it stands (unix `ps`), when it can
/// be read.
fn parent_of(pid: u64) -> Option<u32> {
    #[cfg(unix)]
    {
        let o = std::process::Command::new("ps")
            .args(["-o", "ppid=", "-p", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        String::from_utf8_lossy(&o.stdout).trim().parse().ok()
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        None
    }
}

/// Why the dry run `pid` waiting in a line, its place's text `place`, has
/// lost its caller, if it has; `parent_now` is its parent pid as it stands,
/// when that can be read. A place a gp before this left empty names no
/// caller: one whose parent is now pid 1 was left by it.
fn place_orphaned(place: &Value, parent_now: Option<u32>) -> Option<String> {
    let c = Caller::of(place);
    if c.ppid == 0 {
        return (parent_now == Some(1))
            .then(|| "its caller is gone (its parent is pid 1 now)".to_owned());
    }
    c.gone(parent_now.is_none_or(|p| p == c.ppid))
}

/// gp loop health's problems with the line for `home`'s lock of `lane`
/// (orphaned-dry-runs-leave-the-gate-line): each dry run waiting in it
/// whose caller is gone, by its pid and command. A gate of this gp leaves
/// the line by itself within seconds; one still there is an older gp's.
pub(crate) fn line_problems(home: &Path, lane: Lane) -> Vec<String> {
    line_problems_by(home, lane, &parent_of)
}

fn line_problems_by(home: &Path, lane: Lane, parent: &dyn Fn(u64) -> Option<u32>) -> Vec<String> {
    let lock = lane.lock_name();
    crate::gate_queue::dry_places(&lane.queue_home(home))
        .into_iter()
        .filter_map(|(pid, place)| {
            let why = place_orphaned(&place, parent(pid))?;
            let command = place["command"]
                .as_str()
                .filter(|c| !c.is_empty())
                .unwrap_or("a dry run");
            let since = place["since_ms"]
                .as_u64()
                .map(|ms| format!(", waiting since {}", utc_of_ms(ms)))
                .unwrap_or_default();
            Some(format!(
                "A dry run waits in the line for {lock} with {why}: pid {pid} ({command}{since}). No one reads its verdict, and it takes the lock from the gates behind it: kill {pid}."
            ))
        })
        .collect()
}

/// gp loop health's line on the gate home's lock of `lane`: `Ok(line)`
/// or `Err(problem)`, or `None` with no gate home.
pub(crate) fn health_line(home: &Path, lane: Lane, now_ms: u64) -> Option<Result<String, String>> {
    if !home.is_dir() {
        return None;
    }
    let lock = lock_file(home, lane).display().to_string();
    let Some(h) = live_holder(home, lane) else {
        return Some(if lock_held(home, lane) {
            Err(format!(
                "{lock} is held by a gate run that names no holder (an older gp): find it with lsof {lock}, and kill it if it has logged no step for {} min.",
                IDLE.as_secs() / 60
            ))
        } else {
            Ok(format!("{lock} is free"))
        });
    };
    let pid = h["pid"].as_u64().unwrap_or(0);
    let what = h["what"].as_str().unwrap_or("gate");
    let held = now_ms.saturating_sub(h["since_ms"].as_u64().unwrap_or(0)) / 60_000;
    let quiet = now_ms.saturating_sub(last_ms(&h)) / 60_000;
    let stuck = if h["steps"].is_string() {
        quiet >= IDLE.as_secs() / 60
    } else {
        held >= HELD_LONG.as_secs() / 60
    };
    let line = format!(
        "{lock} is held by pid {pid} ({what}) for {held} min, its last step {quiet} min ago"
    );
    Some(if stuck {
        Err(format!(
            "{line}: every other {} waits behind it. It gives the lock up by itself; if it doesn't, kill {pid}.",
            match lane {
                Lane::Model => "model gate",
                Lane::Tool => "tool gate",
            }
        ))
    } else {
        Ok(line)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dry run whose caller is gone stops; a landing run doesn't. A run
    /// that logged no step for the idle limit stops; one that did, or one
    /// with no steps file, doesn't.
    #[test]
    fn an_orphaned_or_idle_gate_is_told_to_stop() {
        let t = tempfile::tempdir().unwrap();
        let steps = t.path().join("steps.jsonl");
        fs::write(&steps, "{}\n").unwrap();
        let now = modified_ms(&steps).unwrap();
        let idle = Duration::from_secs(60);
        let h = |dry: bool, steps: Option<&Path>, since: u64| {
            json!({"pid": 1, "ppid": 500, "since_ms": since, "what": "tool gate",
                   "steps": steps.map(|p| p.display().to_string()), "dry_run": dry})
        };
        let dry = h(true, Some(&steps), now);
        assert_eq!(why_stop(&dry, now, 500, idle), None);
        assert!(
            why_stop(&dry, now, 1, idle)
                .unwrap()
                .contains("caller (pid 500) is gone")
        );
        let land = h(false, Some(&steps), now);
        assert_eq!(why_stop(&land, now, 1, idle), None);
        // No step for two minutes, the limit one.
        let later = now + 120_000;
        assert_eq!(
            why_stop(&land, later, 500, idle).as_deref(),
            Some("it logged no step for 2 min")
        );
        assert_eq!(why_stop(&land, now + 30_000, 500, idle), None);
        // The model gate logs no steps: only its caller is watched.
        let model = h(false, None, now);
        assert_eq!(why_stop(&model, later, 500, idle), None);
    }

    /// orphaned-dry-runs-leave-the-gate-line: a dry run waiting for the
    /// lock leaves the line once its caller is gone (its parent changed, or
    /// the runner's record of its worker says the worker or its try ended),
    /// and not once it holds the lock; a holding dry run of an ended worker
    /// is told to stop, a landing never; gp loop health names a dry run in
    /// the line whose caller is gone, and only that one.
    #[cfg(unix)]
    #[test]
    fn a_dry_run_whose_caller_is_gone_leaves_the_line() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let me = u64::from(std::process::id());
        let record = home.join("workers/s0123456789ab.json");
        fs::create_dir_all(record.parent().unwrap()).unwrap();
        let set = |state: &str, pid: Option<u64>| {
            fs::write(&record, json!({"state": state, "pid": pid}).to_string()).unwrap();
        };
        set("working", Some(me));
        let c = Caller::with(500, Some(record.clone()));
        assert_eq!(c.worker_pid, Some(me));
        // Its caller and its worker are there: it stays in line.
        assert_eq!(c.gone(true), None);
        assert_eq!(leaves_line(&c, 500, false, "gate.lock"), None);
        // Its parent changed (the worker's gp mcp ended).
        let line = leaves_line(&c, 1, false, "gate.lock").unwrap();
        assert!(
            line.contains("leaves the line for gate.lock: its caller (pid 500) is gone"),
            "{line}"
        );
        // Once it holds the lock, the holder's watch stops it instead.
        assert_eq!(leaves_line(&c, 1, true, "gate.lock"), None);
        // The runner ended or failed its worker.
        set("failed", None);
        assert_eq!(
            c.gone(true).as_deref(),
            Some("its worker loop-s0123456789ab ended (failed)")
        );
        // The runner started a new try of the step: the old try's gate goes.
        let mut dead = std::process::Command::new("true").spawn().unwrap();
        dead.wait().unwrap();
        set("retrying", Some(u64::from(dead.id())));
        assert!(c.gone(true).unwrap().contains("try (pid"), "{c:?}");
        // A try whose process is gone while its record still names it.
        let old = Caller {
            worker_pid: Some(u64::from(dead.id())),
            ..c.clone()
        };
        assert!(old.gone(true).unwrap().contains("try (pid"));
        // No worker record (a gate run by hand): only its parent counts.
        assert_eq!(Caller::with(500, None).gone(true), None);

        // A dry run holding the lock for a worker that ended is told to stop;
        // a landing (the runner's, on a card) never is.
        set("done", None);
        let holder = |dry: bool| {
            let mut h = json!({"pid": 1, "since_ms": 0, "what": "model gate", "dry_run": dry});
            if let (Some(h), Value::Object(m)) = (h.as_object_mut(), c.json()) {
                h.extend(m);
            }
            h
        };
        let idle = Duration::from_secs(60);
        assert!(
            why_stop(&holder(true), 0, 500, idle)
                .unwrap()
                .contains("its worker loop-s0123456789ab ended (done)")
        );
        assert_eq!(why_stop(&holder(false), 0, 500, idle), None);

        // A waiting dry run's place names its caller.
        let lock = open_lock(home, Lane::Model).unwrap();
        lock.lock().unwrap();
        let waits = {
            let home = home.to_owned();
            std::thread::spawn(move || {
                let mine = open_lock(&home, Lane::Model).unwrap();
                crate::gate_queue::take_turn(&mine, &home, crate::gate_queue::Comer::DryRun)
                    .unwrap();
            })
        };
        let places = loop {
            let p = crate::gate_queue::dry_places(home);
            if !p.is_empty() {
                break p;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].0, me);
        assert_eq!(places[0].1["ppid"], json!(parent()));
        assert!(places[0].1["command"].is_string());
        // Health: its parent is the one it named, so it is no problem; with
        // its parent pid 1 it is, named by its pid.
        let ppid = parent();
        assert!(line_problems_by(home, Lane::Model, &|_| Some(ppid)).is_empty());
        let problems = line_problems_by(home, Lane::Model, &|_| Some(1));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains(&format!("its caller (pid {ppid}) is gone: pid {me} (")),
            "{}",
            problems[0]
        );
        assert!(problems[0].contains(&format!("kill {me}.")));
        // The tool gate's line is another line.
        assert!(line_problems_by(home, Lane::Tool, &|_| Some(1)).is_empty());
        lock.unlock().unwrap();
        waits.join().unwrap();
        assert!(crate::gate_queue::dry_places(home).is_empty());
        // A place an older gp left empty: an orphan once its parent is pid 1.
        assert_eq!(place_orphaned(&json!({}), Some(ppid)), None);
        assert!(place_orphaned(&json!({}), Some(1)).is_some());
    }

    /// The holder file names this process while it holds the lock and goes
    /// when its hold does; health names the holder's pid, and calls it a
    /// problem once it logged no step for the idle limit.
    #[test]
    fn health_names_the_pid_holding_the_lock() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let lock = open_lock(home, Lane::Tool).unwrap();
        let now = gp_mcp::asks::now_ms();
        assert!(
            health_line(home, Lane::Tool, now)
                .unwrap()
                .unwrap()
                .ends_with("tool.lock is free")
        );
        lock.lock().unwrap();
        let steps = home.join("steps.jsonl");
        fs::write(&steps, "{}\n").unwrap();
        let hold = Hold::take(
            home,
            Lane::Tool,
            "tool gate dry run",
            Some(&steps),
            false,
            &Default::default(),
        );
        let me = std::process::id();
        let line = health_line(home, Lane::Tool, now).unwrap().unwrap();
        assert!(
            line.contains(&format!(
                "tool.lock is held by pid {me} (tool gate dry run)"
            )),
            "{line}"
        );
        // The model gate's lock is another lock: free while this is held.
        assert!(
            health_line(home, Lane::Model, now)
                .unwrap()
                .unwrap()
                .ends_with("gate.lock is free")
        );
        let later = now + IDLE.as_millis() as u64 + 60_000;
        let problem = health_line(home, Lane::Tool, later).unwrap().unwrap_err();
        assert!(problem.contains(&format!("kill {me}")), "{problem}");
        assert!(problem.contains("every other tool gate"), "{problem}");
        drop(hold);
        assert!(!holder_file(home, Lane::Tool).exists());
    }

    /// A tool gate and a model gate run at the same time: each holds its
    /// own lock, so neither waits for the other, while a second gate of
    /// the same kind does wait.
    #[test]
    fn a_tool_gate_and_a_model_gate_hold_different_locks() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let model = open_lock(home, Lane::Model).unwrap();
        model.lock().unwrap();
        let _m = Hold::take(
            home,
            Lane::Model,
            "model gate",
            None,
            false,
            &Default::default(),
        );
        let tool = open_lock(home, Lane::Tool).unwrap();
        assert!(
            tool.try_lock().is_ok(),
            "a model gate holds back no tool gate"
        );
        let _t = Hold::take(
            home,
            Lane::Tool,
            "tool gate",
            None,
            false,
            &Default::default(),
        );
        assert!(lock_held(home, Lane::Model) && lock_held(home, Lane::Tool));
        assert!(
            open_lock(home, Lane::Model).unwrap().try_lock().is_err(),
            "a second model gate waits"
        );
        assert!(
            open_lock(home, Lane::Tool).unwrap().try_lock().is_err(),
            "a second tool gate waits"
        );
        // Each holder file names its own gate.
        let what = |lane| live_holder(home, lane).unwrap()["what"].clone();
        assert_eq!(
            (what(Lane::Model), what(Lane::Tool)),
            (json!("model gate"), json!("tool gate"))
        );
        // A model gate holding gate.lock is no older tool gate to wait for.
        assert!(wait_for_an_older_tool_gate(home).is_none());
        // Each kind's tickets go in a queue of its own.
        assert_ne!(Lane::Model.queue_home(home), Lane::Tool.queue_home(home));
    }

    /// gate-lock-held-silent: a gate waiting for the lock ends a holder that
    /// logged no step past its limit and its own watch's, and clears the
    /// holder of a process that is gone, so the next gate takes the lock;
    /// what it says, and the line of a gate that gives the lock up, name
    /// the holder: its pid, its command, since when and its last step.
    #[cfg(unix)]
    #[test]
    fn a_dead_or_silent_holder_is_cleared_and_named() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let steps = home.join("steps.jsonl");
        // The holder: a live process that isn't this one.
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let pid = u64::from(child.id());
        let since = gp_mcp::asks::now_ms();
        fs::write(
            &steps,
            format!(
                "{}\n{}\n",
                json!({"at": "2026-11-29T14:02:11Z", "run": pid, "step": "kit", "secs": 1.0, "ok": true}),
                json!({"at": "2026-11-29T14:03:00Z", "run": pid, "beat": true}),
            ),
        )
        .unwrap();
        let h = json!({"pid": pid, "ppid": 1, "since_ms": since, "what": "model gate dry run",
                       "command": "gp model gate rooftop --patch p.patch --dry-run",
                       "steps": steps.display().to_string(), "dry_run": true});
        let names = |line: &str| {
            for part in [
                format!("pid {pid}, gp model gate rooftop --patch p.patch --dry-run"),
                format!("holding since {}", utc_of_ms(since)),
                "its last step kit at 2026-11-29T14:02:11Z".to_owned(),
            ] {
                assert!(line.contains(&part), "{line} lacks {part}");
            }
        };
        // The line its own watch gives the lock up with names it.
        let gives_up = give_up_line(
            "model gate dry run",
            "gate.lock",
            "it logged no step for 15 min",
            &h,
        );
        assert!(
            gives_up.starts_with(&format!(
                "model gate dry run {pid} gives up gate.lock: it logged no step for 15 min ("
            )),
            "{gives_up}"
        );
        names(&gives_up);

        fs::write(holder_file(home, Lane::Model), h.to_string()).unwrap();
        // It holds the lock (here an open of it in this process).
        let held = open_lock(home, Lane::Model).unwrap();
        held.lock().unwrap();
        let ended = Mutex::new(Vec::new());
        let end = |p: u64| {
            ended.lock().unwrap().push(p);
            held.unlock().is_ok()
        };
        let idle = Duration::from_secs(60);
        let quiet = modified_ms(&steps).unwrap();
        // Past its idle limit but not past its own watch's end: left alone.
        let soon = quiet + (idle + GRACE).as_millis() as u64;
        assert_eq!(clear_stuck(home, Lane::Model, soon, idle, &end), None);
        assert!(ended.lock().unwrap().is_empty());
        assert!(open_lock(home, Lane::Model).unwrap().try_lock().is_err());
        // Past it: ended, named, and the next gate takes the lock.
        let later = soon + PAST_ITS_WATCH.as_millis() as u64 + 1000;
        let line = clear_stuck(home, Lane::Model, later, idle, &end).unwrap();
        assert_eq!(*ended.lock().unwrap(), [pid]);
        assert!(line.contains("ended the holder of gate.lock"), "{line}");
        names(&line);
        assert!(!holder_file(home, Lane::Model).exists());
        assert!(
            fs::read_to_string(&steps)
                .unwrap()
                .contains("ended the holder")
        );
        assert!(open_lock(home, Lane::Model).unwrap().try_lock().is_ok());

        // A holder whose process is gone is cleared, and named.
        child.kill().unwrap();
        child.wait().unwrap();
        fs::write(holder_file(home, Lane::Model), h.to_string()).unwrap();
        let line = clear_stuck(home, Lane::Model, since, idle, &|_| {
            panic!("a gone process is not ended")
        })
        .unwrap();
        assert!(line.contains("whose process is gone"), "{line}");
        names(&line);
        assert!(!holder_file(home, Lane::Model).exists());
        // With no holder file there is nothing to clear.
        assert_eq!(clear_stuck(home, Lane::Model, later, idle, &end), None);
    }
}
