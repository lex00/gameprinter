//! gp serve moves itself onto a newly published gp (docs/loop.md, "The
//! runner"). Every few
//! seconds it looks at `$GP_HOME/bin/gp`; when the gate has published
//! another build since this one started, nothing new starts (the runner's
//! workers and its clip keeping wait; the person's yeses still run, since
//! the workers can take half an hour), and once the
//! yeses have written their result, no worker is in the server's hands
//! (one whose process runs keeps running: it runs on its own, and the new
//! build takes it up; serve/runner.rs, `adopt`), the background jobs and
//! the preview's build ended and no request is being answered, the
//! process becomes the new build (exec) with the arguments
//! it was started with, on the port it listens on. The page's own polls
//! reconnect a moment later. `--rom` is left out, so the set the page's
//! picker chose last stays chosen.
//!
//! Each start writes `work/loop/serve/PID.json` (the process's start, its
//! build, its port, the games checkout it serves and, while it waits, what
//! for), which `gp loop health` reads: the
//! process keeps its pid and start time across the exec, so `ps` alone
//! can't tell the build it runs. `GP_SERVE_NO_RELOAD=1` keeps a server on
//! the build it started on.
//!
//! The server moves, but a game's workers don't: the runner starts each
//! worker on a game's port on the gp its port run started on, and the YES
//! on its card runs there too (crate::port_run), until the game's rows are
//! done or `gp loop set --move-on GAME`.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Ctx;

/// How often the published gp is looked at.
const LOOK: Duration = Duration::from_secs(5);
/// How long requests being answered are waited for, once everything else
/// is done, before the exec cuts them.
const REQUESTS_FOR: Duration = Duration::from_secs(120);

/// A newer gp is published: nothing new starts.
static DRAINING: AtomicBool = AtomicBool::new(false);
/// Requests are refused from now on (the exec is next).
static CLOSING: AtomicBool = AtomicBool::new(false);
/// No yes starts from now on: set just before the last look at what is at
/// work, so a yes the runner took in between is seen (runner::run_yeses
/// counts a yes before it looks at this).
static SEALED: AtomicBool = AtomicBool::new(false);
/// Requests being answered now.
static ANSWERING: AtomicUsize = AtomicUsize::new(0);
/// What it waits for, in words, while it drains.
static WAITING: Mutex<Option<String>> = Mutex::new(None);

/// Whether the server is moving onto a newer gp, so nothing new starts.
pub(crate) fn draining() -> bool {
    DRAINING.load(Ordering::SeqCst)
}

/// Whether the move onto a newer gp is under way, so no yes starts.
pub(crate) fn sealed() -> bool {
    SEALED.load(Ordering::SeqCst)
}

/// The runner's words while it moves onto a newer gp.
pub(crate) fn waiting_words() -> Option<String> {
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A request being answered: counted until dropped. None once the server
/// is closing for the exec; the request is then refused with a retry.
pub(crate) struct Answering(());

impl Answering {
    pub(crate) fn begin() -> Option<Self> {
        ANSWERING.fetch_add(1, Ordering::SeqCst);
        if CLOSING.load(Ordering::SeqCst) {
            ANSWERING.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(()))
    }
}

impl Drop for Answering {
    fn drop(&mut self) {
        ANSWERING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) use gp_cli_kit::servers::file;
fn write(home: &Path, v: &Value) {
    let f = file(home, std::process::id());
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
        // Files of servers no longer running.
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let pid = e
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .and_then(|n| n.parse::<u64>().ok());
            if pid.is_some_and(|p| !gp_mcp::proc::alive(p)) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    let tmp = f.with_extension("json.tmp");
    if fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = fs::rename(&tmp, &f);
    }
}

/// `work/loop/serve-move.json`: gp serve's last move onto a build that
/// failed (the build, why and when), which `gp loop health` says is a
/// PROBLEM while that build is still the published one. A server that
/// starts on that build takes it away (issue 176: before, only stderr
/// said).
pub(crate) fn move_failed_file(home: &Path) -> PathBuf {
    gp_mcp::steps::loop_dir(home).join("serve-move.json")
}

/// Records that the server `pid` on build `from` couldn't move onto `to`.
fn move_failed(home: &Path, from: Option<&Path>, to: &Path, why: &str) {
    let f = move_failed_file(home);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let v = json!({
        "at_ms": gp_mcp::asks::now_ms(),
        "pid": std::process::id(),
        "from": from,
        "to": to,
        "why": why,
    });
    let tmp = f.with_extension("json.tmp");
    if fs::write(&tmp, serde_json::to_vec_pretty(&v).unwrap_or_default()).is_ok() {
        let _ = fs::rename(&tmp, &f);
    }
}

/// A server started on build `exe`: a failed move onto that build is over.
fn moved_onto(home: &Path, exe: Option<&Path>) {
    let f = move_failed_file(home);
    let Some(rec) = fs::read(&f)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return;
    };
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if let (Some(to), Some(exe)) = (rec["to"].as_str(), exe)
        && canon(Path::new(to)) == canon(exe)
    {
        let _ = fs::remove_file(&f);
    }
}

