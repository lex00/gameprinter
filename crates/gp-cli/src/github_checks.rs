//! GitHub's checks of main, for `gp loop health`: the newest finished run
//! of each workflow on main, read with `gh` in the checkout gp was built
//! from, and a PROBLEM for each that failed, naming its step and its first
//! FAIL line. Until this, check-web failed at mechanic-page on three pushes
//! (7a2abdff, b8d68308, aa015082, 2026-11-25) before anyone looked: `just
//! check` runs no browser check and nothing in the loop read GitHub.
//!
//! The games checkout's workflows are read the same way, in that checkout
//! ([`Repo`]), and a run of either repo queued on main for over
//! [`QUEUED_LONG_MS`] is a PROBLEM naming the job that waits and, for a
//! self-hosted runner, how to start it (health-reads-the-games-repo-s-checks:
//! from 2026-11-19 to 2026-11-28 the games repo's self-hosted runner was
//! off, every push's run sat queued, and no line said so).
//!
//! The read goes to GitHub at most every [`EVERY_MS`] and is kept in
//! `$GP_HOME/work/loop/github-checks.json` (the games repo's in
//! `github-checks-games.json`); gp serve's runner reads it in
//! the background so its heartbeat never waits on the network, and `gp
//! loop health` by hand reads it first when it is older. A home in the
//! temp folder (a test's) never asks GitHub. Where `gh` can't say (not
//! installed, not logged in, no network), health prints an UNREAD line and
//! counts no problem.
//!
//! One more line, for gameprinter alone (GitHub issue 122): how many of
//! the last day's commits on main are under a green run of the workflow
//! `check`, their own or that of a later commit pushed with them
//! ([`green_commits`], [`green_line`]), an OK line when at least half are
//! and a LOW line otherwise. A LOW line is no PROBLEM: a check that fails
//! is a PROBLEM of its own already, and runs cancelled or still going are
//! nothing a tools row fixes, so nothing is filed and health's exit is not
//! changed by it.
//!
//! And one more, for gameprinter too (GitHub issue 276): how long main's
//! checks were red over the last week ([`red_week`], [`red_line`]), from
//! the settled runs each read keeps beside its lines ([`keep_settled`]):
//! no other call to GitHub. A week with no red is an OK line; red hours
//! are a RED line, which is no PROBLEM either.

use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How old the kept read may be before GitHub is asked again: the runner's
/// health check runs every 5 minutes.
pub(crate) const EVERY_MS: u64 = 5 * 60 * 1000;

/// How long one `gh` call may take.
const GH_LIMIT: Duration = Duration::from_secs(30);

/// The most of a failed run's log read for its FAIL line.
const LOG_MAX: usize = 8 << 20;

/// A conclusion that is a failure of the check (a cancelled or skipped run
/// says nothing about main, so the run before it stands).
fn failed(c: &str) -> bool {
    matches!(c, "failure" | "timed_out" | "startup_failure")
}

fn settled(c: &str) -> bool {
    c == "success" || failed(c)
}

/// How long a run on main may sit queued before it is a problem: a check
/// takes minutes, so an hour is a runner that isn't there.
pub(crate) const QUEUED_LONG_MS: u64 = 60 * 60 * 1000;

/// A repo whose checks health reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repo {
    /// gameprinter's own, the checkout gp was built from.
    Gameprinter,
    /// The games checkout's.
    Games,
}

impl Repo {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Repo::Gameprinter => "gameprinter",
            Repo::Games => "games",
        }
    }

    /// The part of the kept files' names after `github-` that is the
    /// repo's: none for gameprinter's (the names from before the games
    /// repo was read), `games-` for the games repo's.
    fn part(self) -> &'static str {
        match self {
            Repo::Gameprinter => "",
            Repo::Games => "games-",
        }
    }
}

/// The repos to read, each with its checkout: gameprinter's when gp was
/// built from a checkout, and the games checkout (`games`, else
/// crate::roms_cmd::games_dir's) when it is in git and isn't that one.
pub(crate) fn repos(games: Option<&Path>) -> Vec<(Repo, PathBuf)> {
    let in_git = |d: &Path| d.ancestors().any(|a| a.join(".git").exists());
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut out = Vec::new();
    if let Some(r) = crate::repo::built().filter(|r| r.join(".git").exists()) {
        out.push((Repo::Gameprinter, r));
    }
    if let Some(g) = crate::roms_cmd::games_dir(games).filter(|g| in_git(g))
        && !out.iter().any(|(_, r)| canon(r) == canon(&g))
    {
        out.push((Repo::Games, g));
    }
    out
}

/// The kept read's file of `repo`.
pub(crate) fn file(home: &Path, repo: Repo) -> PathBuf {
    let name = match repo {
        Repo::Gameprinter => "github-checks.json".to_owned(),
        Repo::Games => format!("github-checks-{}.json", repo.name()),
    };
    gp_mcp::steps::loop_dir(home).join(name)
}

/// One workflow's standing on main: its newest settled run, and how many
/// settled runs in a row up to it failed (0 when it passed).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Standing {
    pub repo: Repo,
    pub workflow: String,
    pub id: u64,
    pub sha: String,
    pub url: String,
    pub failed_in_a_row: usize,
    /// The commit of a run of the workflow still going (queued or in
    /// progress) newer than this one, when there is one.
    pub running: Option<String>,
}

/// Each workflow's standing from `gh run list --json` (newest first) of
/// `repo`, in the order their newest settled runs come.
pub(crate) fn standings(runs: &Value, repo: Repo) -> Vec<Standing> {
    let mut out: Vec<Standing> = Vec::new();
    let mut done: Vec<String> = Vec::new();
    let mut going: Vec<(String, String)> = Vec::new();
    for r in runs.as_array().into_iter().flatten() {
        let w = r["workflowName"].as_str().unwrap_or("").to_owned();
        let c = r["conclusion"].as_str().unwrap_or("");
        if !w.is_empty()
            && r["status"] != json!("completed")
            && !out.iter().any(|s| s.workflow == w)
            && !going.iter().any(|g| g.0 == w)
        {
            let sha = r["headSha"].as_str().unwrap_or("");
            going.push((w.clone(), sha.to_owned()));
        }
        if w.is_empty() || r["status"] != json!("completed") || !settled(c) || done.contains(&w) {
            continue;
        }
        match out.iter_mut().find(|s| s.workflow == w) {
            Some(s) if failed(c) => s.failed_in_a_row += 1,
            Some(_) => done.push(w),
            None => {
                if !failed(c) {
                    done.push(w.clone());
                }
                let running = going.iter().find(|g| g.0 == w).map(|g| g.1.clone());
                out.push(Standing {
                    repo,
                    workflow: w,
                    id: r["databaseId"].as_u64().unwrap_or(0),
                    sha: r["headSha"].as_str().unwrap_or("").to_owned(),
                    url: r["url"].as_str().unwrap_or("").to_owned(),
                    failed_in_a_row: usize::from(failed(c)),
                    running,
                });
            }
        }
    }
    out
}

/// The failed steps of a run from `gh run view ID --json jobs`, as `STEP
/// (job JOB)`; a failed job with no failed step is `job JOB`.
pub(crate) fn failed_steps(jobs: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for j in jobs["jobs"].as_array().into_iter().flatten() {
        if !failed(j["conclusion"].as_str().unwrap_or("")) {
            continue;
        }
        let job = j["name"].as_str().unwrap_or("");
        let steps: Vec<&str> = j["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| failed(s["conclusion"].as_str().unwrap_or("")))
            .filter_map(|s| s["name"].as_str())
            .collect();
        if steps.is_empty() {
            out.push(format!("job {job}"));
        }
        out.extend(steps.into_iter().map(|s| format!("{s} (job {job})")));
    }
    out
}

/// A run on main that hasn't ended and was made over [`QUEUED_LONG_MS`]
/// ago: the oldest such run of its workflow.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Long {
    pub repo: Repo,
    pub workflow: String,
    pub id: u64,
    pub sha: String,
    pub url: String,
    /// Whether the run itself is still queued (no job of it started).
    pub queued: bool,
    /// How long ago it was made.
    pub waited_ms: u64,
}

fn waits(status: &str) -> bool {
    matches!(status, "queued" | "waiting" | "pending" | "requested")
}

/// The runs of `gh run list --json` (newest first, with `createdAt`) that
/// were made over [`QUEUED_LONG_MS`] before `now` and haven't ended, the
/// oldest of each workflow, in the order of their workflows' newest runs.
pub(crate) fn long_runs(runs: &Value, repo: Repo, now: u64) -> Vec<Long> {
    let mut out: Vec<Long> = Vec::new();
    for r in runs.as_array().into_iter().flatten() {
        let w = r["workflowName"].as_str().unwrap_or("");
        let status = r["status"].as_str().unwrap_or("");
        let Some(made) = r["createdAt"]
            .as_str()
            .and_then(crate::store::rfc3339_seconds)
        else {
            continue;
        };
        let waited = now.saturating_sub((made * 1000.0) as u64);
        if w.is_empty() || status == "completed" || waited <= QUEUED_LONG_MS {
            continue;
        }
        let long = Long {
            repo,
            workflow: w.to_owned(),
            id: r["databaseId"].as_u64().unwrap_or(0),
            sha: r["headSha"].as_str().unwrap_or("").to_owned(),
            url: r["url"].as_str().unwrap_or("").to_owned(),
            queued: waits(status),
            waited_ms: waited,
        };
        // Newest first: a later one of the same workflow is older.
        match out.iter_mut().find(|l| l.workflow == w) {
            Some(l) => *l = long,
            None => out.push(long),
        }
    }
    out
}

