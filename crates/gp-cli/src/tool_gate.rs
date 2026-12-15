//! `gp tool gate`: a patch to the tool repo (`gameprinter`), held to the
//! tool's own checks. A worktree in the gate's home is put at the branch
//! tip, the patch is applied, held to the name check
//! (scripts/check/no-game-names.sh) and built, and `just check` and the
//! tests run at once. `just check` is the game check: Moss Hop, built from its source
//! with no ROM, held to its baselines, in the interpreter, in the page's
//! players and in web parity, all through the patched gp. The gate reads no
//! ROM and no games checkout. What passes lands on the branch and is
//! published at $GP_HOME/bin/gp. Keeps the shape of `gate.rs` and shares its
//! apply, hook, tree and landing code.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;
use crate::gate::{self, Failed, Patch, git};
use crate::publish;

/// The profile the gate builds and publishes (and the train's compile
/// pass checks in).
pub(crate) const PROFILE: &str = "fastdev";
const TIP_TRIES: usize = 5;

#[derive(Args)]
pub struct ToolGateArgs {
    /// The patch: `git diff` output, or a one-commit `git format-patch`
    /// mail, which keeps its own message and author.
    #[arg(long)]
    pub patch: PathBuf,
    /// The commit message, for a patch that isn't a format-patch mail.
    #[arg(long, short)]
    pub message: Option<String>,
    /// The branch to land on (default: the one checked out here).
    #[arg(long)]
    pub onto: Option<String>,
    /// The gate's home (default: $GP_GATE_HOME, else ~/.gameprinter/gate).
    /// Its worktree and target folders are kept there.
    #[arg(long)]
    pub home: Option<PathBuf>,
    /// Say PASS or FAIL and land nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// A test the patch takes out of the checks on purpose: the name of a
    /// test it removes or marks ignored, or the file it leaves with fewer
    /// assertions (repeatable). A patch that does any of these without
    /// naming it fails, as a model gate patch that removes a clip it
    /// doesn't name does; one that names it is never landed on the gate's
    /// own answer, its card waits for the person.
    #[arg(long = "removes-test", value_name = "NAME")]
    pub removes_test: Vec<String>,
    /// The batch of rows the patch is of (repeatable; gp loop train passes
    /// its stack's): the gate refuses to run, dry or not, while a worker on
    /// a row of the batch is live, since a batch is checked once, when it
    /// is built (crate::loop_batch). A worker's own row's batch counts
    /// without it.
    #[arg(long = "batch", value_name = "NAME")]
    pub batch: Vec<String>,
}

/// Why the gate doesn't run for `batches` (with the batch of step
/// `step`'s row, the caller's own): a worker of one is live in `home`.
fn batch_refusal(home: &Path, batches: &[String], step: Option<&str>) -> Option<String> {
    let mut batches = batches.to_vec();
    if let Some(b) = step.and_then(|s| crate::loop_batch::of_step(home, s))
        && !batches.contains(&b)
    {
        batches.push(b);
    }
    let at = crate::loop_batch::at_work(home, &batches, step);
    (!at.is_empty()).then(|| {
        format!(
            "{}. A batch's rows are checked once, together, by gp loop train when none of its workers is live: a worker of the batch gates nothing and hands its patch in (gp loop hand-in)",
            crate::loop_batch::words(&at)
        )
    })
}

struct Cx {
    repo: PathBuf,
    onto: String,
    /// The gate's worktree of the tool, under the gate's home.
    tree: PathBuf,
    /// One target folder for every try, `<home>/tool/target`.
    target: PathBuf,
    /// The person's $GP_HOME: where builds are published.
    home: PathBuf,
    steps: Steps,
    /// The programs `just check` runs that must be on PATH ([`TOOLS`]).
    tools: &'static [&'static str],
    /// How many test binaries the tests lane runs at once; `None` leaves it
    /// to the lane's runner ($GP_TEST_JOBS, else the cores less a quarter).
    test_jobs: Option<usize>,
    /// The jobs the gate's compiles share under the build lock; `None`
    /// counts them from free memory, as the locked cargo does ([`jobs_for`]).
    build_jobs: Option<usize>,
}

/// What `just check` needs on PATH, looked for before anything is built so
/// a missing one fails the gate in a second, not at minute ten: just, the
/// node tools of the page checks and the editor, python3, git, and cc65's
/// ca65 and ld65 for Moss Hop. sccache is optional (scripts/cargo/locked.py
/// runs without it), so it isn't here.
const TOOLS: &[&str] = &[
    "just", "node", "npm", "npx", "python3", "git", "ca65", "ld65",
];

/// A line on stderr, never a panic: a dry run whose caller ended has a
/// closed stderr, where `eprintln!` panics (a lane that panicked there
/// left the gate holding tool.lock with no step logged, 2026-11-22).
fn progress(s: impl AsRef<str>) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "tool gate: {}", s.as_ref());
}

/// How long each of the gate's steps took: a `step NAME: S s` line on
/// stderr and a JSON line in `<gate home>/tool/steps.jsonl`, with the
/// patch's hash as the run and the seconds since the gate started.
struct Steps {
    file: PathBuf,
    run: String,
    t0: std::time::Instant,
}

impl Steps {
    fn new(file: PathBuf, run: &str) -> Self {
        Steps {
            file,
            run: run.to_owned(),
            t0: std::time::Instant::now(),
        }
    }

    /// Runs `f` as the step `step`; `ok` says whether what it gave is a pass.
    fn time<T>(&self, step: &str, f: impl FnOnce() -> T, ok: impl Fn(&T) -> bool) -> T {
        let t = std::time::Instant::now();
        let v = f();
        self.record(step, t.elapsed().as_secs_f64(), ok(&v));
        v
    }

    fn record(&self, step: &str, secs: f64, ok: bool) {
        progress(format!(
            "step {step}: {secs:.1} s{}",
            if ok { "" } else { " (failed)" }
        ));
        self.write(json!({
            "at": crate::open::now_rfc3339(),
            "run": self.run,
            "step": step,
            "secs": (secs * 10.0).round() / 10.0,
            "ok": ok,
            "since_start": (self.t0.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        }));
    }

    /// A line about the run that isn't a timing, such as the files a check
    /// changed.
    fn note(&self, what: &str) {
        progress(format!("step note: {what}"));
        self.write(json!({"at": crate::open::now_rfc3339(), "run": self.run, "note": what}));
    }

    fn write(&self, line: Value) {
        use std::io::Write as _;
        if let Some(d) = self.file.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
        {
            // One write, so lines from lanes and test runs at once don't mix.
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }

    /// The `check-step: NAME S s` lines `just check` printed
    /// (scripts/check/step.sh), each recorded as the step `check/NAME`.
    fn check_lines(&self, out: &str) {
        for (name, secs, ok) in check_steps(out) {
            self.record(&format!("check/{name}"), secs, ok);
        }
    }
}

/// `(name, seconds, passed)` of each `check-step: NAME S s` line in `out`;
/// a failed step's line ends in `(failed)`.
fn check_steps(out: &str) -> Vec<(String, f64, bool)> {
    out.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("check-step: ")?;
            let mut w = rest.split_whitespace();
            let name = w.next()?.to_owned();
            let secs = w.next()?.parse().ok()?;
            (w.next()? == "s").then_some(())?;
            Some((name, secs, w.next() != Some("(failed)")))
        })
        .collect()
}

/// `cargo`, through the machine's build lock when it's installed.
fn cargo(c: &Cx) -> Command {
    let mut cmd = Command::new(cargo_program(c));
    cargo_env(c, &mut cmd);
    cmd
}

/// The cargo the gate runs: $GP_CARGO, else the machine's build lock when
/// it's installed, else `cargo`.
fn cargo_program(c: &Cx) -> PathBuf {
    let locked = c.home.join("bin/locked/cargo");
    match std::env::var_os("GP_CARGO") {
        Some(p) => PathBuf::from(p),
        None if locked.is_file() => locked,
        None => PathBuf::from("cargo"),
    }
}

/// What a command that runs the gate's cargo is given: [`gate_env`], and
/// sccache when this machine has it.
fn cargo_env(c: &Cx, cmd: &mut Command) {
    gate_env(cmd);
    // The gate's two targets (the build's and the tests') and every tree
    // share compiled crates through sccache when this machine has it, so a
    // gate builds only what the patch changed.
    if std::env::var_os("RUSTC_WRAPPER").is_none() && which("sccache") {
        cmd.env("RUSTC_WRAPPER", "sccache");
        if std::env::var_os("SCCACHE_DIR").is_none() {
            cmd.env("SCCACHE_DIR", c.home.join("work/sccache"));
        }
    }
}

/// Whether `name` is a program on PATH.
fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// The gate's own build settings for a child that builds: the profile's
/// `incremental = true` (Cargo.toml, fastdev) stands, so a caller's
/// CARGO_INCREMENTAL=0, or a CARGO_PROFILE_FASTDEV_INCREMENTAL, doesn't
/// reach it and make every build in the kept target a whole one.
/// GP_GATE_NO_INCREMENTAL=1 keeps the caller's (after an incremental-cache
/// failure, say).
///
/// A loop worker's gate runs with the worker's GP_STEP and GP_WORKER set;
/// the tests' own servers would cite that step and be refused, so they
/// never reach a child.
fn gate_env(cmd: &mut Command) -> &mut Command {
    cmd.env_remove("GP_STEP").env_remove("GP_WORKER");
    if std::env::var_os("GP_GATE_NO_INCREMENTAL").is_some_and(|v| v == "1") {
        return cmd;
    }
    cmd.env_remove("CARGO_INCREMENTAL")
        .env_remove("CARGO_PROFILE_FASTDEV_INCREMENTAL")
}

/// `Err` carrying the command's last lines.
fn run_step(cmd: &mut Command, what: &str) -> std::result::Result<(), String> {
    run_out(cmd, what).map(|_| ())
}

/// The command's output, stdout then stderr, or `Err` with its last lines.
fn run_out(cmd: &mut Command, what: &str) -> std::result::Result<String, String> {
    let o = cmd.output().map_err(|e| format!("running {what}: {e}"))?;
    let all = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    if o.status.success() {
        return Ok(all);
    }
    Err(tail_text(what, &all))
}

/// What a failed command says: its last 25 lines, after the tests cargo
/// says failed.
fn tail_text(what: &str, all: &str) -> String {
    let tail: Vec<&str> = all
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(25)
        .collect();
    let names = failed_tests(all);
    let named = if names.is_empty() {
        String::new()
    } else {
        format!(" ({})", names.join(", "))
    };
    format!(
        "{what} failed{named}:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    )
}

/// The start of the line a failed lane's command ends its words with:
/// the two files its whole output is kept in.
pub(crate) const KEPT_IN: &str = "its whole output is kept in ";

/// The tests cargo's output says failed, by their paths, each once, so a
/// FAIL line names them: `test PATH ... FAILED`, and `PATH --- FAILED`,
/// which is how a quiet run (`cargo test -q`, the gate's own) words it.
/// Reading only the first, the gate's FAIL for a failing test named none
/// (GitHub issue 93).
pub(crate) fn failed_tests(out: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for l in out.lines() {
        let name = l
            .strip_prefix("test ")
            .and_then(|r| r.strip_suffix(" ... FAILED"))
            .or_else(|| l.strip_suffix(" --- FAILED"));
        if let Some(n) = name
            && !names.iter().any(|o| o == n)
        {
            names.push(n.to_owned());
        }
    }
    names
}

fn path_with_locked(c: &Cx) -> Result<std::ffi::OsString> {
    let locked = c.home.join("bin/locked");
    let path = std::env::var_os("PATH").unwrap_or_default();
    Ok(if locked.is_dir() {
        std::env::join_paths(std::iter::once(locked).chain(std::env::split_paths(&path)))?
    } else {
        path
    })
}

/// The tools of [`Cx::tools`] missing from the PATH the checks run with.
fn missing_tools(c: &Cx) -> Vec<&'static str> {
    let path = path_with_locked(c).unwrap_or_default();
    c.tools
        .iter()
        .copied()
        .filter(|t| {
            !std::env::split_paths(&path).any(|d| {
                gp_mcp::proc::is_executable(&d.join(t))
                    || (cfg!(windows) && d.join(format!("{t}.exe")).is_file())
            })
        })
        .collect()
}

/// The name check (scripts/check/no-game-names.sh) in the tree: the gate's
/// first step once the patch is applied, since it takes under a second and
/// needs no build, so a comment that names a ported game or cites a row
/// with its game fails before anything is built. `just check` runs it too.
/// A tree without the script (an older tip) skips it.
fn names(c: &Cx) -> std::result::Result<(), String> {
    let script = "scripts/check/no-game-names.sh";
    if !c.tree.join(script).is_file() {
        return Ok(());
    }
    let mut cmd = Command::new("bash");
    cmd.arg(script)
        .current_dir(&c.tree)
        .env("PATH", path_with_locked(c).map_err(|e| e.to_string())?);
    run_step(gate_env(&mut cmd), script)
}