/// The failed move `rec` ([`move_failed_file`]) as gp loop health's
/// problem: while the build it couldn't move onto is still the one
/// published (`published`, the link followed). None once another is
/// published, which the server tries next.
pub(crate) fn move_failed_problem(rec: &Value, published: Option<&Path>) -> Option<String> {
    let to = rec["to"].as_str()?;
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if canon(Path::new(to)) != canon(published?) {
        return None;
    }
    let from = rec["from"]
        .as_str()
        .map_or_else(|| "its build".to_owned(), str::to_owned);
    Some(format!(
        "gp serve {} couldn't move onto the published {to} from {from}: {}. It stays on the older build until another is published; restart it on the published build once that build runs.",
        rec["pid"].as_u64().unwrap_or(0),
        rec["why"].as_str().unwrap_or("no why kept")
    ))
}

/// The commit of a published build's file (`gp-COMMIT`), None for a
/// build that isn't one (a checkout's own).
fn build_commit(build: &Path) -> Option<String> {
    let real = fs::canonicalize(build).unwrap_or_else(|_| build.to_path_buf());
    real.file_name()?
        .to_str()?
        .strip_prefix("gp-")
        .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
}

/// Why the server on build `own` doesn't move onto build `to`: `to`'s
/// commit doesn't contain `own`'s, as `holds(own, to)` says (None when it
/// can't tell, and then the move goes on). None when it may move, or
/// either build is no published `gp-COMMIT` file.
pub(crate) fn lacks_own_commit(
    own: Option<&Path>,
    to: &Path,
    holds: impl Fn(&str, &str) -> Option<bool>,
) -> Option<String> {
    let old = build_commit(own?)?;
    let new = build_commit(to)?;
    if old == new || holds(&old, &new) != Some(false) {
        return None;
    }
    Some(format!(
        "the published {} is of {new}, which doesn't contain {old}, the commit this server runs: a publish of another line is no move forward",
        to.display()
    ))
}

/// Whether commit `new` contains `old`: by git in the checkout gp was
/// built from, else by the publish log (crate::publish::log_file), where
/// a later line holds an earlier one. None when neither can tell.
fn commit_holds(home: &Path, old: &str, new: &str) -> Option<bool> {
    if let Some(repo) = crate::repo::built().filter(|r| r.join(".git").exists()) {
        let known = |c: &str| {
            crate::git::git(&repo, &["cat-file", "-e", &format!("{c}^{{commit}}")]).is_ok()
        };
        if known(old) && known(new) {
            return Some(
                crate::git::git(&repo, &["merge-base", "--is-ancestor", old, new]).is_ok(),
            );
        }
    }
    let log = crate::publish::published_log(home);
    let at = |c: &str| {
        log.iter()
            .rposition(|l| l["commit"].as_str().is_some_and(|x| x.starts_with(c)))
    };
    Some(at(old)? < at(new)? && crate::publish::log_goes_forward(&log).is_ok())
}