/// The jobs of a run that wait for a runner, from `gh api
/// repos/{owner}/{repo}/actions/runs/ID/jobs` (whose jobs have their
/// runner's `labels`, which `gh run view --json jobs` hasn't): each job's
/// name and labels.
pub(crate) fn waiting_jobs(jobs: &Value) -> Vec<(String, Vec<String>)> {
    jobs["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|j| waits(j["status"].as_str().unwrap_or("")))
        .map(|j| {
            let labels = j["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            (j["name"].as_str().unwrap_or("?").to_owned(), labels)
        })
        .collect()
}

/// The runner folder a home may hold for the games repo's self-hosted
/// runner (its run.sh starts it).
pub(crate) fn runner_dir(home: &Path) -> PathBuf {
    home.join("runner-games")
}

/// How long after gp started the games runner it waits before starting it
/// again, while a job still waits for it.
const RUNNER_AGAIN_MS: u64 = 60 * 60 * 1000;

/// When gp last started the games runner (`{"started_ms": MS}`).
fn runner_started_file(home: &Path) -> PathBuf {
    home.join("work")
        .join("loop")
        .join("runner-games-start.json")
}

/// The output of a games runner gp started.
pub(crate) fn runner_log(home: &Path) -> PathBuf {
    home.join("work").join("loop").join("runner-games.log")
}

/// Whether a listener of the runner in `dir` is running: the runner's
/// run.sh, and its service, run `DIR/bin/Runner.Listener`. `pgrep` is the
/// pgrep to look with. It exits 0 for a match and 1 for none; one that
/// couldn't run, or ended any other way, looked at nothing, and Err says why
/// (games-runner-test-reads-its-listener-gone-too-soon: it was read as no
/// listener, which starts a second runner).
fn runner_running(pgrep: &Path, dir: &Path) -> Result<bool, String> {
    let ended = Command::new(pgrep)
        .arg("-f")
        .arg(format!("{}/bin/Runner.Listener", dir.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("pgrep couldn't run: {e}"))?;
    match ended.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!("pgrep failed: {ended}")),
    }
}

/// gp serve's start of the games repo's self-hosted runner, for a job that
/// has waited over an hour for it: its run.sh in `dir`, in a process group
/// of its own so it outlives gp serve, its output appended to
/// [`runner_log`]. Started at most once an hour, and not while a listener
/// of it runs or when gp can't tell whether one does (the next read looks
/// again). Until this, health only said to start it, and the runner
/// stayed off until the person read that (trouble-github-s-check-of-games-has-a-run-on-e236a8;
/// before it, 2026-11-19 to 2026-11-28). The line under the PROBLEM's words
/// saying what gp did, so the words, and the trouble row, stay the same.
pub(crate) fn start_runner(home: &Path, dir: &Path, now: u64) -> String {
    start_runner_with(Path::new("pgrep"), home, dir, now)
}

/// [`start_runner`], looking for the listener with `pgrep`.
fn start_runner_with(pgrep: &Path, home: &Path, dir: &Path, now: u64) -> String {
    match runner_running(pgrep, dir) {
        Ok(false) => {}
        Ok(true) => {
            return format!(
                "           a listener of the runner in {} is running, so it is on: it may be busy with a long job or not reach GitHub; its _diag folder says which",
                dir.display()
            );
        }
        Err(why) => {
            return format!(
                "           gp couldn't tell whether the runner in {} is on, so it didn't start it ({why}); it looks again at its next read",
                dir.display()
            );
        }
    }
    let kept = runner_started_file(home);
    let last = std::fs::read(&kept)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["started_ms"].as_u64());
    let log = runner_log(home);
    if let Some(t) = last.filter(|t| now.saturating_sub(*t) < RUNNER_AGAIN_MS) {
        return format!(
            "           gp started it {} min ago and it isn't running now: its output is in {}",
            now.saturating_sub(t) / 60_000,
            log.display()
        );
    }
    let started = (|| -> std::io::Result<std::process::Child> {
        std::fs::create_dir_all(log.parent().unwrap_or(home))?;
        let out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)?;
        let err = out.try_clone()?;
        use std::os::unix::process::CommandExt;
        Command::new(dir.join("run.sh"))
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .process_group(0)
            .spawn()
    })();
    match started {
        Ok(mut child) => {
            let _ = std::fs::write(&kept, json!({"started_ms": now}).to_string());
            let pid = child.id();
            // Reaped when it ends, so it leaves no zombie under gp serve.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            format!(
                "           gp started it: ./run.sh in {} (pid {pid}), its output in {}",
                dir.display(),
                log.display()
            )
        }
        Err(e) => format!(
            "           gp couldn't start ./run.sh in {}: {e}",
            dir.display()
        ),
    }
}