/// `cargo fmt --all --check` in the tree: the first line of `just check`,
/// run before the build too, since it takes a second and needs no build.
/// `just check` still runs it, so this only refuses earlier.
fn fmt(c: &Cx) -> std::result::Result<(), String> {
    let what = "cargo fmt --all --check";
    let o = cargo(c)
        .args(["fmt", "--all", "--check"])
        .current_dir(&c.tree)
        .output()
        .map_err(|e| format!("running {what}: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let all = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    Err(fmt_why(&c.tree, &all, &tail_text(what, &all)))
}

/// A fmt failure whose first line names the files rustfmt would change
/// (the `Diff in FILE at line N:` lines of its whole output `all`, as paths
/// in the tree), then its last lines `tail`, so one dry run says all a
/// worker must format.
fn fmt_why(tree: &Path, all: &str, tail: &str) -> String {
    let files = fmt_files(tree, all);
    if files.is_empty() {
        return tail.to_owned();
    }
    format!(
        "cargo fmt would change {}: run cargo fmt --all in your worktree and make the patch again\n{tail}",
        files.join(", ")
    )
}

/// The files rustfmt would change, from the `Diff in FILE at line N:` lines
/// of its whole output `all`, as paths in the tree where they are in it.
fn fmt_files(tree: &Path, all: &str) -> Vec<String> {
    let real = fs::canonicalize(tree).unwrap_or_else(|_| tree.to_owned());
    let mut files: Vec<String> = Vec::new();
    for l in all.lines() {
        let Some(rest) = l.trim().strip_prefix("Diff in ") else {
            continue;
        };
        // `Diff in FILE at line N:`, or the older `Diff in FILE:N:`.
        let f = match rest.find(" at line ") {
            Some(i) => &rest[..i],
            None => rest
                .trim_end_matches(':')
                .trim_end_matches(char::is_numeric),
        };
        let p = Path::new(f.trim_end_matches(':'));
        let shown = match p.strip_prefix(tree).or_else(|_| p.strip_prefix(&real)) {
            Ok(rel) => rel.display().to_string(),
            Err(_) => p.display().to_string(),
        };
        if !files.contains(&shown) {
            files.push(shown);
        }
    }
    files
}

/// Where the gate keeps the trees a dry run passed: `<gate home>/tool/passed`,
/// one file per tree, named by its git tree hash.
fn passed_dir(c: &Cx) -> PathBuf {
    c.target.with_file_name("passed")
}

/// How long a dry run's pass stands for the same tree: past it the gate
/// checks again (a new toolchain or node on the machine, say).
const PASS_KEEPS: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// The dry run that passed `tree` within [`PASS_KEEPS`], as its record.
fn passed_before(c: &Cx, tree: &str) -> Option<Value> {
    let f = passed_dir(c).join(tree);
    let age = fs::metadata(&f).ok()?.modified().ok()?.elapsed().ok()?;
    if age > PASS_KEEPS {
        return None;
    }
    serde_json::from_str(&fs::read_to_string(&f).ok()?).ok()
}

/// A hash's first 12 digits, as the gate's lines show it.
fn short(hash: &str) -> &str {
    &hash[..hash.len().min(12)]
}

/// Keeps a dry run's pass of `tree`, so the gate after the person's yes
/// lands the same tree without checking it again.
fn keep_pass(c: &Cx, tree: &str, tip: &str, commit: &str) {
    let d = passed_dir(c);
    if fs::create_dir_all(&d).is_err() {
        return;
    }
    let rec = json!({
        "at": crate::open::now_rfc3339(),
        "patch": c.steps.run,
        "tip": tip,
        "commit": commit,
    });
    let tmp = d.join(format!("{tree}.{}.new", std::process::id()));
    if fs::write(&tmp, rec.to_string()).is_ok() {
        let _ = fs::rename(&tmp, d.join(tree));
    }
}

/// Builds gp in the gate's tree, in the gate's profile: all a landing of
/// a tree a dry run passed builds ([`compiles`] is the build of a tree
/// that is checked).
fn build(c: &Cx) -> std::result::Result<(), String> {
    progress("building gp");
    run_step(
        cargo(c)
            .arg("build")
            .args(BUILD)
            .current_dir(&c.tree)
            .env("CARGO_TARGET_DIR", &c.target),
        "cargo build",
    )
}

fn built_gp(c: &Cx) -> PathBuf {
    c.target.join(PROFILE).join("gp")
}

/// What scripts/cargo/locked.py sets for a cargo it starts under the
/// machine's build lock: a cargo that sees it takes no lock of its own.
const LOCK_HELD: &str = "GP_CARGO_LOCK_HELD";

/// The fewest jobs free memory must allow (at locked.py's 3 GB a job, 27
/// GB) for the gate's compiles to run at once. The largest compiler of
/// each, from the lock's own log of the tool gate's builds of 2026-12-01
/// to 2026-12-03: 8.4 GB in the test build, which runs two such at once
/// (gp and gp's unit tests), and 4.4 GB in clippy, which runs two as well
/// (gp checked as the binary and as its tests): 25.6 GB.
const AT_ONCE_JOBS: usize = 9;

/// The machine's build lock (`$GP_HOME/work/build.lock`, a lock the kernel
/// drops when its holder ends), held by this gate for its compiles, with
/// the jobs free memory allowed when it was taken.
struct BuildLock {
    _file: fs::File,
    jobs: usize,
    free_gb: f64,
    waited: f64,
}

/// Memory a build can take without the machine swapping, in GB, as
/// locked.py counts it: Linux's MemAvailable, else the free, inactive,
/// speculative and purgeable pages `vm_stat` prints.
fn free_gb() -> f64 {
    if let Ok(text) = fs::read_to_string("/proc/meminfo")
        && let Some(gb) = meminfo_gb(&text)
    {
        return gb;
    }
    Command::new("vm_stat")
        .output()
        .map(|o| vm_stat_gb(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(0.0)
}

fn meminfo_gb(text: &str) -> Option<f64> {
    let kb: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(kb / (1u64 << 20) as f64)
}

fn vm_stat_gb(out: &str) -> f64 {
    let mut page = 16384.0;
    let mut pages = 0.0;
    for line in out.lines() {
        if let Some((_, rest)) = line.split_once("page size of")
            && let Some(n) = rest.split_whitespace().next().and_then(|n| n.parse().ok())
        {
            page = n;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if [
            "Pages free",
            "Pages inactive",
            "Pages speculative",
            "Pages purgeable",
        ]
        .contains(&name.trim())
        {
            pages += value
                .trim()
                .trim_end_matches('.')
                .parse::<f64>()
                .unwrap_or(0.0);
        }
    }
    pages * page / (1u64 << 30) as f64
}

/// The jobs a build under the lock gets, locked.py's rule: one for each
/// `per_job` GB of free memory ($GP_BUILD_GB_PER_JOB, 3 by default), at
/// least one, and never more than `asked` ($CARGO_BUILD_JOBS) or, with
/// none asked, the machine's cores.
fn jobs_for(gb: f64, per_job: Option<&str>, asked: Option<&str>, cores: usize) -> usize {
    let per = per_job
        .and_then(|p| p.trim().parse::<f64>().ok())
        .filter(|p| *p > 0.0)
        .unwrap_or(3.0);
    let cap = ((gb / per) as usize).max(1);
    let upper = asked
        .and_then(|a| a.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(cores.max(1));
    cap.min(upper)
}

/// The jobs of the two compiles that run at once, clippy's and the test
/// build's (the build of gp after it finds its work done), out of the
/// `jobs` the lock allows: a third and the rest, since the test build
/// compiles gp twice with machine code and clippy only checks it. They
/// add up to `jobs`, so the two together take no more than one build
/// under the lock would. `None` under [`AT_ONCE_JOBS`]: the compiles then
/// run one after another, each with them all.
fn shares(jobs: usize) -> Option<(usize, usize)> {
    (jobs >= AT_ONCE_JOBS).then(|| (jobs / 3, jobs - jobs / 3))
}

/// Takes the machine's build lock for the gate's compiles, waiting for
/// the build that holds it as a locked cargo would. `None` when the gate's
/// cargo isn't the locked one (none installed, or $GP_CARGO names
/// another): this machine then has no such lock.
fn take_build_lock(c: &Cx) -> std::result::Result<Option<BuildLock>, String> {
    if cargo_program(c) != c.home.join("bin/locked/cargo") {
        return Ok(None);
    }
    let work = c.home.join("work");
    let path = work.join("build.lock");
    let who = work.join("build.lock.who");
    let open = || {
        fs::create_dir_all(&work)?;
        fs::OpenOptions::new().create(true).append(true).open(&path)
    };
    let file = open().map_err(|e| format!("{}: {e}", path.display()))?;
    let t = std::time::Instant::now();
    // A thread waits in the kernel's queue with the other builds: asking
    // again and again would never find the lock free while one of them
    // waits. A gate told to stop leaves the thread to end with it.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = file.lock();
        let _ = tx.send(r.map(|()| file));
    });
    let mut said = false;
    let file = loop {
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(Ok(f)) => break f,
            Ok(Err(e)) => return Err(format!("locking {}: {e}", path.display())),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format!("locking {}: the wait ended", path.display()));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if crate::gate_hold::stopping() {
            return Err(format!(
                "waiting for the build lock stopped: {}",
                crate::gate_hold::why()
            ));
        }
        if !said && t.elapsed() >= std::time::Duration::from_secs(1) {
            said = true;
            progress(format!(
                "waiting for the machine's build lock: {}",
                fs::read_to_string(&who)
                    .map(|w| w.trim().to_owned())
                    .unwrap_or_else(|_| "another build".into())
            ));
        }
    };
    let _ = fs::write(
        &who,
        format!(
            "pid {} in {}: gp tool gate (cargo build, clippy and the test build)\n",
            std::process::id(),
            c.tree.display()
        ),
    );
    let free_gb = free_gb();
    Ok(Some(BuildLock {
        _file: file,
        jobs: c.build_jobs.unwrap_or_else(|| {
            jobs_for(
                free_gb,
                std::env::var("GP_BUILD_GB_PER_JOB").ok().as_deref(),
                std::env::var("CARGO_BUILD_JOBS").ok().as_deref(),
                std::thread::available_parallelism().map_or(2, std::num::NonZero::get),
            )
        }),
        free_gb,
        waited: t.elapsed().as_secs_f64(),
    }))
}

/// One of the gate's compiles: cargo's command `sub` with `rest`, in the
/// tree, into `target`. Under the gate's hold of the build lock it gets
/// its jobs and its target folder as flags, where locked.py puts them
/// (sccache hashes every CARGO_ variable rustc sees), and [`LOCK_HELD`],
/// so the locked cargo starts it at once.
fn compile_cmd(c: &Cx, jobs: Option<usize>, sub: &str, target: &Path, rest: &[&str]) -> Command {
    let mut cmd = cargo(c);
    cmd.arg(sub).current_dir(&c.tree);
    match jobs {
        Some(n) => {
            cmd.arg("--target-dir")
                .arg(target)
                .args(["--jobs", &n.to_string()])
                .env(LOCK_HELD, "1")
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("CARGO_BUILD_JOBS");
        }
        None => {
            cmd.env("CARGO_TARGET_DIR", target);
        }
    }
    cmd.args(rest);
    cmd
}

/// What `just check`'s clippy step runs after `cargo clippy`
/// (the justfile, `_check-rust`).
const CLIPPY: [&str; 8] = [
    "-q",
    "--workspace",
    "--all-targets",
    "--profile",
    PROFILE,
    "--",
    "-D",
    "warnings",
];

/// Runs one compile as the step `step`, its output kept as a lane's is,
/// and adds its line to the build lock's log when the gate holds the lock
/// (locked.py writes one for each build it locks, and this one it doesn't).
fn compile(
    c: &Cx,
    lock: Option<&BuildLock>,
    step: &str,
    what: &str,
    cmd: &mut Command,
    stop: &AtomicBool,
) -> std::result::Result<(), String> {
    let t = std::time::Instant::now();
    let r = run_killable(cmd, what, stop, &lane_log(c, step)).map(|_| ());
    let secs = t.elapsed().as_secs_f64();
    c.steps.record(step, secs, r.is_ok());
    if let Some(l) = lock {
        use std::io::Write as _;
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let line = json!({
            "at": crate::open::now_rfc3339(),
            "cwd": c.tree,
            "command": args.join(" ").chars().take(300).collect::<String>(),
            "waited_s": 0.0,
            "secs": (secs * 10.0).round() / 10.0,
            "jobs": args
                .iter()
                .position(|a| a == "--jobs")
                .and_then(|i| args.get(i + 1))
                .and_then(|n| n.parse::<usize>().ok()),
            "free_gb": (l.free_gb * 10.0).round() / 10.0,
            "exit": i32::from(r.is_err()),
            "by": "gp tool gate, its compiles under one hold of the lock",
        });
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(c.home.join("work/build-log.jsonl"))
        {
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }
    r
}

/// The gate's three compiles before its lanes: the tests built
/// (`cargo test --workspace --no-run`), then gp built for publishing
/// (`cargo build -p gp-cli`, [`build`]'s command) in the same target
/// folder, and beside the two clippy in a folder of its own
/// ([`clippy_target`]). Each is the command a lane runs again after it, the
/// test runner's own build and `just check`'s build and clippy, which then
/// find their work done: nothing is checked here that a lane doesn't
/// check, and a compile that fails here fails the gate with the phase its
/// lane would have given (build, `just check` for clippy, tests).
///
/// The tests' build compiles gp itself, for the tests that run it, and
/// gp's unit tests, two compilers side by side. The build of gp after it,
/// in the same folder, is that same gp and compiles nothing (0.1 to 0.2
/// s, measured). Until 2026-12-03 the build had a folder of its own beside
/// the tests' and compiled gp a second time, 56 s beside the tests' 60 s,
/// with clippy 22 s after it: 78 s where this order took 51 s on the same
/// change (GitHub issue 117; docs/gate.md, "The compiles"). A patch whose
/// gp doesn't compile fails the tests' build first; the build of gp is
/// then run to say which it is, so the phase is still build when gp
/// itself is broken and tests when only a test is.
///
/// The locked cargo (scripts/cargo/locked.py) lets one build compile on
/// the machine at a time, so as lanes these three ran one after another
/// whatever the lanes did, 106 s at the median of 13 landings on
/// 2026-12-03, and cargo's question of what the tests would run waited
/// for clippy. The gate takes that lock once for the three and gives them
/// the jobs one build would get ([`shares`]); with less free memory than
/// [`AT_ONCE_JOBS`] asks they run in turn under the same hold.
fn compiles(c: &Cx) -> std::result::Result<(), Failed> {
    let failed = |why, phase| Failed { why, phase };
    let no_roms = no_roms_dir(c).map_err(|why| failed(why, "tests"))?;
    let lock = match take_build_lock(c) {
        Ok(l) => l,
        Err(why) => {
            c.steps.record("build lock", 0.0, false);
            return Err(failed(why, "build"));
        }
    };
    let lock = lock.as_ref();
    if let Some(l) = lock {
        c.steps.record("build lock", l.waited, true);
    }
    let at_once = lock.is_none_or(|l| shares(l.jobs).is_some());
    let (clippy_jobs, test_jobs) = match lock {
        None => (None, None),
        Some(l) => match shares(l.jobs) {
            Some((b, t)) => (Some(b.max(1)), Some(t.max(1))),
            None => (Some(l.jobs), Some(l.jobs)),
        },
    };
    progress(match (lock, at_once) {
        (None, _) => "building the tests and then gp, and clippy beside them".to_owned(),
        (Some(l), true) => format!(
            "building the tests and then gp, and clippy beside them, under one hold of the build lock: {} and {} of {} jobs ({:.0} GB free)",
            test_jobs.unwrap_or(1),
            clippy_jobs.unwrap_or(1),
            l.jobs,
            l.free_gb
        ),
        (Some(l), false) => format!(
            "building the tests, gp and clippy one after another: {:.0} GB free allow {} jobs, and at once they take {AT_ONCE_JOBS}",
            l.free_gb, l.jobs
        ),
    });
    let build_step = |stop: &AtomicBool| {
        compile(
            c,
            lock,
            "build",
            "cargo build",
            &mut compile_cmd(c, test_jobs, "build", &c.target, &BUILD),
            stop,
        )
    };
    let clippy_step = |stop: &AtomicBool| {
        compile(
            c,
            lock,
            "clippy",
            "cargo clippy",
            &mut compile_cmd(c, clippy_jobs, "clippy", &clippy_target(c), &CLIPPY),
            stop,
        )
    };
    let tests_step = |stop: &AtomicBool| {
        let mut cmd = compile_cmd(c, test_jobs, "test", &c.target, &TEST_BUILD);
        tests_env(&mut cmd, &no_roms);
        compile(c, lock, "test build", "cargo test --no-run", &mut cmd, stop)
    };
    // The tests' build and then gp's, in the one folder. When the tests'
    // build fails, gp's says whether it is gp that doesn't build.
    let gp_broken = AtomicBool::new(false);
    let tests_then_gp = |stop: &AtomicBool| -> std::result::Result<(), String> {
        let tests = tests_step(stop);
        if tests.is_err() && stop.load(Ordering::SeqCst) {
            // Stopped for clippy's failure: there is nothing to find out.
            return tests;
        }
        let with_tests = tests.is_ok().then(|| gp_mark(c)).flatten();
        if let Err(why) = build_step(stop) {
            gp_broken.store(true, Ordering::SeqCst);
            return Err(why);
        }
        tests?;
        if with_tests.is_some_and(|m| gp_mark(c).is_some_and(|b| b != m)) {
            c.steps.note(GP_BUILT_TWICE);
            progress(GP_BUILT_TWICE);
        }
        Ok(())
    };
    if !at_once {
        let t = std::time::Instant::now();
        let stop = AtomicBool::new(false);
        let r = tests_then_gp(&stop)
            .map_err(|why| {
                let phase = if gp_broken.load(Ordering::SeqCst) {
                    "build"
                } else {
                    "tests"
                };
                failed(why, phase)
            })
            .and_then(|()| clippy_step(&stop).map_err(|why| failed(why, "just check")));
        c.steps
            .record("compile", t.elapsed().as_secs_f64(), r.is_ok());
        return r;
    }
    let lanes: Vec<(&'static str, &'static str, LaneFn<'_>)> = vec![
        (
            "test build",
            "tests",
            Box::new(|stop| tests_then_gp(stop).map(|()| Vec::new())),
        ),
        (
            "clippy",
            "just check",
            Box::new(|stop| clippy_step(stop).map(|()| Vec::new())),
        ),
    ];
    run_lanes(c, "compile", lanes).map(|_| ()).map_err(|f| {
        if f.phase == "tests" && gp_broken.load(Ordering::SeqCst) {
            failed(f.why, "build")
        } else {
            f
        }
    })
}

/// What the gate says when the gp the tests' build made and the gp
/// `cargo build -p gp-cli` made in the same folder are not the same file:
/// cargo compiled gp twice, as it does when the workspace's tests turn on
/// a feature of a shared dependency that gp alone does not.
const GP_BUILT_TWICE: &str = "the tests' build and the build of gp made two different gp: a dependency gets other features under cargo test --workspace than under cargo build -p gp-cli, so gp compiles twice a gate (cargo tree -e features -i CRATE says who asks for a feature); the gp that is published is cargo build -p gp-cli's";

/// A mark of the built gp's bytes, to tell whether a later cargo run in
/// the same folder put another gp there. `None` when there is no file.
fn gp_mark(c: &Cx) -> Option<String> {
    let mut h = blake3::Hasher::new();
    let mut f = fs::File::open(built_gp(c)).ok()?;
    std::io::copy(&mut f, &mut h).ok()?;
    Some(h.finalize().to_hex().to_string())
}

/// The gp to publish is `cargo build -p gp-cli`'s: `built` is its mark
/// from before the lanes ([`gp_mark`]). The tests lane's cargo works in
/// the same folder, and where its gp is another ([`GP_BUILT_TWICE`]) it
/// leaves its own there; gp is then built again, and the line says so.
/// `just check` runs a copy of the gp it finds after its own build of gp
/// (the justfile, GP_CHECK_BIN), which in that case can be either of the
/// two: both are the patched tree's code.
fn gp_as_built(c: &Cx, built: Option<&str>) -> std::result::Result<Option<String>, String> {
    if built.is_none() || gp_mark(c).as_deref() == built {
        return Ok(None);
    }
    c.steps.time("build again", || build(c), Result::is_ok)?;
    Ok(Some(
        "gp built again after the lanes: the tests' cargo had left its own gp in the build folder"
            .to_owned(),
    ))
}

/// The build's arguments after `cargo build`: gp, in the gate's profile.
const BUILD: [&str; 5] = ["-q", "--profile", PROFILE, "-p", "gp-cli"];

/// The test build's arguments after `cargo test`: what the tests' runner
/// builds first (scripts/check/test-binaries.py, `build`), less its JSON.
const TEST_BUILD: [&str; 5] = ["-q", "--workspace", "--profile", PROFILE, "--no-run"];

/// What the tests and their build see of ROMs and games: none of the
/// caller's. $GP_ROM_DIR is `no_roms` (an empty folder, [`no_roms_dir`])
/// and $GP_GAMES_DIR and $GP_SLOW_TESTS are unset.
fn tests_env(cmd: &mut Command, no_roms: &Path) {
    cmd.env_remove("GP_SLOW_TESTS")
        .env_remove("GP_GAMES_DIR")
        .env("GP_ROM_DIR", no_roms);
}

/// The page's two players built into the tree's target/play-web, where the
/// published gp (built from the tree) serves them from: `just check` builds
/// them into the gate's own target, which that gp never reads, so without
/// this the screen and the mechanic page can't start.
fn players(c: &Cx, lines: &mut Vec<String>) -> Result<()> {
    let script = c.tree.join("scripts/web/build-play.sh");
    if !script.is_file() {
        return Ok(());
    }
    let out = c.tree.join("target/play-web");
    for arcade in [false, true] {
        let mut cmd = Command::new(&script);
        if arcade {
            cmd.arg("--arcade");
        }
        cmd.arg(&out)
            .current_dir(&c.tree)
            .env("CARGO_TARGET_DIR", &c.target);
        gate_env(&mut cmd);
        let o = cmd.output().context("running build-play.sh")?;
        if !o.status.success() {
            bail!(
                "the published gp's players didn't build (build-play.sh{}): {}",
                if arcade { " --arcade" } else { "" },
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
    }
    // Marked as built from the tree's sources, so they are published
    // beside the build with the page (publish::ensure_players).
    if let Some(source) = publish::players_source(&c.tree).map_err(|e| anyhow::anyhow!(e))? {
        publish::ensure_players(&c.tree, &source, |_| Ok(())).map_err(|e| anyhow::anyhow!(e))?;
    }
    lines.push(format!("the page's players built in {}", out.display()));
    Ok(())
}

/// Runs `cmd` in a process group of its own, its stdout and stderr in
/// `<log>.out` and `<log>.err` (files, not pipes: a grandchild that
/// outlives a stopped lane can't hold a pipe open), and stops the whole
/// group when `stop` is set. `Ok((stdout, stderr))` when it exits 0, else
/// `Err` with its last lines and, when it ran to a failing end, a last
/// line naming those two files ([`KEPT_IN`]).
fn run_killable(
    cmd: &mut Command,
    what: &str,
    stop: &AtomicBool,
    log: &Path,
) -> std::result::Result<(String, String), String> {
    if let Some(d) = log.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let (out, err) = (log.with_extension("out"), log.with_extension("err"));
    let file = |p: &Path| fs::File::create(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut child = gp_mcp::proc::own_group(cmd)
        .stdin(Stdio::null())
        .stdout(file(&out)?)
        .stderr(file(&err)?)
        .spawn()
        .map_err(|e| format!("running {what}: {e}"))?;
    let pid = child.id();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {}
            Err(e) => return Err(format!("waiting for {what}: {e}")),
        }
        if stop.load(Ordering::SeqCst) || crate::gate_hold::stopping() {
            kill_group(pid, &mut child);
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let read = |p: &Path| String::from_utf8_lossy(&fs::read(p).unwrap_or_default()).into_owned();
    let (stdout, stderr) = (read(&out), read(&err));
    match status {
        None if crate::gate_hold::stopping() => {
            Err(format!("{what} stopped: {}", crate::gate_hold::why()))
        }
        None => Err(format!("{what} stopped: another lane failed")),
        Some(st) if st.success() => Ok((stdout, stderr)),
        Some(_) => Err(format!(
            "{}\n{KEPT_IN}{} and {}",
            tail_text(what, &format!("{stdout}\n{stderr}")),
            out.display(),
            err.display()
        )),
    }
}

/// Stops a lane's process group: TERM, then KILL after 3 s. std has no
/// killpg and gp-cli no libc, so through kill(1).
fn kill_group(pid: u32, child: &mut std::process::Child) {
    if cfg!(not(unix)) {
        gp_mcp::proc::stop_group(pid, std::time::Duration::ZERO);
        let _ = child.wait();
        return;
    }
    let signal = |sig: &str| {
        let _ = Command::new("kill")
            .args([sig, "--", &format!("-{pid}")])
            .stderr(Stdio::null())
            .status();
    };
    signal("-TERM");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < end {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // What's left of the group, the leader too.
    signal("-KILL");
    let _ = child.wait();
}

/// A lane: its name, its phase in a FAIL line, and what it runs. It gives
/// the lines it adds to the gate's output, or its failure.
type LaneFn<'a> =
    Box<dyn FnOnce(&AtomicBool) -> std::result::Result<Vec<String>, String> + Send + 'a>;

/// Runs the lanes at once, each on a thread. The first to fail sets the
/// stop flag, which stops the others' processes, and its failure is the
/// gate's. Every lane must pass for `Ok`: the same conjunction as running
/// them one after another, so the order of failures changes only which
/// failure is named when two lanes would fail. `all` is the step the
/// whole of them is recorded as.
fn run_lanes(
    c: &Cx,
    all: &str,
    lanes: Vec<(&'static str, &'static str, LaneFn<'_>)>,
) -> std::result::Result<Vec<String>, Failed> {
    let stop = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::channel();
    let t0 = std::time::Instant::now();
    let n = lanes.len();
    let mut first: Option<Failed> = None;
    let mut lines = Vec::new();
    std::thread::scope(|s| {
        for (name, phase, f) in lanes {
            let (tx, stop) = (tx.clone(), &stop);
            s.spawn(move || {
                // A lane that panics fails as itself: its result still
                // comes, so the loop below never waits for it.
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(stop)))
                    .unwrap_or_else(|p| Err(format!("lane {name} panicked: {}", panic_text(&*p))));
                let _ = tx.send((name, phase, r));
            });
        }
        // Only the lanes hold a sender now: if one ends without sending,
        // recv ends instead of waiting for ever.
        drop(tx);
        for _ in 0..n {
            let Ok((name, phase, r)) = rx.recv() else {
                break;
            };
            c.steps.record(
                &format!("lane {name}"),
                t0.elapsed().as_secs_f64(),
                r.is_ok(),
            );
            match r {
                Ok(l) => lines.extend(l),
                Err(why) if first.is_none() => {
                    if n > 1 {
                        progress(format!("{name} failed: stopping the other lanes"));
                    }
                    stop.store(true, Ordering::SeqCst);
                    first = Some(Failed { why, phase });
                }
                Err(_) => {}
            }
        }
    });
    c.steps
        .record(all, t0.elapsed().as_secs_f64(), first.is_none());
    match first {
        Some(f) => Err(f),
        None => Ok(lines),
    }
}

/// What a panic said, from its payload.
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".into())
}

/// Where a lane's output is kept: `<steps folder>/logs/NAME`.
fn lane_log(c: &Cx, name: &str) -> PathBuf {
    c.steps
        .file
        .with_file_name("logs")
        .join(name.replace(['/', ' '], "_"))
}

/// What the gate says when this machine can't build a module from the
/// kit (`why`, crate::self_check::why_no_module_build): no check here
/// builds one, and gp self check skips its own, so a change that breaks
/// the kit's module build passes here unseen (0.1.3's build script
/// panicked on the kit's manifests, and no worker's shell ever ran that
/// step; docs/release.md). The release
/// job's `gp self check --as-installed --strict` builds one and fails
/// without it.
fn module_build_note(why: Option<String>) -> Option<String> {
    why.map(|why| {
        format!(
            "not checked here: a module built from the kit (gp self check skips it on this machine: {why}); the release job's gp self check --strict builds one"
        )
    })
}

/// The lane `just check`, from the tree, in the gate's profile, told
/// (GP_GATE_RUNS_TESTS=1) to leave its own test run to the tests lane.
/// GP_GATE_RUN names this gate's process: `just check` honours
/// GP_GATE_RUNS_TESTS only while that process lives, so the variable left
/// in someone's shell doesn't skip their tests.
fn check_lane(c: &Cx, stop: &AtomicBool) -> std::result::Result<Vec<String>, String> {
    let path = path_with_locked(c).map_err(|e| e.to_string())?;
    progress("just check");
    let since = std::time::SystemTime::now();
    let r = run_killable(
        gate_env(&mut Command::new("just"))
            .arg("check")
            .current_dir(&c.tree)
            .env("CARGO_TARGET_DIR", &c.target)
            .env("GP_CLIPPY_TARGET_DIR", clippy_target(c))
            .env("GP_PROFILE", PROFILE)
            .env("GP_GATE_RUNS_TESTS", "1")
            .env("GP_GATE_RUN", std::process::id().to_string())
            .env("PATH", &path),
        "just check",
        stop,
        &lane_log(c, "just-check"),
    );
    match &r {
        Ok((out, err)) => c.steps.check_lines(&format!("{out}\n{err}")),
        Err(why) => c.steps.check_lines(why),
    }
    note_changes(c, "just check", since);
    r.map(|_| Vec::new())
}

/// Clippy's own target folder, `<gate home>/tool/target-clippy`: two cargo
/// runs in one target folder wait for each other, and in its own clippy
/// runs beside the tests' build ([`compiles`]). `just check` is handed it
/// as $GP_CLIPPY_TARGET_DIR, which its clippy step builds in (the
/// justfile, `clippy_target`), so the lane finds the gate's clippy done.
///
/// The tests are built in the gate's one target folder with gp, where
/// they had a folder of their own (`tool/target-tests`) until 2026-12-03.
/// That folder was for a `--workspace` build that resolved some shared
/// dependencies with more features than `-p gp-cli` did (syn's
/// extra-traits, fold and visit, through the workspace's
/// dev-dependencies), so in one folder each rebuilt tetanes-core and
/// everything above it for the other. On 2026-12-03 the two resolve the
/// same: the gate's two folders held gp under one name, `gp-HASH` of
/// cargo's, and `cargo build -p gp-cli` after the tests' build in one
/// folder took 0.1 to 0.2 s, eight times of eight. Should they part
/// again the gate says so ([`GP_BUILT_TWICE`]) and still publishes
/// `cargo build -p gp-cli`'s gp ([`gp_as_built`]).
fn clippy_target(c: &Cx) -> PathBuf {
    c.target.with_file_name("target-clippy")
}

/// The folder the tests get as their $GP_ROM_DIR, `<gate home>/tool/no-roms`,
/// made empty if it isn't there; `Err` when something is in it. The tool's
/// tests run with no ROM and no games checkout (row tests-run-without-roms):
/// Moss Hop, built from source, is their game.
fn no_roms_dir(c: &Cx) -> std::result::Result<PathBuf, String> {
    let dir = c.target.with_file_name("no-roms");
    fs::create_dir_all(&dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
    let held: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    if !held.is_empty() {
        return Err(format!(
            "the tests' empty ROM folder {} holds {}: empty it, since the tool's tests run with no ROM",
            dir.display(),
            held.join(", ")
        ));
    }
    Ok(dir)
}

/// The tests lane's runner, scripts/check/test-binaries.py as this gp was
/// built with it: the gate runs its own copy, never the tree's, so a patch
/// can't change how the gate runs the tests.
const TEST_BINARIES: &str = include_str!("../../../scripts/check/test-binaries.py");

/// The test binaries that never run beside each other, one name a line,
/// read from the tree: it changes only what runs at once, never what runs.
const SERIAL_TESTS: &str = "scripts/check/serial-tests.txt";

/// The test binaries the gate runs as several processes at once, a line
/// each with the starts of the test names that get a process of their own,
/// read from the tree: like [`SERIAL_TESTS`] it changes only what runs at
/// once. The runner ([`TEST_BINARIES`], the gate's own copy) cuts the
/// parts from the binary's own list of its tests and fails unless they are
/// every test once and each part ran exactly the tests it was given.
const TEST_PARTS: &str = "scripts/check/test-parts.txt";

/// Where the tests lane keeps each test binary's output and the last run's
/// times: `<steps folder>/logs/test-binaries`.
fn test_logs(c: &Cx) -> PathBuf {
    lane_log(c, "test-binaries")
}

/// The tests lane's command: the runner ([`TEST_BINARIES`], written to
/// `script`) on the workspace, in the gate's profile and target folder,
/// where [`compiles`] built them, with the gate's cargo. No ROM and no
/// games checkout of the caller's reach the tests: $GP_ROM_DIR is `no_roms`
/// (an empty folder, [`no_roms_dir`]) and $GP_GAMES_DIR is unset.
fn tests_cmd(c: &Cx, no_roms: &Path, script: &Path) -> Command {
    let mut cmd = Command::new("python3");
    cargo_env(c, &mut cmd);
    cmd.args(["-I", "-B"])
        .arg(script)
        .arg("--logs")
        .arg(test_logs(c))
        .args(["--profile", PROFILE])
        .arg("--cargo")
        .arg(cargo_program(c));
    if let Some(n) = c.test_jobs {
        cmd.args(["--jobs", &n.to_string()]);
    }
    let serial = c.tree.join(SERIAL_TESTS);
    if serial.is_file() {
        cmd.arg("--serial").arg(serial);
    }
    let parts = c.tree.join(TEST_PARTS);
    if parts.is_file() {
        cmd.arg("--parts").arg(parts);
    }
    cmd.current_dir(&c.tree).env("CARGO_TARGET_DIR", &c.target);
    tests_env(&mut cmd, no_roms);
    cmd
}

/// The step a `check-step:` line of the tests' runner is recorded as: the
/// build as `test compile`, cargo's list of what it would run as `test
/// plan`, a test binary as its own `tests/NAME`.
fn test_step(name: &str) -> String {
    match name {
        "test-compile" => "test compile".to_owned(),
        "test-plan" => "test plan".to_owned(),
        n => n.to_owned(),
    }
}

/// The lane of the tests, on their own: the patch can't remove them by
/// changing the justfile. The workspace's tests in the gate's profile,
/// built once in the gate's target folder ([`compiles`]), then each test
/// binary run as a process of its own, several at once, and the doctests
/// beside them ([`TEST_BINARIES`]): the lane takes as long as its longest
/// binary, where `cargo test` took their sum (GitHub issue 117). Each
/// binary is a step `tests/NAME` and the build is `test compile`, read from
/// the runner's lines whether the lane passed, failed or was stopped. The
/// slow ones are off (GP_SLOW_TESTS unset), so a change lands in minutes.
/// The slow tests run before a push or a release, in `gp tool preflight`
/// (crate::tool_preflight, the owner's decision of 2026-12-01, GitHub
/// issue 85), and on GitHub after the push; this lane says how many it
/// leaves out.
fn tests_lane(c: &Cx, stop: &AtomicBool) -> std::result::Result<Vec<String>, String> {
    progress("cargo test");
    let since = std::time::SystemTime::now();
    let no_roms = no_roms_dir(c)?;
    // The slow tests (GP_SLOW_TESTS) are the preflight's and GitHub's:
    // the gate runs the rest, so a change lands in minutes.
    progress(left_out_line(slow_tests(&c.tree).len()));
    let log = lane_log(c, "tests");
    let script = log.with_file_name("test-binaries.py");
    if let Some(d) = script.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&script, TEST_BINARIES).map_err(|e| format!("{}: {e}", script.display()))?;
    let r = run_killable(
        &mut tests_cmd(c, &no_roms, &script),
        "cargo test",
        stop,
        &log,
    );
    // The runner's lines so far, also when the lane failed or was stopped.
    let said = fs::read(log.with_extension("out")).unwrap_or_default();
    for (name, secs, ok) in check_steps(&String::from_utf8_lossy(&said)) {
        c.steps.record(&test_step(&name), secs, ok);
    }
    note_changes(c, "the tests", since);
    r.map(|_| Vec::new())
}

/// Prints, as a `step note`, the files of the tree a step changed: what
/// `git diff` sees against the index, and the files under the parts cargo
/// watches (crates/, third_party/, .cargo/, Cargo.toml, Cargo.lock,
/// rust-toolchain.toml) written since `since`. A file a check writes there
/// makes cargo build gp again. Only a note: it refuses nothing.
fn note_changes(c: &Cx, step: &str, since: std::time::SystemTime) {
    let files = changed_since(&c.tree, since);
    if files.is_empty() {
        return;
    }
    let shown: Vec<&str> = files.iter().take(20).map(String::as_str).collect();
    c.steps.note(&format!(
        "files changed during {step} ({}): {}",
        files.len(),
        shown.join(", ")
    ));
}

fn changed_since(tree: &Path, since: std::time::SystemTime) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    if let Ok(d) = git(tree, &["diff", "--name-only"]) {
        out.extend(d.lines().map(|l| format!("{l} (differs from the index)")));
    }
    let newer = |p: &Path| {
        fs::symlink_metadata(p)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > since)
    };
    let mut dirs = Vec::new();
    for top in ["crates", "third_party", ".cargo"] {
        dirs.push(tree.join(top));
    }
    for f in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        if newer(&tree.join(f)) {
            out.insert(f.to_owned());
        }
    }
    while let Some(d) = dirs.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                let n = e.file_name();
                if n != "target" && n != "node_modules" && n != ".git" {
                    dirs.push(p);
                }
            } else if newer(&p)
                && let Ok(rel) = p.strip_prefix(tree)
            {
                out.insert(rel.to_string_lossy().into_owned());
            }
        }
    }
    out.into_iter().collect()
}