/// The arguments the new build is started with: this one's, without
/// `--rom` (the set the page chose last is kept in the home) and with the
/// port it listens on (a `--port 0` picked one).
pub(crate) fn again_args(args: &[OsString], port: u16) -> Vec<OsString> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let s = a.to_string_lossy();
        if s == "--rom" || s == "--port" {
            it.next();
            continue;
        }
        if s.starts_with("--rom=") || s.starts_with("--port=") {
            continue;
        }
        out.push(a.clone());
    }
    out.push("--port".into());
    out.push(port.to_string().into());
    out
}

/// What is still at work, in words; None when nothing is.
fn still_at_work() -> Option<String> {
    still_at_work_with(crate::mechanic::server::making_count())
}

/// [`still_at_work`] with `making` poses' GENERATEs at work: the marks of
/// every run this server makes, so a test says its own count.
fn still_at_work_with(making: usize) -> Option<String> {
    let (workers, yeses, keeping) = super::runner::at_work();
    let jobs = super::background::jobs_in_flight();
    let building = crate::mechanic::live::building();
    let mut parts = Vec::new();
    let n = |k: usize, one: &str, many: &str| {
        if k == 1 {
            format!("1 {one}")
        } else {
            format!("{k} {many}")
        }
    };
    // Only a worker gp serve has in hand now (making its worktree, between
    // tries, writing its report): one whose process runs keeps running
    // across the move.
    if workers > 0 {
        parts.push(format!(
            "{} {} starting or reporting",
            n(workers, "worker", "workers"),
            if workers == 1 { "is" } else { "are" }
        ));
    }
    if yeses > 0 {
        parts.push(format!(
            "{} {} running",
            n(yeses, "yes", "yeses"),
            if yeses == 1 { "is" } else { "are" }
        ));
    }
    if keeping {
        parts.push("the clip keeping's landing ends".into());
    }
    if jobs > 0 {
        parts.push(format!(
            "{} {}",
            n(jobs, "background job", "background jobs"),
            if jobs == 1 { "ends" } else { "end" }
        ));
    }
    if building {
        parts.push("the preview's build ends".into());
    }
    if making > 0 {
        parts.push(format!(
            "{} {}",
            n(making, "pose's GENERATE", "poses' GENERATEs"),
            if making == 1 { "ends" } else { "end" }
        ));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Starts the watch, once per process.
pub(crate) fn start(ctx: Arc<Ctx>) {
    let home = ctx.paths.home.clone();
    let exe = std::env::current_exe().ok();
    // The build this server runs, its link followed now: one started as
    // bin/gp would read as the newest build once the link moved.
    let running = exe
        .as_ref()
        .map(|e| fs::canonicalize(e).unwrap_or_else(|_| e.clone()));
    let started_ms = gp_mcp::asks::now_ms();
    // The editor it serves, null when it isn't built (its start line says
    // so), which gp loop health calls a problem.
    let editor = ctx.editor.clone();
    // Its port, which a second gp serve on the home is told
    // (one-serve-per-home), and the games checkout it serves, which gp
    // loop health holds to the person's.
    let (port, games) = (ctx.port, ctx.games.clone());
    let own = move |moving: Value| {
        json!({
            "pid": std::process::id(),
            "started_ms": started_ms,
            "build": exe,
            "editor": editor,
            "port": port,
            "games": games,
            "moving": moving,
        })
    };
    write(&home, &own(Value::Null));
    moved_onto(&home, running.as_deref());
    if std::env::var_os("GP_SERVE_NO_RELOAD").is_some_and(|v| v != "0") || !cfg!(unix) {
        return;
    }
    let link = home.join("bin").join("gp");
    let mut seen = crate::mechanic::server::published_id(&link);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(LOOK);
            let now = crate::mechanic::server::published_id(&link);
            let Some((bin, _)) = now.clone().filter(|_| now != seen) else {
                continue;
            };
            // Never onto a build that lacks the commit this one runs: a
            // publish of another line is no move forward (issue 171).
            if let Some(why) = lacks_own_commit(running.as_deref(), &bin, |old, new| {
                commit_holds(&home, old, new)
            }) {
                eprintln!("gp serve: staying on this build: {why}");
                move_failed(&home, running.as_deref(), &bin, &why);
                seen = now;
                continue;
            }
            if !DRAINING.swap(true, Ordering::SeqCst) {
                eprintln!(
                    "gp serve: {} is published; moving onto it once nothing is at work",
                    bin.display()
                );
            }
            let words = match still_at_work() {
                Some(w) => format!(
                    "A new gp is published: gp serve moves onto it once {w}. Nothing new starts until then."
                ),
                None => "A new gp is published: gp serve is moving onto it now.".into(),
            };
            *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some(words.clone());
            write(&home, &own(json!({"to": bin, "says": words})));
            if still_at_work().is_some() {
                continue;
            }
            // The yeses still start while it drains; now none does, and a
            // yes taken since the look above is waited for.
            SEALED.store(true, Ordering::SeqCst);
            if still_at_work().is_some() {
                SEALED.store(false, Ordering::SeqCst);
                continue;
            }
            if !crate::mechanic::server::runs(&bin) {
                SEALED.store(false, Ordering::SeqCst);
                eprintln!(
                    "gp serve: {} doesn't run `--version`; staying on this build",
                    bin.display()
                );
                move_failed(
                    &home,
                    running.as_deref(),
                    &bin,
                    "the build doesn't run `--version`",
                );
                // Until another is published; gp loop health says it's old.
                seen = now;
                DRAINING.store(false, Ordering::SeqCst);
                *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = None;
                write(&home, &own(Value::Null));
                continue;
            }
            // Requests already being answered finish; new ones are told
            // to try again.
            CLOSING.store(true, Ordering::SeqCst);
            let t = Instant::now();
            while ANSWERING.load(Ordering::SeqCst) > 0 && t.elapsed() < REQUESTS_FOR {
                std::thread::sleep(Duration::from_millis(20));
            }
            // The workers held from here to the exec: none goes from
            // running on its own to work in this process, and the new
            // build takes up the ones running.
            let (held, in_hand) = super::runner::hold_workers();
            if in_hand > 0 {
                drop(held);
                CLOSING.store(false, Ordering::SeqCst);
                SEALED.store(false, Ordering::SeqCst);
                continue;
            }
            let args: Vec<OsString> = std::env::args_os().skip(1).collect();
            let mut c = std::process::Command::new(&bin);
            c.args(again_args(&args, ctx.port))
                .env("GP_SERVE_RELOADED", "1")
                // Its record's watcher goes on: the new image starts none.
                .env(super::stop::WATCHED_ENV, std::process::id().to_string());
            eprintln!("gp serve: moving onto {}", bin.display());
            let e = crate::mechanic::server::exec(c);
            drop(held);
            eprintln!("gp serve: couldn't move onto {}: {e:#}", bin.display());
            move_failed(
                &home,
                running.as_deref(),
                &bin,
                &format!("its exec failed: {e:#}"),
            );
            seen = now;
            CLOSING.store(false, Ordering::SeqCst);
            SEALED.store(false, Ordering::SeqCst);
            DRAINING.store(false, Ordering::SeqCst);
            *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = None;
            write(&home, &own(Value::Null));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_new_build_gets_the_same_arguments_without_the_set_and_with_the_port() {
        let a = os(&[
            "serve",
            "--port",
            "0",
            "--games",
            "/g",
            "--rom",
            "hilltop=hilltop2",
            "--rom=rooftop=rooftop2",
            "--clip-agent",
            "claude --model sonnet",
        ]);
        assert_eq!(
            again_args(&a, 7796),
            os(&[
                "serve",
                "--games",
                "/g",
                "--clip-agent",
                "claude --model sonnet",
                "--port",
                "7796"
            ])
        );
        assert_eq!(
            again_args(&os(&["serve", "--port=7710"]), 7710),
            os(&["serve", "--port", "7710"])
        );
    }

    /// Issue 176: a failed move onto the published build is kept where
    /// health reads it, a problem while that build is published, none once
    /// another is, and gone once a server starts on it.
    #[test]
    fn a_failed_move_is_a_problem_while_its_build_is_published() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let (old, new, newer) = (
            home.join("gp-old"),
            home.join("gp-new"),
            home.join("gp-newer"),
        );
        for f in [&old, &new, &newer] {
            fs::write(f, b"x").unwrap();
        }
        move_failed(home, Some(&old), &new, "its exec failed: made up");
        let rec: Value =
            serde_json::from_slice(&fs::read(move_failed_file(home)).unwrap()).unwrap();
        let p = move_failed_problem(&rec, Some(&new)).expect("a problem");
        assert!(p.contains("couldn't move onto the published"), "{p}");
        assert!(p.contains("its exec failed: made up"), "{p}");
        assert_eq!(move_failed_problem(&rec, Some(&newer)), None);
        assert_eq!(move_failed_problem(&rec, None), None);
        moved_onto(home, Some(&old));
        assert!(
            move_failed_file(home).is_file(),
            "another build's start keeps it"
        );
        moved_onto(home, Some(&new));
        assert!(!move_failed_file(home).is_file());
    }

    /// Issue 171: gp serve never moves onto a build that lacks the commit
    /// it runs; one that holds it, the same commit, a checkout's build, or
    /// one git can't place, it moves onto.
    #[test]
    fn serve_never_moves_onto_a_build_that_lacks_its_commit() {
        let own = Path::new("/h/bin/gp-aaaaaaaaaaaa");
        let to = Path::new("/h/bin/gp-bbbbbbbbbbbb");
        let why = lacks_own_commit(Some(own), to, |_, _| Some(false)).expect("refused");
        assert!(
            why.contains("bbbbbbbbbbbb, which doesn't contain aaaaaaaaaaaa"),
            "{why}"
        );
        assert_eq!(lacks_own_commit(Some(own), to, |_, _| Some(true)), None);
        assert_eq!(lacks_own_commit(Some(own), to, |_, _| None), None);
        assert_eq!(lacks_own_commit(Some(own), own, |_, _| Some(false)), None);
        assert_eq!(
            lacks_own_commit(Some(Path::new("/c/target/fastdev/gp")), to, |_, _| Some(
                false
            )),
            None
        );
        assert_eq!(lacks_own_commit(None, to, |_, _| Some(false)), None);
    }

    #[test]
    fn a_request_begun_while_closing_is_refused() {
        let before = ANSWERING.load(Ordering::SeqCst);
        let a = Answering::begin();
        assert!(a.is_some());
        CLOSING.store(true, Ordering::SeqCst);
        assert!(Answering::begin().is_none());
        CLOSING.store(false, Ordering::SeqCst);
        drop(a);
        assert_eq!(ANSWERING.load(Ordering::SeqCst), before);
    }

    /// A pose's GENERATE this server is making holds the move onto a newly
    /// published gp: the move would end its thread with the task paid for
    /// and its picture never downloaded (GitHub issue 85: a pose's call
    /// was cut off this way on 2026-12-01).
    ///
    /// The marks are shared by every test of the process, and other tests
    /// mark poses of their own runs at any moment (GitHub issue 280): this
    /// one holds only what its own mark decides. While it is on, at least
    /// one GENERATE holds the move whatever else is marked; the words for
    /// a count are said from that count alone.
    #[test]
    fn a_generate_in_flight_holds_the_move() {
        use crate::mechanic::server::{making_count, making_set};
        use crate::theme_pose_editor::making_now;
        let run = std::path::Path::new("/made/up/run-held-move");
        making_set(run, "P1", true);
        assert!(making_now(run, "P1"));
        assert!(making_count() >= 1);
        let w = still_at_work().unwrap_or_default();
        assert!(w.contains("GENERATE"), "{w}");
        making_set(run, "P1", false);
        assert!(!making_now(run, "P1"));
        let w = still_at_work_with(1).unwrap_or_default();
        assert!(w.contains("1 pose's GENERATE ends"), "{w}");
        let w = still_at_work_with(2).unwrap_or_default();
        assert!(w.contains("2 poses' GENERATEs end"), "{w}");
        let w = still_at_work_with(0).unwrap_or_default();
        assert!(!w.contains("GENERATE"), "{w}");
    }
}