/// A long run as health's PROBLEM (its words and the lines under it), or
/// None when it is going with no job waiting (a long check, not a missing
/// runner). `jobs` are its [`waiting_jobs`]. The words name no commit or
/// run, which go under them, so a runner that stays off is one trouble row
/// that doesn't move from push to push.
pub(crate) fn long_line(
    l: &Long,
    jobs: &[(String, Vec<String>)],
    runner: Option<&Path>,
) -> Option<(String, Vec<String>)> {
    if jobs.is_empty() && !l.queued {
        return None;
    }
    let hours = (l.waited_ms / 3_600_000).max(1);
    let what = if jobs.is_empty() {
        "no job of it has started".to_owned()
    } else {
        jobs.iter()
            .map(|(name, labels)| {
                if labels.is_empty() {
                    format!("its job {name} waits for a runner")
                } else {
                    format!(
                        "its job {name} waits for a runner labelled {}",
                        labels.join(", ")
                    )
                }
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    let self_hosted = jobs
        .iter()
        .any(|(_, labels)| labels.iter().any(|x| x == "self-hosted"));
    let how = if self_hosted {
        let at = match runner {
            Some(d) => format!(" ({})", d.display()),
            None => String::new(),
        };
        format!(
            "Only a self-hosted runner takes it, and none has: the runner is likely off. Start it on the machine it was set up on with ./run.sh in the runner's folder{at}, and the queued runs go."
        )
    } else {
        format!(
            "GitHub's runners haven't taken it: GitHub's status page may say why; `gh run view {}` in the {} checkout shows it.",
            l.id,
            l.repo.name()
        )
    };
    let words = format!(
        "GitHub's {} of {} has a run on main queued for over {hours} hour(s): {what}. {how}",
        l.workflow,
        l.repo.name()
    );
    let mut under = vec![format!(
        "           the oldest such run is on {}",
        &l.sha[..l.sha.len().min(8)]
    )];
    if !l.url.is_empty() {
        under.push(format!("           {}", l.url));
    }
    Some((words, under))
}

/// The lines of a failed run's log (`gh run view ID --log-failed`, each
/// line `JOB<tab>STEP<tab>TIME TEXT`) that say why, with the job, step,
/// time and terminal colours taken off: the first that starts with FAIL;
/// `just check`'s failed steps (`check-step: NAME S s (failed)`, from
/// scripts/check/step.sh) and its failed test runs (`tests: NAME failed`);
/// the tests cargo failed (`test PATH ... FAILED`, at most three) and the
/// first panic with the line after it. With none of those, the first error
/// GitHub marked (`##[error]`). Until this only FAIL and `##[error]` were
/// read, and `just check` prints no FAIL: on 1c2cc41a (2026-11-27) health
/// kept "Process completed with exit code 1." and nothing else.
pub(crate) fn why_lines(log: &str) -> Vec<String> {
    let texts: Vec<String> = log.lines().map(log_text).collect();
    let mut out: Vec<String> = Vec::new();
    fn add(out: &mut Vec<String>, t: &str) {
        let t = crate::next::cut(t.trim(), 200);
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    if let Some(f) = texts.iter().find(|t| t.starts_with("FAIL")) {
        add(&mut out, f);
    }
    for t in &texts {
        if t.starts_with("check-step: ") && t.ends_with("(failed)") {
            add(&mut out, t);
        }
    }
    for t in &texts {
        if t.starts_with("tests: ") && t.contains(" failed") {
            add(&mut out, t);
        }
    }
    for t in texts
        .iter()
        .filter(|t| t.starts_with("test ") && t.ends_with("... FAILED"))
        .take(3)
    {
        add(&mut out, t);
    }
    if let Some(i) = texts.iter().position(|t| t.contains("' panicked at ")) {
        add(&mut out, &texts[i]);
        if let Some(next) = texts.get(i + 1) {
            add(&mut out, next);
        }
    }
    if out.is_empty()
        && let Some(e) = texts.iter().find_map(|t| t.strip_prefix("##[error]"))
    {
        add(&mut out, e);
    }
    out
}

/// Where health keeps the failed steps' log of `workflow`'s newest failed
/// run on main: `$GP_HOME/work/loop/github-failed-NAME.log` for
/// gameprinter's (`github-failed-games-NAME.log` for the games repo's),
/// NAME the workflow's name with each other character made `-`. A loop
/// worker's shell runs no `gh`, but it can read the home's work folders.
pub(crate) fn log_file(home: &Path, repo: Repo, workflow: &str) -> PathBuf {
    let name: String = workflow
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    gp_mcp::steps::loop_dir(home).join(format!("github-failed-{}{name}.log", repo.part()))
}

fn log_text(line: &str) -> String {
    let text = line.rsplit('\t').next().unwrap_or(line);
    let mut clean = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // A colour: ESC [ ... letter.
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        clean.push(c);
    }
    let t = clean.trim_start_matches('\u{feff}').trim();
    // GitHub's time at the start: 2026-11-25T10:00:00.1234567Z.
    match t.split_once(' ') {
        Some((time, rest)) if time.len() >= 20 && time.ends_with('Z') && time.contains('T') => {
            rest.trim().to_owned()
        }
        _ => t.to_owned(),
    }
}

/// A standing as health's line: Ok for a pass, Err (the problem's words,
/// and the lines under it) for a failure. The words leave out what changes
/// from push to push only as numbers (the commit, the run, the count),
/// which crate::trouble's key turns into `#`, so a check that stays red
/// adds to one row.
/// `log` is where its failed steps' log was kept, when it was: the words
/// name it after the part [`crate::trouble::key`] keeps (its first 240
/// characters), so the row stays the one it was.
pub(crate) fn line(
    s: &Standing,
    steps: &[String],
    why: &[String],
    log: Option<&Path>,
) -> Result<String, (String, Vec<String>)> {
    let at = &s.sha[..s.sha.len().min(8)];
    let repo = s.repo.name();
    if s.failed_in_a_row == 0 {
        return Ok(format!(
            "GitHub's {} of {repo} passes on main at {at}",
            s.workflow
        ));
    }
    let step = if steps.is_empty() {
        String::new()
    } else {
        format!(" at {}", steps.join(", "))
    };
    let kept = match log {
        Some(p) => format!(
            " Its failed steps' log, read by health, is at {} (a worker's shell runs no gh; read it there).",
            p.display()
        ),
        None => String::new(),
    };
    let fix = match s.repo {
        Repo::Gameprinter => {
            "`just check` runs no such check, so fix it as a tools row and land it as a commit"
        }
        Repo::Games => "Fix it as a games row and land it as a commit",
    };
    let words = format!(
        "GitHub's {} of {repo} fails on main{step}: its last {} finished run(s) failed, the newest on {at}. {fix}; `gh run view {} --log-failed` in the {repo} checkout prints the whole failure.{kept}",
        s.workflow, s.failed_in_a_row, s.id
    );
    let mut under = Vec::new();
    for w in why {
        under.push(format!("           {w}"));
    }
    if !s.url.is_empty() {
        under.push(format!("           {}", s.url));
    }
    Err((words, under))
}

/// A failing standing with a newer run of its workflow still going, as
/// health's WAITING line: the failure is held back, not a PROBLEM, so
/// nothing new is filed and its trouble row stays as it is until that run
/// ends (2026-11-26: health filed check-web's failure on aa015082 and a
/// worker took it up while b32f4590's run, its fix, was still going).
pub(crate) fn waiting_line(s: &Standing) -> Option<String> {
    if s.failed_in_a_row == 0 {
        return None;
    }
    let going = s.running.as_deref()?;
    let at = &s.sha[..s.sha.len().min(8)];
    let on = if going.is_empty() {
        String::new()
    } else {
        format!(" on {}", &going[..going.len().min(8)])
    };
    Some(format!(
        "GitHub's {} of {} failed on main at {at}, and a newer run{on} is still going: health waits for it to end",
        s.workflow,
        s.repo.name()
    ))
}

/// A failing standing with no newer run on GitHub while the checkout's own
/// main is `past` commits past its commit (`past` from [`past_on_main`]):
/// those commits aren't on GitHub yet, so no run can say whether they fix
/// it, and health holds the failure back as a WAITING line until they are
/// pushed and run (trouble-github-s-check-of-gameprinter-fails-on-f5e415:
/// efd928bf failed at fmt, main's 67bd7897 fixed it through the tool gate,
/// and with nothing pushed health filed the same row again after each
/// worker found the fix on main and set it done).
pub(crate) fn unpushed_line(s: &Standing, past: usize) -> Option<String> {
    if s.failed_in_a_row == 0 || s.running.is_some() || past == 0 {
        return None;
    }
    let at = &s.sha[..s.sha.len().min(8)];
    Some(format!(
        "GitHub's {} of {} failed on main at {at}, and main here is {past} commit(s) past it that GitHub has no run of (not pushed yet): health waits for a run on a newer commit",
        s.workflow,
        s.repo.name()
    ))
}

/// How many commits the checkout `repo`'s own main has past `sha` that
/// origin/main hasn't (pushed ones a workflow's paths left unrun don't
/// count, so their failure stays a PROBLEM): 0 when main doesn't hold
/// `sha` (a rebased history) or git can't say.
pub(crate) fn past_on_main(repo: &Path, sha: &str) -> usize {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(repo)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    if sha.is_empty() || git(&["merge-base", "--is-ancestor", sha, "refs/heads/main"]).is_none() {
        return 0;
    }
    let not = format!("^{sha}");
    git(&[
        "rev-list",
        "--count",
        "refs/heads/main",
        &not,
        "^refs/remotes/origin/main",
    ])
    .and_then(|n| n.parse().ok())
    .unwrap_or(0)
}

/// The workflow whose green run on a commit is the commit's green check.
const CHECK: &str = "check";

/// The time [`green_commits`] counts over.
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The most runs of [`CHECK`] read for a day: a day of landings every few
/// minutes is under it.
const DAY_RUNS: &str = "300";

/// The last day's commits on main against GitHub's runs of [`CHECK`].
/// Each commit is in exactly one of `covered`, `not_green` and `waiting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Green {
    /// The commits on main in the day.
    pub commits: usize,
    /// Those with a run of the workflow on them, whatever it came to. A
    /// commit pushed together with later ones has no run of its own:
    /// GitHub runs a push's last commit.
    pub with_run: usize,
    /// Those with a run of their own that concluded success.
    pub green: usize,
    /// Those under a green run: `green`, and those whose nearest settled
    /// run after them, on a later commit of main, concluded success.
    pub covered: usize,
    /// Those under a failed run (their own, or the nearest settled run
    /// after them) or with nothing but cancelled runs at or after them.
    pub not_green: usize,
    /// Those a run has yet to say of: a run at or after them is still
    /// going, or there is none yet.
    pub waiting: usize,
}

/// `commits` (full hashes, main's first-parent line newest first, as
/// [`main_commits_since`] gives them) counted against `runs`, a `gh run
/// list --json workflowName,headSha,status,conclusion` listing.
///
/// A commit has a run when a run of [`CHECK`] names it as its head, and
/// is green by its own run when one of those is completed with the
/// conclusion success (one success among two runs is enough). GitHub runs
/// only a push's last commit, and that run checked the tree every commit
/// pushed with it is part of, so each commit takes the conclusion of the
/// nearest settled run at or after it, walking from the newest:
///
/// - Its own run passed, or it has no settled run of its own and the
///   nearest one after it passed: covered.
/// - Its own run failed, or the nearest settled run after it failed: not
///   green. A failed run stands for its own batch whatever passes later,
///   since the failure was that commit's or its batch's.
/// - A cancelled run and one still going settle nothing and pass over to
///   the next later run. With no settled run at or after it, a commit
///   waits while a run there is still going or none was made, and is not
///   green when every run there was cancelled.
///
/// A run on a commit not in `commits` (an older one, or a run of another
/// workflow) counts nowhere.
pub(crate) fn green_commits(commits: &[String], runs: &Value) -> Green {
    let of = |sha: &str| {
        runs.as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["workflowName"] == json!(CHECK))
            .filter(|r| r["headSha"].as_str() == Some(sha))
            .collect::<Vec<&Value>>()
    };
    let mut g = Green {
        commits: commits.len(),
        with_run: 0,
        green: 0,
        covered: 0,
        not_green: 0,
        waiting: 0,
    };
    // What the runs on newer commits say so far: the nearest settled one
    // (true for a pass), and with none, whether one is going or cancelled.
    let mut later: Option<bool> = None;
    let (mut going, mut cancelled) = (false, false);
    for c in commits {
        let mine = of(c);
        let done = |r: &&Value| r["status"] == json!("completed");
        let conclusion = |r: &&Value| r["conclusion"].as_str().unwrap_or("").to_owned();
        g.with_run += usize::from(!mine.is_empty());
        if mine.iter().any(|r| done(r) && conclusion(r) == "success") {
            g.green += 1;
            later = Some(true);
        } else if mine.iter().any(|r| done(r) && failed(&conclusion(r))) {
            later = Some(false);
        } else {
            going |= mine.iter().any(|r| !done(r));
            cancelled |= mine.iter().any(done);
        }
        match later {
            Some(true) => g.covered += 1,
            Some(false) => g.not_green += 1,
            None if cancelled && !going => g.not_green += 1,
            None => g.waiting += 1,
        }
    }
    g
}

/// [`Green`] as health's words: Ok for an OK line, when at least half of
/// the commits are under a green run or there was no commit, and Err for a
/// LOW line. Both say every number: the commits, those under a green run
/// (by their own run and by a later commit's), those under a failed or
/// cancelled run, those waiting, and those with a run of their own.
pub(crate) fn green_line(g: Green, repo: Repo) -> Result<String, String> {
    let repo = repo.name();
    if g.commits == 0 {
        return Ok(format!(
            "No commit came to main of {repo} in the last day, so none waits for a green {CHECK} on GitHub"
        ));
    }
    let half = g.covered * 2 >= g.commits;
    let words = format!(
        "{} of the last day's {} commit(s) on main of {repo} are under a green {CHECK} on GitHub, {} ({} by a run of their own, {} by the run of a later commit pushed with them); {} are under a failed or cancelled run; {} wait on a run; {} had a run of their own",
        g.covered,
        g.commits,
        if half { "at least half" } else { "under half" },
        g.green,
        g.covered - g.green,
        g.not_green,
        g.waiting,
        g.with_run
    );
    if half { Ok(words) } else { Err(words) }
}

/// The commits of the checkout `repo`'s main made since `since_s` (seconds
/// since 1970, by the committer's date), its first-parent line newest
/// first, so each commit has the ones before it in the list as its later
/// commits: of origin/main, what GitHub has, and of the checkout's own
/// main when it has no origin/main. None when git can't say.
pub(crate) fn main_commits_since(repo: &Path, since_s: u64) -> Option<Vec<String>> {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(repo)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let main = ["refs/remotes/origin/main", "refs/heads/main"]
        .into_iter()
        .find(|r| git(&["rev-parse", "--verify", "--quiet", r]).is_some())?;
    let since = format!("--since=@{since_s} +0000");
    let out = git(&["log", "--first-parent", &since, "--format=%H", main])?;
    Some(
        out.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// The kept line on the last day's commits of `which` (its checkout
/// `repo`): `ok` or `low` from [`green_line`], or `unread` with why when
/// git or gh gave no list. One `gh run list` of [`CHECK`]'s runs on main
/// made since the day before `now`'s day began, and none when the day has
/// no commit.
fn green_read(which: Repo, repo: &Path, now: u64) -> Value {
    let since = now.saturating_sub(DAY_MS);
    let unread = |why: String| {
        json!({"unread": format!(
            "The last day's commits on main of {} with a green {CHECK}: {why}",
            which.name()
        )})
    };
    let Some(commits) = main_commits_since(repo, since / 1000) else {
        return unread("git gave no list of main's commits".to_owned());
    };
    let runs = if commits.is_empty() {
        Ok(json!([]))
    } else {
        let created = format!(">={}", crate::worker_runs::day_of(since));
        gh_out(
            repo,
            &[
                "run",
                "list",
                "--branch",
                "main",
                "--workflow",
                CHECK,
                "--created",
                &created,
                "--limit",
                DAY_RUNS,
                "--json",
                "workflowName,headSha,status,conclusion",
            ],
        )
        .and_then(|o| {
            serde_json::from_str::<Value>(&o).map_err(|e| format!("gh run list said no list: {e}"))
        })
    };
    match runs.map(|r| green_line(green_commits(&commits, &r), which)) {
        Ok(Ok(l)) => json!({"ok": l}),
        Ok(Err(l)) => json!({"low": l}),
        Err(why) => unread(why),
    }
}

/// How far back [`red_week`] counts.
const WEEK_MS: u64 = 7 * DAY_MS;

/// When a run of `gh run list --json` ended (its `updatedAt`, else when it
/// was made), in ms.
fn run_end_ms(r: &Value) -> Option<u64> {
    ["updatedAt", "createdAt"]
        .iter()
        .find_map(|k| r[*k].as_str().and_then(crate::store::rfc3339_seconds))
        .map(|s| (s * 1000.0) as u64)
}

/// The settled runs of main kept for [`red_week`] (GitHub issue 276): the
/// runs of `runs`, a `gh run list --json` with `databaseId` and
/// `updatedAt`, that passed or failed, merged into `kept` (the last read's)
/// by run id, so a run read again (run again, say) takes its new end. A
/// run that ended over a week before `now` is dropped, but for each
/// workflow's newest such run, which says whether main was red when the
/// week began. Each is `{id, workflow, conclusion, at_ms}`, oldest first.
pub(crate) fn keep_settled(kept: &Value, runs: &Value, now: u64) -> Value {
    let mut all: Vec<Value> = kept.as_array().cloned().unwrap_or_default();
    for r in runs.as_array().into_iter().flatten() {
        let c = r["conclusion"].as_str().unwrap_or("");
        let w = r["workflowName"].as_str().unwrap_or("");
        let (Some(id), Some(at)) = (r["databaseId"].as_u64(), run_end_ms(r)) else {
            continue;
        };
        if r["status"] != json!("completed") || !settled(c) || w.is_empty() {
            continue;
        }
        all.retain(|k| k["id"].as_u64() != Some(id));
        all.push(json!({"id": id, "workflow": w, "conclusion": c, "at_ms": at}));
    }
    all.sort_by_key(|k| k["at_ms"].as_u64().unwrap_or(0));
    let start = now.saturating_sub(WEEK_MS);
    let before: Vec<u64> = {
        let mut newest: Vec<(&str, u64)> = Vec::new();
        for k in &all {
            let at = k["at_ms"].as_u64().unwrap_or(0);
            if at >= start {
                continue;
            }
            let w = k["workflow"].as_str().unwrap_or("");
            let id = k["id"].as_u64().unwrap_or(0);
            match newest.iter_mut().find(|(n, _)| *n == w) {
                Some(n) => n.1 = id,
                None => newest.push((w, id)),
            }
        }
        newest.into_iter().map(|(_, id)| id).collect()
    };
    all.retain(|k| {
        k["at_ms"].as_u64().unwrap_or(0) >= start
            || k["id"].as_u64().is_some_and(|id| before.contains(&id))
    });
    Value::Array(all)
}

/// How long main was red over the week before a time, by [`red_week`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RedWeek {
    /// The time in the week some check of main was red, in ms.
    pub red_ms: u64,
    /// The red spells: a spell starts when a check fails while none is
    /// red, and ends when every check that failed has passed again.
    pub spells: usize,
    /// When the count starts: a week before the time, or the first run
    /// kept when that is later (before it gp can't say).
    pub from_ms: u64,
}

/// How long main's checks were red in the week before `now`, from
/// [`keep_settled`]'s runs: a workflow is red from a failed run's end to
/// the end of its next run that passed, or to `now`, and main is red while
/// any workflow is. None when no run is kept.
pub(crate) fn red_week(kept: &Value, now: u64) -> Option<RedWeek> {
    let runs: Vec<(&str, bool, u64)> = kept
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|k| {
            Some((
                k["workflow"].as_str()?,
                failed(k["conclusion"].as_str()?),
                k["at_ms"].as_u64()?,
            ))
        })
        .collect();
    let first = runs.iter().map(|r| r.2).min()?;
    let start = now.saturating_sub(WEEK_MS);
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut workflows: Vec<&str> = runs.iter().map(|r| r.0).collect();
    workflows.sort_unstable();
    workflows.dedup();
    for w in workflows {
        let mut mine: Vec<(bool, u64)> = runs
            .iter()
            .filter(|r| r.0 == w)
            .map(|r| (r.1, r.2))
            .collect();
        mine.sort_by_key(|r| r.1);
        let mut red_since = None;
        for (red, at) in mine {
            match (red, red_since) {
                (true, None) => red_since = Some(at),
                (false, Some(s)) => {
                    spans.push((s, at));
                    red_since = None;
                }
                _ => {}
            }
        }
        if let Some(s) = red_since {
            spans.push((s, now));
        }
    }
    let mut clipped: Vec<(u64, u64)> = spans
        .into_iter()
        .map(|(a, b)| (a.max(start), b.min(now)))
        .filter(|(a, b)| a < b)
        .collect();
    clipped.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (a, b) in clipped {
        match merged.last_mut() {
            Some(m) if a <= m.1 => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    Some(RedWeek {
        red_ms: merged.iter().map(|(a, b)| b - a).sum(),
        spells: merged.len(),
        from_ms: first.max(start),
    })
}

/// [`red_week`] as health's line, with its tag: OK when no check of main
/// was red, RED with the hours when one was, UNREAD when no run is kept.
/// None of them is a PROBLEM: a check failing now is a problem of its own.
pub(crate) fn red_line(r: Option<RedWeek>, repo: Repo, now: u64) -> String {
    let repo = repo.name();
    let Some(r) = r else {
        return format!(
            "UNREAD   How long main of {repo} was red on GitHub in the last week: no finished run of its checks is kept yet"
        );
    };
    let span = if r.from_ms <= now.saturating_sub(WEEK_MS) {
        "in the last week".to_owned()
    } else {
        format!(
            "in the {:.1} h since {}, when the runs gp keeps begin",
            now.saturating_sub(r.from_ms) as f64 / 3_600_000.0,
            crate::worker_runs::day_of(r.from_ms)
        )
    };
    if r.red_ms == 0 {
        format!("OK       Main of {repo} was never red on GitHub {span}: no check of it failed")
    } else {
        format!(
            "RED      Main of {repo} was red on GitHub for {:.1} h {span}, in {} spell(s), each from a check failing to its next pass",
            r.red_ms as f64 / 3_600_000.0,
            r.spells
        )
    }
}

/// The `gh` to run: $GP_GH, else gh on the PATH, else Homebrew's (gp serve
/// started from launchd has a short PATH).
fn gh() -> String {
    if let Ok(g) = std::env::var("GP_GH")
        && !g.is_empty()
    {
        return g;
    }
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join("gh").is_file()))
        .unwrap_or(false);
    if !on_path {
        for g in ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"] {
            if Path::new(g).is_file() {
                return g.to_owned();
            }
        }
    }
    "gh".to_owned()
}