/// The tests lane's line for the `n` slow tests it leaves out: where they
/// do run, so nobody reads a gate's pass as theirs.
fn left_out_line(n: usize) -> String {
    format!(
        "cargo test: the {n} slow tests are left to gp tool preflight (before a push or a release) and to GitHub's check"
    )
}

/// The tests that start with the slow-test switch
/// (`if gp_arcade::skip_slow_test()`), by function name, from the tree's
/// crates: the names `just test` finds the same way.
fn slow_tests(tree: &Path) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut dirs = vec![tree.join("crates")];
    while let Some(d) = dirs.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs")
                && let Ok(text) = fs::read_to_string(&p)
            {
                names.extend(slow_in(&text));
            }
        }
    }
    names.into_iter().collect()
}

/// The functions in `text` that have a line starting with
/// `if ...skip_slow_test()`: each is the nearest `fn NAME(` above it.
fn slow_in(text: &str) -> Vec<String> {
    let mut f: Option<&str> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(i) = line.find("fn ") {
            let rest = &line[i + 3..];
            if let Some(j) = rest.find('(') {
                let n = &rest[..j];
                if !n.is_empty()
                    && n.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                {
                    f = Some(n);
                }
            }
        }
        let t = line.trim_start();
        if t.starts_with("if ")
            && t.contains("skip_slow_test()")
            && let Some(n) = f
        {
            out.push(n.to_owned());
        }
    }
    out
}

/// The tree's patch, or why it was refused: the commit a passing try made.
/// After the build, `just check` and the tests run at once as lanes
/// ([`run_lanes`]); the first failure stops the other.
/// One patch of a tool gate's batch: its own, or a waiting tool gate's it
/// took in (`gate_queue`, with the ticket's name).
struct Item {
    patch: Patch,
    message: String,
    shown: String,
    ticket: Option<String>,
    /// Where the patch came from (crate::gate_hold::landing_from), for the
    /// gate log's landed line.
    from: String,
    /// The tests it takes out on purpose (`--removes-test`).
    removes: Vec<String>,
}

/// Applies `item` on the tree and commits it: the patch's own checks
/// (it applies, changes something, not the hook) and the hook.
fn apply_one(
    c: &Cx,
    item: &Item,
    lines: &mut Vec<String>,
    merged_cli: &mut bool,
) -> Result<std::result::Result<(), Failed>> {
    let tree = &c.tree;
    let fail = |why: String, phase| Ok(Err(Failed { why, phase }));
    let merged = match c.steps.time(
        "apply",
        || gate::apply_how(tree, &item.patch.diff, true),
        Result::is_ok,
    ) {
        Ok(how) => how,
        Err(why) => return fail(why, "patch"),
    };
    if let Some(how) = &merged {
        *merged_cli |= how.contains("CLI.md written again");
        lines.push(how.clone());
    }
    let files = git(tree, &["diff", "--cached", "--name-only", "HEAD"])?;
    if files.is_empty() {
        return fail("the patch changes nothing".into(), "patch");
    }
    if let Some(f) = files
        .lines()
        .find(|f| f.starts_with(".githooks/") || f.starts_with("scripts/romguard/"))
    {
        return fail(
            format!("the patch changes {f}, the ROM-blocking hook, which only the person edits"),
            "patch",
        );
    }
    // What judges a tool change is guarded as the corpus is (issue 51): a
    // test the patch removes or ignores, or a file it leaves with fewer
    // assertions, is named or the gate fails.
    let diff = fs::read(&item.patch.diff)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let weak = crate::tool_guard::weakened(&diff);
    if let Some(why) = crate::tool_guard::unnamed(&weak, &item.removes) {
        return fail(why, "tests");
    }
    for w in &weak {
        lines.push(format!("named with --removes-test: the patch {}", w.says()));
    }
    if let Some(why) = crate::tool_guard::needs_person(&diff, &item.removes) {
        lines.push(format!(
            "its card waits for the person's yes, the gate does not answer it: {why}"
        ));
    }
    let gate_gp = std::env::current_exe()?;
    let hooked = c
        .steps
        .time("hook", || gate::hook(tree, &gate_gp), Result::is_ok);
    // A hook its watch stopped says nothing of the patch.
    if crate::gate_hold::stopping() {
        bail!("the gate stopped: {}", crate::gate_hold::why());
    }
    if let Err(why) = hooked {
        return fail(format!("the ROM-blocking hook refuses it: {why}"), "hook");
    }
    let committed = c.steps.time(
        "commit",
        || gate::commit(tree, &item.message, &item.patch, &gate_gp),
        Result::is_ok,
    );
    if crate::gate_hold::stopping() {
        bail!("the gate stopped: {}", crate::gate_hold::why());
    }
    if let Err(e) = committed {
        return fail(format!("{e:#}"), "commit");
    }
    Ok(Ok(()))
}

/// One try of a batch on `tip`: each patch is applied and committed in
/// turn, then the batch is built and checked once. In a batch of more than
/// one, a patch that doesn't apply (or the hook refuses) is left out into
/// `dropped` and the rest go on; alone, it fails the try.
///
/// A gate that lands checks a tree a dry run passed ([`passed_before`]) no
/// further: it builds it, for publishing, and lands it. The tree is the
/// tip with the patches applied, so the same patch on a tip that moved is
/// another tree, checked again. A dry run always checks, and keeps its pass
/// ([`keep_pass`]).
fn trial(
    c: &Cx,
    items: &[Item],
    tip: &str,
    dry_run: bool,
    lines: &mut Vec<String>,
    dropped: &mut Vec<(usize, Failed)>,
) -> Result<std::result::Result<Tried, Failed>> {
    macro_rules! refuse {
        ($why:expr, $phase:expr) => {
            return Ok(Err(Failed {
                why: $why,
                phase: $phase,
            }))
        };
    }
    let tree = &c.tree;
    let mut merged_cli = false;
    for (k, item) in items.iter().enumerate() {
        if let Err(f) = apply_one(c, item, lines, &mut merged_cli)? {
            if items.len() == 1 {
                return Ok(Err(f));
            }
            lines.push(format!(
                "{} is left out of the batch: {}",
                item.shown, f.why
            ));
            gate::clean(tree);
            dropped.push((k, f));
        }
    }
    if dropped.len() == items.len() {
        refuse!("no patch of the batch applies".into(), "patch");
    }
    if let Err(why) = c.steps.time("names", || names(c), Result::is_ok) {
        refuse!(why, "names");
    }
    let files = git(tree, &["diff", "--name-only", tip, "HEAD"])?;
    let applied = git(tree, &["rev-parse", "HEAD^{tree}"])?;
    let tried = |commit: String, words_only: bool| Tried {
        commit,
        words_only,
        tree: applied.clone(),
    };
    let gate_gp = std::env::current_exe()?;
    // Words alone (Markdown, the site's pages): the prose lint, then land.
    // Nothing is built, so nothing is tested twice and nothing is published.
    // So a docs-only dry run says nothing of main's code: to see whether
    // main passes, dry-run a patch that changes a source file.
    if docs_only(&files) {
        lines.push("words only: the prose lint, no build and no checks".into());
        let mut lint = Command::new("just");
        lint.current_dir(tree)
            .args(["--no-deps", "site-prose"])
            .env("PATH", path_with_locked(c)?);
        if let Err(why) = c.steps.time(
            "prose",
            || run_step(gate_env(&mut lint), "just site-prose"),
            Result::is_ok,
        ) {
            refuse!(why, "prose");
        }
        return Ok(Ok(tried(git(tree, &["rev-parse", "HEAD"])?, true)));
    }
    let before = if dry_run {
        None
    } else {
        passed_before(c, &applied)
    };
    if let Some(rec) = &before {
        let msg = format!(
            "a dry run passed this same tree ({}) at {} (patch {}, on {}): built for publishing, not checked again",
            short(&applied),
            rec["at"].as_str().unwrap_or("?"),
            rec["patch"].as_str().unwrap_or("?"),
            short(rec["tip"].as_str().unwrap_or("?")),
        );
        c.steps.note(&msg);
        lines.push(msg);
    } else if let Err(why) = c.steps.time("fmt", || fmt(c), Result::is_ok) {
        refuse!(why, "fmt");
    }
    // A tree a dry run passed is only built, for publishing. One that is
    // checked has all its compiling done here, at once ([`compiles`]).
    if before.is_some() {
        if let Err(why) = c.steps.time("build", || build(c), Result::is_ok) {
            refuse!(why, "build");
        }
    } else if let Err(f) = compiles(c) {
        return Ok(Err(f));
    }
    // A merge that took the tip's CLI.md: written again by the merged gp,
    // into the last commit.
    if merged_cli {
        match gate::regenerate(tree, &built_gp(c)) {
            Ok(true) => {
                let mut amend = Command::new("git");
                amend
                    .arg("-C")
                    .arg(tree)
                    .args(["commit", "-q", "--amend", "--no-edit"])
                    .env("GP", &gate_gp);
                if let Err(why) = run_step(&mut amend, "git commit --amend") {
                    refuse!(why, "commit");
                }
                lines.push("CLI.md written again by the merged gp".into());
            }
            Ok(false) => {}
            Err(e) => refuse!(format!("{e:#}"), "build"),
        }
    }
    if before.is_none() {
        let built = gp_mark(c);
        let lanes: Vec<(&'static str, &'static str, LaneFn<'_>)> = vec![
            ("check", "just check", Box::new(|stop| check_lane(c, stop))),
            ("tests", "tests", Box::new(|stop| tests_lane(c, stop))),
        ];
        match run_lanes(c, "lanes", lanes) {
            Ok(l) => lines.extend(l),
            Err(f) => return Ok(Err(f)),
        }
        // The tests lane's cargo works in the folder gp was built in.
        match gp_as_built(c, built.as_deref()) {
            Ok(Some(l)) => {
                c.steps.note(&l);
                lines.push(l);
            }
            Ok(None) => {}
            Err(why) => refuse!(why, "build"),
        }
    }
    if let Some(msg) = module_build_note(crate::self_check::why_no_module_build()) {
        c.steps.note(&msg);
        lines.push(msg);
    }
    // The editor the landing publishes beside the build (crate::publish):
    // `just check` doesn't build it, and this tree's own is kept between
    // gates, so it is built here when editor/ changed since.
    match c.steps.time("editor", || editor(c), Result::is_ok) {
        Ok(Some(l)) => lines.push(l),
        Ok(None) => {}
        Err(why) => refuse!(why, "editor"),
    }
    Ok(Ok(tried(git(tree, &["rev-parse", "HEAD"])?, false)))
}

/// The gate's tree's editor/dist built from its editor/ at HEAD
/// ([`publish::ensure_editor`]): npm ci and the vite build, as the
/// justfile's `editor` recipe, only when editor/'s sources or lock differ
/// from the ones the kept dist was built from.
fn editor(c: &Cx) -> std::result::Result<Option<String>, String> {
    if !c.tree.join("editor/package.json").is_file() {
        return Ok(None);
    }
    let source = git(&c.tree, &["rev-parse", "HEAD:editor"]).map_err(|e| format!("{e:#}"))?;
    let path = path_with_locked(c).map_err(|e| format!("{e:#}"))?;
    publish::ensure_editor(&c.tree, &source, |dir| {
        progress("building the editor");
        let npm = |args: &[&str]| {
            let mut cmd = Command::new("npm");
            cmd.args(args).current_dir(dir).env("PATH", &path);
            gate_env(&mut cmd);
            cmd
        };
        run_step(
            &mut npm(&["ci", "--silent", "--no-audit", "--no-fund"]),
            "npm ci in editor/",
        )?;
        run_step(
            &mut npm(&["run", "--silent", "build"]),
            "npm run build in editor/",
        )
    })
}

/// A try that passed: the commit to land, whether it was words alone, and
/// the tree the patches made on the tip (before any CLI.md written again).
struct Tried {
    commit: String,
    words_only: bool,
    tree: String,
}

/// A patch of words alone: every file it changes is Markdown or a page of
/// the docs site. CLI.md is generated from gp's commands, so a change to it
/// is not words alone.
pub(crate) fn docs_only(files: &str) -> bool {
    files.lines().all(|f| {
        f != "CLI.md"
            && (f.ends_with(".md")
                || f.starts_with("site/src/content/")
                || f.starts_with("site/public/"))
    })
}

/// The checks that need no lock and no gate tree: the patch applies to the
/// branch's tip (through a scratch index, so no working tree is touched),
/// and the files the patch changes pass `cargo fmt --all --check` in the
/// tree the patch was cut from: the patch file's own checkout or the
/// caller's, whichever holds each of those files as the patch makes it on
/// the tip; with neither, it isn't checked here. Other files that tree has
/// changed are not the patch's, so a worker's patch run from the person's
/// checkout isn't failed on their edits (row
/// tool-gate-fmt-checks-the-owners-tree). The phase and why of
/// the first that fails. A check that can't run isn't a failure: the gate's
/// own steps check both again.
fn before_the_lock(
    repo: &Path,
    cwd: &Path,
    onto: &str,
    patch: &Path,
) -> std::result::Result<(), (&'static str, String)> {
    // A scratch index of each call's own: two calls in one process (the
    // tests' threads) don't share it.
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let index = std::env::temp_dir().join(format!(
        "gp-tool-gate-{}-{}.index",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    ));
    let with_index = |args: &[&str]| {
        Command::new("git")
            .current_dir(repo)
            .env("GIT_INDEX_FILE", &index)
            .args(args)
            .output()
    };
    let patch = cwd.join(patch);
    let read = with_index(&["read-tree", onto]);
    let applies = match (read, patch.to_str()) {
        (Ok(r), Some(p)) if r.status.success() => {
            with_index(&["apply", "--cached", "--check", "--3way", p]).ok()
        }
        _ => None,
    };
    // What the patch makes of each file it changes on the tip: the blob
    // the scratch index holds once the patch is applied to it, or None for
    // a file it deletes.
    let made: Option<Vec<(String, Option<String>)>> = match (&applies, patch.to_str()) {
        (Some(o), Some(p)) if o.status.success() => made_by(with_index, p),
        _ => None,
    };
    let _ = fs::remove_file(&index);
    if let Some(o) = applies
        && !o.status.success()
    {
        let said = String::from_utf8_lossy(&o.stderr);
        return Err((
            "patch",
            format!(
                "the patch doesn't apply to {onto}'s tip (checked before waiting for the lock): {}",
                said.lines().take(6).collect::<Vec<_>>().join("; ")
            ),
        ));
    }
    let Some(made) = made else {
        return Ok(());
    };
    // The tree the patch was cut from: the checkout the patch file is in
    // (a worker's worktree), else the caller's, and only one whose every
    // file the patch changes is what the patch makes of it. A checkout
    // with edits of its own in those files isn't it, so the person's
    // unformatted edit doesn't fail a worker's formatted patch (row
    // tool-gate-fmt-precheck-reads-the-persons-checkout).
    let patch_tree = patch
        .parent()
        .and_then(|d| git(d, &["rev-parse", "--show-toplevel"]).ok())
        .map(PathBuf::from);
    let Some(tree) = [patch_tree, Some(repo.to_path_buf())]
        .into_iter()
        .flatten()
        .find(|t| holds_what_was_made(t, &made))
    else {
        return Ok(());
    };
    let ours: Vec<String> = made.into_iter().map(|(f, _)| f).collect();
    let Ok(o) = Command::new("cargo")
        .current_dir(&tree)
        .args(["fmt", "--all", "--check"])
        .output()
    else {
        return Ok(());
    };
    if o.status.success() {
        return Ok(());
    }
    let all = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let theirs: Vec<String> = fmt_files(&tree, &all)
        .into_iter()
        .filter(|f| ours.contains(f))
        .collect();
    if theirs.is_empty() {
        return Ok(());
    }
    Err((
        "fmt",
        format!(
            "cargo fmt would change {} (checked before waiting for the lock): run cargo fmt --all in your worktree and make the patch again",
            theirs.join(", ")
        ),
    ))
}