/// One `gh` call in `repo`, stopped after [`GH_LIMIT`]: its stdout, or why
/// it gave none.
fn gh_out(repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new(gh())
        .args(args)
        .current_dir(repo)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("couldn't run gh: {e}"))?;
    let drain = |p: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut p) = p {
                let _ = p.by_ref().take(LOG_MAX as u64).read_to_end(&mut b);
                // Read the rest so gh never blocks on a full pipe.
                let _ = std::io::copy(&mut p, &mut std::io::sink());
            }
            b
        })
    };
    let out = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() < GH_LIMIT => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "gh {} took over {} s",
                    args.join(" "),
                    GH_LIMIT.as_secs()
                ));
            }
            Err(e) => return Err(format!("couldn't wait for gh: {e}")),
        }
    };
    let out = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let err = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    if status.success() {
        Ok(out)
    } else {
        let e = err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        Err(format!(
            "gh {} failed: {}",
            args[..2.min(args.len())].join(" "),
            crate::next::cut(e, 160)
        ))
    }
}

/// Reads `which`'s checks on GitHub now, `gh` run in its checkout `repo`:
/// the read as kept in [`file`], with each failed run's log kept at
/// [`log_file`]. With `start` (gp serve's runner, not `gp loop health` by
/// hand), a games job waiting over an hour for the self-hosted runner
/// starts it ([`start_runner`]).
pub(crate) fn read_now(home: &Path, which: Repo, repo: &Path, now: u64, start: bool) -> Value {
    // The settled runs the last read kept, for the week's red time.
    let was_settled = kept(home, which)
        .map(|v| v["settled"].clone())
        .unwrap_or(Value::Null);
    let runs = gh_out(
        repo,
        &[
            "run",
            "list",
            "--branch",
            "main",
            "--limit",
            "60",
            "--json",
            "databaseId,workflowName,headSha,status,conclusion,url,createdAt,updatedAt",
        ],
    )
    .and_then(|o| {
        serde_json::from_str::<Value>(&o).map_err(|e| format!("gh run list said no list: {e}"))
    });
    let runs = match runs {
        Ok(r) => r,
        Err(why) => {
            let mut v = json!({"read_ms": now, "unread": why});
            if which == Repo::Gameprinter && !was_settled.is_null() {
                v["settled"] = was_settled;
            }
            return v;
        }
    };
    let mut lines = Vec::new();
    for s in standings(&runs, which) {
        let (steps, why, log) = if s.failed_in_a_row > 0 {
            let id = s.id.to_string();
            let steps = gh_out(repo, &["run", "view", &id, "--json", "jobs"])
                .ok()
                .and_then(|o| serde_json::from_str::<Value>(&o).ok())
                .map(|j| failed_steps(&j))
                .unwrap_or_default();
            let text = gh_out(repo, &["run", "view", &id, "--log-failed"]).ok();
            let why = text.as_deref().map(why_lines).unwrap_or_default();
            let log = text.and_then(|t| keep_log(home, &s, &t));
            (steps, why, log)
        } else {
            (Vec::new(), Vec::new(), None)
        };
        // A failure with a newer run going is held back until that run ends,
        // and one main here is past with commits GitHub has no run of until
        // they are pushed and run.
        let waiting = waiting_line(&s).or_else(|| {
            (s.failed_in_a_row > 0 && s.running.is_none())
                .then(|| unpushed_line(&s, past_on_main(repo, &s.sha)))
                .flatten()
        });
        lines.push(match (waiting, line(&s, &steps, &why, log.as_deref())) {
            (_, Ok(l)) => json!({"ok": l}),
            (Some(w), Err((p, _))) => json!({"waiting": w, "held": p}),
            (None, Err((p, under))) => json!({"problem": p, "under": under}),
        });
    }
    // A run sitting queued: the jobs waiting, with their runners' labels.
    let runner = Some(runner_dir(home)).filter(|d| d.join("run.sh").is_file());
    for l in long_runs(&runs, which, now) {
        let jobs = gh_out(
            repo,
            &[
                "api",
                &format!("repos/{{owner}}/{{repo}}/actions/runs/{}/jobs", l.id),
            ],
        )
        .ok()
        .and_then(|o| serde_json::from_str::<Value>(&o).ok())
        .map(|j| waiting_jobs(&j))
        .unwrap_or_default();
        if let Some((p, mut under)) = long_line(&l, &jobs, runner.as_deref()) {
            let self_hosted = jobs
                .iter()
                .any(|(_, labels)| labels.iter().any(|x| x == "self-hosted"));
            if let (true, true, Some(dir)) = (
                start && which == Repo::Games,
                self_hosted,
                runner.as_deref(),
            ) {
                under.push(start_runner(home, dir, now));
            }
            lines.push(json!({"problem": p, "under": under}));
        }
    }
    // The last day's commits on main with a green check, for the tools
    // repo (GitHub issue 122).
    if which == Repo::Gameprinter {
        lines.push(green_read(which, repo, now));
        let settled = keep_settled(&was_settled, &runs, now);
        return json!({"read_ms": now, "lines": lines, "settled": settled});
    }
    json!({"read_ms": now, "lines": lines})
}

/// Writes a failed run's log to [`log_file`], its first line naming the
/// run, the commit and its address: the file, or None when it couldn't be
/// written.
fn keep_log(home: &Path, s: &Standing, log: &str) -> Option<PathBuf> {
    let f = log_file(home, s.repo, &s.workflow);
    std::fs::create_dir_all(f.parent()?).ok()?;
    let head = format!(
        "GitHub's {} of {} on main at {}, run {} ({}): gh run view {} --log-failed\n",
        s.workflow,
        s.repo.name(),
        s.sha,
        s.id,
        s.url,
        s.id
    );
    let tmp = f.with_extension("log.tmp");
    std::fs::write(&tmp, format!("{head}{log}")).ok()?;
    std::fs::rename(&tmp, &f).ok()?;
    Some(f)
}