/// Each path the patch changes, as `git apply --numstat` gives them (added,
/// deleted, then the path, tab-separated), with the blob it has in an index
/// the patch was applied to by `with_index` (None: the patch deletes it).
/// None when either can't be read.
fn made_by(
    with_index: impl Fn(&[&str]) -> std::io::Result<std::process::Output>,
    patch: &str,
) -> Option<Vec<(String, Option<String>)>> {
    let ok = |args: &[&str]| {
        with_index(args)
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    ok(&["apply", "--cached", "--3way", patch])?;
    let files: Vec<String> = ok(&["apply", "--numstat", patch])?
        .lines()
        .filter_map(|l| l.splitn(3, '\t').nth(2).map(str::to_owned))
        .collect();
    let mut args = vec!["ls-files", "--stage", "--"];
    args.extend(files.iter().map(String::as_str));
    // `MODE BLOB STAGE\tPATH`, a line for each file the index holds.
    let staged = ok(&args)?;
    let blob = |f: &str| {
        staged.lines().find_map(|l| {
            let (meta, path) = l.split_once('\t')?;
            (path == f).then(|| meta.split(' ').nth(1).map(str::to_owned))?
        })
    };
    Some(files.iter().map(|f| (f.clone(), blob(f))).collect())
}

/// Whether `tree` is a Cargo workspace whose every file in `made` is what
/// the patch makes of it: the blob given, or no file where it deletes one.
fn holds_what_was_made(tree: &Path, made: &[(String, Option<String>)]) -> bool {
    if !tree.join("Cargo.toml").is_file() {
        return false;
    }
    made.iter().all(|(f, blob)| match blob {
        None => !tree.join(f).exists(),
        Some(b) => git(tree, &["hash-object", "--", f]).is_ok_and(|h| h == *b),
    })
}

/// What a step after the landing says when it failed: one line for the
/// PASS, naming the step, the error and that the patch is landed all the
/// same. None when it went through.
fn after_landing<T>(r: Result<T>, doing: &str) -> Option<String> {
    r.err().map(|e| {
        format!(
            "landed, but {doing} failed: {e:#}. The patch is on the branch; run `just publish` in the checkout to publish this build"
        )
    })
}

/// The outcome of a patch refused before the lock: a FAIL of `phase`, as
/// the gate's own step would give it.
fn fail_before_the_lock(a: &ToolGateArgs, phase: &str, why: &str) -> Outcome {
    let line = format!("FAIL ({phase}): {why}");
    Outcome {
        text: format!("{line}\n"),
        json: json!({
            "pass": false,
            "phase": phase,
            "why": why,
            "dry_run": a.dry_run,
            "before_the_lock": true,
        }),
        exit: 1,
    }
}

pub(crate) fn run(a: &ToolGateArgs, paths: &Paths) -> Result<Outcome> {
    let cwd = std::env::current_dir()?;
    let repo = PathBuf::from(git(&cwd, &["rev-parse", "--show-toplevel"])?);
    let onto = gate::onto_branch(a.onto.as_deref(), &repo, false)?;
    // A landing meant for main (--onto main, as workers give it, or a
    // checkout of main) goes to the home's in-progress branch while one is
    // set; gp loop train merges it into main (crate::in_progress).
    let onto = crate::in_progress::onto(&paths.home, &repo, &onto)?;
    let home = gate::gate_home(a.home.as_deref())?;
    // A batch is checked once it is built: no run of it while one of its
    // workers is live (row batch-rows-hand-in).
    let step = std::env::var(gp_mcp::steps::STEP_ENV)
        .ok()
        .filter(|s| !s.is_empty());
    if let Some(why) = batch_refusal(&paths.home, &a.batch, step.as_deref()) {
        return Ok(fail_before_the_lock(a, "batch", &why));
    }
    // The tool gate's own lock and queue: a model gate lands in the games
    // checkout, holds gate.lock and runs beside this one (gate_hold::Lane).
    let lane = crate::gate_hold::Lane::Tool;
    let lock = crate::gate_hold::open_lock(&home, lane)?;
    // A gate that lands takes a ticket first, so the tool gate holding the
    // lock can take its patch into its batch (gate_queue), as model gates do.
    let ticket = if a.dry_run {
        None
    } else {
        let common = git(
            &repo,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        let req = crate::gate_queue::Request {
            patch: PathBuf::new(),
            shown: a.patch.display().to_string(),
            message: a.message.clone(),
            repo: PathBuf::from(common),
            game: String::new(),
            onto: onto.clone(),
            run: TOOL_RUN.into(),
            // The tests the patch takes out on purpose (--removes-test),
            // for the gate that takes this patch into its batch.
            removes: a.removes_test.clone(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            from: crate::gate_hold::landing_from(),
        };
        Some(crate::gate_queue::Ticket::enter(
            &lane.queue_home(&home),
            req,
            &a.patch,
        )?)
    };
    // What takes seconds and needs no lock is checked before the wait for
    // it: 28 dry runs in one day failed on cargo fmt after waiting up to
    // 45 minutes for the lock, and 8 on a patch that didn't apply.
    if let Err((phase, why)) = before_the_lock(&repo, &cwd, &onto, &a.patch) {
        return Ok(fail_before_the_lock(a, phase, &why));
    }
    // While it waits, a holder that is gone or stuck past its watch is
    // cleared, and a dry run whose caller is gone leaves the line
    // (gate_hold::Waiter).
    let waiter = crate::gate_hold::Waiter::start(&home, lane, a.dry_run);
    // Landings before dry runs, each oldest first (gate_queue::take_turn).
    let turn = crate::gate_queue::take_turn(
        &lock,
        &lane.queue_home(&home),
        match &ticket {
            Some(t) => crate::gate_queue::Comer::Landing(t),
            None => crate::gate_queue::Comer::DryRun,
        },
    )?;
    drop(waiter);
    if let Some(o) = ticket.as_ref().and_then(|t| t.result()) {
        return Ok(o);
    }
    // A tool gate of an older gp holds gate.lock and works in tool/ too.
    let _older = crate::gate_hold::wait_for_an_older_tool_gate(&home);
    let tool = home.join("tool");
    // Who holds the lock, and the watch that gives it up when this run's
    // caller is gone (a dry run) or it logs no step for a while (gate_hold).
    let _hold = crate::gate_hold::Hold::take(
        &home,
        lane,
        if a.dry_run {
            "tool gate dry run"
        } else {
            "tool gate"
        },
        Some(&tool.join("steps.jsonl")),
        a.dry_run,
        &turn,
    );
    fs::create_dir_all(&tool)?;
    let patch_bytes = fs::read(&a.patch).with_context(|| a.patch.display().to_string())?;
    let patch_hash = blake3::hash(&patch_bytes).to_hex()[..12].to_owned();
    let patch = match gate::read_patch(&a.patch, &tool)? {
        Ok(p) => p,
        Err(why) => {
            return Ok(fail(
                Failed {
                    why,
                    phase: "patch",
                },
                Vec::new(),
            ));
        }
    };
    let c = Cx {
        repo,
        onto,
        tree: tool.join(TREE),
        target: tool.join("target"),
        home: paths.home.clone(),
        steps: Steps::new(tool.join("steps.jsonl"), &patch_hash),
        tools: TOOLS,
        test_jobs: None,
        build_jobs: None,
    };
    // Under the lock no cargo builds in the gate's targets: their old
    // incremental sessions go (crate::builds::prune_gate_incremental).
    let freed = crate::builds::prune_gate_incremental(&home);
    if freed > 0 {
        progress(format!(
            "cleared {} of old incremental builds",
            crate::builds::gb(freed)
        ));
    }
    // The yeses the runner starts together take their tickets within a
    // moment of each other: the gate waits that moment, counted from the
    // newest ticket, where it takes its batch (gate_queue::Ticket::claim).
    // It waited 3 s here as well whenever it found the lock free.
    let mut items = vec![Item {
        patch,
        message: own_message(a),
        shown: a.patch.display().to_string(),
        ticket: None,
        from: crate::gate_hold::landing_from(),
        removes: a.removes_test.clone(),
    }];
    if let Some(t) = &ticket {
        for (k, (name, r)) in t.claim().into_iter().enumerate() {
            match gate::read_patch(&r.patch, &tool.join(BATCH).join((k + 1).to_string()))? {
                Ok(p) => items.push(Item {
                    patch: p,
                    message: r
                        .message
                        .unwrap_or_else(|| "A patch, by gp tool gate".into()),
                    shown: r.shown,
                    ticket: Some(name),
                    removes: r.removes.clone(),
                    from: if r.from.is_empty() {
                        "unknown".to_owned()
                    } else {
                        r.from
                    },
                }),
                Err(why) => t.answer(
                    &name,
                    &fail(
                        Failed {
                            why,
                            phase: "patch",
                        },
                        Vec::new(),
                    ),
                ),
            }
        }
    }
    let o = batch(&c, a, ticket.as_ref(), items);
    c.steps.record(
        "gate",
        c.steps.t0.elapsed().as_secs_f64(),
        o.as_ref().is_ok_and(|o| o.exit == 0),
    );
    o
}

/// The tool gate's tree, under the gate home's `tool/`: one per lock. A
/// tool gate of a gp from before the two locks holds `gate.lock`, not
/// `tool.lock`, and works in `tool/tree`, so it could start while this
/// gate runs and share its tree, each git stopping on the other's
/// index.lock; this gate's tree is its own (issue 45).
pub(crate) const TREE: &str = "tree-tool-lock";
/// Where a batch's patches are read to, apart from an older gp's
/// `tool/batch` for the same reason.
const BATCH: &str = "batch-tool-lock";

/// The run name of a tool gate's ticket: tool gates batch only together.
const TOOL_RUN: &str = "tool gate";

/// Gates `items` (this gate's own first) as one batch. When it lands, each
/// patch it took in is answered with the landing, and one it left out is
/// given back to gate itself; when it fails, each is given back and this
/// gate's own patch is gated alone, so one bad patch never costs the rest.
fn batch(
    c: &Cx,
    a: &ToolGateArgs,
    ticket: Option<&crate::gate_queue::Ticket>,
    items: Vec<Item>,
) -> Result<Outcome> {
    let alone = |items: &[Item]| tries_of(c, a.dry_run, &items[..1]).map(|(o, _)| o);
    let Some(t) = ticket.filter(|_| items.len() > 1) else {
        return alone(&items);
    };
    let (o, dropped) = match tries_of(c, a.dry_run, &items) {
        Ok(r) => r,
        Err(e) => {
            for i in &items[1..] {
                t.release(i.ticket.as_deref().unwrap_or(""));
            }
            return Err(e);
        }
    };
    let left_out = |k: usize| dropped.iter().any(|(d, _)| *d == k);
    for (k, i) in items.iter().enumerate().skip(1) {
        let name = i.ticket.as_deref().unwrap_or("");
        if o.exit == 0 && !left_out(k) {
            t.answer(name, &o);
        } else {
            t.release(name);
        }
    }
    if o.exit == 0 && !left_out(0) {
        return Ok(o);
    }
    let mut again = alone(&items)?;
    let why = if o.exit == 0 {
        "it was left out of the batch that landed".to_owned()
    } else {
        format!(
            "the batch of {} failed ({}), so each patch is gated alone",
            items.len(),
            o.json["why"].as_str().unwrap_or("no reason given")
        )
    };
    if let Some(l) = again.json["lines"].as_array_mut() {
        l.insert(0, json!(why));
    }
    again.text = format!("{why}\n{}", again.text);
    Ok(again)
}

/// The gate's tries of its one patch.
#[cfg(test)]
fn tries(c: &Cx, a: &ToolGateArgs, patch: &Patch) -> Result<Outcome> {
    let item = Item {
        patch: Patch {
            diff: patch.diff.clone(),
            message: patch.message.clone(),
            author: patch.author.clone(),
            date: patch.date.clone(),
        },
        message: own_message(a),
        shown: a.patch.display().to_string(),
        ticket: None,
        from: "hand".into(),
        removes: a.removes_test.clone(),
    };
    Ok(tries_of(c, a.dry_run, std::slice::from_ref(&item))?.0)
}

fn own_message(a: &ToolGateArgs) -> String {
    a.message
        .clone()
        .unwrap_or_else(|| "A patch, by gp tool gate".into())
}

/// The gate's tries of a batch on the branch tip, each from a fresh tree,
/// until one lands, fails, or the tip has moved [`TIP_TRIES`] times: the
/// outcome, and the patches the landing try left out (by their place in
/// `items`).
fn tries_of(c: &Cx, dry_run: bool, items: &[Item]) -> Result<(Outcome, Vec<(usize, Failed)>)> {
    let mut dropped = Vec::new();
    let o = tries_in(c, dry_run, items, &mut dropped)?;
    Ok((o, dropped))
}

fn tries_in(
    c: &Cx,
    dry_run: bool,
    items: &[Item],
    dropped: &mut Vec<(usize, Failed)>,
) -> Result<Outcome> {
    let mut lines = Vec::new();
    if items.len() > 1 {
        lines.push(format!(
            "a batch of {}: {}",
            items.len(),
            items
                .iter()
                .map(|i| i.shown.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut failed = None;
    let missing = missing_tools(c);
    if !missing.is_empty() {
        let f = Failed {
            why: format!(
                "just check needs {} on PATH, and this machine has none",
                missing.join(", ")
            ),
            phase: "preflight",
        };
        return Ok(fail(f, lines));
    }
    // Before the tree is touched: a lock in it, or a checkout to land in
    // with edits to the same files, keeps the person's yes.
    let files: Vec<String> = items
        .iter()
        .flat_map(|i| gate::patch_files(&c.repo, &i.patch.diff))
        .collect();
    let made = gate::patch_blobs(items.iter().map(|i| i.patch.diff.as_path()));
    if let Err(n) = gate::can_land(&c.repo, &c.tree, &c.onto, &files, &made, !dry_run) {
        let f = Failed {
            why: n.why,
            phase: n.phase,
        };
        return Ok(fail(f, lines));
    }
    if dry_run && let Some(note) = gate::landing_note(&c.repo, &c.onto, &files, &made) {
        eprintln!("gp tool gate: {note}");
        lines.push(note);
    }
    for _ in 0..TIP_TRIES {
        let tip = git(&c.repo, &["rev-parse", &c.onto])?;
        let out = c.steps.time(
            "checkout",
            || gate::checkout(&c.repo, &c.tree, &tip),
            Result::is_ok,
        );
        if let Err(e) = out {
            let f = Failed {
                why: format!(
                    "the gate's tree {} couldn't be checked out: {e:#}",
                    c.tree.display()
                ),
                phase: "checkout",
            };
            return Ok(fail(f, lines));
        }
        dropped.clear();
        let tried = c.steps.time(
            "try",
            || trial(c, items, &tip, dry_run, &mut lines, dropped),
            |r| matches!(r, Ok(Ok(_))),
        )?;
        match tried {
            Err(f) => {
                failed = Some(f);
                gate::clean(&c.tree);
                break;
            }
            Ok(Tried {
                commit,
                words_only,
                tree,
            }) => {
                if dry_run {
                    if !words_only {
                        keep_pass(c, &tree, &tip, &commit);
                        lines.push(format!(
                            "this pass is kept: the gate after the yes lands this same tree without checking it again, while {} stays at {}",
                            c.onto,
                            short(&tip)
                        ));
                    }
                    lines.push("--dry-run: PASS, nothing lands".into());
                    return Ok(Outcome::ok(
                        json!({"verdict": "PASS", "commit": commit, "tip": tip, "lines": lines}),
                        lines.join("\n"),
                    ));
                }
                let landed = c.steps.time(
                    "land",
                    || gate::land(&c.repo, &c.onto, &tip, &commit),
                    Result::is_ok,
                );
                match landed {
                    Ok(()) => {
                        lines.push(format!("PASS: landed {commit} on {}", c.onto));
                        // Where each landed patch came from, in the gate's
                        // log (issue 50).
                        let from: Vec<String> = items
                            .iter()
                            .enumerate()
                            .filter(|(k, _)| !dropped.iter().any(|(d, _)| d == k))
                            .map(|(_, i)| i.from.clone())
                            .collect();
                        crate::gate_hold::landed(&commit, &from);
                        // A landing that names an objection to one of the
                        // loop's steps clears it (crate::wrong).
                        lines.extend(crate::wrong::clear_landed(&c.home, &c.repo, &commit));
                        // The tools' hand-ins waiting for the train, tried
                        // on the new tip (stale-hand-ins-go-back-on-landing).
                        lines.extend(crate::loop_train::sweep(
                            &c.home, &c.repo, &c.onto, "tools", &commit,
                        ));
                        if words_only {
                            lines.push(
                                "words only: nothing built, so gp isn't published again".into(),
                            );
                            return Ok(Outcome::ok(
                                json!({"verdict": "PASS", "commit": commit, "landed": commit, "tip": tip, "lines": lines}),
                                lines.join("\n"),
                            ));
                        }
                        // The patch is on the branch now. What follows
                        // (publishing the built gp, building the page's
                        // players) can fail, and that failure is a line on
                        // the PASS, never the gate's FAIL: a FAIL here made
                        // a train try a landed stack again, find it empty,
                        // and hold rows whose work was on main (GitHub
                        // issue 85).
                        let after = after_landing(
                            c.steps.time(
                                "publish",
                                || {
                                    publish::publish(
                                        &c.home,
                                        &built_gp(c),
                                        &commit,
                                        &c.repo,
                                        &c.tree,
                                        Some(&c.onto),
                                        &mut lines,
                                    )
                                },
                                Result::is_ok,
                            ),
                            "publishing the built gp",
                        );
                        lines.extend(after);
                        let after = after_landing(
                            c.steps
                                .time("players", || players(c, &mut lines), Result::is_ok),
                            "building the page's players",
                        );
                        lines.extend(after);
                        // `landed` names the commit on main, as the model
                        // gate's does: a card's run reads it to say landed,
                        // not passed (gp_mcp::asks::outcome), and the row's
                        // archive keeps it (archive-keeps-a-tools-rows-landed-commit).
                        return Ok(Outcome::ok(
                            json!({"verdict": "PASS", "commit": commit, "landed": commit, "tip": tip, "lines": lines}),
                            lines.join("\n"),
                        ));
                    }
                    Err((why, moved)) if moved => {
                        lines.push(format!("the tip moved: {why}; again"));
                    }
                    Err((why, _)) => {
                        let f = Failed {
                            why: format!("couldn't land {commit}: {why}"),
                            phase: "land",
                        };
                        return Ok(fail(f, lines));
                    }
                }
            }
        }
    }
    let f = failed.unwrap_or(Failed {
        why: format!("the tip moved {TIP_TRIES} times"),
        phase: "tip",
    });
    Ok(fail(f, lines))
}

/// The gate's FAIL. One whose cause is outside the patch (a phase of
/// [`gate::NOT_THE_PATCH`]) says so in `not_the_patch`, and the runner
/// keeps the yes and runs it again.
fn fail(f: Failed, mut lines: Vec<String>) -> Outcome {
    let outside = gate::NOT_THE_PATCH.contains(&f.phase);
    lines.push(format!("FAIL ({}): {}", f.phase, f.why));
    Outcome {
        json: json!({"verdict": "FAIL", "phase": f.phase, "why": f.why,
            "not_the_patch": outside, "lines": lines}),
        text: lines.join("\n"),
        exit: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step that fails after the landing is a line on the PASS: the
    /// patch is on the branch whatever publishing did.
    #[test]
    fn a_publish_error_after_the_landing_is_still_a_pass() {
        assert_eq!(
            after_landing(Ok::<(), anyhow::Error>(()), "publishing the built gp"),
            None
        );
        let line = after_landing(
            Err::<(), anyhow::Error>(anyhow::anyhow!("no space left on device")),
            "publishing the built gp",
        )
        .unwrap();
        assert!(
            line.starts_with("landed, but publishing the built gp failed"),
            "{line}"
        );
        assert!(line.contains("no space left on device"), "{line}");
        assert!(line.contains("just publish"), "{line}");
        assert!(!line.contains("FAIL"), "{line}");
    }

    use std::collections::BTreeSet;
    use std::io::Write as _;
    use std::time::{Duration, SystemTime};

    fn set_time(p: &Path, secs: u64) {
        fs::File::open(p)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    fn cx(root: &Path) -> Cx {
        Cx {
            repo: root.join("repo"),
            onto: "main".into(),
            tree: root.join("tree"),
            target: root.join("target"),
            home: root.join("home"),
            steps: Steps::new(root.join("steps.jsonl"), "test"),
            tools: &["just", "git"],
            test_jobs: None,
            // Enough for the compiles to run at once, whatever memory the
            // machine the tests run on has free.
            build_jobs: Some(9),
        }
    }

    /// The gate's test run gets no ROM and no games checkout of the
    /// caller's: $GP_GAMES_DIR unset and $GP_ROM_DIR an empty folder of the
    /// gate's, which the lane refuses once something is in it (row
    /// tests-run-without-roms).
    #[test]
    fn the_gates_tests_run_with_no_roms_and_no_games() {
        let d = tempfile::tempdir().unwrap();
        let c = cx(d.path());
        let empty = no_roms_dir(&c).unwrap();
        assert_eq!(empty, d.path().join("no-roms"));
        assert!(fs::read_dir(&empty).unwrap().next().is_none());
        let cmd = tests_cmd(&c, &empty, Path::new("/made-up/test-binaries.py"));
        let envs: std::collections::BTreeMap<_, _> = cmd
            .get_envs()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(Path::new)))
            .collect();
        assert_eq!(envs.get("GP_GAMES_DIR"), Some(&None), "{envs:?}");
        assert_eq!(
            envs.get("GP_ROM_DIR"),
            Some(&Some(empty.as_path())),
            "{envs:?}"
        );
        // The runner, in the gate's profile; the runner's own cargo calls
        // are the whole workspace's.
        assert_eq!(cmd.get_program(), "python3");
        let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
        let at = |a: &str| args.iter().position(|x| x == a);
        assert_eq!(at("/made-up/test-binaries.py"), Some(2), "{args:?}");
        assert_eq!(
            at("--profile").map(|i| args[i + 1].as_ref()),
            Some(PROFILE),
            "{args:?}"
        );
        assert!(
            at("--jobs").is_none() && at("--serial").is_none(),
            "{args:?}"
        );
        assert!(
            TEST_BINARIES
                .contains(r#"[cargo, "test", "--workspace", "--profile", profile, "--no-run","#)
        );
        assert!(
            TEST_BINARIES.contains(
                r#"[cargo, "test", "-q", "--workspace", "--profile", profile, "--tests","#
            )
        );
        assert!(TEST_BINARIES.contains(
            r#"[a.cargo, "test", "-q", "--workspace", "--profile", a.profile, "--doc"]"#
        ));

        fs::write(empty.join("rooftop.nes"), b"not a rom").unwrap();
        let why = no_roms_dir(&c).unwrap_err();
        assert!(why.contains("rooftop.nes"), "{why}");
    }

    /// `just test`, which `just check` runs, unsets GP_GAMES_DIR and points
    /// GP_ROM_DIR at an empty folder before the tests' runner (the script
    /// the gate runs its own copy of, with the tree's serial list), and
    /// fails when that folder holds a file (row tests-run-without-roms).
    #[test]
    fn just_test_runs_with_no_roms_and_no_games() {
        let justfile = include_str!("../../../justfile");
        let recipe: Vec<&str> = justfile
            .lines()
            .skip_while(|l| *l != "test SHARD=\"\":")
            .skip(1)
            .take_while(|l| l.starts_with("    ") || l.is_empty())
            .collect();
        let at = |needle: &str| {
            recipe
                .iter()
                .position(|l| l.contains(needle))
                .unwrap_or_else(|| panic!("just test has no line with {needle}"))
        };
        let first_cargo = at("scripts/check/test-binaries.py");
        assert!(recipe[first_cargo].contains(&format!("--serial {SERIAL_TESTS}")));
        for needle in [
            "unset GP_GAMES_DIR",
            "export GP_ROM_DIR=",
            "ls -A \"$GP_ROM_DIR\"",
        ] {
            assert!(
                at(needle) < first_cargo,
                "{needle} after the first cargo test"
            );
        }
        assert!(recipe[at("export GP_ROM_DIR=")].contains("no-roms"));
    }

    /// `just test` puts every crate the lock names in cargo's cache before
    /// any test runs: gp-kit's make and the model gate's test run cargo
    /// metadata --offline, which reads them all, and GitHub's tests job,
    /// whose cache held only what its build compiled, failed on a crate of
    /// another platform (trouble-github-s-check-of-gameprinter-fails-on-c77ece).
    #[test]
    fn the_tests_lane_fetches_every_locked_crate_before_the_tests() {
        let justfile = include_str!("../../../justfile");
        let recipe: Vec<&str> = justfile
            .lines()
            .skip_while(|l| *l != "test SHARD=\"\":")
            .skip(1)
            .take_while(|l| l.starts_with("    ") || l.is_empty())
            .map(str::trim)
            .collect();
        let fetch = recipe
            .iter()
            .position(|l| *l == "cargo fetch --locked || exit")
            .unwrap_or_else(|| panic!("just test fetches no crates:\n{}", recipe.join("\n")));
        let tests = recipe
            .iter()
            .position(|l| l.contains("scripts/check/test-binaries.py"))
            .expect("just test runs the test binaries");
        assert!(fetch < tests, "the fetch is after the tests start");
        // The tests lane GitHub runs is that recipe.
        let check_tests: Vec<&str> = justfile
            .lines()
            .skip_while(|l| *l != "_check-tests SHARD=\"\":")
            .take_while(|l| !l.is_empty())
            .collect();
        assert!(
            check_tests
                .iter()
                .any(|l| l.contains("exec scripts/check/step.sh test just --no-deps test")),
            "{check_tests:?}"
        );
    }

    /// A FAIL line names the tests cargo says failed.
    #[test]
    fn a_patch_of_words_alone_lands_after_the_prose_lint_with_no_build() {
        let d = tempfile::tempdir().unwrap();
        let c = gate_rig(d.path());
        let patch = patch_of(&c, "README.md", "the tool, said in other words\n");
        let out = gate(&c, &patch, false);
        assert!(out.text.contains("words only"), "{}", out.text);
        assert!(out.text.contains("PASS: landed"), "{}", out.text);
        assert!(!out.text.contains("just check"), "{}", out.text);
    }

    #[test]
    fn words_only_is_markdown_and_the_sites_pages_never_cli_md_or_code() {
        assert!(docs_only(
            "README.md\nsite/src/content/docs/themes.md\ndocs/gate.md"
        ));
        assert!(docs_only("site/public/logo.svg"));
        assert!(!docs_only("CLI.md"));
        assert!(!docs_only("docs/gate.md\ncrates/gp-cli/src/main.rs"));
        assert!(!docs_only("site/src/components/Landing.astro"));
        assert!(!docs_only("justfile"));
    }

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// check.yml's sorting of a push (scripts/check/what-changed.sh) keeps
    /// the gate's rule for words alone, and calls a change of the version
    /// lines alone a version push.
    #[test]
    fn check_yml_sorts_a_push_by_the_gate_s_rule_for_words() {
        let script = repo_root().join("scripts/check/what-changed.sh");
        let kind = |files: &str| {
            let mut c = Command::new("bash")
                .arg(&script)
                .arg("--files")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            c.stdin.take().unwrap().write_all(files.as_bytes()).unwrap();
            let o = c.wait_with_output().unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        for files in [
            "README.md\nsite/src/content/docs/themes.md",
            "site/public/logo.svg",
            "CLI.md",
            "CHANGELOG.md\ncrates/gp-cli/src/main.rs",
            "site/src/components/Landing.astro",
            "justfile",
            "plugin/skills/x/SKILL.md",
        ] {
            let want = if docs_only(files) { "docs" } else { "full" };
            assert_eq!(kind(&format!("{files}\n")), want, "{files}");
        }
        // A made-up checkout: the stamp commit's lines alone are a version
        // push; any other line in the same files is a full one.
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let g = |args: &[&str]| {
            let o = Command::new("git")
                .current_dir(r)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success(), "{args:?}");
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        let put = |f: &str, t: &str| {
            let p = r.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        };
        let toml = |v: &str, edition: &str| {
            format!("[package]\nname = \"gp-cli\"\nversion = \"{v}\"\nedition = \"{edition}\"\n")
        };
        let json =
            |v: &str| format!("{{\n  \"name\": \"gp\",\n  \"version\": \"{v}\",\n  \"x\": 1\n}}\n");
        g(&["init", "-q", "-b", "main"]);
        put("crates/gp-cli/Cargo.toml", &toml("0.1.9", "2024"));
        put("plugin/.claude-plugin/plugin.json", &json("0.1.9"));
        put("docs/a.md", "words\n");
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "start"]);
        let base = g(&["rev-parse", "HEAD"]);
        let sort = |base: &str| {
            let o = Command::new("bash")
                .current_dir(r)
                .arg(&script)
                .arg(base)
                .output()
                .unwrap();
            assert!(o.status.success());
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        put("crates/gp-cli/Cargo.toml", &toml("0.1.10", "2024"));
        put("plugin/.claude-plugin/plugin.json", &json("0.1.10"));
        g(&["commit", "-q", "-am", "stamp"]);
        assert_eq!(sort(&base), "version");
        let stamp = g(&["rev-parse", "HEAD"]);
        put("crates/gp-cli/Cargo.toml", &toml("0.1.10", "2021"));
        g(&["commit", "-q", "-am", "edition"]);
        assert_eq!(sort(&stamp), "full");
        assert_eq!(sort(&base), "full");
        let edition = g(&["rev-parse", "HEAD"]);
        put("docs/a.md", "other words\n");
        g(&["commit", "-q", "-am", "words"]);
        assert_eq!(sort(&edition), "docs");
        // A first push's zeros, or a commit that isn't here: the whole check.
        assert_eq!(sort("0000000000000000000000000000000000000000"), "full");
        assert_eq!(sort("not-a-commit"), "full");
    }

    /// Whether a source line reads a Markdown file of the repo, by
    /// scripts/check/doc-readers.txt's rule: an include_str! of a .md file,
    /// a string naming a .md file under docs/ (after any ../), CHANGELOG.md
    /// or SKILL.md anywhere, or one of three top files named as a string.
    fn doc_reader(line: &str) -> bool {
        if line.contains("CHANGELOG.md") || line.contains("SKILL.md") {
            return true;
        }
        if ["AGENTS", "ARCHITECTURE", "README"]
            .iter()
            .any(|n| line.contains(&format!("\"{n}.md\"")))
        {
            return true;
        }
        let quoted = |rest: &str| {
            rest.split('"')
                .next()
                .filter(|s| s.ends_with(".md"))
                .is_some()
        };
        let mut at = 0;
        while let Some(i) = line[at..].find("include_str!(\"") {
            let rest = &line[at + i + "include_str!(\"".len()..];
            if let Some(end) = rest.find('"')
                && rest[..end].ends_with(".md")
                && rest[end..].starts_with("\")")
            {
                return true;
            }
            at += i + 1;
        }
        for (i, _) in line.match_indices('"') {
            let mut rest = &line[i + 1..];
            while let Some(r) = rest.strip_prefix("../") {
                rest = r;
            }
            if rest.starts_with("docs/") && rest.contains('"') && quoted(rest) {
                return true;
            }
        }
        false
    }

    /// Every source file in crates/ that reads the repo's words is in the
    /// list scripts/check/doc-tests.sh runs on a push of words alone, and
    /// the list holds no other.
    #[test]
    fn the_doc_readers_list_is_every_reader_of_the_repo_s_words() {
        let root = repo_root();
        let mut found = BTreeSet::new();
        let mut stack = vec![root.join("crates")];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != "target") {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "rs")
                    && fs::read_to_string(&p).is_ok_and(|t| t.lines().any(doc_reader))
                {
                    let rel = p
                        .strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    found.insert(rel);
                }
            }
        }
        let listed: BTreeSet<String> =
            fs::read_to_string(root.join("scripts/check/doc-readers.txt"))
                .unwrap()
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim().to_owned())
                .filter(|l| !l.is_empty())
                .collect();
        let missing: Vec<&String> = found.difference(&listed).collect();
        let extra: Vec<&String> = listed.difference(&found).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "scripts/check/doc-readers.txt: add {missing:?}, remove {extra:?}"
        );
        assert!(doc_reader(r#"let d = include_str!("../../../docs/x.md");"#));
        assert!(doc_reader(r#"root.join("docs/workers.md")"#));
        assert!(!doc_reader(r#"root.join("notes.md")"#));
    }

    /// The tool's recipes and check scripts read no game's own files (row
    /// game-checks-out-of-tools): the checks that ran on each game of the
    /// games checkout live in the games repo, calling an installed gp. Fails
    /// while the justfile or scripts/check names one of those files, defines
    /// one of the recipes that read them, or a doc tells you to run one.
    #[test]
    fn the_tools_checks_read_no_games_files() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        let mut left = Vec::new();
        let mut scripts = vec![repo.join("justfile")];
        if let Ok(dir) = std::fs::read_dir(repo.join("scripts/check")) {
            scripts.extend(dir.flatten().map(|e| e.path()));
        }
        for f in &scripts {
            let text = read(f).to_lowercase();
            for file in ["corpus.toml", "mame-captures", "checks.toml", "bench.toml"] {
                if text.contains(file) {
                    left.push(format!("{} names {file}", f.display()));
                }
            }
        }
        let gone = [
            "check-all",
            "play-web-arcade",
            "check-roms",
            "check-profiles-roms",
            "check-clip-agree-roms",
            "_game-module",
            "_rom-tier",
            "web-parity-arcade",
        ];
        let justfile = read(&repo.join("justfile"));
        for line in justfile.lines() {
            for r in gone {
                if line
                    .strip_prefix(r)
                    .is_some_and(|rest| rest.starts_with([' ', ':']))
                {
                    left.push(format!("the justfile defines {r}"));
                }
            }
        }
        let mut docs = vec![repo.join("README.md"), repo.join("ARCHITECTURE.md")];
        let mut dirs = vec![repo.join("docs")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "md") {
                    docs.push(p);
                }
            }
        }
        for doc in &docs {
            let text = read(doc);
            for r in gone {
                let said = format!("just {r}");
                let named = text.match_indices(&said).any(|(i, _)| {
                    !text[i + said.len()..]
                        .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                });
                if named {
                    left.push(format!("{} names {said}", doc.display()));
                }
            }
        }
        assert!(left.is_empty(), "left in the tool:\n{}", left.join("\n"));
    }

    #[test]
    fn the_failed_tests_are_read_from_cargos_output() {
        let out = "running 3 tests\ntest a::b ... ok\ntest serve::agent::tests::slow ... FAILED\ntest c ... FAILED\n\nfailures:\n";
        assert_eq!(failed_tests(out), ["serve::agent::tests::slow", "c"]);
        // A quiet run's words, as the gate's own cargo test -q gives them,
        // with the name once though the failures list has it again.
        let quiet = "running 2 tests\n. 1/2\nshelf::tests::holds_a_jar --- FAILED\n\nfailures:\n\n---- shelf::tests::holds_a_jar stdout ----\n\nfailures:\n    shelf::tests::holds_a_jar\n\ntest result: FAILED. 1 passed; 1 failed\n";
        assert_eq!(failed_tests(quiet), ["shelf::tests::holds_a_jar"]);
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("logs/tests");
        let why = run_killable(
            Command::new("sh").args(["-c", "printf 'x::y --- FAILED\\n'; exit 101"]),
            "cargo test",
            &AtomicBool::new(false),
            &log,
        )
        .unwrap_err();
        assert!(why.starts_with("cargo test failed (x::y):"), "{why}");
        assert!(
            why.ends_with(&format!(
                "{KEPT_IN}{} and {}",
                log.with_extension("out").display(),
                log.with_extension("err").display()
            )),
            "{why}"
        );
        let why = run_step(
            Command::new("sh").args(["-c", "printf 'test x::y ... FAILED\\n'; exit 101"]),
            "cargo test",
        )
        .unwrap_err();
        assert!(why.starts_with("cargo test failed (x::y):"), "{why}");
    }

    fn git_in(dir: &Path, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}: {o:?}");
    }

    /// A lane that panics (as `eprintln!` does on an orphaned dry run's
    /// closed stderr) fails the gate in its own name; before, run_lanes
    /// waited for its result for ever, holding tool.lock.
    #[test]
    fn a_lane_that_panics_fails_the_gate() {
        let dir = tempfile::tempdir().unwrap();
        let c = cx(dir.path());
        type R = std::result::Result<Vec<String>, String>;
        let panics: LaneFn<'_> =
            Box::new(|_: &AtomicBool| -> R { panic!("failed printing to stderr") });
        let passes: LaneFn<'_> =
            Box::new(|_: &AtomicBool| -> R { Ok(vec!["the tests passed".into()]) });
        let lanes = vec![("check", "check", panics), ("tests", "tests", passes)];
        let f = run_lanes(&c, "lanes", lanes).unwrap_err();
        assert_eq!(f.phase, "check");
        assert!(
            f.why
                .contains("lane check panicked: failed printing to stderr"),
            "{}",
            f.why
        );
    }

    /// On a machine that can't build a
    /// module from the kit, the gate says it didn't check one, and why;
    /// on one that can, it says nothing.
    #[test]
    fn a_gate_that_cant_build_a_module_says_so() {
        let why = "no toolchain (rustup not on PATH)".to_owned();
        let note = module_build_note(Some(why)).unwrap();
        assert!(
            note.starts_with("not checked here: a module built from the kit"),
            "{note}"
        );
        assert!(note.contains("no toolchain (rustup not on PATH)"), "{note}");
        assert!(note.contains("gp self check --strict"), "{note}");
        assert_eq!(module_build_note(None), None);
    }

    fn script(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
        gp_mcp::proc::make_executable(path).unwrap();
    }

    /// The test binaries the rig's cargo builds, each PACKAGE:KIND:TARGET,
    /// in cargo's order. The lane names them gp-x, gp-x.slow, gp-y,
    /// gp-y.why and gp-z.wide.
    const RIG_BINARIES: [&str; 5] = [
        "gp-x:lib:gp_x",
        "gp-x:test:slow",
        "gp-y:lib:gp_y",
        "gp-y:bin:why",
        "gp-z:test:wide",
    ];

    /// The lines the rig's test runs left in `<times>/ran`, each split at
    /// its bars: the name, GP_SLOW_TESTS, GP_GAMES_DIR, the folder and
    /// CARGO_PKG_NAME.
    fn ran(c: &Cx) -> Vec<Vec<String>> {
        stamp(c, "ran")
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('|').map(str::to_owned).collect())
            .collect()
    }

    /// A tool repo and a gate around it, with stand-ins for cargo and just,
    /// and no ROM folder and no games checkout anywhere: the gate needs
    /// neither. The cargo stand-in's `build` writes a gp that prints the
    /// tree it was built in; its `test` adds a line of its arguments and
    /// GP_SLOW_TESTS to `<target>/cargo-test-seen`. Its `test --no-run`
    /// builds five test binaries ([`RIG_BINARIES`]) and a gp that is no
    /// test, and its `test --tests` hands each of the five to the lane's
    /// runner from its package's folder with CARGO_PKG_NAME set, as cargo
    /// runs a test. Each binary is a stand-in that lists two tests, adds a
    /// line `NAME|GP_SLOW_TESTS|GP_GAMES_DIR|its folder|CARGO_PKG_NAME` to
    /// `<times>/ran` and passes; `slow` fails when the tree's
    /// tool.txt says `a failing test`, as a failing test would, and `gp_y`
    /// too when it says `two failing tests`. Started with `--exact` and
    /// names it runs those of its two tests (NAME::one, NAME::two) and
    /// counts the other as filtered out. `ctl/short` names a binary
    /// that runs one test fewer than it should, and `ctl/unlisted` has
    /// cargo hand the runner a binary its JSON leaves out. The stand-in
    /// cargo adds each call to `<times>/cargo-calls` (whether the caller
    /// held the build lock for it, then its arguments), waits in its
    /// command SUB until the command `ctl/cargo-SUB-after` names has been
    /// called (`<times>/cargo-SUB.alone` after 5 min without it), and fails its
    /// build, clippy or test build with `ctl/build-fails`,
    /// `ctl/clippy-fails` or `ctl/test-build-fails`. With
    /// `ctl/tests-own-gp` its `test --no-run` leaves a gp of other bytes
    /// where `build` writes gp, as cargo does when the two resolve a
    /// dependency apart. Each binary adds
    /// how many are running to `<times>/at-once`; with `ctl/pair` it waits
    /// for a second run to start (`<times>/pair.alone` after 5 min without
    /// one); one named in `ctl/serial` leaves `<times>/serial.overlap` when
    /// another named there is running. The
    /// repo has one slow test, `a_slow_one`. The just stand-in leaves
    /// GP_GATE_RUNS_TESTS and GP_GATE_RUN in `<target>/just-seen`, and the
    /// gp it was handed (`target/fastdev/gp`, the patched build) in
    /// `<times>/just-gp` and its $GP_CLIPPY_TARGET_DIR in
    /// `<times>/just-clippy-target`. Each test binary adds its process ID
    /// to `<times>/test.pids` when it starts, a line each, before it writes
    /// `<times>/test.start`.
    fn gate_rig(root: &Path) -> Cx {
        let c = cx(root);
        fs::create_dir_all(&c.repo).unwrap();
        git_in(&c.repo, &["init", "-q", "-b", "main"]);
        git_in(&c.repo, &["config", "user.name", "gate test"]);
        git_in(&c.repo, &["config", "user.email", "gate@test"]);
        fs::write(c.repo.join("README.md"), "the tool\n").unwrap();
        fs::write(c.repo.join("tool.txt"), "the tool\n").unwrap();
        fs::create_dir_all(c.repo.join("crates/gp-x/tests")).unwrap();
        for krate in ["gp-y", "gp-z"] {
            fs::create_dir_all(c.repo.join("crates").join(krate)).unwrap();
            fs::write(c.repo.join("crates").join(krate).join("Cargo.toml"), "").unwrap();
        }
        fs::write(
            c.repo.join("crates/gp-x/tests/slow.rs"),
            "#[test]\nfn a_slow_one() {\n    if gp_arcade::skip_slow_test() {\n        return;\n    }\n}\n",
        )
        .unwrap();
        script(&c.repo.join(".githooks/pre-commit"), "#!/bin/sh\nexit 0\n");
        git_in(&c.repo, &["add", "-A"]);
        git_in(&c.repo, &["commit", "-q", "-m", "the tip"]);

        let (ctl, times) = (root.join("ctl"), root.join("times"));
        fs::create_dir_all(&ctl).unwrap();
        fs::create_dir_all(&times).unwrap();
        // `ctl/meet`: each lane, once started, waits until both have
        // started (just check, a cargo test run), so the lanes end only if
        // they ran at once. One that waits 5 min without the other leaves
        // NAME.alone and goes on: long enough that a busy machine does not
        // reach it, and a test that finds NAME.alone fails.
        let meet = |me: &str| {
            format!(
                "if [ -f '{ctl}/meet' ]; then n=0; while [ ! -f '{times}/just.start' ] || [ ! -f '{times}/test.start' ]; do n=$((n+1)); if [ $n -gt 3000 ]; then : > '{times}/{me}.alone'; break; fi; sleep 0.1; done; fi",
                ctl = ctl.display(),
                times = times.display()
            )
        };
        // A test binary: its name is its file's, less cargo's hash.
        script(
            &ctl.join("test-binary"),
            &format!(
                r#"#!/bin/sh
me=$(basename "$0")
me=${{me%-0a1b}}
if [ "$1" = --list ]; then printf '%s::one: test\n%s::two: test\n' "$me" "$me"; exit 0; fi
echo "$me|${{GP_SLOW_TESTS:-}}|${{GP_GAMES_DIR:-}}|$(pwd -P)|${{CARGO_PKG_NAME:-}}" >> '{times}/ran'
echo $$ >> '{times}/test.pids'
date +%s > '{times}/test.start'
{meet_test}
mkdir -p '{times}/running'
: > "{times}/running/$me"
ls '{times}/running' | wc -l >> '{times}/at-once'
if [ -f '{ctl}/pair' ]; then n=0; while [ "$(wc -l < '{times}/ran')" -lt 2 ]; do n=$((n+1)); if [ $n -gt 3000 ]; then : > '{times}/pair.alone'; break; fi; sleep 0.1; done; fi
serial=0
case " $(cat '{ctl}/serial' 2>/dev/null) " in *" $me "*) serial=1 ;; esac
if [ $serial = 1 ]; then mkdir '{times}/serial-now' 2>/dev/null || : > '{times}/serial.overlap'; fi
[ -f '{ctl}/test-sleep' ] && sleep "$(cat '{ctl}/test-sleep')"
[ $serial = 1 ] && rmdir '{times}/serial-now' 2>/dev/null
rm -f "{times}/running/$me"
bad=''
[ "$me" = slow ] && grep -q 'failing test' ../../tool.txt && bad='test fails ... FAILED'
[ "$me" = gp_y ] && grep -q 'two failing tests' ../../tool.txt && bad='y::breaks --- FAILED'
if [ -n "$bad" ]; then
  echo "$bad"
  echo 'test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'
  exit 101
fi
date +%s > '{times}/test.end'
ran=2
case " $* " in *" --exact "*) ran=0; for a in "$@"; do case "$a" in "$me"::*) ran=$((ran+1)) ;; esac; done ;; esac
out=$((2-ran))
[ "$(cat '{ctl}/short' 2>/dev/null)" = "$me" ] && ran=$((ran-1))
echo "test result: ok. $ran passed; 0 failed; 0 ignored; 0 measured; $out filtered out; finished in 0.00s"
"#,
                ctl = ctl.display(),
                times = times.display(),
                meet_test = meet("test")
            ),
        );
        let locked = c.home.join("bin/locked");
        script(
            &locked.join("cargo"),
            &format!(
                r#"#!/bin/sh
prev=''
for a in "$@"; do [ "$prev" = --target-dir ] && CARGO_TARGET_DIR=$a; prev=$a; done
echo "${{GP_CARGO_LOCK_HELD:-0}} $*" >> '{times}/cargo-calls'
if [ -f "{ctl}/cargo-$1-after" ]; then n=0; while ! grep -q "^[^ ]* $(cat "{ctl}/cargo-$1-after") " '{times}/cargo-calls'; do n=$((n+1)); if [ $n -gt 3000 ]; then : > "{times}/cargo-$1.alone"; break; fi; sleep 0.1; done; fi
if [ "$1" = clippy ] && [ -f '{ctl}/clippy-fails' ]; then echo 'error: a lint says no' >&2; exit 101; fi
if [ "$1" = build ] && [ -f '{ctl}/build-fails' ]; then echo 'error: gp does not build' >&2; exit 101; fi
if [ "$1" = test ]; then
  mkdir -p "$CARGO_TARGET_DIR"
  echo "$* | GP_SLOW_TESTS=${{GP_SLOW_TESTS:-}}" >> "$CARGO_TARGET_DIR/cargo-test-seen"
  case " $* " in
  *" --no-run "*)
    if [ -f '{ctl}/test-build-fails' ]; then echo 'error: a test does not build' >&2; exit 101; fi
    if [ -f '{ctl}/tests-own-gp' ]; then
      mkdir -p "$CARGO_TARGET_DIR/fastdev"
      printf '#!/bin/sh\necho built for the tests\n' > "$CARGO_TARGET_DIR/fastdev/gp"
      chmod +x "$CARGO_TARGET_DIR/fastdev/gp"
    fi
    deps="$CARGO_TARGET_DIR/fastdev/deps"
    mkdir -p "$deps"
    for b in {bins}; do
      pkg=${{b%%:*}}; rest=${{b#*:}}; kind=${{rest%%:*}}; name=${{rest#*:}}
      cp '{ctl}/test-binary' "$deps/$name-0a1b"
      printf '{{"reason":"compiler-artifact","manifest_path":"%s/crates/%s/Cargo.toml","target":{{"kind":["%s"],"name":"%s"}},"profile":{{"test":true}},"executable":"%s"}}\n' "$(pwd -P)" "$pkg" "$kind" "$name" "$deps/$name-0a1b"
    done
    echo '{{"reason":"compiler-artifact","target":{{"kind":["bin"],"name":"gp"}},"profile":{{"test":false}},"executable":"/no/such/gp"}}'
    echo '    Finished `fastdev` profile' >&2
    exit 0 ;;
  *" --tests "*)
    deps="$CARGO_TARGET_DIR/fastdev/deps"
    hand() {{ (cd "crates/$1" && CARGO_PKG_NAME="$1" python3 -I -B '{runner}' --record "$2" --quiet) || exit 1; }}
    for b in {bins}; do
      pkg=${{b%%:*}}; name=${{b##*:}}
      hand "$pkg" "$deps/$name-0a1b"
    done
    [ -f '{ctl}/unlisted' ] && hand gp-x "$deps/hidden-0a1b"
    exit 0 ;;
  *" --doc "*)
    echo "doctests|${{GP_SLOW_TESTS:-}}|${{GP_GAMES_DIR:-}}|$(pwd -P)|" >> '{times}/ran'
    exit 0 ;;
  esac
  echo 'the stand-in cargo runs no tests itself' >&2
  exit 2
fi
if [ "$1" = fmt ] && grep -q 'bad format' tool.txt; then echo 'Diff in src/lib.rs at line 1:'; exit 1; fi
[ "$1" = build ] || exit 0
mkdir -p "$CARGO_TARGET_DIR/fastdev"
out="$CARGO_TARGET_DIR/fastdev/gp"
printf '#!/bin/sh\necho built in %s\n' "$(pwd -P)" > "$out.new"
chmod +x "$out.new"
mv "$out.new" "$out"
"#,
                ctl = ctl.display(),
                times = times.display(),
                bins = RIG_BINARIES.join(" "),
                runner = root.join("logs/test-binaries.py").display(),
            ),
        );
        // just check: `ctl/just-fails` fails it 0.2 s after `ctl/meet`'s
        // wait, if that is on; `ctl/just-sleep` holds it.
        script(
            &locked.join("just"),
            &format!(
                r#"#!/bin/sh
printf 'GP_GATE_RUNS_TESTS=%s\nGP_GATE_RUN=%s\n' "${{GP_GATE_RUNS_TESTS:-}}" "${{GP_GATE_RUN:-}}" > "$CARGO_TARGET_DIR/just-seen"
"$CARGO_TARGET_DIR/fastdev/gp" > '{times}/just-gp'
printf '%s\n' "${{GP_CLIPPY_TARGET_DIR:-}}" > '{times}/just-clippy-target'
date +%s > '{times}/just.start'
{meet_just}
if [ -f '{ctl}/just-fails' ]; then sleep 0.2; echo 'check-step: clippy 0.2 s (failed)'; exit 1; fi
[ -f '{ctl}/just-sleep' ] && sleep "$(cat '{ctl}/just-sleep')"
echo 'check-step: fmt 0.4 s'
echo 'check-step: baseline-mosshop 1.5 s'
date +%s > '{times}/just.end'
"#,
                ctl = ctl.display(),
                times = times.display(),
                meet_just = meet("just")
            ),
        );
        c
    }

    /// Turns on one of the rig's switches (see [`gate_rig`]).
    fn switch(c: &Cx, name: &str, value: &str) {
        fs::write(c.repo.parent().unwrap().join("ctl").join(name), value).unwrap();
    }

    fn stamp(c: &Cx, name: &str) -> Option<String> {
        fs::read_to_string(c.repo.parent().unwrap().join("times").join(name)).ok()
    }

    /// A patch to `file` in the rig's repo, written as `git diff` writes it.
    fn patch_of(c: &Cx, file: &str, text: &str) -> Patch {
        fs::write(c.repo.join(file), text).unwrap();
        let o = Command::new("git")
            .arg("-C")
            .arg(&c.repo)
            .arg("diff")
            .output()
            .unwrap();
        git_in(&c.repo, &["checkout", "--", "."]);
        let f = c.repo.parent().unwrap().join("fix.patch");
        fs::write(&f, &o.stdout).unwrap();
        Patch {
            diff: f,
            message: Some("a patch".into()),
            author: None,
            date: None,
        }
    }

    fn gate(c: &Cx, patch: &Patch, dry_run: bool) -> Outcome {
        let a = ToolGateArgs {
            patch: patch.diff.clone(),
            message: None,
            onto: Some("main".into()),
            home: None,
            removes_test: Vec::new(),
            batch: Vec::new(),
            dry_run,
        };
        tries(c, &a, patch).unwrap()
    }

    /// A run of a batch is refused while a worker on another row of it is
    /// live (row batch-rows-hand-in): by --batch, or by the batch of the
    /// caller's own step's row. Its own worker, other batches and ended
    /// workers don't hold it.
    #[test]
    fn a_batch_is_not_gated_while_a_worker_of_it_is_live() {
        let t = tempfile::tempdir().unwrap();
        let h = t.path();
        let q = h.join("mechanics").join("rooftop");
        fs::create_dir_all(&q).unwrap();
        fs::write(
            q.join("queue.json"),
            json!([
                {"mechanic": "tip-money", "status": "agent working", "batch": "night-run"},
                {"mechanic": "awning", "status": "agent working", "batch": "night-run"},
                {"mechanic": "chimney", "status": "agent working", "batch": "day-run"},
            ])
            .to_string(),
        )
        .unwrap();
        let w = gp_mcp::steps::workers_dir(h);
        fs::create_dir_all(&w).unwrap();
        let worker = |id: &str, row: &str, state: &str| {
            fs::write(
                w.join(format!("{id}.json")),
                json!({"state": state, "pid": std::process::id(), "started_ms": 1,
                    "step": {"id": id, "touches": [format!("row:rooftop/{row}")]}})
                .to_string(),
            )
            .unwrap();
        };
        worker("s000000000001", "tip-money", "working");
        worker("s000000000002", "awning", "working");
        worker("s000000000003", "chimney", "working");
        let night = vec!["night-run".to_owned()];
        let why = batch_refusal(h, &night, None).expect("refused");
        assert!(
            why.contains("batch night-run is still being built"),
            "{why}"
        );
        assert!(why.contains("gp loop hand-in"), "{why}");
        // A worker's own row's batch, with no --batch: the other row's
        // worker holds it, its own doesn't.
        let why = batch_refusal(h, &[], Some("s000000000001")).expect("refused");
        assert!(why.contains("rooftop/awning"), "{why}");
        assert!(!why.contains("rooftop/tip-money"), "{why}");
        assert!(batch_refusal(h, &[], None).is_none());
        assert!(batch_refusal(h, &["dusk-run".to_owned()], None).is_none());
        // The batch built: its workers ended, the gate runs.
        worker("s000000000001", "tip-money", "done");
        worker("s000000000002", "awning", "done");
        assert!(batch_refusal(h, &night, None).is_none());
        // Refused before the lock, as a failed phase of its own.
        let a = ToolGateArgs {
            patch: h.join("x.patch"),
            message: None,
            onto: None,
            home: None,
            removes_test: Vec::new(),
            batch: night,
            dry_run: true,
        };
        let o = fail_before_the_lock(&a, "batch", "batch night-run is still being built");
        assert_eq!((o.exit, o.json["phase"].clone()), (1, json!("batch")));
        assert!(o.text.starts_with("FAIL (batch): "), "{}", o.text);
    }

    /// Issue 51, through the gate: a patch that takes a test out fails in
    /// the tests phase before anything is built, names the test and the
    /// flag, and passes once it is named, saying its card waits for the
    /// person.
    #[test]
    fn a_patch_that_removes_a_test_fails_until_it_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "crates/gp-x/tests/slow.rs", "fn a_slow_one() {}\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        let why = o.json["why"].as_str().unwrap();
        assert!(why.contains("removes the test a_slow_one"), "{why}");
        assert!(why.contains("--removes-test a_slow_one"), "{why}");
        let steps = fs::read_to_string(dir.path().join("steps.jsonl")).unwrap();
        assert!(!steps.contains(r#""step":"build""#), "{steps}");
        let named = ToolGateArgs {
            patch: patch.diff.clone(),
            message: None,
            onto: Some("main".into()),
            home: None,
            dry_run: true,
            removes_test: vec!["a_slow_one".into()],
            batch: Vec::new(),
        };
        let o = tries(&c, &named, &patch).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.contains("its card waits for the person's yes"),
            "{}",
            o.text
        );
    }

    /// The real name check (scripts/check/no-game-names.sh) fails on an old
    /// game's disassembly name and on its hooks' prefix, which aren't a
    /// ported game's folder, and passes a file with neither (row
    /// old-disassembly-names-in-tests). The words are built here from parts,
    /// so this file doesn't trip the check itself.
    #[test]
    fn the_name_check_finds_old_disassembly_names() {
        let old = concat!("sm", "b");
        let check = |body: &str| -> (i32, String) {
            let dir = tempfile::tempdir().unwrap();
            let at = dir.path().join("scripts/check/no-game-names.sh");
            script(&at, include_str!("../../../scripts/check/no-game-names.sh"));
            fs::create_dir_all(dir.path().join("crates/gp-x/src")).unwrap();
            fs::write(dir.path().join("crates/gp-x/src/lib.rs"), body).unwrap();
            git_in(dir.path(), &["init", "-q", "-b", "main"]);
            let o = Command::new("bash")
                .arg(&at)
                .env_remove("GP_GAMES_DIR")
                .output()
                .unwrap();
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (o.status.code().unwrap_or(-1), text)
        };
        for body in [
            format!("// Cited as {old}dis@7e8e9777.\n"),
            format!("// At {}DIS.ASM:12.\n", old.to_uppercase()),
            format!("// The hook {old}_crow keeps it.\n"),
        ] {
            let (rc, text) = check(&body);
            assert_eq!(rc, 1, "{body}: {text}");
            assert!(text.contains("crates/gp-x/src/lib.rs:1:"), "{text}");
        }
        let (rc, text) = check("// Cited as rooftopdis@7e8e9777, hook rooftop_crow.\n");
        assert_eq!(rc, 0, "{text}");
    }

    /// The owner, 2026-12-01 (GitHub issue 85): the slow tests run before
    /// a push or a release, in gp tool preflight, not in the gate.
    /// docs/gate.md and docs/workers.md said the gate ran them, with
    /// GP_SLOW_TESTS=1; the gate's own line and both docs now say where
    /// they do run.
    #[test]
    fn the_gate_and_its_docs_say_where_the_slow_tests_run() {
        let line = left_out_line(7);
        assert!(line.contains("the 7 slow tests are left to gp tool preflight"));
        assert!(!line.contains("CI"), "{line}");
        let gate = include_str!("../../../docs/gate.md");
        assert!(!gate.contains("with the slow tests on (`GP_SLOW_TESTS=1`)"));
        assert!(gate.contains("with the slow tests off (`GP_SLOW_TESTS` unset)"));
        assert!(gate.contains("`gp tool preflight`"));
        assert!(!gate.contains("five lanes"), "just check has two lanes");
        let workers = include_str!("../../../docs/workers.md");
        assert!(!workers.contains("and `gp tool gate` run every test, the slow ones included"));
        assert!(workers.contains("`gp tool gate` runs the rest and leaves the slow ones out"));
    }

    /// The real name check scans the justfile and .github/workflows/ too
    /// (GitHub issue 85: neither was scanned, and both are code every
    /// check and every push reads). A recipe or a workflow line that names
    /// an old game fails with its file and line, by git's search and by
    /// plain grep's (a tree that is no git repository); made-up names
    /// pass. The words are built here from parts, so this file doesn't
    /// trip the check itself.
    #[test]
    fn the_name_check_scans_the_justfile_and_the_workflows() {
        let old = concat!("sm", "b1");
        let check = |file: &str, body: &str, in_git: bool| -> (i32, String) {
            let dir = tempfile::tempdir().unwrap();
            let at = dir.path().join("scripts/check/no-game-names.sh");
            script(&at, include_str!("../../../scripts/check/no-game-names.sh"));
            let f = dir.path().join(file);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(&f, body).unwrap();
            if in_git {
                git_in(dir.path(), &["init", "-q", "-b", "main"]);
            }
            let o = Command::new("bash")
                .arg(&at)
                .env_remove("GP_GAMES_DIR")
                // Outside git's reach, so the plain grep is what runs.
                .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
                .output()
                .unwrap();
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (o.status.code().unwrap_or(-1), text)
        };
        for in_git in [true, false] {
            for file in ["justfile", ".github/workflows/check.yml"] {
                let (rc, text) = check(file, &format!("# first\n# as {old} did it\n"), in_git);
                assert_eq!(rc, 1, "{file} (git {in_git}): {text}");
                assert!(text.contains(&format!("{file}:2:")), "{text}");
                let (rc, text) = check(file, "# as rooftop did it\n", in_git);
                assert_eq!(rc, 0, "{file} (git {in_git}): {text}");
                assert!(
                    text.contains("the justfile and .github/workflows/"),
                    "{text}"
                );
            }
        }
    }

    fn dry_run(c: &Cx, patch: &Patch) -> Outcome {
        gate(c, patch, true)
    }

    /// The name check is the gate's first step after the patch applies: a
    /// patch whose comment cites a row with its game fails in the names
    /// phase with the check's own lines, before fmt and the build; one that
    /// cites none goes on to them. The rig's check is a stand-in that
    /// fails on `rooftop/`, a made-up game's row cited with its game.
    #[test]
    fn the_name_check_runs_first_and_fails_before_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        script(
            &c.repo.join("scripts/check/no-game-names.sh"),
            "#!/bin/bash\nif git grep -nI 'rooftop/' -- crates; then echo 'no-game-names: the tools name a ported game' >&2; exit 1; fi\necho 'no-game-names: none'\n",
        );
        git_in(&c.repo, &["add", "-A"]);
        git_in(&c.repo, &["commit", "-q", "-m", "the name check"]);
        let step_names = || -> Vec<String> {
            fs::read_to_string(dir.path().join("steps.jsonl"))
                .unwrap()
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap()["step"].to_string())
                .collect()
        };

        let cited = patch_of(
            &c,
            "crates/gp-x/tests/slow.rs",
            "// As rooftop/a-row asked.\n#[test]\nfn a_slow_one() {\n    if gp_arcade::skip_slow_test() {\n        return;\n    }\n}\n",
        );
        let o = dry_run(&c, &cited);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "names", "{}", o.text);
        let why = o.json["why"].as_str().unwrap();
        assert!(why.contains("rooftop/a-row"), "{why}");
        assert!(why.contains("the tools name a ported game"), "{why}");
        let steps = step_names();
        assert!(steps.contains(&r#""names""#.to_owned()), "{steps:?}");
        for not in [r#""fmt""#, r#""build""#] {
            assert!(!steps.contains(&not.to_owned()), "{not} ran: {steps:?}");
        }

        fs::remove_file(dir.path().join("steps.jsonl")).unwrap();
        let clean = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &clean);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let steps = step_names();
        let at = |s: &str| steps.iter().position(|n| n == s).unwrap();
        assert!(at(r#""names""#) < at(r#""fmt""#), "{steps:?}");
        assert!(at(r#""fmt""#) < at(r#""build""#), "{steps:?}");
    }

    /// The name check knows the games the tools were first written for
    /// (row no-old-game-names): it passes on this repo, and fails on a tree
    /// whose crates/ names one of them, the short name as a word of its
    /// own, but not on a longer word that only starts with its letters.
    /// The names are put together here so this file names none.
    #[test]
    fn no_old_game_names_in_crates() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let run = |tree: &Path| {
            std::process::Command::new("bash")
                .arg(tree.join("scripts/check/no-game-names.sh"))
                .env_remove("GP_GAMES_DIR")
                .output()
                .unwrap()
        };
        let o = run(&root);
        assert!(
            o.status.success(),
            "the repo names an old game:\n{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let check = fs::read_to_string(root.join("scripts/check/no-game-names.sh")).unwrap();
        for (line, named) in [
            (concat!("// as sm", "b1 did it"), true),
            (concat!("// the SM", "B way"), true),
            (concat!("// a sm", "b-music list"), true),
            (concat!("// m", "m2 spawns"), true),
            (concat!("// the sm", "bdis labels"), true),
            ("// as rooftop did it", false),
        ] {
            let t = tempfile::tempdir().unwrap();
            fs::create_dir_all(t.path().join("scripts/check")).unwrap();
            fs::create_dir_all(t.path().join("crates/gp-x/src")).unwrap();
            fs::write(t.path().join("scripts/check/no-game-names.sh"), &check).unwrap();
            fs::write(t.path().join("crates/gp-x/src/lib.rs"), format!("{line}\n")).unwrap();
            let o = run(t.path());
            assert_eq!(
                o.status.code(),
                Some(if named { 1 } else { 0 }),
                "{line}:\n{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
        }
    }

    /// Before the gate touches its tree it checks it can land: git's
    /// index.lock in the tree, or uncommitted edits to the patch's files in
    /// the checkout it lands in, is a FAIL that says it isn't the patch
    /// (`not_the_patch`, so the runner keeps the yes); edits to other files
    /// don't stop it, a dry run doesn't land so edits don't stop it either,
    /// and a failed check is the patch's (issue 45).
    #[test]
    fn a_gate_that_cant_land_says_it_isnt_the_patch() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(o.json["not_the_patch"], Value::Null);

        let lock = PathBuf::from(
            git(
                &c.tree,
                &[
                    "rev-parse",
                    "--path-format=absolute",
                    "--git-path",
                    "index.lock",
                ],
            )
            .unwrap(),
        );
        fs::write(&lock, "").unwrap();
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "ready");
        assert_eq!(o.json["not_the_patch"], true);
        assert!(o.text.contains("index.lock"), "{}", o.text);
        fs::remove_file(&lock).unwrap();

        // The person's checkout has an edit to tool.txt, not committed.
        fs::write(c.repo.join("tool.txt"), "the person's own edit\n").unwrap();
        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "ready");
        assert_eq!(o.json["not_the_patch"], true);
        assert!(o.text.contains("tool.txt"), "{}", o.text);
        assert_eq!(
            o.json["why"].as_str().unwrap().matches("tool.txt").count(),
            1
        );
        assert_eq!(dry_run(&c, &patch).json["verdict"], "PASS");
        git_in(&c.repo, &["checkout", "--", "tool.txt"]);

        // An edit to another file doesn't stop the landing.
        fs::write(c.repo.join("README.md"), "the person's notes\n").unwrap();
        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        git_in(&c.repo, &["checkout", "--", "README.md"]);

        let failing = patch_of(&c, "tool.txt", "a failing test\n");
        let o = dry_run(&c, &failing);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["not_the_patch"], false);
    }

    /// The gate's game check is `just check`'s, through the patched gp: the
    /// gp `just check` runs is the one built from the patched tree. With no
    /// ROM folder and no games checkout the gate passes, and it reads and
    /// makes nothing of a game's: no score homes, no module builds.
    #[test]
    fn the_gate_checks_through_the_patched_gp_with_no_rom_and_no_games() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let tree = fs::canonicalize(&c.tree).unwrap();
        assert_eq!(
            stamp(&c, "just-gp").unwrap().trim(),
            format!("built in {}", tree.display())
        );
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "ctl",
                "fix.patch",
                "home",
                "logs",
                "no-roms",
                "passed",
                "repo",
                "steps.jsonl",
                "target",
                "times",
                "tree"
            ]
        );
        // The home's work folder holds the build lock the gate took for
        // its compiles and nothing else: no module build started.
        let mut work: Vec<String> = fs::read_dir(c.home.join("work"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        work.sort();
        assert_eq!(work, ["build-log.jsonl", "build.lock", "build.lock.who"]);
    }

    /// The names the tests lane gives the rig's test binaries, in cargo's
    /// order, and the doctests' run.
    const RIG_RUNS: [&str; 6] = [
        "gp-x",
        "gp-x.slow",
        "gp-y",
        "gp-y.why",
        "gp-z.wide",
        "doctests",
    ];

    /// The steps of the rig's steps.jsonl, as `(step, ok)`.
    fn steps_of(dir: &Path) -> Vec<(String, bool)> {
        fs::read_to_string(dir.join("steps.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|v| Some((v["step"].as_str()?.to_owned(), v["ok"].as_bool()?)))
            .collect()
    }

    /// The gate's own test run is the whole workspace in the gate's
    /// profile with the slow tests off (they are CI's): built once, then
    /// each test binary cargo built run once as a process of its own, in
    /// its package's folder, and the doctests as one more run (GitHub issue
    /// 117). Each is a step `tests/NAME` with its output kept. A failing
    /// test there fails the gate.
    #[test]
    fn the_gates_test_run_has_every_test_and_a_failure_stops_it() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let seen = fs::read_to_string(c.target.join("cargo-test-seen")).unwrap();
        let runs: Vec<&str> = seen.lines().collect();
        // The gate's own build of the tests before the lanes, then the
        // runner's: its build, cargo asked what it would run, and the
        // doctests.
        assert_eq!(runs.len(), 4, "{seen}");
        assert_eq!(
            runs[0],
            format!(
                "test --target-dir {} --jobs 6 -q --workspace --profile fastdev --no-run | GP_SLOW_TESTS=",
                c.target.display()
            )
        );
        assert_eq!(
            runs[1],
            "test --workspace --profile fastdev --no-run --message-format=json-render-diagnostics | GP_SLOW_TESTS="
        );
        assert!(
            runs[2].starts_with(
                "test -q --workspace --profile fastdev --tests --config target.'cfg(all())'.runner=["
            ) && runs[2].ends_with("\"--record\"] | GP_SLOW_TESTS="),
            "{seen}"
        );
        assert_eq!(
            runs[3],
            "test -q --workspace --profile fastdev --doc | GP_SLOW_TESTS="
        );
        // Each binary once, and nothing else: the gp cargo also built is
        // no test and isn't run.
        let tree = fs::canonicalize(&c.tree).unwrap();
        let mut got = ran(&c);
        got.sort();
        let mut want: Vec<Vec<String>> = [
            ("doctests", "", ""),
            ("gp_x", "crates/gp-x", "gp-x"),
            ("gp_y", "crates/gp-y", "gp-y"),
            ("slow", "crates/gp-x", "gp-x"),
            ("why", "crates/gp-y", "gp-y"),
            ("wide", "crates/gp-z", "gp-z"),
        ]
        .iter()
        .map(|(name, folder, package)| {
            // The doctests run from the tree, a binary from its package.
            let at = match *folder {
                "" => tree.clone(),
                f => tree.join(f),
            };
            let at = at.display().to_string();
            vec![
                name.to_string(),
                String::new(),
                String::new(),
                at,
                package.to_string(),
            ]
        })
        .collect();
        want.sort();
        assert_eq!(
            got, want,
            "each run once, with no slow tests and no games, in the folder and with the variables cargo gave it"
        );
        let steps = steps_of(dir.path());
        for name in RIG_RUNS {
            let step = format!("tests/{name}");
            let n = steps.iter().filter(|(s, ok)| *s == step && *ok).count();
            assert_eq!(n, 1, "one passing step {step}: {steps:?}");
            assert!(
                test_logs(&c).join(format!("{name}.log")).is_file(),
                "{name}'s output is kept"
            );
        }
        assert!(test_logs(&c).join("times.tsv").is_file());
        assert_eq!(
            fs::read_to_string(c.target.join("just-seen")).unwrap(),
            format!("GP_GATE_RUNS_TESTS=1\nGP_GATE_RUN={}\n", std::process::id()),
            "just check leaves the tests to this gate's run, which it names"
        );

        let patch = patch_of(&c, "tool.txt", "a failing test\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        assert!(o.text.contains("cargo test failed (fails)"), "{}", o.text);
    }

    /// Every failing test binary is named, with its tests and its output,
    /// and the others still run to their end: one failure doesn't hide the
    /// next (GitHub issue 117).
    #[test]
    fn every_failing_test_binary_is_named_with_its_output() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "two failing tests\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        let why = o.json["why"].as_str().unwrap();
        // The two fail in the order they end, as the runs line below does.
        assert!(
            why.starts_with("cargo test failed (fails, y::breaks):")
                || why.starts_with("cargo test failed (y::breaks, fails):"),
            "{why}"
        );
        assert!(
            why.contains("tests: 2 of 6 runs failed: gp-x.slow, gp-y")
                || why.contains("tests: 2 of 6 runs failed: gp-y, gp-x.slow"),
            "{why}"
        );
        for said in [
            "tests: gp-x.slow failed (exit 101); the end of its output",
            "tests: gp-y failed (exit 101); the end of its output",
            "test result: FAILED. 1 passed; 1 failed",
        ] {
            assert!(why.contains(said), "{said}: {why}");
        }
        assert!(
            why.contains(&test_logs(&c).join("gp-y.log").display().to_string()),
            "{why}"
        );
        assert_eq!(ran(&c).len(), 6, "every run ran: {:?}", ran(&c));
        let steps = steps_of(dir.path());
        for (name, ok) in [
            ("gp-x", true),
            ("gp-x.slow", false),
            ("gp-y", false),
            ("gp-y.why", true),
            ("gp-z.wide", true),
            ("doctests", true),
        ] {
            assert!(
                steps.contains(&(format!("tests/{name}"), ok)),
                "tests/{name} ok {ok}: {steps:?}"
            );
        }
        assert!(steps.contains(&("lane tests".to_owned(), false)));
    }

    /// Every test runs exactly once, or the lane fails: a binary that runs
    /// fewer tests than it lists (a filter got in), and a binary cargo
    /// would run that its build didn't name as a test.
    #[test]
    fn the_tests_lane_fails_when_it_cant_show_every_test_ran() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        switch(&c, "short", "why");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        assert!(
            o.text.contains(
                "tests: gp-y.why failed (it lists 2 tests and ran 1 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out)"
            ),
            "{}",
            o.text
        );
        fs::remove_file(dir.path().join("ctl/short")).unwrap();
        fs::remove_file(dir.path().join("times/ran")).unwrap();
        switch(&c, "unlisted", "");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        assert!(
            o.text.contains(
                "the test binaries cargo built are not the ones it would run: built and not run none, run and not built ['hidden-0a1b']"
            ),
            "{}",
            o.text
        );
        assert!(ran(&c).is_empty(), "nothing ran: {:?}", ran(&c));
    }

    /// The largest number in the rig's `<times>/at-once`: how many test
    /// runs were going at once, by the binaries' own count.
    fn most_at_once(c: &Cx) -> usize {
        stamp(c, "at-once")
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .max()
            .unwrap_or(0)
    }

    /// The test binaries run side by side, and never more at once than
    /// the bound: with 2, the first waits for a second to start (so run
    /// one after another it would wait alone and say so), and no binary
    /// ever counts more than 2 running. No clock bound.
    #[test]
    fn the_test_binaries_run_side_by_side_up_to_the_bound() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = gate_rig(dir.path());
        c.test_jobs = Some(2);
        switch(&c, "pair", "");
        switch(&c, "test-sleep", "0.3");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(
            stamp(&c, "pair.alone").is_none(),
            "a binary waited 5 min and no other started: they ran one after another"
        );
        assert_eq!(most_at_once(&c), 2, "{:?}", stamp(&c, "at-once"));
        assert_eq!(ran(&c).len(), 6);
    }

    /// A binary named in scripts/check/test-parts.txt runs as parts, each a
    /// process and a step of its own: the tests whose names start as the
    /// file says, and the rest. Together they are every test of the binary
    /// once, each part must run exactly the tests it was given, and a line
    /// that names no test binary fails the lane.
    #[test]
    fn a_test_binary_named_for_parts_runs_as_parts_that_are_every_test_once() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let parts = |text: &str| {
            fs::create_dir_all(c.repo.join("scripts/check")).unwrap();
            fs::write(c.repo.join(TEST_PARTS), text).unwrap();
            git_in(&c.repo, &["add", "-A"]);
            git_in(&c.repo, &["commit", "-q", "-m", "the parts"]);
        };
        // gp-x's test `gp_x::two` in a process of its own, `gp_x::one` in
        // the other; gp-y's prefix fits both its tests, so it runs whole.
        parts("# why\ngp-x gp_x::tw  # the slow one\ngp-y gp_y::\n");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let steps = steps_of(dir.path());
        for (step, there) in [
            ("tests/gp-x.1of2", true),
            ("tests/gp-x.2of2", true),
            ("tests/gp-x", false),
            ("tests/gp-y", true),
            ("tests/gp-x.slow", true),
        ] {
            assert_eq!(
                steps.contains(&(step.to_owned(), true)),
                there,
                "{step}: {steps:?}"
            );
        }
        let runs = |name: &str| ran(&c).iter().filter(|r| r[0] == name).count();
        assert_eq!((runs("gp_x"), runs("gp_y"), runs("slow")), (2, 1, 1));
        let said = fs::read_to_string(lane_log(&c, "tests").with_extension("out")).unwrap();
        assert!(
            said.contains("tests: gp-x runs as 2 parts at once, of 1, 1 of its 2 tests"),
            "{said}"
        );
        assert!(
            said.contains("5 test binaries (6 runs) and the doctests passed"),
            "{said}"
        );
        for part in ["gp-x.1of2", "gp-x.2of2"] {
            assert!(test_logs(&c).join(format!("{part}.log")).is_file());
        }

        // A part that runs fewer tests than it was given fails by name.
        switch(&c, "short", "gp_x");
        let patch = patch_of(&c, "tool.txt", "the tool, said a third time\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        assert!(
            o.text.contains(
                "gp-x.1of2 failed (it was given 1 tests by name, the other parts 1, and ran 0 passed, 0 failed, 0 ignored, 0 measured, 1 filtered out)"
            ),
            "{}",
            o.text
        );
        fs::remove_file(dir.path().join("ctl/short")).unwrap();

        // A name that is no test binary, and a line with no prefix.
        for (text, why) in [
            (
                "gp-q gone::\n",
                "names gp-q, which cargo built no test binary for",
            ),
            (
                "gp-x\n",
                "`gp-x` is not a binary's name, once, and one or more prefixes, each once",
            ),
        ] {
            parts(text);
            let patch = patch_of(&c, "tool.txt", &format!("the tool, {text}"));
            let o = dry_run(&c, &patch);
            assert_eq!(o.json["phase"], "tests", "{}", o.text);
            assert!(o.text.contains(why), "{why}: {}", o.text);
        }
    }

    /// The runner's cut of a binary's tests into parts by the starts of
    /// their names is every name once, whatever the prefixes: a name goes
    /// to the first prefix that fits and else to the last part.
    #[test]
    fn the_parts_of_a_binary_are_its_tests_each_in_exactly_one() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("test-binaries.py");
        fs::write(&script, TEST_BINARIES).unwrap();
        let check = r#"