const REPOS: [Repo; 2] = [Repo::Gameprinter, Repo::Games];

fn kept(home: &Path, repo: Repo) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(file(home, repo)).ok()?).ok()
}

fn fresh(home: &Path, repo: Repo, now: u64) -> bool {
    kept(home, repo)
        .and_then(|v| v["read_ms"].as_u64())
        .is_some_and(|t| now.saturating_sub(t) < EVERY_MS)
}

fn keep(home: &Path, repo: Repo, v: &Value) {
    let f = file(home, repo);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = f.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

/// Reads GitHub for each of `repos` (from [`repos`]) whose kept read is
/// older than [`EVERY_MS`] (`gp loop health` by hand, before its checks).
pub(crate) fn refresh(home: &Path, repos: &[(Repo, PathBuf)]) {
    let now = gp_mcp::asks::now_ms();
    if !crate::trouble::live_home(home) {
        return;
    }
    for (which, dir) in repos {
        if !fresh(home, *which, now) {
            keep(home, *which, &read_now(home, *which, dir, now, false));
        }
    }
}

static READING: AtomicBool = AtomicBool::new(false);

/// [`refresh`] on a thread of its own, one at a time (gp serve's runner,
/// whose heartbeat mustn't wait on GitHub).
pub(crate) fn refresh_behind(home: &Path, repos: Vec<(Repo, PathBuf)>) {
    let now = gp_mcp::asks::now_ms();
    let stale: Vec<(Repo, PathBuf)> = repos
        .into_iter()
        .filter(|(which, _)| !fresh(home, *which, now))
        .collect();
    if !crate::trouble::live_home(home) || stale.is_empty() || READING.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let home = home.to_path_buf();
    std::thread::spawn(move || {
        for (which, dir) in stale {
            keep(
                &home,
                which,
                &read_now(&home, which, &dir, gp_mcp::asks::now_ms(), true),
            );
        }
        READING.store(false, Ordering::SeqCst);
    });
}

/// The failures health holds back while a newer run goes (their PROBLEM
/// words, for crate::trouble to keep their rows open), of every repo read,
/// or None when the kept reads can't say: there is none yet, or gh couldn't
/// read GitHub for one of them.
pub(crate) fn held(home: &Path) -> Option<Vec<String>> {
    let mut held = Vec::new();
    let mut any = false;
    for v in REPOS.iter().filter_map(|r| kept(home, *r)) {
        if v["unread"].is_string() {
            return None;
        }
        any = true;
        held.extend(
            v["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l["held"].as_str())
                .map(str::to_owned),
        );
    }
    any.then_some(held)
}

/// Health's lines from the kept reads, gameprinter's then the games
/// repo's: Ok lines, Err problems with the lines that go under each, and an
/// UNREAD line for a repo gh couldn't say of. The Ok lines are OK, WAITING,
/// LOW (under half of the last day's commits with a green check,
/// [`green_line`]) and UNREAD for that count alone, and the week's red
/// time as OK, RED or UNREAD ([`red_line`]).
pub(crate) fn health_lines(home: &Path, now: u64) -> Vec<Result<String, (String, Vec<String>)>> {
    REPOS
        .iter()
        .flat_map(|r| repo_lines(home, *r, now))
        .collect()
}

fn repo_lines(home: &Path, repo: Repo, now: u64) -> Vec<Result<String, (String, Vec<String>)>> {
    let Some(v) = kept(home, repo) else {
        return Vec::new();
    };
    let ago = now.saturating_sub(v["read_ms"].as_u64().unwrap_or(0)) / 60_000;
    let read = if ago == 0 {
        "read under a minute ago".to_owned()
    } else {
        format!("read {ago} min ago")
    };
    if let Some(why) = v["unread"].as_str() {
        return vec![Ok(format!(
            "UNREAD   GitHub's checks of the {} repo's main ({read}): {why}",
            repo.name()
        ))];
    }
    let mut out = Vec::new();
    for l in v["lines"].as_array().into_iter().flatten() {
        if let Some(ok) = l["ok"].as_str() {
            out.push(Ok(format!("OK       {ok} ({read})")));
        } else if let Some(w) = l["waiting"].as_str() {
            out.push(Ok(format!("WAITING  {w} ({read})")));
        } else if let Some(w) = l["low"].as_str() {
            out.push(Ok(format!("LOW      {w} ({read})")));
        } else if let Some(w) = l["unread"].as_str() {
            out.push(Ok(format!("UNREAD   {w} ({read})")));
        } else if let Some(p) = l["problem"].as_str() {
            let under = l["under"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            out.push(Err((p.to_owned(), under)));
        }
    }
    // How long main was red over the week before now (GitHub issue 276).
    if v.get("settled").is_some() {
        let r = red_week(&v["settled"], now);
        out.push(Ok(format!("{} ({read})", red_line(r, repo, now))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &str, id: u64, sha: &str, status: &str, c: &str) -> Value {
        json!({"workflowName": w, "databaseId": id, "headSha": sha, "status": status,
               "conclusion": c, "url": format!("https://github.com/o/r/actions/runs/{id}")})
    }

    #[test]
    fn a_check_failing_on_main_is_a_problem_naming_its_step_and_fail_line() {
        // gh run list, newest first: check-web failed on its last three
        // finished runs (one cancelled between them, one still running),
        // check passed, site failed once before passing.
        let runs = json!([
            run("check-web", 9, "", "in_progress", ""),
            run("check-web", 8, "aa015082aaaa", "completed", "failure"),
            run("check", 7, "aa015082aaaa", "completed", "success"),
            run("check-web", 6, "b8d68308bbbb", "completed", "cancelled"),
            run("check-web", 5, "b8d68308bbbb", "completed", "failure"),
            run("site", 4, "7405143dcccc", "completed", "success"),
            run("check-web", 3, "7a2abdffdddd", "completed", "failure"),
            run("site", 2, "7a2abdffdddd", "completed", "failure"),
            run("check-web", 1, "f5f1e226eeee", "completed", "success"),
            run("check-web", 0, "f5f1e226eeee", "completed", "failure"),
        ]);
        let s = standings(&runs, Repo::Gameprinter);
        assert_eq!(
            s.iter()
                .map(|s| (s.workflow.as_str(), s.id, s.failed_in_a_row))
                .collect::<Vec<_>>(),
            vec![("check-web", 8, 3), ("check", 7, 0), ("site", 4, 0)]
        );
        assert_eq!(s[0].running.as_deref(), Some(""));
        let jobs = json!({"jobs": [
            {"name": "build", "conclusion": "success", "steps": []},
            {"name": "web", "conclusion": "failure", "steps": [
                {"name": "players", "conclusion": "success"},
                {"name": "mechanic-page", "conclusion": "failure"},
                {"name": "page", "conclusion": "skipped"}]}]});
        let steps = failed_steps(&jobs);
        assert_eq!(steps, vec!["mechanic-page (job web)"]);
        let log = "web\tmechanic-page\t2026-11-25T10:00:00.1234567Z ok the root\n\
                   web\tmechanic-page\t2026-11-25T10:01:00.1234567Z \u{1b}[31mFAIL timed out: the game's page\u{1b}[0m\n\
                   web\tmechanic-page\t2026-11-25T10:01:01.1234567Z ##[error]Process completed with exit code 1.\n";
        let why = why_lines(log);
        assert_eq!(why, vec!["FAIL timed out: the game's page"]);
        let Err((words, under)) = line(&s[0], &steps, &why, None) else {
            panic!("a failing check is a problem");
        };
        assert!(words.starts_with("GitHub's check-web of gameprinter fails on main at mechanic-page (job web): its last 3 finished run(s) failed, the newest on aa015082."), "{words}");
        assert_eq!(under[0], "           FAIL timed out: the game's page");
        assert_eq!(
            line(&s[1], &[], &[], None),
            Ok("GitHub's check of gameprinter passes on main at aa015082".to_owned())
        );
        // The next push failing the same way is the same trouble row.
        let later = Standing {
            id: 12,
            sha: "0c0ffee12345".into(),
            failed_in_a_row: 4,
            ..s[0].clone()
        };
        let Err((again, _)) = line(&later, &steps, &[], None) else {
            panic!()
        };
        assert_eq!(crate::trouble::key(&words), crate::trouble::key(&again));
        // With no FAIL line, GitHub's own error says why.
        assert_eq!(
            why_lines(
                "j\ts\t2026-11-25T10:01:01.1234567Z ##[error]Process completed with exit code 1."
            ),
            vec!["Process completed with exit code 1."]
        );
    }

    /// `just check` prints no FAIL line: its failed step, its failed test
    /// run, the tests cargo failed and the first panic are what say why, and
    /// GitHub's "exit code 1" isn't kept beside them (2026-11-27: health kept
    /// only that for 1c2cc41a). The failed steps' log is kept where a
    /// worker can read it, named after the part of the words the trouble
    /// row's key keeps, so the row stays the one it was.
    #[test]
    fn a_just_check_failure_names_its_step_and_tests_and_its_log_is_kept() {
        let at = "check\tRun just check\t2026-11-27T05:00:00.1234567Z ";
        let log = [
            "check-step: fmt 1.2 s",
            "running 3 tests",
            "test loop_train::tests::a_train_lands_two ... ok",
            "test loop_train::tests::a_train_lands_one ... FAILED",
            "test runner_limits::tests::a_run_past_its_limit_is_cut ... FAILED",
            "---- loop_train::tests::a_train_lands_one stdout ----",
            "thread 'loop_train::tests::a_train_lands_one' panicked at crates/gp-cli/src/loop_train.rs:900:9:",
            "assertion `left == right` failed: the tree",
            "tests: rest failed; its output:",
            "check-step: test 812.0 s (failed)",
            "##[error]Process completed with exit code 1.",
        ]
        .iter()
        .map(|l| format!("{at}{l}\n"))
        .collect::<String>();
        assert_eq!(
            why_lines(&log),
            vec![
                "check-step: test 812.0 s (failed)",
                "tests: rest failed; its output:",
                "test loop_train::tests::a_train_lands_one ... FAILED",
                "test runner_limits::tests::a_run_past_its_limit_is_cut ... FAILED",
                "thread 'loop_train::tests::a_train_lands_one' panicked at crates/gp-cli/src/loop_train.rs:900:9:",
                "assertion `left == right` failed: the tree",
            ]
        );

        let home = tempfile::tempdir().unwrap();
        let s = Standing {
            repo: Repo::Gameprinter,
            workflow: "check".into(),
            id: 46113570452,
            sha: "1c2cc41ab7d1".into(),
            url: "https://github.com/o/r/actions/runs/46113570452".into(),
            failed_in_a_row: 1,
            running: None,
        };
        let f = keep_log(home.path(), &s, &log).unwrap();
        assert_eq!(f, log_file(home.path(), Repo::Gameprinter, "check"));
        assert!(
            f.ends_with("work/loop/github-failed-check.log"),
            "{}",
            f.display()
        );
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.starts_with("GitHub's check of gameprinter on main at 1c2cc41ab7d1, run 46113570452 (https://github.com/o/r/actions/runs/46113570452): gh run view 46113570452 --log-failed\n"), "{text}");
        assert!(text.ends_with(&log));
        assert_eq!(
            log_file(home.path(), Repo::Gameprinter, "chant release")
                .file_name()
                .unwrap(),
            "github-failed-chant-release.log"
        );
        assert_eq!(
            log_file(home.path(), Repo::Games, "check")
                .file_name()
                .unwrap(),
            "github-failed-games-check.log"
        );

        let steps = vec!["Run just check (job check)".to_owned()];
        let why = why_lines(&log);
        let Err((words, under)) = line(&s, &steps, &why, Some(&f)) else {
            panic!("a failing check is a problem")
        };
        assert!(
            words.ends_with(&format!(
                "prints the whole failure. Its failed steps' log, read by health, is at {} (a worker's shell runs no gh; read it there).",
                f.display()
            )),
            "{words}"
        );
        assert_eq!(under.len(), 7, "{under:?}");
        assert_eq!(under[0], "           check-step: test 812.0 s (failed)");
        assert_eq!(
            under[6],
            "           https://github.com/o/r/actions/runs/46113570452"
        );
        let Err((unkept, _)) = line(&s, &steps, &[], None) else {
            panic!()
        };
        assert_eq!(crate::trouble::key(&words), crate::trouble::key(&unkept));
    }

    /// A failure with a newer run of its workflow still going is held back
    /// as a WAITING line (2026-11-26: check-web's fix b32f4590 was still
    /// running while health filed aa015082's failure); a run still going
    /// that is older than the settled one holds nothing.
    #[test]
    fn a_failure_with_a_newer_run_going_waits_for_it() {
        let runs = json!([
            run("check-web", 3, "b32f4590ffff", "in_progress", ""),
            run("check-web", 2, "aa015082aaaa", "completed", "failure"),
            run("site", 1, "aa015082aaaa", "completed", "failure"),
            run("site", 0, "0c0ffee12345", "queued", ""),
        ]);
        let s = standings(&runs, Repo::Gameprinter);
        assert_eq!(s[0].running.as_deref(), Some("b32f4590ffff"));
        assert_eq!(s[1].running, None, "its run going is older");
        let w = waiting_line(&s[0]).unwrap();
        assert!(w.starts_with("GitHub's check-web of gameprinter failed on main at aa015082"));
        assert!(w.contains("newer run on b32f4590 is still going"));
        assert_eq!(waiting_line(&s[1]), None);
        let ended = Standing {
            running: None,
            ..s[0].clone()
        };
        assert_eq!(waiting_line(&ended), None);
    }

    /// A failure main here is past with commits origin/main hasn't is held
    /// back as WAITING: with nothing pushed, GitHub never runs the fix, and
    /// health filed the same row after each worker set it done
    /// (trouble-github-s-check-of-gameprinter-fails-on-f5e415). Once they
    /// are pushed, or main holds nothing past it, it is a PROBLEM again.
    #[test]
    fn a_failure_main_is_past_with_unpushed_commits_waits() {
        let d = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let o = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(d.path())
                .output()
                .unwrap();
            assert!(o.status.success(), "{args:?}: {o:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["commit", "-q", "--allow-empty", "-m", "failed"]);
        let failed = git(&["rev-parse", "HEAD"]);
        git(&["update-ref", "refs/remotes/origin/main", &failed]);
        git(&["commit", "-q", "--allow-empty", "-m", "fix"]);
        git(&["commit", "-q", "--allow-empty", "-m", "after"]);
        assert_eq!(past_on_main(d.path(), &failed), 2);
        let runs = json!([run("check", 7, &failed, "completed", "failure")]);
        let s = standings(&runs, Repo::Gameprinter);
        let w = unpushed_line(&s[0], past_on_main(d.path(), &failed)).unwrap();
        assert!(
            w.starts_with(&format!(
                "GitHub's check of gameprinter failed on main at {}, and main here is 2 commit(s) past it",
                &failed[..8]
            )),
            "{w}"
        );
        // Pushed: GitHub has them, so no wait (a run that never came, or
        // one that will, is GitHub's to say).
        let fix = git(&["rev-parse", "HEAD~1"]);
        git(&["update-ref", "refs/remotes/origin/main", &fix]);
        assert_eq!(past_on_main(d.path(), &failed), 1, "only the unpushed one");
        let tip = git(&["rev-parse", "HEAD"]);
        git(&["update-ref", "refs/remotes/origin/main", &tip]);
        assert_eq!(past_on_main(d.path(), &failed), 0);
        assert_eq!(unpushed_line(&s[0], 0), None);
        // A commit main doesn't hold counts nothing.
        git(&["checkout", "-q", "-b", "side", &failed]);
        git(&["commit", "-q", "--allow-empty", "-m", "side"]);
        let side = git(&["rev-parse", "HEAD"]);
        git(&["update-ref", "refs/remotes/origin/main", &failed]);
        assert_eq!(past_on_main(d.path(), &side), 0);
        // A passing check, or one with a newer run going, isn't this wait.
        let passing = Standing {
            failed_in_a_row: 0,
            ..s[0].clone()
        };
        assert_eq!(unpushed_line(&passing, 2), None);
        let going = Standing {
            running: Some("b32f4590".into()),
            ..s[0].clone()
        };
        assert_eq!(unpushed_line(&going, 2), None);
    }

    /// GitHub issue 276: how long main's checks were red over the last
    /// week, from made-up runs as `gh run list --json` prints them (newest
    /// first) and a fixed clock, through the kept read to health's line.
    #[test]
    fn health_counts_the_hours_mains_checks_were_red_in_the_last_week() {
        let ms = |t: &str| (crate::store::rfc3339_seconds(t).unwrap() * 1000.0) as u64;
        let now = ms("2026-12-18T12:00:00Z");
        let r = |w: &str, id: u64, status: &str, c: &str, end: &str| {
            json!({"workflowName": w, "databaseId": id, "headSha": "a", "status": status,
                   "conclusion": c, "createdAt": "2026-11-01T00:00:00Z", "updatedAt": end})
        };
        let runs = json!([
            // site failed two hours ago and hasn't passed since: 2 h.
            r("site", 9, "completed", "failure", "2026-12-18T10:00:00Z"),
            r("check", 8, "in_progress", "", "2026-12-18T11:00:00Z"),
            // A cancelled run says nothing.
            r("check", 7, "completed", "cancelled", "2026-12-14T00:00:00Z"),
            // check-web red 00:00 to 03:00 and check 02:00 to 04:00: one
            // spell of 4 h.
            r("check", 6, "completed", "success", "2026-12-13T04:00:00Z"),
            r(
                "check-web",
                5,
                "completed",
                "success",
                "2026-12-13T03:00:00Z"
            ),
            r("check", 4, "completed", "failure", "2026-12-13T02:00:00Z"),
            r(
                "check-web",
                3,
                "completed",
                "failure",
                "2026-12-13T00:00:00Z"
            ),
            // check red from before the week to six hours into it: 6 h.
            r("check", 2, "completed", "success", "2026-12-11T18:00:00Z"),
            r("check", 1, "completed", "failure", "2026-12-10T00:00:00Z"),
            // Older than check's last run before the week: dropped.
            r("check", 0, "completed", "success", "2026-12-01T00:00:00Z"),
        ]);
        let settled = keep_settled(&Value::Null, &runs, now);
        let ids: Vec<u64> = settled
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k["id"].as_u64().unwrap())
            .collect();
        assert_eq!(
            ids,
            [1, 2, 3, 4, 5, 6, 9],
            "oldest first; no cancelled, going or old run"
        );
        let week = red_week(&settled, now).unwrap();
        assert_eq!(week.red_ms, 12 * 3_600_000, "6 h + 4 h + 2 h");
        assert_eq!(week.spells, 3);
        assert_eq!(week.from_ms, now - WEEK_MS);
        // Kept and read again: the next read keeps them, and run 9 run
        // again and passed an hour ago ends site's spell there.
        let again = keep_settled(
            &settled,
            &json!([r("site", 9, "completed", "success", "2026-12-18T11:00:00Z")]),
            now,
        );
        assert_eq!(red_week(&again, now).unwrap().red_ms, 10 * 3_600_000);
        // Through a home's kept read to health: a RED line, no PROBLEM.
        let home = tempfile::tempdir().unwrap();
        keep(
            home.path(),
            Repo::Gameprinter,
            &json!({"read_ms": now - 60_000, "lines": [], "settled": settled}),
        );
        assert_eq!(
            health_lines(home.path(), now),
            vec![Ok("RED      Main of gameprinter was red on GitHub for 12.0 h in the last week, in 3 spell(s), each from a check failing to its next pass (read 1 min ago)".to_owned())]
        );
        // A week with no red: a plain OK line.
        let green = keep_settled(
            &Value::Null,
            &json!([
                r("check", 2, "completed", "success", "2026-12-17T00:00:00Z"),
                r("check", 1, "completed", "success", "2026-12-01T00:00:00Z"),
            ]),
            now,
        );
        keep(
            home.path(),
            Repo::Gameprinter,
            &json!({"read_ms": now, "lines": [], "settled": green}),
        );
        assert_eq!(
            health_lines(home.path(), now),
            vec![Ok("OK       Main of gameprinter was never red on GitHub in the last week: no check of it failed (read under a minute ago)".to_owned())]
        );
        // Runs kept for less than a week say from when; none kept says so.
        let short = keep_settled(
            &Value::Null,
            &json!([r(
                "check",
                1,
                "completed",
                "failure",
                "2026-12-17T12:00:00Z"
            )]),
            now,
        );
        assert_eq!(
            red_line(red_week(&short, now), Repo::Gameprinter, now),
            "RED      Main of gameprinter was red on GitHub for 24.0 h in the 24.0 h since 2026-12-17, when the runs gp keeps begin, in 1 spell(s), each from a check failing to its next pass"
        );
        assert_eq!(red_week(&json!([]), now), None);
        assert!(red_line(None, Repo::Gameprinter, now).starts_with("UNREAD   "));
    }

    #[test]
    fn health_reads_the_kept_read_and_a_test_home_never_asks_github() {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        assert!(health_lines(home.path(), 0).is_empty());
        assert_eq!(held(home.path()), None, "nothing read yet");
        // A home in the temp folder: no gh is run and nothing is kept.
        let both = [
            (Repo::Gameprinter, repo.path().to_path_buf()),
            (Repo::Games, repo.path().to_path_buf()),
        ];
        refresh(home.path(), &both);
        assert!(!file(home.path(), Repo::Gameprinter).exists());
        assert!(!file(home.path(), Repo::Games).exists());
        assert!(
            file(home.path(), Repo::Games).ends_with("work/loop/github-checks-games.json"),
            "the games repo's read is kept apart"
        );
        keep(
            home.path(),
            Repo::Gameprinter,
            &json!({"read_ms": 0, "lines": [
            {"ok": "GitHub's check of gameprinter passes on main at aa015082"},
            {"problem": "GitHub's check-web of gameprinter fails on main", "under": ["           FAIL x"]},
            {"waiting": "red", "held": "red"}]}),
        );
        let l = health_lines(home.path(), 120_000);
        assert_eq!(
            l[0],
            Ok("OK       GitHub's check of gameprinter passes on main at aa015082 (read 2 min ago)".to_owned())
        );
        assert_eq!(
            l[1],
            Err((
                "GitHub's check-web of gameprinter fails on main".to_owned(),
                vec!["           FAIL x".to_owned()]
            ))
        );
        assert_eq!(l[2], Ok("WAITING  red (read 2 min ago)".to_owned()));
        assert_eq!(held(home.path()), Some(vec!["red".to_owned()]));
        // The games repo's read comes after gameprinter's, and its held
        // failures join gameprinter's.
        keep(
            home.path(),
            Repo::Games,
            &json!({"read_ms": 60_000, "lines": [
            {"ok": "GitHub's check of games passes on main at 0c0ffee1"},
            {"waiting": "games red", "held": "games red"}]}),
        );
        let l = health_lines(home.path(), 120_000);
        assert_eq!(l.len(), 5);
        assert_eq!(
            l[3],
            Ok(
                "OK       GitHub's check of games passes on main at 0c0ffee1 (read 1 min ago)"
                    .to_owned()
            )
        );
        assert_eq!(
            held(home.path()),
            Some(vec!["red".to_owned(), "games red".to_owned()])
        );
        keep(
            home.path(),
            Repo::Games,
            &json!({"read_ms": 0, "unread": "gh auth status failed: not logged in"}),
        );
        assert_eq!(held(home.path()), None, "gh couldn't say of the games repo");
        assert_eq!(
            health_lines(home.path(), 1000)[3],
            Ok("UNREAD   GitHub's checks of the games repo's main (read under a minute ago): gh auth status failed: not logged in".to_owned())
        );
    }

    /// GitHub issue 122: the last day's commits on main, newest first,
    /// counted against a listing of the runs of check, as `gh run list
    /// --json` prints it. A commit is under a green check by its own run
    /// or by the nearest settled run on a later commit; a failed run
    /// stands for its own batch whatever passes later; a cancelled run
    /// and one still going pass over to the next later run.
    #[test]
    fn the_last_days_commits_are_counted_against_the_runs_of_check() {
        let runs: Value = serde_json::from_str(
            r#"[
          {"workflowName": "check", "headSha": "n1", "status": "in_progress", "conclusion": ""},
          {"workflowName": "check", "headSha": "m1", "status": "queued", "conclusion": null},
          {"workflowName": "check", "headSha": "k1", "status": "completed", "conclusion": "success"},
          {"workflowName": "check", "headSha": "j1", "status": "completed", "conclusion": "cancelled"},
          {"workflowName": "check", "headSha": "h1", "status": "completed", "conclusion": "success"},
          {"workflowName": "check", "headSha": "g1", "status": "completed", "conclusion": "failure"},
          {"workflowName": "check", "headSha": "d1", "status": "completed", "conclusion": "cancelled"},
          {"workflowName": "check", "headSha": "d1", "status": "completed", "conclusion": "success"},
          {"workflowName": "check-web", "headSha": "d2", "status": "completed", "conclusion": "failure"},
          {"workflowName": "check", "headSha": "0ld", "status": "completed", "conclusion": "failure"}
        ]"#,
        )
        .unwrap();
        let list = |c: &[&str]| -> Vec<String> { c.iter().map(|c| (*c).to_owned()).collect() };
        let count = |c: &[&str]| green_commits(&list(c), &runs);
        let green = |commits, with_run, green, covered, not_green, waiting| Green {
            commits,
            with_run,
            green,
            covered,
            not_green,
            waiting,
        };
        // A batch of four with a green run on its head, d1 (which also
        // has a cancelled run): all four are under it. d2 has only
        // another workflow's failed run, which counts nowhere.
        let batch = ["d1", "d2", "d3", "d4"];
        assert_eq!(count(&batch), green(4, 1, 1, 4, 0, 0));
        assert_eq!(
            green_line(count(&batch), Repo::Gameprinter),
            Ok("4 of the last day's 4 commit(s) on main of gameprinter are under a green check on GitHub, at least half (1 by a run of their own, 3 by the run of a later commit pushed with them); 0 are under a failed or cancelled run; 0 wait on a run; 1 had a run of their own".to_owned())
        );
        // A batch whose head run failed, g1, and the next push, h1, is
        // green: the failed batch's three stay not green.
        let failed_then_green = ["h1", "g1", "g2", "g3"];
        assert_eq!(count(&failed_then_green), green(4, 2, 1, 1, 3, 0));
        // A commit with a cancelled run of its own, j1, and the commit
        // pushed with it, under a green later run, k1: both green.
        let cancelled_then_green = ["k1", "j1", "j2"];
        assert_eq!(count(&cancelled_then_green), green(3, 2, 1, 3, 0, 0));
        // The newest commits: a run in progress, one queued, and the
        // commit pushed with it wait. A newer commit with no run yet
        // waits too.
        assert_eq!(count(&["n1", "m1", "m2"]), green(3, 2, 0, 0, 0, 3));
        assert_eq!(count(&["p1", "n1"]), green(2, 1, 0, 0, 0, 2));
        // A cancelled run with nothing after it is not green, and with a
        // run going after it it waits for that run.
        assert_eq!(count(&["j1", "j2"]), green(2, 1, 0, 0, 2, 0));
        assert_eq!(count(&["n1", "j1", "j2"]), green(3, 2, 0, 0, 0, 3));
        // The whole day, newest first, and its line.
        let day = [
            "n1", "m1", "m2", "k1", "j1", "j2", "h1", "g1", "g2", "g3", "d1", "d2", "d3", "d4",
        ];
        let g = count(&day);
        assert_eq!(g, green(14, 7, 3, 8, 3, 3));
        assert_eq!(g.covered + g.not_green + g.waiting, g.commits);
        assert_eq!(
            green_line(g, Repo::Gameprinter),
            Ok("8 of the last day's 14 commit(s) on main of gameprinter are under a green check on GitHub, at least half (3 by a run of their own, 5 by the run of a later commit pushed with them); 3 are under a failed or cancelled run; 3 wait on a run; 7 had a run of their own".to_owned())
        );
        // Under half is LOW, decided on the covered count: 1 of 4.
        assert_eq!(
            green_line(count(&failed_then_green), Repo::Gameprinter),
            Err("1 of the last day's 4 commit(s) on main of gameprinter are under a green check on GitHub, under half (1 by a run of their own, 0 by the run of a later commit pushed with them); 3 are under a failed or cancelled run; 0 wait on a run; 2 had a run of their own".to_owned())
        );
        // Half is enough: 2 of 4, one of them by a later commit's run.
        assert!(green_line(count(&["k1", "j1", "g1", "g2"]), Repo::Gameprinter).is_ok());
        // No run read: every commit waits, which is LOW. No commit: OK.
        assert_eq!(
            green_commits(&list(&day), &json!([])),
            green(14, 0, 0, 0, 0, 14)
        );
        assert!(green_line(green_commits(&list(&day), &json!(null)), Repo::Gameprinter).is_err());
        assert_eq!(count(&[]), green(0, 0, 0, 0, 0, 0));
        assert_eq!(
            green_line(count(&[]), Repo::Gameprinter),
            Ok("No commit came to main of gameprinter in the last day, so none waits for a green check on GitHub".to_owned())
        );
    }

    /// GitHub issue 122: the day's commits are those of origin/main, which
    /// GitHub has, by the committer's date; a checkout with no origin/main
    /// gives its own main's. The kept line is OK, LOW or UNREAD in health,
    /// never a problem, and a LOW line holds no failure back.
    #[test]
    fn the_days_commits_are_origin_mains_and_a_low_share_is_no_problem() {
        let d = tempfile::tempdir().unwrap();
        let now_s = gp_mcp::asks::now_ms() / 1000;
        let git = |at: u64, args: &[&str]| {
            let date = format!("@{at} +0000");
            let o = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .env("GIT_COMMITTER_DATE", &date)
                .env("GIT_AUTHOR_DATE", &date)
                .current_dir(d.path())
                .output()
                .unwrap();
            assert!(o.status.success(), "{args:?}: {o:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        let hour = 3600;
        assert_eq!(main_commits_since(d.path(), 0), None, "no repository");
        git(now_s, &["init", "-q", "-b", "main"]);
        assert_eq!(main_commits_since(d.path(), 0), None, "no main yet");
        git(
            now_s - 30 * hour,
            &["commit", "-q", "--allow-empty", "-m", "old"],
        );
        git(
            now_s - 20 * hour,
            &["commit", "-q", "--allow-empty", "-m", "one"],
        );
        let one = git(now_s, &["rev-parse", "HEAD"]);
        git(
            now_s - 2 * hour,
            &["commit", "-q", "--allow-empty", "-m", "two"],
        );
        let two = git(now_s, &["rev-parse", "HEAD"]);
        let since = now_s - 24 * hour;
        // No origin/main: the checkout's own main, newest first.
        assert_eq!(
            main_commits_since(d.path(), since),
            Some(vec![two.clone(), one.clone()])
        );
        assert_eq!(main_commits_since(d.path(), now_s - hour), Some(Vec::new()));
        assert_eq!(main_commits_since(d.path(), 0).map(|c| c.len()), Some(3));
        // origin/main behind: the commit not pushed is not counted.
        git(now_s, &["update-ref", "refs/remotes/origin/main", &one]);
        assert_eq!(main_commits_since(d.path(), since), Some(vec![one.clone()]));

        // The kept lines in health: LOW and UNREAD are lines, not problems.
        let home = tempfile::tempdir().unwrap();
        keep(
            home.path(),
            Repo::Gameprinter,
            &json!({"read_ms": 0, "lines": [
            {"ok": "9 of the last day's 14 commit(s) got a green check"},
            {"low": "2 of the last day's 14 commit(s) got a green check"},
            {"unread": "The last day's commits: gh run list failed: no network"}]}),
        );
        assert_eq!(
            health_lines(home.path(), 60_000),
            vec![
                Ok("OK       9 of the last day's 14 commit(s) got a green check (read 1 min ago)".to_owned()),
                Ok("LOW      2 of the last day's 14 commit(s) got a green check (read 1 min ago)".to_owned()),
                Ok("UNREAD   The last day's commits: gh run list failed: no network (read 1 min ago)".to_owned()),
            ]
        );
        assert_eq!(held(home.path()), Some(Vec::new()));
    }

    /// The games repo's check runs a job on a self-hosted runner that was
    /// off for nine days (health-reads-the-games-repo-s-checks): a run
    /// queued on main for over an hour is a PROBLEM naming the job and its
    /// labels, saying the runner is likely off and how to start it, and
    /// its words stay the same from push to push. A run going with no job
    /// waiting, or queued under an hour, is none.
    #[test]
    fn a_run_queued_for_over_an_hour_names_the_job_and_its_runner() {
        let at = |w: &str, id: u64, sha: &str, status: &str, made: &str| {
            let mut r = run(w, id, sha, status, "");
            r["createdAt"] = json!(made);
            r
        };
        // 2026-11-28T12:00:00Z.
        let now = (crate::store::rfc3339_seconds("2026-11-28T12:00:00Z").unwrap() * 1000.0) as u64;
        let runs = json!([
            at("check", 7, "bbbb2222bbbb", "queued", "2026-11-28T11:50:00Z"),
            at("check", 6, "aaaa1111aaaa", "queued", "2026-11-27T09:00:00Z"),
            at(
                "site",
                5,
                "aaaa1111aaaa",
                "in_progress",
                "2026-11-27T09:00:00Z"
            ),
            at(
                "check",
                4,
                "99990000cccc",
                "completed",
                "2026-11-19T08:00:00Z"
            ),
        ]);
        let long = long_runs(&runs, Repo::Games, now);
        assert_eq!(
            long.iter()
                .map(|l| (l.workflow.as_str(), l.id, l.queued))
                .collect::<Vec<_>>(),
            vec![("check", 6, true), ("site", 5, false)],
            "the oldest of each workflow, the one ten minutes old passed over"
        );
        assert_eq!(long[0].waited_ms, 27 * 3_600_000);

        // gh api .../actions/runs/6/jobs: one job ran, the other waits.
        let jobs = json!({"jobs": [
            {"name": "build", "status": "completed", "labels": ["ubuntu-latest"]},
            {"name": "rom", "status": "queued", "labels": ["self-hosted", "rom"]}]});
        let waiting = waiting_jobs(&jobs);
        assert_eq!(
            waiting,
            vec![(
                "rom".to_owned(),
                vec!["self-hosted".to_owned(), "rom".to_owned()]
            )]
        );
        let home = tempfile::tempdir().unwrap();
        let runner = runner_dir(home.path());
        let (words, under) = long_line(&long[0], &waiting, Some(&runner)).unwrap();
        assert_eq!(
            words,
            format!(
                "GitHub's check of games has a run on main queued for over 27 hour(s): its job rom waits for a runner labelled self-hosted, rom. Only a self-hosted runner takes it, and none has: the runner is likely off. Start it on the machine it was set up on with ./run.sh in the runner's folder ({}), and the queued runs go.",
                runner.display()
            )
        );
        assert_eq!(
            under,
            vec![
                "           the oldest such run is on aaaa1111".to_owned(),
                "           https://github.com/o/r/actions/runs/6".to_owned(),
            ]
        );
        assert!(runner.ends_with("runner-games"));
        // A later read, a later push and longer waited: the same trouble
        // row, and the words name no commit for the row to move to.
        let later = Long {
            id: 9,
            sha: "cccc3333cccc".into(),
            waited_ms: 40 * 3_600_000,
            ..long[0].clone()
        };
        let (again, _) = long_line(&later, &waiting, Some(&runner)).unwrap();
        assert_eq!(crate::trouble::key(&words), crate::trouble::key(&again));
        assert!(!words.contains("aaaa1111") && !again.contains("cccc3333"));
        // No runner folder in the home: still how to start it.
        let (bare, _) = long_line(&long[0], &waiting, None).unwrap();
        assert!(
            bare.contains("with ./run.sh in the runner's folder, and"),
            "{bare}"
        );
        // A job waiting on GitHub's own runners says so.
        let hosted = vec![("build".to_owned(), vec!["ubuntu-latest".to_owned()])];
        let (h, _) = long_line(&long[0], &hosted, None).unwrap();
        assert!(h.contains("GitHub's runners haven't taken it"), "{h}");
        assert!(h.contains("in the games checkout"), "{h}");
        // A queued run whose jobs couldn't be read is still a problem.
        let (none, _) = long_line(&long[0], &[], None).unwrap();
        assert!(none.contains(": no job of it has started."), "{none}");
        // A run going whose jobs all run is a long check, not a problem.
        assert_eq!(long_line(&long[1], &[], None), None);

        // A failure in the games repo is a PROBLEM naming that repo, fixed
        // through the model gate, read in the games checkout.
        let red = json!([run("check", 3, "dddd4444dddd", "completed", "failure")]);
        let s = standings(&red, Repo::Games);
        let Err((words, _)) = line(&s[0], &["rom (job rom)".to_owned()], &[], None) else {
            panic!("a failing check is a problem")
        };
        assert!(
            words.starts_with("GitHub's check of games fails on main at rom (job rom):"),
            "{words}"
        );
        assert!(words.contains("Fix it as a games row and land it as a commit"));
        assert!(words.contains("--log-failed` in the games checkout"));
        assert_eq!(
            line(
                &Standing {
                    failed_in_a_row: 0,
                    ..s[0].clone()
                },
                &[],
                &[],
                None
            ),
            Ok("GitHub's check of games passes on main at dddd4444".to_owned())
        );
    }

    /// The games repo's self-hosted runner off again, with a job waiting
    /// on it (trouble-github-s-check-of-games-has-a-run-on-e236a8): gp
    /// serve starts the runner's run.sh itself, once, says so under the
    /// PROBLEM, starts no second one while its listener runs, and starts
    /// it again only an hour after.
    #[test]
    fn the_games_runners_start_file_is_no_servers_heartbeat() {
        // trouble-gp-serve-its-runner-last-looked-s-ago-4349a3: it shares
        // the loop folder with gp serve's runner-PID.json beats.
        let home = Path::new("/h");
        let f = runner_started_file(home);
        assert_eq!(f.parent(), Some(gp_mcp::steps::loop_dir(home).as_path()));
        let n = f.file_name().unwrap().to_string_lossy();
        assert!(!gp_mcp::steps::is_beat_name(&n), "{n}");
    }

    #[test]
    fn gp_serve_starts_the_games_runner_a_job_waits_on() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let dir = runner_dir(home.path());
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let exe = |p: &Path, text: &str| {
            std::fs::write(p, text).unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        // A runner's run.sh: counts its starts and runs its listener, which
        // stays up until the test writes `stop` (or its folder is gone), and
        // writes `ended` last.
        exe(
            &dir.join("run.sh"),
            "#!/bin/sh\necho start >> \"$(dirname \"$0\")/starts\"\nexec \"$(dirname \"$0\")/bin/Runner.Listener\" run\n",
        );
        exe(
            &dir.join("bin").join("Runner.Listener"),
            "#!/bin/sh\nd=\"$(dirname \"$0\")/..\"\necho listening\nwhile [ -e \"$0\" ] && [ ! -e \"$d/stop\" ]; do sleep 0.1; done\n[ -e \"$0\" ] && echo ended >> \"$d/ended\"\n",
        );
        let starts = || {
            std::fs::read_to_string(dir.join("starts"))
                .unwrap_or_default()
                .lines()
                .count()
        };
        let until = |what: &str, is: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !is() {
                assert!(t.elapsed() < Duration::from_secs(60), "no {what} in 60 s");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let listener = || runner_running(Path::new("pgrep"), &dir);
        // A look that failed starts nothing, so it is asked again.
        let start = |now: u64| {
            let t = Instant::now();
            loop {
                let said = start_runner(home.path(), &dir, now);
                if !said.contains("couldn't tell") || t.elapsed() > Duration::from_secs(60) {
                    return said;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let now = 10 * RUNNER_AGAIN_MS;

        let first = start(now);
        assert!(first.contains("gp started it: ./run.sh in"), "{first}");
        until("listener", &|| listener() == Ok(true));
        assert_eq!(starts(), 1);

        // Its listener running: on, and no second start.
        let on = start(now + 1000);
        assert!(on.contains("is running, so it is on"), "{on}");

        // The listener ended, under an hour later: not started again.
        let ended = |n: usize| {
            std::fs::read_to_string(dir.join("ended")).is_ok_and(|t| t.lines().count() == n)
                && listener() == Ok(false)
        };
        std::fs::write(dir.join("stop"), "").unwrap();
        until("end of the listener", &|| ended(1));
        let soon = start(now + 5 * 60_000);
        assert!(soon.contains("gp started it 5 min ago"), "{soon}");
        assert_eq!(starts(), 1);
        let log = std::fs::read_to_string(runner_log(home.path())).unwrap();
        assert!(log.contains("listening"), "{log}");

        // An hour on and still waiting: started again.
        let again = start(now + RUNNER_AGAIN_MS);
        assert!(again.contains("gp started it: "), "{again}");
        until("second end of the listener", &|| ended(2));
        assert_eq!(starts(), 2);
    }

    /// games-runner-test-reads-its-listener-gone-too-soon: a pgrep that
    /// couldn't run, or failed, says nothing of the listener, so gp serve
    /// starts no runner on its word.
    #[test]
    fn a_look_for_the_games_runners_listener_that_fails_is_not_read_as_none() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let dir = runner_dir(home.path());
        std::fs::create_dir_all(&dir).unwrap();
        let exe = |name: &str, text: &str| {
            let p = home.path().join(name);
            std::fs::write(&p, text).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        // A run.sh there to start, were the look read as none.
        let run = exe("runner-games/run.sh", "#!/bin/sh\n");
        assert!(run.is_file());

        // pgrep's two answers: a match, and none.
        assert_eq!(runner_running(Path::new("true"), &dir), Ok(true));
        assert_eq!(runner_running(Path::new("false"), &dir), Ok(false));

        for pgrep in [
            home.path().join("no-pgrep"),
            exe("pgrep-2", "#!/bin/sh\nexit 2\n"),
            exe("pgrep-3", "#!/bin/sh\nexit 3\n"),
            exe("pgrep-killed", "#!/bin/sh\nkill -9 $$\n"),
        ] {
            let looked = runner_running(&pgrep, &dir);
            assert!(looked.is_err(), "{}: {looked:?}", pgrep.display());
            let said = start_runner_with(&pgrep, home.path(), &dir, 10 * RUNNER_AGAIN_MS);
            assert!(said.contains("gp couldn't tell whether"), "{said}");
            assert!(!runner_started_file(home.path()).exists(), "{said}");
        }
    }
}