import importlib.util, itertools, sys
spec = importlib.util.spec_from_file_location("tb", sys.argv[1])
tb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tb)
names = ["a::one", "a::two", "ab::one", "b::one", "b::c::two", "one", "zz"]
prefixes = ["a::", "a", "b::", "b::c::", "one", "q::", ""]
for n in range(0, 4):
    for chosen in itertools.permutations(prefixes, n):
        parts = tb.cut(names, list(chosen))
        assert len(parts) == n + 1, (chosen, parts)
        assert tb.held(parts, names), (chosen, parts)
        for i, part in enumerate(parts[:-1]):
            for name in part:
                assert name.startswith(chosen[i]), (chosen, parts)
                assert not any(name.startswith(p) for p in chosen[:i]), (chosen, parts)
        assert not any(name.startswith(p) for name in parts[-1] for p in chosen), (chosen, parts)
assert tb.cut(names, ["a::", "b::"]) == [["a::one", "a::two"], ["b::one", "b::c::two"], ["ab::one", "one", "zz"]]
print("held")
"#;
        let o = Command::new("python3")
            .args(["-I", "-B", "-c", check])
            .arg(&script)
            .output()
            .unwrap();
        assert!(
            o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "held",
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// The runner's own cut of names into parts (`--split N`, no cargo):
    /// each line `I<tab>NAME` as a part's number and the name.
    fn split_names(
        names: &[String],
        n: usize,
        times: Option<&Path>,
    ) -> std::result::Result<Vec<(usize, String)>, String> {
        let dir = tempfile::tempdir().unwrap();
        let runner = dir.path().join("test-binaries.py");
        fs::write(&runner, TEST_BINARIES).unwrap();
        let mut cmd = Command::new("python3");
        cmd.args(["-I", "-B"])
            .arg(&runner)
            .args(["--split", &n.to_string()]);
        if let Some(t) = times {
            cmd.arg("--times").arg(t);
        }
        let mut child = cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let text: String = names.iter().map(|n| format!("{n}\n")).collect();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        let o = child.wait_with_output().unwrap();
        if !o.status.success() {
            return Err(String::from_utf8_lossy(&o.stderr).into_owned());
        }
        Ok(String::from_utf8(o.stdout)
            .unwrap()
            .lines()
            .map(|l| {
                let (i, name) = l.split_once('\t').unwrap_or_else(|| panic!("{l}"));
                (i.parse().unwrap(), name.to_owned())
            })
            .collect())
    }

    /// The shards of GitHub's tests lane are every run, each in exactly one
    /// (GitHub issue 122): whatever the names, the kept times and the count
    /// of parts, the parts the runner cuts hold each name once and nothing
    /// else, the same for the names in any order, so every runner of one
    /// commit cuts the same parts. Held on the names the repo's kept times
    /// list (scripts/check/test-times.tsv), on those with names the file
    /// has no line for, and with no times at all. With the repo's times
    /// three parts are even to within the fourth-longest run, and the
    /// three longest runs are in three different parts.
    #[test]
    fn the_shards_are_every_test_run_each_in_exactly_one() {
        let times_file = repo_root().join("scripts/check/test-times.tsv");
        let times: Vec<(String, f64)> = fs::read_to_string(&times_file)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let (name, secs) = l.split_once('\t').unwrap_or_else(|| panic!("{l}"));
                (name.to_owned(), secs.parse().unwrap())
            })
            .collect();
        assert!(times.len() > 50, "{} kept times", times.len());
        assert!(times.iter().any(|(n, _)| n == "doctests"));
        let kept: Vec<String> = times.iter().map(|(n, _)| n.clone()).collect();
        let mut more = kept.clone();
        more.extend((0..7).map(|i| format!("gp-new.made_up_{i}")));
        let few: Vec<String> = vec!["gp-a".into(), "gp-b.c".into()];
        for names in [&kept, &more, &few] {
            let want: BTreeSet<&String> = names.iter().collect();
            for with_times in [true, false] {
                let t = with_times.then_some(times_file.as_path());
                for n in 1..=8 {
                    let parts = split_names(names, n, t).unwrap();
                    assert_eq!(parts.len(), names.len(), "{n} parts: a name twice or lost");
                    let got: BTreeSet<&String> = parts.iter().map(|(_, name)| name).collect();
                    assert_eq!(got, want, "{n} parts");
                    assert!(parts.iter().all(|(i, _)| (1..=n).contains(i)), "{n} parts");
                    let mut turned = (*names).clone();
                    turned.reverse();
                    let mut again = split_names(&turned, n, t).unwrap();
                    let mut first = parts.clone();
                    again.sort();
                    first.sort();
                    assert_eq!(first, again, "{n} parts, the names turned round");
                }
            }
        }
        // One part is the whole lane.
        assert!(
            split_names(&kept, 1, Some(&times_file))
                .unwrap()
                .iter()
                .all(|(i, _)| *i == 1)
        );
        // The repo's three parts.
        let secs = |name: &str| times.iter().find(|(n, _)| n == name).unwrap().1;
        let parts = split_names(&kept, 3, Some(&times_file)).unwrap();
        let load = |i: usize| -> f64 {
            parts
                .iter()
                .filter(|(p, _)| *p == i)
                .map(|(_, n)| secs(n))
                .sum()
        };
        let loads = [load(1), load(2), load(3)];
        let mut by_secs: Vec<f64> = times.iter().map(|(_, s)| *s).collect();
        by_secs.sort_by(|a, b| b.total_cmp(a));
        let (most, least) = (
            loads.iter().cloned().fold(f64::MIN, f64::max),
            loads.iter().cloned().fold(f64::MAX, f64::min),
        );
        assert!(most - least <= by_secs[3], "{loads:?}");
        let mut longest = times.clone();
        longest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let of = |name: &str| parts.iter().find(|(_, n)| n == name).unwrap().0;
        let three: BTreeSet<usize> = longest[..3].iter().map(|(n, _)| of(n)).collect();
        assert_eq!(three.len(), 3, "{:?}", &longest[..3]);
        // A name twice and no parts are refused, with nothing cut.
        let twice = vec!["gp-a".to_owned(), "gp-a".to_owned()];
        let why = split_names(&twice, 2, None).unwrap_err();
        assert!(why.contains("a name is there twice"), "{why}");
        let why = split_names(&few, 0, None).unwrap_err();
        assert!(why.contains("no parts"), "{why}");
    }

    /// The runner with `--shard I/N` on the rig's stand-in cargo, run as a
    /// job of GitHub's tests lane runs it: each of the three shards builds
    /// and asks cargo the same, runs its own part, and the three together
    /// run each of the five binaries and the doctests exactly once. Each
    /// shard names the same whole list, and a shard's checks are of its own
    /// runs: one whose binary runs fewer tests than it lists fails, and the
    /// other shards pass. A shard that is no I/N is refused before cargo.
    #[test]
    fn the_shards_together_run_every_test_binary_once() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let runner = dir.path().join("logs/test-binaries.py");
        fs::create_dir_all(runner.parent().unwrap()).unwrap();
        fs::write(&runner, TEST_BINARIES).unwrap();
        let times = dir.path().join("kept.tsv");
        fs::write(
            &times,
            "# made up\ngp-x.slow\t30.0\ndoctests\t20.0\ngp-y\t10.0\n",
        )
        .unwrap();
        let shard = |s: &str| {
            let o = Command::new("python3")
                .args(["-I", "-B"])
                .arg(&runner)
                .arg("--logs")
                .arg(dir.path().join("shard-logs").join(s.replace('/', "-of-")))
                .args(["--profile", PROFILE, "--jobs", "2"])
                .arg("--cargo")
                .arg(c.home.join("bin/locked/cargo"))
                .arg("--times")
                .arg(&times)
                .args(["--shard", s])
                .current_dir(&c.repo)
                .env("CARGO_TARGET_DIR", dir.path().join("shard-target"))
                .env_remove("GP_SLOW_TESTS")
                .env_remove("GP_GAMES_DIR")
                .output()
                .unwrap();
            (
                o.status.code().unwrap_or(-1),
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
            )
        };
        let names = |c: &Cx| -> Vec<String> {
            let mut names: Vec<String> = ran(c).iter().map(|r| r[0].clone()).collect();
            names.sort();
            names
        };
        let mut lists = BTreeSet::new();
        let mut each = Vec::new();
        for s in ["1/3", "2/3", "3/3"] {
            let before = ran(&c).len();
            let (rc, text) = shard(s);
            assert_eq!(rc, 0, "{s}: {text}");
            let line = text
                .lines()
                .find(|l| l.starts_with(&format!("tests: shard {s}: ")))
                .unwrap_or_else(|| panic!("{s}: {text}"));
            assert!(
                line.contains(" of the 6 runs (the whole list is "),
                "{line}"
            );
            lists.insert(
                line.split("the whole list is ")
                    .nth(1)
                    .unwrap()
                    .split(',')
                    .next()
                    .unwrap()
                    .to_owned(),
            );
            each.push(ran(&c).len() - before);
            assert!(text.contains(&format!("(shard {s}; the other shards run the other ")));
        }
        assert_eq!(lists.len(), 1, "{lists:?}");
        // By the made-up times: slow alone and longest, then the doctests,
        // then gp-y, and the three with no time to the lightest part.
        assert_eq!(each, [1, 1, 4]);
        assert_eq!(
            names(&c),
            ["doctests", "gp_x", "gp_y", "slow", "why", "wide"],
            "each run once over the three shards"
        );
        // A shard's own binary that runs one test of its two fails that
        // shard and no other.
        fs::remove_file(dir.path().join("times/ran")).unwrap();
        switch(&c, "short", "slow");
        let (rc, text) = shard("1/3");
        assert_eq!(rc, 1, "{text}");
        assert!(
            text.contains("tests: gp-x.slow failed (it lists 2 tests and ran 1 passed"),
            "{text}"
        );
        let (rc, text) = shard("2/3");
        assert_eq!(rc, 0, "{text}");
        for bad in ["0/3", "4/3", "2", "a/b"] {
            fs::remove_file(dir.path().join("times/ran")).unwrap();
            let seen = dir.path().join("shard-target/cargo-test-seen");
            let before = fs::read_to_string(&seen).unwrap();
            let (rc, text) = shard(bad);
            assert_eq!(rc, 1, "{bad}: {text}");
            assert!(
                text.contains(&format!("--shard {bad} is not I/N with I from 1 to N")),
                "{text}"
            );
            assert_eq!(fs::read_to_string(&seen).unwrap(), before, "{bad}");
            fs::write(dir.path().join("times/ran"), "").unwrap();
        }
    }

    /// The binaries the tree's serial list names never run beside each
    /// other, while the others run beside them; a name there that is no
    /// test binary fails the lane, so the list can't go stale.
    #[test]
    fn the_serial_test_binaries_never_run_beside_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = gate_rig(dir.path());
        c.test_jobs = Some(4);
        let list = |text: &str| {
            fs::create_dir_all(c.repo.join("scripts/check")).unwrap();
            fs::write(c.repo.join(SERIAL_TESTS), text).unwrap();
            git_in(&c.repo, &["add", "-A"]);
            git_in(&c.repo, &["commit", "-q", "-m", "the serial tests"]);
        };
        // The first two in cargo's order, which start together otherwise.
        list("# they share a folder\ngp-x\ngp-x.slow # with a note\n");
        switch(&c, "serial", "gp_x slow");
        switch(&c, "pair", "");
        switch(&c, "test-sleep", "0.3");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(
            stamp(&c, "serial.overlap").is_none(),
            "two serial binaries ran at once"
        );
        assert!(
            stamp(&c, "pair.alone").is_none(),
            "nothing ran beside a serial binary"
        );
        assert_eq!(ran(&c).len(), 6);

        list("gp-x\ngp-q.gone\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        assert!(
            o.text
                .contains("names gp-q.gone, which cargo built no test binary for"),
            "{}",
            o.text
        );
    }

    /// Each step of a gate run leaves a line in steps.jsonl with its
    /// seconds, and `just check`'s own step lines are kept as `check/NAME`.
    #[test]
    fn a_gate_run_leaves_a_line_per_step() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let text = fs::read_to_string(dir.path().join("steps.jsonl")).unwrap();
        let steps: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        for want in [
            "checkout",
            "apply",
            "hook",
            "fmt",
            "build lock",
            "test build",
            "build",
            "lane test build",
            "clippy",
            "lane clippy",
            "compile",
            "lane check",
            "check/fmt",
            "check/baseline-mosshop",
            "test compile",
            "test plan",
            "tests/gp-x",
            "tests/gp-x.slow",
            "tests/gp-y",
            "tests/gp-y.why",
            "tests/gp-z.wide",
            "tests/doctests",
            "lane tests",
            "lanes",
            "commit",
            "try",
        ] {
            let s = steps
                .iter()
                .find(|s| s["step"] == want)
                .unwrap_or_else(|| panic!("no {want} in {text}"));
            assert_eq!(s["ok"], true, "{want}");
            assert!(s["secs"].as_f64().is_some() && s["since_start"].as_f64().is_some());
        }
        for gone in ["tip build", "tip publish", "lane canary"] {
            assert!(!steps.iter().any(|s| s["step"] == gone), "{gone} in {text}");
        }
        let fmt = steps.iter().find(|s| s["step"] == "check/fmt").unwrap();
        assert_eq!(fmt["secs"], 0.4);
        assert_eq!(
            check_steps(
                "x\ncheck-step: clippy 25.0 s\n  check-step: play-web 3 s (failed)\ncheck-step: bad\n"
            ),
            [
                ("clippy".to_owned(), 25.0, true),
                ("play-web".to_owned(), 3.0, false)
            ]
        );
    }

    /// The stand-in cargo's calls in the rig, in the order they started:
    /// whether the caller held the build lock for it, cargo's command, and
    /// the whole line.
    fn cargo_calls(c: &Cx) -> Vec<(bool, String, String)> {
        stamp(c, "cargo-calls")
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (held, rest) = l.split_once(' ')?;
                let sub = rest.split(' ').next()?.to_owned();
                Some((held == "1", sub, rest.to_owned()))
            })
            .collect()
    }

    /// The jobs the gate's compiles get are the locked cargo's count from
    /// free memory, the two that run at once share them and take no more,
    /// and under [`AT_ONCE_JOBS`] nothing runs at once.
    #[test]
    fn the_compiles_share_the_jobs_one_build_would_get() {
        // scripts/cargo/locked.py, jobs_for.
        assert_eq!(jobs_for(31.2, None, None, 18), 10);
        assert_eq!(jobs_for(100.0, None, None, 18), 18);
        assert_eq!(jobs_for(100.0, None, Some("6"), 18), 6);
        assert_eq!(jobs_for(100.0, None, Some("0"), 18), 18);
        assert_eq!(jobs_for(100.0, None, Some("many"), 18), 18);
        assert_eq!(jobs_for(1.0, None, None, 18), 1);
        assert_eq!(jobs_for(0.0, None, None, 18), 1);
        assert_eq!(jobs_for(31.2, Some("4"), None, 18), 7);
        assert_eq!(jobs_for(31.2, Some("x"), None, 18), 10);
        assert_eq!(jobs_for(31.2, Some("0"), None, 18), 10);
        for jobs in 0..=64 {
            match shares(jobs) {
                Some((build, tests)) => {
                    assert!(jobs >= AT_ONCE_JOBS, "{jobs}");
                    assert!(build >= 1 && tests >= build, "{jobs}: {build} and {tests}");
                    assert_eq!(build + tests, jobs, "no more than one build's jobs");
                }
                None => assert!(jobs < AT_ONCE_JOBS, "{jobs}"),
            }
        }
        assert_eq!(shares(11), Some((3, 8)));
        // Free memory as locked.py reads it, on a Mac and on Linux.
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
            Pages free:                               65536.\n\
            Pages active:                            900000.\n\
            Pages inactive:                           65536.\n\
            Pages speculative:                            0.\n\
            Pages wired down:                        500000.\n\
            Pages purgeable:                          65536.\n";
        assert_eq!(vm_stat_gb(vm), 3.0);
        assert_eq!(vm_stat_gb(""), 0.0);
        assert_eq!(
            meminfo_gb("MemTotal:       65536000 kB\nMemAvailable:    8388608 kB\n"),
            Some(8.0)
        );
        assert_eq!(meminfo_gb("MemTotal:       65536000 kB\n"), None);
    }

    /// The gate's compiles are the lanes' own commands, word for word, so
    /// the lanes find them done: `just check`'s build and clippy lines and
    /// the test runner's build.
    #[test]
    fn the_compiles_are_the_commands_the_lanes_run_again() {
        let justfile = fs::read_to_string(repo_root().join("justfile")).unwrap();
        let in_profile = |words: &[&str]| words.join(" ").replace(PROFILE, "{{profile}}");
        let clippy = format!(
            "scripts/check/step.sh clippy cargo clippy {}\n",
            in_profile(&CLIPPY)
        );
        assert!(justfile.contains(&clippy), "{clippy}");
        let build = format!("\nbuild:\n    cargo build {}\n", in_profile(&BUILD));
        assert!(justfile.contains(&build), "{build}");
        let words: Vec<String> = TEST_BUILD
            .iter()
            .filter(|w| **w != "-q")
            .map(|w| match *w {
                PROFILE => "profile".to_owned(),
                w => format!("\"{w}\""),
            })
            .collect();
        let tests = format!("cmd = [cargo, \"test\", {},", words.join(", "));
        assert!(TEST_BINARIES.contains(&tests), "{tests}");
    }

    /// A tree that is checked has its three compiles done before the lanes,
    /// under one hold of the machine's build lock, which the gate waits for
    /// as any build does: the tests and clippy at once, each in its own
    /// folder, and gp after the tests in theirs, with the jobs one build
    /// would get between them. The lanes' own cargo calls come after and
    /// take the lock themselves. With too few jobs for two at once the
    /// three run in turn, each with them all.
    #[test]
    fn a_checked_tree_is_compiled_at_once_under_one_hold_of_the_build_lock() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        // The tests' build ends only once clippy has been called, so
        // clippy's call comes before gp's build, which follows the tests',
        // by that wait and by no clock.
        switch(&c, "cargo-test-after", "clippy");
        let lock_file = || {
            fs::create_dir_all(c.home.join("work")).unwrap();
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(c.home.join("work/build.lock"))
                .unwrap()
        };
        // Another build holds the lock: the gate compiles nothing till it ends.
        let other = lock_file();
        other.lock().unwrap();
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = std::thread::scope(|s| {
            let gate = s.spawn(|| dry_run(&c, &patch));
            let t = std::time::Instant::now();
            while !steps_of(dir.path()).iter().any(|(s, _)| s == "fmt") {
                assert!(t.elapsed().as_secs() < 60, "the gate never got to fmt");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
            assert!(
                !cargo_calls(&c).iter().any(|(_, sub, _)| sub != "fmt"),
                "nothing compiles while another build holds the lock: {:?}",
                cargo_calls(&c)
            );
            other.unlock().unwrap();
            gate.join().unwrap()
        });
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let calls = cargo_calls(&c);
        let held: Vec<&str> = calls
            .iter()
            .filter(|(held, _, _)| *held)
            .map(|(_, _, line)| line.as_str())
            .collect();
        let target = c.target.display().to_string();
        let lints = clippy_target(&c).display().to_string();
        assert_ne!(target, lints);
        let build = format!("build --target-dir {target} --jobs 6 -q --profile fastdev -p gp-cli");
        let clippy = format!(
            "clippy --target-dir {lints} --jobs 3 -q --workspace --all-targets --profile fastdev -- -D warnings"
        );
        let test_build = format!(
            "test --target-dir {target} --jobs 6 -q --workspace --profile fastdev --no-run"
        );
        // The tests' build waited for clippy's call: clippy started beside it,
        // in its own folder, and gp's build, in the tests' folder, after it.
        assert_eq!(held.len(), 3, "{calls:?}");
        assert!(held[..2].contains(&test_build.as_str()), "{held:?}");
        assert!(held[..2].contains(&clippy.as_str()), "{held:?}");
        assert!(
            stamp(&c, "cargo-test.alone").is_none(),
            "the tests' build waited 5 min and clippy was not called beside it"
        );
        assert_eq!(held[2], build);
        // The lanes' own calls came after the three and hold nothing.
        let last_held = calls.iter().rposition(|(held, _, _)| *held).unwrap();
        let after: Vec<&str> = calls[last_held + 1..]
            .iter()
            .map(|(_, sub, _)| sub.as_str())
            .collect();
        assert_eq!(after, ["test", "test", "test"], "{calls:?}");
        assert!(
            calls[..last_held]
                .iter()
                .all(|(held, sub, _)| *held || sub == "fmt"),
            "{calls:?}"
        );
        let steps = steps_of(dir.path());
        let at = |name: &str| {
            steps
                .iter()
                .position(|(s, ok)| s == name && *ok)
                .unwrap_or_else(|| panic!("no passing step {name}: {steps:?}"))
        };
        assert!(at("fmt") < at("build lock"));
        assert!(at("build lock") < at("test build") && at("build lock") < at("clippy"));
        assert!(at("test build") < at("build") && at("build") < at("compile"));
        assert!(at("clippy") < at("compile") && at("compile") < at("test compile"));
        assert!(at("compile") < at("lane check") && at("lane check") < at("lanes"));
        // One gp was built, so nothing is said of two and none is built again.
        assert!(!steps.iter().any(|(s, _)| s == "build again"), "{steps:?}");
        let text = fs::read_to_string(dir.path().join("steps.jsonl")).unwrap();
        assert!(!text.contains("two different gp"), "{text}");
        let waited = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v["step"] == "build lock")
            .unwrap();
        assert!(waited["secs"].as_f64().unwrap() >= 0.5, "{waited}");
        // The lock is free again, and its log has the three compiles.
        let again = lock_file();
        assert!(again.try_lock().is_ok(), "the gate let the lock go");
        again.unlock().unwrap();
        let log = fs::read_to_string(c.home.join("work/build-log.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 3, "{log}");
        assert!(log.contains(&build) && log.contains(&clippy) && log.contains(&test_build));
        // `just check` is told where the gate's clippy was built.
        assert_eq!(stamp(&c, "just-clippy-target").unwrap().trim(), lints);

        // Fewer jobs than two compiles at once take: in turn, each with all.
        let dir = tempfile::tempdir().unwrap();
        let mut c = gate_rig(dir.path());
        c.build_jobs = Some(AT_ONCE_JOBS - 1);
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let calls = cargo_calls(&c);
        let all = format!(" --jobs {} ", AT_ONCE_JOBS - 1);
        let held: Vec<(&str, bool)> = calls
            .iter()
            .filter(|(held, _, _)| *held)
            .map(|(_, sub, line)| (sub.as_str(), line.contains(&all)))
            .collect();
        assert_eq!(
            held,
            [("test", true), ("build", true), ("clippy", true)],
            "{calls:?}"
        );
        assert!(steps_of(dir.path()).contains(&("compile".to_owned(), true)));
    }

    /// Where the tests' build and the build of gp make two different gp in
    /// the one folder, the gate says so, and the gp it leaves for
    /// publishing is `cargo build -p gp-cli`'s: the tests lane's cargo put
    /// its own there again, and gp is built once more after the lanes.
    #[test]
    fn a_gp_the_tests_cargo_left_in_the_build_folder_is_not_the_one_published() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        switch(&c, "tests-own-gp", "");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let tree = fs::canonicalize(&c.tree).unwrap();
        assert_eq!(
            fs::read_to_string(built_gp(&c)).unwrap(),
            format!("#!/bin/sh\necho built in {}\n", tree.display())
        );
        let steps = steps_of(dir.path());
        assert!(
            steps.contains(&("build again".to_owned(), true)),
            "{steps:?}"
        );
        let builds: Vec<bool> = cargo_calls(&c)
            .into_iter()
            .filter(|(_, sub, _)| sub == "build")
            .map(|(held, _, _)| held)
            .collect();
        assert_eq!(
            builds,
            [true, false],
            "under the gate's hold, then on its own"
        );
        let text = fs::read_to_string(dir.path().join("steps.jsonl")).unwrap();
        assert!(text.contains(GP_BUILT_TWICE), "{text}");
        assert!(
            o.text.contains("gp built again after the lanes"),
            "{}",
            o.text
        );
    }

    /// A compile that fails before the lanes fails the gate as its lane
    /// would have: gp's build as build, clippy as `just check`, the tests'
    /// build as tests, each with cargo's words and the files they are kept
    /// in, and no lane runs. The tests' build compiles gp too, so when it
    /// fails gp's build still runs and says whether gp is what is broken.
    #[test]
    fn a_compile_that_fails_is_its_lanes_failure() {
        for (jobs, at_once) in [(9, true), (AT_ONCE_JOBS - 1, false)] {
            for (switch_on, phase, what, said) in [
                (
                    "build-fails",
                    "build",
                    "cargo build failed",
                    "gp does not build",
                ),
                (
                    "clippy-fails",
                    "just check",
                    "cargo clippy failed",
                    "a lint says no",
                ),
                (
                    "test-build-fails",
                    "tests",
                    "cargo test --no-run failed",
                    "a test does not build",
                ),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let mut c = gate_rig(dir.path());
                c.build_jobs = Some(jobs);
                switch(&c, switch_on, "");
                let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
                let o = dry_run(&c, &patch);
                let hint = format!("{switch_on}, at once {at_once}: {}", o.text);
                assert_eq!(o.json["verdict"], "FAIL", "{hint}");
                assert_eq!(o.json["phase"], phase, "{hint}");
                let why = o.json["why"].as_str().unwrap();
                assert!(why.starts_with(what) && why.contains(said), "{hint}");
                assert!(why.contains(KEPT_IN), "{hint}");
                let steps = steps_of(dir.path());
                assert!(steps.contains(&("compile".to_owned(), false)), "{steps:?}");
                assert!(
                    !steps.iter().any(|(s, _)| s == "lanes" || s == "lane check"),
                    "no lane ran: {steps:?}"
                );
                assert!(
                    !cargo_calls(&c)
                        .iter()
                        .any(|(held, sub, _)| !held && sub != "fmt"),
                    "{:?}",
                    cargo_calls(&c)
                );
                // gp's build said which it was: it ran after the tests'
                // build, also when that one failed.
                if switch_on != "clippy-fails" {
                    let subs: Vec<String> = cargo_calls(&c)
                        .into_iter()
                        .filter(|(_, sub, _)| sub == "test" || sub == "build")
                        .map(|(_, sub, _)| sub)
                        .collect();
                    assert_eq!(subs, ["test", "build"], "{hint}");
                }
            }
        }
    }

    /// A patch cargo fmt refuses fails at "fmt" before anything is built
    /// or tested; a tool missing from PATH fails before the tip is touched.
    #[test]
    fn fmt_and_the_tools_fail_first() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "bad format\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "fmt", "{}", o.text);
        assert!(
            o.json["why"]
                .as_str()
                .unwrap()
                .starts_with("cargo fmt would change src/lib.rs: run cargo fmt --all"),
            "the first line names the files: {}",
            o.text
        );
        assert!(o.text.contains("Diff in src/lib.rs"), "{}", o.text);
        assert!(!c.target.join("cargo-test-seen").exists());
        let steps = fs::read_to_string(dir.path().join("steps.jsonl")).unwrap();
        assert!(
            !steps.contains(r#""step":"build""#),
            "the patch wasn't built: {steps}"
        );

        let mut c = c;
        c.tools = &["just", "no-such-tool-here"];
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "preflight", "{}", o.text);
        assert!(
            o.text.contains("needs no-such-tool-here on PATH"),
            "{}",
            o.text
        );
    }

    /// rustfmt's two ways of naming a file, absolute in the tree or not,
    /// each named once, as a path in the tree.
    #[test]
    fn a_fmt_failure_names_each_file_once_in_the_tree() {
        let all = "Diff in /t/tree/crates/a/src/lib.rs at line 3:\n-x\n+y\n\
            Diff in /t/tree/crates/a/src/lib.rs at line 9:\n\
            Diff in /t/tree/crates/b/src/main.rs:12:\n\
            Diff in other.rs at line 1:\n";
        let why = fmt_why(Path::new("/t/tree"), all, "the tail");
        assert_eq!(
            why,
            "cargo fmt would change crates/a/src/lib.rs, crates/b/src/main.rs, other.rs: run cargo fmt --all in your worktree and make the patch again\nthe tail"
        );
        assert_eq!(
            fmt_why(Path::new("/t"), "error: no rustfmt", "the tail"),
            "the tail"
        );
    }

    /// The gate after a yes lands a tree its dry run passed without running
    /// just check and the tests again, and says so; the same patch on a tip
    /// that moved is another tree, and is checked.
    #[test]
    fn a_yes_after_a_passing_dry_run_lands_without_checking_again() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let lanes = || {
            fs::read_to_string(dir.path().join("steps.jsonl"))
                .unwrap()
                .lines()
                .filter(|l| l.contains(r#""step":"lane check""#))
                .count()
        };
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(o.text.contains("this pass is kept"), "{}", o.text);
        assert_eq!(lanes(), 1);

        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(o.text.contains("not checked again"), "{}", o.text);
        assert_eq!(lanes(), 1, "just check and the tests ran once");
        let commit = o.json["commit"].as_str().unwrap();
        assert_eq!(git(&c.repo, &["rev-parse", "main"]).unwrap(), commit);
        assert!(
            c.home
                .join("bin")
                .join(format!("gp-{}", &commit[..12]))
                .is_file(),
            "the build is published"
        );

        let patch = patch_of(&c, "tool.txt", "the tool, said a third way\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(lanes(), 2);
        fs::write(c.repo.join("README.md"), "the tool, moved on\n").unwrap();
        git_in(&c.repo, &["commit", "-q", "-am", "the tip moves"]);
        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(!o.text.contains("not checked again"), "{}", o.text);
        assert_eq!(lanes(), 3, "the moved tip is checked again");
    }

    /// A caller's CARGO_INCREMENTAL doesn't reach the gate's builds.
    #[test]
    fn the_gates_builds_drop_a_callers_incremental_switch() {
        let mut cmd = Command::new("cargo");
        cmd.env("CARGO_INCREMENTAL", "0");
        gate_env(&mut cmd);
        let envs: Vec<_> = cmd.get_envs().collect();
        for k in ["CARGO_INCREMENTAL", "CARGO_PROFILE_FASTDEV_INCREMENTAL"] {
            assert!(
                envs.contains(&(std::ffi::OsStr::new(k), None)),
                "{k}: {envs:?}"
            );
        }
        let c = cx(Path::new("/nowhere"));
        let envs: Vec<_> = cargo(&c)
            .get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(ToOwned::to_owned)))
            .collect();
        assert!(
            envs.contains(&("CARGO_INCREMENTAL".into(), None)),
            "{envs:?}"
        );
    }

    /// Files a step writes under the parts cargo watches are named, and
    /// older files and target/ are not.
    #[test]
    fn the_files_a_check_changed_are_named() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path();
        git_in(t, &["init", "-q"]);
        fs::create_dir_all(t.join("crates/a/src")).unwrap();
        fs::create_dir_all(t.join("crates/a/target")).unwrap();
        fs::write(t.join("crates/a/src/lib.rs"), "old").unwrap();
        set_time(&t.join("crates/a/src/lib.rs"), 1000);
        let since = SystemTime::now() - Duration::from_secs(5);
        fs::write(t.join("crates/a/src/new.rs"), "x").unwrap();
        fs::write(t.join("crates/a/target/out"), "x").unwrap();
        fs::write(t.join("Cargo.lock"), "x").unwrap();
        assert_eq!(
            changed_since(t, since),
            ["Cargo.lock", "crates/a/src/new.rs"]
        );
    }

    /// just check and the tests run at once: each lane waits for the other
    /// to start (`ctl/meet`), so run one after the other the first would
    /// wait alone and say so. No clock bound: a loaded machine makes them
    /// slower, not apart.
    #[test]
    fn lanes_run_at_the_same_time() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        switch(&c, "meet", "");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        for n in ["just.start", "test.start", "just.end", "test.end"] {
            assert!(stamp(&c, n).is_some(), "{n}: the lane didn't run through");
        }
        for n in ["just", "test"] {
            assert!(
                stamp(&c, &format!("{n}.alone")).is_none(),
                "{n} waited 5 min and the other lane didn't start: they ran one after the other"
            );
        }
    }

    /// Fails if a lane of a test with `ctl/meet` on waited alone: then the
    /// other lane had not started when this one went on, and the test's
    /// order did not hold.
    fn lanes_met(c: &Cx) {
        for n in ["just", "test"] {
            assert!(
                stamp(c, &format!("{n}.alone")).is_none(),
                "{n} waited 5 min and the other lane didn't start"
            );
        }
    }

    /// A lane that fails stops the other: just check fails once a test
    /// binary runs, and the test runs that had started are gone when the
    /// gate ends. The order is held by `ctl/meet` and by no clock: just
    /// check waits for a test binary's start stamp before it fails, so
    /// there is always a started test run to stop, also on a machine where
    /// the tests lane is slow to start (GitHub issue 126). Not stopped, a
    /// test binary would sleep its 10 min and write test.end, which is far
    /// longer than a gate takes to stop a lane and bounds nothing else.
    #[test]
    fn the_first_failing_lane_stops_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        switch(&c, "meet", "");
        switch(&c, "just-fails", "");
        switch(&c, "test-sleep", "600");
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "FAIL", "{}", o.text);
        assert_eq!(o.json["phase"], "just check", "{}", o.text);
        lanes_met(&c);
        assert!(stamp(&c, "test.end").is_none(), "the tests were stopped");
        // Every test binary that started wrote its process ID before the
        // start stamp just check waited for, so there is at least one.
        let pids = stamp(&c, "test.pids").expect("a test binary had started");
        let pids: Vec<&str> = pids.split_whitespace().collect();
        assert!(!pids.is_empty(), "a test binary had started");
        // The gate waits for the lane's first process and signals the rest
        // of its group, so a test binary may take a moment more to end. The
        // 2 min are for that moment on a busy machine.
        let t = std::time::Instant::now();
        for pid in pids {
            let alive = || {
                Command::new("kill")
                    .args(["-0", pid])
                    .stderr(Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            };
            while alive() {
                assert!(t.elapsed().as_secs() < 120, "the test run {pid} lives");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }

    /// A failing test stops just check. The order is held by `ctl/meet`
    /// and by no clock: the failing test binary waits for just check to
    /// have started before it fails, so there is a running just check to
    /// stop. Not stopped, just check would sleep its 10 min and write
    /// just.end. With a sleep of 30 s the test failed on a busy machine
    /// (GitHub issue 126): the tests lane took longer than that to reach
    /// its failing binary, so just check had ended by itself.
    #[test]
    fn a_failing_test_stops_check_early() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        switch(&c, "meet", "");
        switch(&c, "just-sleep", "600");
        let patch = patch_of(&c, "tool.txt", "a failing test\n");
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["phase"], "tests", "{}", o.text);
        lanes_met(&c);
        assert!(stamp(&c, "just.start").is_some(), "just check had started");
        assert!(stamp(&c, "just.end").is_none(), "just check was stopped");
    }

    /// archive-keeps-a-tools-rows-landed-commit: a tool gate card that
    /// landed was kept as passed (its JSON had no `landed`), so its row went
    /// to the archive with no landed commit. A landing's JSON, read as the
    /// runner reads a card's run, is landed with the commit on main in its
    /// lines (crate::mechanic::archive::commit_of); a dry run's is passed
    /// and names none.
    #[test]
    fn a_landing_reads_as_landed_on_its_card_with_its_commit() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let card = |o: &Outcome| {
            gp_mcp::asks::outcome(Some(o.exit == 0), o.json.to_string().as_bytes(), b"")
        };

        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(o.json["landed"], Value::Null);
        let (state, lines) = card(&o);
        assert_eq!(state, "passed");
        assert_eq!(crate::mechanic::archive::commit_of(&json!(lines)), None);

        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let commit = git(&c.repo, &["rev-parse", "main"]).unwrap();
        assert_eq!(o.json["landed"], json!(commit));
        let (state, lines) = card(&o);
        assert_eq!(state, "landed", "{lines:?}");
        assert_eq!(
            crate::mechanic::archive::commit_of(&json!(lines)).as_deref(),
            Some(commit.as_str()),
            "{lines:?}"
        );
    }

    /// A landing moves the branch to the commit the try made and publishes
    /// that build as the gp of the commit; a dry run lands and publishes
    /// nothing.
    #[test]
    fn a_landing_lands_and_publishes_the_patched_build() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let patch = patch_of(&c, "tool.txt", "the tool, said again\n");
        let tip = git(&c.repo, &["rev-parse", "main"]).unwrap();
        let o = dry_run(&c, &patch);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(git(&c.repo, &["rev-parse", "main"]).unwrap(), tip);
        assert!(
            !c.home.join("bin/gp").exists(),
            "a dry run publishes nothing"
        );

        let o = gate(&c, &patch, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let commit = o.json["commit"].as_str().unwrap();
        assert_eq!(git(&c.repo, &["rev-parse", "main"]).unwrap(), commit);
        let published = c.home.join("bin").join(format!("gp-{}", &commit[..12]));
        assert_eq!(
            fs::read(&published).unwrap(),
            fs::read(built_gp(&c)).unwrap()
        );
        assert!(
            o.text.contains(&format!("PASS: landed {commit} on main")),
            "{}",
            o.text
        );
    }

    /// A landing publishes the page's files beside the build, and a dry
    /// run after it, which leaves its patch's page in the gate's tree,
    /// leaves the published page as the landing left it: what gp serve
    /// reads (crate::repo::page_files) changes only when a landing
    /// publishes.
    #[test]
    fn a_dry_run_leaves_the_published_page_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        fs::create_dir_all(c.repo.join("mechanic")).unwrap();
        fs::write(c.repo.join("mechanic/screen.js"), "the page\n").unwrap();
        git_in(&c.repo, &["add", "-A"]);
        git_in(&c.repo, &["commit", "-q", "-m", "the page"]);

        let landed = patch_of(&c, "mechanic/screen.js", "the landed page\n");
        let o = gate(&c, &landed, false);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        let commit = o.json["commit"].as_str().unwrap();
        let build = c.home.join("bin").join(format!("gp-{}", &commit[..12]));
        let pages = crate::repo::pages_beside(&build);
        let pages = pages.expect("the page published with the build");
        let js = pages.join("mechanic/screen.js");
        let served = || fs::read_to_string(&js).unwrap();
        assert_eq!(served(), "the landed page\n");

        let tried = patch_of(&c, "mechanic/screen.js", "a page that may never land\n");
        let o = dry_run(&c, &tried);
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(crate::repo::pages_beside(&build), Some(pages.clone()));
        assert_eq!(
            served(),
            "the landed page\n",
            "a dry run leaves the published page alone"
        );
    }

    /// A patch of the rig as a batch item, its diff kept under `name`.
    fn item_of(c: &Cx, file: &str, text: &str, name: &str) -> Item {
        let p = patch_of(c, file, text);
        let kept = c.repo.parent().unwrap().join(name);
        fs::rename(&p.diff, &kept).unwrap();
        Item {
            patch: Patch {
                diff: kept,
                message: None,
                ..p
            },
            message: format!("{name} by the batch"),
            shown: name.into(),
            ticket: None,
            from: "hand".into(),
            removes: Vec::new(),
        }
    }

    /// A batch lands each patch as a commit of its own after one build
    /// and one run of the checks; a patch that doesn't apply beside the
    /// others is left out and the rest land.
    #[test]
    fn a_batch_lands_its_patches_in_one_run_and_leaves_out_one_that_doesnt_apply() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let tip = git(&c.repo, &["rev-parse", "main"]).unwrap();
        let items = [
            item_of(&c, "tool.txt", "the tool, said again\n", "a.patch"),
            item_of(&c, "README.md", "the tool, read me\n", "b.patch"),
            item_of(&c, "tool.txt", "the tool, said otherwise\n", "c.patch"),
        ];
        let (o, dropped) = tries_of(&c, false, &items).unwrap();
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(dropped.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [2]);
        assert!(o.text.contains("c.patch is left out"), "{}", o.text);
        let log = git(&c.repo, &["log", "--format=%s", &format!("{tip}..main")]).unwrap();
        assert_eq!(log, "b.patch by the batch\na.patch by the batch");
        let tests = fs::read_to_string(c.target.join("cargo-test-seen")).unwrap();
        let builds = tests
            .lines()
            .filter(|l| l.contains("--message-format"))
            .count();
        assert_eq!(builds, 1, "one build of the tests for the batch: {tests}");
    }

    /// A batch that lands answers the gate it took in with its landing; one
    /// that fails gives the other gate's patch back to gate itself and
    /// lands this gate's own alone.
    #[test]
    fn a_failed_batch_gives_the_others_back_and_lands_its_own_alone() {
        let dir = tempfile::tempdir().unwrap();
        let c = gate_rig(dir.path());
        let queue_home = dir.path().join("gate-home");
        fs::create_dir_all(&queue_home).unwrap();
        let req = |shown: &str| crate::gate_queue::Request {
            patch: PathBuf::new(),
            shown: shown.into(),
            message: None,
            repo: c.repo.join(".git"),
            game: String::new(),
            onto: "main".into(),
            run: TOOL_RUN.into(),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            from: String::new(),
        };
        let a = |p: &Item| ToolGateArgs {
            patch: p.patch.diff.clone(),
            message: Some(p.message.clone()),
            onto: Some("main".into()),
            home: None,
            removes_test: Vec::new(),
            batch: Vec::new(),
            dry_run: false,
        };
        let round = |own: Item, other: Item| {
            let me =
                crate::gate_queue::Ticket::enter(&queue_home, req("own"), &own.patch.diff).unwrap();
            let them =
                crate::gate_queue::Ticket::enter(&queue_home, req("other"), &other.patch.diff)
                    .unwrap();
            let (name, _) = me.claim().pop().unwrap();
            let args = a(&own);
            let other = Item {
                ticket: Some(name),
                ..other
            };
            let o = batch(&c, &args, Some(&me), vec![own, other]).unwrap();
            (o, them.result())
        };

        let tip = git(&c.repo, &["rev-parse", "main"]).unwrap();
        let (o, theirs) = round(
            item_of(&c, "tool.txt", "the tool, said again\n", "a.patch"),
            item_of(&c, "README.md", "the tool, read me\n", "b.patch"),
        );
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert_eq!(theirs.unwrap().json["commit"], o.json["commit"]);
        let log = git(&c.repo, &["log", "--format=%s", &format!("{tip}..main")]).unwrap();
        assert_eq!(log.lines().count(), 2, "{log}");

        let tip = git(&c.repo, &["rev-parse", "main"]).unwrap();
        let (o, theirs) = round(
            item_of(&c, "README.md", "the tool, read me again\n", "c.patch"),
            item_of(&c, "tool.txt", "a failing test\n", "d.patch"),
        );
        assert_eq!(o.json["verdict"], "PASS", "{}", o.text);
        assert!(o.text.contains("the batch of 2 failed"), "{}", o.text);
        assert!(theirs.is_none(), "the other gate gates its patch itself");
        let log = git(&c.repo, &["log", "--format=%s", &format!("{tip}..main")]).unwrap();
        assert_eq!(log, "c.patch by the batch");
    }

    /// A slow test is the `fn` above its switch line; a mention of the
    /// switch in a comment is not one.
    #[test]
    fn the_slow_tests_are_read_from_their_switch_lines() {
        let text = "/// Start with `if gp_arcade::skip_slow_test() { return; }`.\n\
            pub fn skip_slow_test() -> bool {\n    true\n}\n\
            mod tests {\n    #[test]\n    fn long_one() {\n        if gp_arcade::skip_slow_test() {\n            return;\n        }\n    }\n\
            #[test]\n    fn quick_one() {}\n}\n\
            #[test]\nfn other_long1() {\n    if skip_slow_test() {\n        return;\n    }\n}\n";
        assert_eq!(slow_in(text), ["long_one", "other_long1"]);
    }

    /// A patch that doesn't apply to the branch's tip is refused before
    /// the lock, with nothing touched; one that applies goes on to the lock.
    #[test]
    fn a_patch_that_doesnt_apply_is_refused_before_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let run = |args: &[&str]| {
            let o = Command::new("git")
                .current_dir(repo)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t.invalid")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t.invalid")
                .output()
                .unwrap();
            assert!(o.status.success(), "git {args:?}");
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        run(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("a.txt"), "one\n").unwrap();
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", "one"]);
        fs::write(repo.join("a.txt"), "two\n").unwrap();
        let good = dir.path().join("good.patch");
        fs::write(&good, run(&["diff"])).unwrap();
        run(&["checkout", "-q", "--", "."]);
        assert_eq!(before_the_lock(repo, repo, "main", &good), Ok(()));
        let bad = dir.path().join("bad.patch");
        fs::write(
            &bad,
            "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-nine\n+ten\n",
        )
        .unwrap();
        let (phase, why) = before_the_lock(repo, repo, "main", &bad).unwrap_err();
        assert_eq!(phase, "patch");
        assert!(why.contains("before waiting for the lock"), "{why}");
        assert_eq!(
            run(&["status", "--porcelain", "--untracked-files=no"]),
            "",
            "nothing is touched"
        );
    }

    /// The fmt check before the lock is of the patch's own files: a
    /// formatted patch passes while the caller's checkout holds unformatted
    /// edits it doesn't carry, whether the checkout holds the patch too or
    /// not; a patch with an unformatted file of its own is refused, naming it.
    #[test]
    fn before_the_lock_passes_a_formatted_patch_beside_the_callers_unformatted_edits() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        let run = |args: &[&str]| {
            let o = Command::new("git")
                .current_dir(&repo)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t.invalid")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t.invalid")
                .output()
                .unwrap();
            assert!(o.status.success(), "git {args:?}");
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        fs::write(
            repo.join("Cargo.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        fs::write(repo.join("src/lib.rs"), "mod other;\n\npub fn a() {}\n").unwrap();
        fs::write(repo.join("src/other.rs"), "pub fn b() {}\n").unwrap();
        run(&["init", "-q", "-b", "main"]);
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", "one"]);
        let repo = PathBuf::from(run(&["rev-parse", "--show-toplevel"]).trim());
        let cut = |name: &str, lib: &str| {
            fs::write(repo.join("src/lib.rs"), lib).unwrap();
            let patch = dir.path().join(name);
            fs::write(&patch, run(&["diff"])).unwrap();
            run(&["checkout", "-q", "--", "."]);
            patch
        };
        let good = cut(
            "good.patch",
            "mod other;\n\npub fn a() {}\n\npub fn c() {}\n",
        );
        let bad = cut(
            "bad.patch",
            "mod other;\n\npub fn a() {}\npub   fn c( ) {   }\n",
        );
        // The person's own edit, unformatted, in a file no patch touches.
        let theirs = "pub   fn b( ) {   }\n";
        fs::write(repo.join("src/other.rs"), theirs).unwrap();
        assert_eq!(
            before_the_lock(&repo, &repo, "main", &good),
            Ok(()),
            "a checkout without the patch"
        );
        run(&["apply", good.to_str().unwrap()]);
        assert_eq!(
            before_the_lock(&repo, &repo, "main", &good),
            Ok(()),
            "a checkout holding the patch and edits of its own"
        );
        run(&["checkout", "-q", "--", "src/lib.rs"]);
        run(&["apply", bad.to_str().unwrap()]);
        let (phase, why) = before_the_lock(&repo, &repo, "main", &bad).unwrap_err();
        assert_eq!(phase, "fmt");
        assert!(why.contains("src/lib.rs"), "{why}");
        assert!(!why.contains("src/other.rs"), "{why}");
        assert_eq!(
            fs::read_to_string(repo.join("src/other.rs")).unwrap(),
            theirs
        );
    }

    /// The fmt check before the lock reads the tree the patch was cut
    /// from: a formatted patch cut in a worker's worktree passes while the
    /// calling checkout holds it with an unformatted edit of its own in the
    /// same file, and an unformatted patch cut there is refused while the
    /// calling checkout is clean (row
    /// tool-gate-fmt-precheck-reads-the-persons-checkout).
    #[test]
    fn the_fmt_check_reads_the_tree_the_patch_was_cut_from() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        let run_in = |at: &Path, args: &[&str]| {
            let o = Command::new("git")
                .current_dir(at)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t.invalid")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t.invalid")
                .output()
                .unwrap();
            assert!(o.status.success(), "git {args:?}");
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        fs::write(
            repo.join("Cargo.toml"),
            "[package]\nname = \"hilltop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        let lib = "pub fn a() {}\n\npub fn b() {}\n\npub fn c() {}\n\npub fn d() {}\n";
        fs::write(repo.join("src/lib.rs"), lib).unwrap();
        run_in(&repo, &["init", "-q", "-b", "main"]);
        run_in(&repo, &["add", "-A"]);
        run_in(&repo, &["commit", "-q", "-m", "one"]);
        let repo = PathBuf::from(run_in(&repo, &["rev-parse", "--show-toplevel"]).trim());
        let tree = dir.path().join("tree");
        run_in(
            &repo,
            &["worktree", "add", "-q", "-b", "w", tree.to_str().unwrap()],
        );
        let tree = PathBuf::from(run_in(&tree, &["rev-parse", "--show-toplevel"]).trim());
        // The worker's formatted change, left in its worktree with the patch
        // beside it, as `git diff > FILE` leaves them.
        let good_lib = lib.replace("pub fn a() {}", "pub fn a() -> u8 {\n    1\n}");
        fs::write(tree.join("src/lib.rs"), &good_lib).unwrap();
        let good = tree.join("good.patch");
        fs::write(&good, run_in(&tree, &["diff"])).unwrap();
        // The person's checkout holds that change and, in the same file, an
        // unformatted edit of their own, far enough off to be its own hunk.
        fs::write(
            repo.join("src/lib.rs"),
            good_lib.replace("pub fn d() {}", "pub   fn d( ) {   }"),
        )
        .unwrap();
        assert_eq!(
            before_the_lock(&repo, &repo, "main", &good),
            Ok(()),
            "the person's unformatted edit beside the patch"
        );
        // An unformatted patch cut in the worktree is refused, the person's
        // checkout clean.
        run_in(&repo, &["checkout", "-q", "--", "."]);
        fs::write(
            tree.join("src/lib.rs"),
            lib.replace("pub fn a() {}", "pub   fn a( ) {   }"),
        )
        .unwrap();
        let bad = tree.join("bad.patch");
        fs::write(&bad, run_in(&tree, &["diff"])).unwrap();
        let (phase, why) = before_the_lock(&repo, &repo, "main", &bad).unwrap_err();
        assert_eq!(phase, "fmt");
        assert!(why.contains("src/lib.rs"), "{why}");
    }
}
