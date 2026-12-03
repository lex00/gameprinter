//! `gp tool preflight [LABEL]`: the checks before a release of gp, or
//! with `--before-push` before a push of main (GitHub issue 85). `just
//! release` runs it first and stops when it refuses, so nothing is
//! dispatched, built or uploaded from a tree that would fail.
//!
//! Why it exists. A release ships origin's main: `just release` dispatches
//! the workflow from there, and on 2026-12-01 local main was 13 landings
//! ahead of it. The tool gate lands in minutes by leaving the slow tests
//! (`GP_SLOW_TESTS=1`) out and never runs `just check-web`, so both first
//! failed on GitHub, after the push. And the release's own refusals (the
//! commit's checks on GitHub are green, CHANGELOG.md has the version's
//! section) run in the workflow's `cut` job, after every build, about 25
//! minutes in: chant renders that order under `green: "forge-checks"` and
//! has no setting for another, so the cut's dry run is run here, before
//! the dispatch.
//!
//! The checks, in order, the quick ones first ([`checks`]):
//!
//! - `tree`: nothing tracked is changed, and for a release HEAD is main;
//! - `origin`: main is origin's main (asked with `git ls-remote`, which
//!   writes nothing);
//! - `cut-plan`: `scripts/release/plan.sh LABEL`, chant's dry run of the
//!   cut: the commit is pushed and green on GitHub and CHANGELOG.md has the
//!   version's section;
//! - `check`: `just check`, as GitHub's check runs it, its tests with the
//!   slow ones;
//! - `check-web`: `just check-web`, as GitHub's check-web runs it.
//!
//! The first that fails stops the rest, named with its failed steps and
//! tests. `--before-push` leaves out `origin` and `cut-plan`, which hold
//! only once main is pushed. A check whose program is not on PATH is
//! skipped with a line that names the program, never without one: a
//! machine that can't run a check still releases, and its line says that
//! GitHub's run is then the only one. `--dry-run` says each check, what
//! it would run and what it needs, and runs nothing.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use clap::Args;
use serde_json::{Value, json};

use crate::Outcome;
use crate::gate::git;

#[derive(Args)]
pub struct ToolPreflightArgs {
    /// The release's label, as `just release` takes it: auto, or a version
    /// such as 0.2.0. The cut's dry run checks CHANGELOG.md for it.
    #[arg(default_value = "auto")]
    pub label: String,
    /// Before a push of main, not a release: run this machine's checks
    /// (the tree, `just check` with the slow tests, `just check-web`) and
    /// leave out the two that hold only once main is pushed.
    #[arg(long)]
    pub before_push: bool,
    /// Say each check, what it would run and what it needs, and run
    /// nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// How a check is made.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum How {
    /// Read from git here: nothing tracked is changed, and for a release
    /// HEAD is main.
    Tree,
    /// Read from git and origin: main is origin's main.
    Origin,
    /// A command run in the checkout, its output kept in a log.
    Run(Vec<String>),
}

/// One check of the preflight.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Check {
    pub name: &'static str,
    /// What it holds, in a line.
    pub about: &'static str,
    pub how: How,
    /// The programs it needs on PATH. With one missing it is skipped with
    /// a line.
    pub needs: &'static [&'static str],
    /// Whether it holds only once main is pushed, so `--before-push`
    /// leaves it out.
    pub after_push: bool,
}

impl Check {
    /// What it runs, in words.
    fn runs(&self) -> String {
        match &self.how {
            How::Tree => "git status and git rev-parse, here".into(),
            How::Origin => "git ls-remote origin refs/heads/main".into(),
            How::Run(argv) => argv.join(" "),
        }
    }
}

/// What `just check` and `just check-web` need on PATH: the tool gate's
/// list with cargo. `just check-web`'s page checks drive a pinned Chrome
/// Headless Shell, which scripts/inspector/fetch-browser.sh fetches once
/// into $GP_HOME/work/chrome-headless-shell, so no browser is listed.
const CHECK_NEEDS: &[&str] = &[
    "just", "cargo", "node", "npm", "npx", "python3", "git", "ca65", "ld65",
];

/// The preflight's checks in the order they run: what costs seconds
/// before what costs minutes, so a release that can't start says so at
/// once.
pub(crate) fn checks(label: &str) -> Vec<Check> {
    let argv = |words: &[&str]| How::Run(words.iter().map(|w| (*w).to_owned()).collect());
    vec![
        Check {
            name: "tree",
            about: "nothing tracked is changed and, for a release, HEAD is main, so the checks run on the commit that ships",
            how: How::Tree,
            needs: &["git"],
            after_push: false,
        },
        Check {
            name: "origin",
            about: "main is origin's main: a release ships origin's main, never local landings",
            how: How::Origin,
            needs: &["git"],
            after_push: true,
        },
        Check {
            name: "cut-plan",
            about: "the dry run of the release's cut: the commit is pushed, its checks on GitHub are green and CHANGELOG.md has the version's section (the workflow checks these only after every build)",
            how: argv(&["bash", "scripts/release/plan.sh", label]),
            needs: &["bash", "npx", "gh"],
            after_push: true,
        },
        Check {
            name: "check",
            about: "just check as GitHub's check runs it: its tests with the slow ones (GP_SLOW_TESTS=1), which the tool gate leaves out",
            how: argv(&["just", "check"]),
            needs: CHECK_NEEDS,
            after_push: false,
        },
        Check {
            name: "check-web",
            about: "just check-web as GitHub's check-web runs it: the browser checks, which the tool gate never runs and the train runs only for page files",
            how: argv(&["just", "check-web"]),
            needs: CHECK_NEEDS,
            after_push: false,
        },
    ]
}

/// What became of a check.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum State {
    Passed(String),
    /// Not run, with why: a program it needs is missing, or
    /// `--before-push` leaves it out.
    Skipped(String),
    Failed(String),
    /// A check before it failed.
    NotRun,
}

impl State {
    fn word(&self) -> &'static str {
        match self {
            State::Passed(_) => "passed",
            State::Skipped(_) => "skipped",
            State::Failed(_) => "failed",
            State::NotRun => "not run",
        }
    }

    fn words(&self) -> &str {
        match self {
            State::Passed(w) | State::Skipped(w) | State::Failed(w) => w,
            State::NotRun => "a check before it failed",
        }
    }
}

/// Why `check` is skipped, when it is: `--before-push` leaves it out, or
/// a program it needs isn't on PATH (`has`).
fn skip_why(check: &Check, before_push: bool, has: &dyn Fn(&str) -> bool) -> Option<String> {
    if before_push && check.after_push {
        return Some("left out before a push (--before-push): it holds only once main is pushed, and the release's preflight runs it".into());
    }
    let missing: Vec<&str> = check.needs.iter().copied().filter(|p| !has(p)).collect();
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "it needs {}, not on PATH here, so it can't run on this machine: GitHub's run is then the only one of it",
        missing.join(", ")
    ))
}

/// Runs `checks` in order with `run` (Ok with a check's words, Err with
/// why it fails) and stops at the first failure: the checks after it are
/// not run. `started` is told each check as it starts.
pub(crate) fn preflight(
    checks: &[Check],
    before_push: bool,
    has: &dyn Fn(&str) -> bool,
    run: &mut dyn FnMut(&Check) -> std::result::Result<String, String>,
    started: &mut dyn FnMut(&Check),
) -> Vec<(Check, State)> {
    let mut failed = false;
    checks
        .iter()
        .map(|c| {
            let state = if failed {
                State::NotRun
            } else if let Some(why) = skip_why(c, before_push, has) {
                State::Skipped(why)
            } else {
                started(c);
                match run(c) {
                    Ok(words) => State::Passed(words),
                    Err(why) => {
                        failed = true;
                        State::Failed(why)
                    }
                }
            };
            (c.clone(), state)
        })
        .collect()
}

/// A commit's first 12 letters.
fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

/// The tree check: Err when a tracked file has an uncommitted change (the
/// checks would run on a tree no commit holds) or, for a release, when
/// HEAD isn't main's commit (the checks would run on another commit than
/// the one that ships). Files git doesn't track are left alone: they
/// reach neither a push nor a release.
pub(crate) fn tree_state(top: &Path, release: bool) -> std::result::Result<String, String> {
    let say = |e: anyhow::Error| e.to_string();
    // Not through `git()`: it trims, and a status line starts with a space.
    let status = Command::new("git")
        .arg("-C")
        .arg(top)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .map_err(|e| format!("git status didn't run: {e}"))?;
    if !status.status.success() {
        return Err(format!(
            "git status: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        ));
    }
    let status = String::from_utf8_lossy(&status.stdout).into_owned();
    let changed: Vec<&str> = status
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| l[3..].trim())
        .collect();
    if !changed.is_empty() {
        let more = match changed.len().saturating_sub(3) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        return Err(format!(
            "{} tracked file(s) have uncommitted changes ({}{more}): the checks would run on a tree no commit holds. Commit them or put them aside, then run it again",
            changed.len(),
            changed
                .iter()
                .take(3)
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let head = git(top, &["rev-parse", "HEAD"]).map_err(say)?;
    if !release {
        return Ok(format!("at {}, nothing uncommitted", short(&head)));
    }
    let main = git(
        top,
        &["rev-parse", "--verify", "--quiet", "refs/heads/main"],
    )
    .map_err(|_| "there is no branch main here, and a release is of main".to_owned())?;
    if head != main {
        return Err(format!(
            "this checkout is at {}, and main is at {}: a release is of main, so the checks would run on another commit than the one that ships. Run it in the checkout that has main checked out",
            short(&head),
            short(&main)
        ));
    }
    Ok(format!("main at {}, nothing uncommitted", short(&main)))
}

/// The origin check: Err unless main is the commit origin's main is at.
/// Origin is asked with `git ls-remote`, which changes nothing here. When
/// main is ahead, the words say by how many commits and to push; a
/// release would otherwise ship origin's commit without them, as on
/// 2026-12-01 (GitHub issue 85).
pub(crate) fn origin_state(top: &Path) -> std::result::Result<String, String> {
    let main = git(
        top,
        &["rev-parse", "--verify", "--quiet", "refs/heads/main"],
    )
    .map_err(|_| "there is no branch main here, and a release is of main".to_owned())?;
    let said = git(top, &["ls-remote", "origin", "refs/heads/main"]).map_err(|e| {
        format!(
            "origin couldn't be asked for its main ({e}): a release ships origin's main, so it has to be reachable"
        )
    })?;
    let Some(theirs) = said.split_whitespace().next().filter(|s| !s.is_empty()) else {
        return Err("origin has no branch main, and a release ships origin's main".into());
    };
    if theirs == main {
        return Ok(format!(
            "main and origin's main are both at {}",
            short(&main)
        ));
    }
    let within = |a: &str, b: &str| git(top, &["merge-base", "--is-ancestor", a, b]).is_ok();
    let count = |range: String| git(top, &["rev-list", "--count", &range]).unwrap_or_default();
    if within(theirs, &main) {
        return Err(format!(
            "main is {} commit(s) ahead of origin's main (main {}, origin {}): a release ships origin's main, which lacks them. Check them with gp tool preflight --before-push, git push origin main, wait for GitHub's checks of it, then run it again",
            count(format!("{theirs}..{main}")),
            short(&main),
            short(theirs)
        ));
    }
    if within(&main, theirs) {
        return Err(format!(
            "origin's main is {} commit(s) ahead of main (main {}, origin {}): the checks here would run on an older commit than the one that ships. Bring main up to origin's (git merge --ff-only origin/main after a fetch), then run it again",
            count(format!("{main}..{theirs}")),
            short(&main),
            short(theirs)
        ));
    }
    Err(format!(
        "main ({}) and origin's main ({}) each have commits the other lacks, or origin's commit was never fetched: fetch, merge origin/main into main, push, then run it again",
        short(&main),
        short(theirs)
    ))
}

/// The tests a check's output says failed, by their paths: libtest's
/// `test PATH ... FAILED`, its terse `PATH --- FAILED`, and the `---- PATH
/// stdout ----` head of a failed test's output, each path once.
pub(crate) fn failed_tests(said: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in said.lines().map(str::trim) {
        let name = l
            .strip_prefix("test ")
            .and_then(|r| r.strip_suffix(" ... FAILED"))
            .or_else(|| l.strip_suffix(" --- FAILED"))
            .or_else(|| {
                l.strip_prefix("---- ")
                    .and_then(|r| r.strip_suffix(" stdout ----"))
            });
        if let Some(n) = name
            .map(str::trim)
            .filter(|n| !n.is_empty() && !n.contains(' '))
            && !out.iter().any(|o| o == n)
        {
            out.push(n.to_owned());
        }
    }
    out
}

/// Why a failed check's command failed, from its output: the steps of
/// `just check` or `just check-web` that failed (scripts/check/step.sh's
/// `check-step: NAME S s (failed)`), `just test`'s failed runs (`tests:
/// NAME failed`) and the tests that failed, up to eight by name. With
/// none of those, its last lines.
pub(crate) fn failure_words(said: &str) -> String {
    let steps: Vec<&str> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("check-step: "))
        .filter(|l| l.ends_with("(failed)"))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    let runs: Vec<&str> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("tests: "))
        .filter_map(|l| l.strip_suffix(" failed; its output:"))
        .collect();
    let tests = failed_tests(said);
    let mut parts: Vec<String> = Vec::new();
    if !steps.is_empty() {
        parts.push(format!("step {} failed", steps.join(", ")));
    }
    if !runs.is_empty() {
        parts.push(format!("just test's run {} failed", runs.join(", ")));
    }
    if !tests.is_empty() {
        let more = match tests.len().saturating_sub(8) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        parts.push(format!(
            "the test(s) that failed: {}{more}",
            tests.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if parts.is_empty() {
        let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
        return lines[lines.len().saturating_sub(6)..].join(" / ");
    }
    parts.join("; ")
}

/// A check's command in `top`, as GitHub's workflows run it: the slow
/// tests on (`GP_SLOW_TESTS=1`, which check.yml sets), and nothing of a
/// tool gate's left in the shell, since `just check` leaves its tests to
/// a gate that `GP_GATE_RUNS_TESTS` and `GP_GATE_RUN` name and the
/// preflight is the run that must not leave them out.
pub(crate) fn command_for(top: &Path, argv: &[String]) -> Command {
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..])
        .current_dir(top)
        .env("GP_SLOW_TESTS", "1")
        .env_remove("GP_GATE_RUNS_TESTS")
        .env_remove("GP_GATE_RUN")
        .stdin(Stdio::null());
    c
}

/// Runs a check's command with its whole output in `logs/NAME.log`: Ok
/// with how long it took, Err with why it failed and the log's path.
fn run_command(
    top: &Path,
    logs: &Path,
    name: &str,
    argv: &[String],
) -> std::result::Result<String, String> {
    let log = logs.join(format!("{name}.log"));
    let t0 = Instant::now();
    let ran = fs::create_dir_all(logs)
        .and_then(|()| File::create(&log))
        .and_then(|out| {
            let err = out.try_clone()?;
            command_for(top, argv).stdout(out).stderr(err).status()
        })
        .map_err(|e| format!("{} didn't run: {e}", argv.join(" ")))?;
    let secs = t0.elapsed().as_secs();
    if ran.success() {
        return Ok(format!("{} passed in {secs} s", argv.join(" ")));
    }
    let said = fs::read(&log)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    Err(format!(
        "{} failed after {secs} s: {} (its whole output: {})",
        argv.join(" "),
        failure_words(&said),
        log.display()
    ))
}

/// Whether `program` is an executable file in a folder of PATH.
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|d| {
            gp_mcp::proc::is_executable(&d.join(program))
                || (cfg!(windows) && d.join(format!("{program}.exe")).is_file())
        })
    })
}

/// What no run on this machine can say, printed with every result so a
/// pass isn't read as more than it is.
const NOT_HERE: &str = "Not checked here: GitHub runs these on Linux, so a failure only Linux has is still first seen after the push; and the release's own builds (the release profile, each target) are first built by the release run.";

/// The checks as `--dry-run` says them: each with what it would run and
/// need, and whether it would be skipped here.
fn plan_lines(checks: &[Check], before_push: bool, has: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, c) in checks.iter().enumerate() {
        lines.push(format!("{}. {}: {}", i + 1, c.name, c.about));
        lines.push(format!(
            "   would run: {} (needs {})",
            c.runs(),
            c.needs.join(", ")
        ));
        if let Some(why) = skip_why(c, before_push, has) {
            lines.push(format!("   would be skipped: {why}"));
        }
    }
    lines
}

/// One line a check, then the verdict.
fn result_lines(done: &[(Check, State)], before_push: bool) -> Vec<String> {
    let mut lines: Vec<String> = done
        .iter()
        .map(|(c, s)| {
            let head = match s {
                State::Passed(_) => "PASS    ",
                State::Skipped(_) => "SKIPPED ",
                State::Failed(_) => "FAIL    ",
                State::NotRun => "NOT RUN ",
            };
            format!("{head} {}: {}", c.name, s.words())
        })
        .collect();
    let skipped = done
        .iter()
        .filter(|(_, s)| matches!(s, State::Skipped(_)))
        .count();
    let what = if before_push { "a push" } else { "a release" };
    match done.iter().find(|(_, s)| matches!(s, State::Failed(_))) {
        Some((c, _)) => lines.push(format!(
            "gp tool preflight: refused: the check {} failed, so this tree isn't ready for {what}. Nothing was dispatched, built for upload or pushed.",
            c.name
        )),
        None => lines.push(format!(
            "gp tool preflight: passed for {what}: {} check(s) passed, {skipped} skipped.",
            done.len() - skipped
        )),
    }
    lines.push(NOT_HERE.to_owned());
    lines
}

pub(crate) fn run(a: &ToolPreflightArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
    if !crate::tool_release::label_ok(&a.label) {
        bail!(
            "{:?} isn't a release's label: auto, or a version such as 0.2.0",
            a.label
        );
    }
    let cwd = std::env::current_dir()?;
    let top = PathBuf::from(
        git(&cwd, &["rev-parse", "--show-toplevel"])
            .context("gp tool preflight runs in the gameprinter checkout")?,
    );
    if !top.join("scripts/release/plan.sh").is_file() || !top.join("justfile").is_file() {
        bail!(
            "{} isn't the gameprinter checkout (no justfile and scripts/release/plan.sh): gp tool preflight runs there",
            top.display()
        );
    }
    let checks = checks(&a.label);
    let for_what = if a.before_push { "push" } else { "release" };
    if a.dry_run {
        let mut lines = vec![format!(
            "gp tool preflight would run these in {}, in order, and stop at the first that fails:",
            top.display()
        )];
        lines.extend(plan_lines(&checks, a.before_push, &on_path));
        lines.push(NOT_HERE.to_owned());
        let list: Vec<Value> = checks
            .iter()
            .map(|c| {
                json!({"name": c.name, "about": c.about, "would_run": c.runs(), "needs": c.needs,
                    "would_skip": skip_why(c, a.before_push, &on_path)})
            })
            .collect();
        return Ok(Outcome::ok(
            json!({"dry_run": true, "for": for_what, "label": a.label, "in": top, "checks": list}),
            lines.join("\n"),
        ));
    }
    let logs = paths.home.join("work").join("preflight");
    let mut run = |c: &Check| match &c.how {
        How::Tree => tree_state(&top, !a.before_push),
        How::Origin => origin_state(&top),
        How::Run(argv) => run_command(&top, &logs, c.name, argv),
    };
    // A line as each check starts: the long ones run for minutes with
    // their output in a log, and a quiet terminal reads as a hung one.
    let mut started = |c: &Check| match &c.how {
        How::Run(argv) => eprintln!(
            "gp tool preflight: {}: {} (its output: {})",
            c.name,
            argv.join(" "),
            logs.join(format!("{}.log", c.name)).display()
        ),
        _ => eprintln!("gp tool preflight: {}", c.name),
    };
    let done = preflight(&checks, a.before_push, &on_path, &mut run, &mut started);
    let failed = done
        .iter()
        .find(|(_, s)| matches!(s, State::Failed(_)))
        .map(|(c, _)| c.name);
    let list: Vec<Value> = done
        .iter()
        .map(|(c, s)| json!({"name": c.name, "state": s.word(), "words": s.words(), "ran": c.runs()}))
        .collect();
    Ok(Outcome {
        json: json!({"dry_run": false, "for": for_what, "label": a.label, "in": top,
            "pass": failed.is_none(), "failed": failed, "checks": list}),
        text: result_lines(&done, a.before_push).join("\n"),
        exit: u8::from(failed.is_some()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_ok(dir: &Path, args: &[&str]) {
        let mut all = vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@localhost",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        git(dir, &all).unwrap();
    }

    /// A checkout on main with one commit, and a bare origin that has it.
    fn pushed(d: &Path) -> PathBuf {
        let origin = d.join("origin.git");
        let repo = d.join("repo");
        fs::create_dir_all(&origin).unwrap();
        fs::create_dir_all(&repo).unwrap();
        git_ok(&origin, &["init", "-q", "--bare", "-b", "main"]);
        git_ok(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("tool.txt"), "the tool\n").unwrap();
        git_ok(&repo, &["add", "-A"]);
        git_ok(&repo, &["commit", "-q", "-m", "base"]);
        git_ok(
            &repo,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git_ok(&repo, &["push", "-q", "origin", "main"]);
        repo
    }

    fn commit(repo: &Path, file: &str, body: &str) {
        fs::write(repo.join(file), body).unwrap();
        git_ok(repo, &["add", "-A"]);
        git_ok(repo, &["commit", "-q", "-m", file]);
    }

    fn everything(_: &str) -> bool {
        true
    }

    /// GitHub issue 85: on 2026-12-01 `just release` would have shipped
    /// origin's main while local main was 13 landings ahead. The origin
    /// check passes when the two are one commit and refuses when main is
    /// ahead, saying by how many and to push; the preflight stops there, so
    /// no later check (the cut's dry run, the long ones) runs. Before a
    /// push the same tree is not refused for it.
    #[test]
    fn a_release_is_refused_while_main_is_ahead_of_origin() {
        let d = tempfile::tempdir().unwrap();
        let repo = pushed(d.path());
        let said = origin_state(&repo).unwrap();
        assert!(said.contains("both at"), "{said}");

        commit(&repo, "one.txt", "one\n");
        commit(&repo, "two.txt", "two\n");
        let why = origin_state(&repo).unwrap_err();
        assert!(
            why.contains("main is 2 commit(s) ahead of origin's main"),
            "{why}"
        );
        assert!(why.contains("git push origin main"), "{why}");

        let mut ran: Vec<&'static str> = Vec::new();
        let mut run = |c: &Check| {
            ran.push(c.name);
            match c.how {
                How::Tree => tree_state(&repo, true),
                How::Origin => origin_state(&repo),
                How::Run(_) => Ok("ran".into()),
            }
        };
        let done = preflight(&checks("auto"), false, &everything, &mut run, &mut |_| {});
        assert_eq!(ran, ["tree", "origin"], "nothing runs after the refusal");
        let state = |n: &str| done.iter().find(|(c, _)| c.name == n).unwrap().1.clone();
        assert!(matches!(state("tree"), State::Passed(_)));
        assert!(matches!(state("origin"), State::Failed(w) if w.contains("2 commit(s) ahead")));
        for n in ["cut-plan", "check", "check-web"] {
            assert_eq!(state(n), State::NotRun, "{n}");
        }
        let lines = result_lines(&done, false).join("\n");
        assert!(
            lines.contains("refused: the check origin failed"),
            "{lines}"
        );
        assert!(lines.contains("Nothing was dispatched"), "{lines}");

        // Before a push, being ahead is the point: origin isn't asked.
        let mut ran: Vec<&'static str> = Vec::new();
        let mut run = |c: &Check| {
            ran.push(c.name);
            match c.how {
                How::Tree => tree_state(&repo, false),
                How::Origin => origin_state(&repo),
                How::Run(_) => Ok("ran".into()),
            }
        };
        let done = preflight(&checks("auto"), true, &everything, &mut run, &mut |_| {});
        assert_eq!(ran, ["tree", "check", "check-web"]);
        assert!(
            done.iter()
                .all(|(_, s)| matches!(s, State::Passed(_) | State::Skipped(_)))
        );
        let lines = result_lines(&done, true).join("\n");
        assert!(
            lines.contains("passed for a push: 3 check(s) passed, 2 skipped"),
            "{lines}"
        );
    }

    /// Origin ahead of main, and the two apart, are refused too, each with
    /// its own way on; so is an origin that can't be asked.
    #[test]
    fn a_release_is_refused_while_origin_has_what_main_lacks() {
        let d = tempfile::tempdir().unwrap();
        let repo = pushed(d.path());
        commit(&repo, "one.txt", "one\n");
        git_ok(&repo, &["push", "-q", "origin", "main"]);
        git_ok(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        let why = origin_state(&repo).unwrap_err();
        assert!(
            why.contains("origin's main is 1 commit(s) ahead of main"),
            "{why}"
        );
        commit(&repo, "other.txt", "other\n");
        let why = origin_state(&repo).unwrap_err();
        assert!(why.contains("each have commits the other lacks"), "{why}");
        git_ok(
            &repo,
            &["remote", "set-url", "origin", "/no/such/origin.git"],
        );
        let why = origin_state(&repo).unwrap_err();
        assert!(why.contains("origin couldn't be asked"), "{why}");
    }

    /// The tree check: an uncommitted change to a tracked file is refused
    /// by its name, a file git doesn't track is not, and for a release a
    /// checkout that isn't at main's commit is refused, though before a
    /// push it is not.
    #[test]
    fn the_checks_run_only_on_a_committed_tree_at_main() {
        let d = tempfile::tempdir().unwrap();
        let repo = pushed(d.path());
        assert!(tree_state(&repo, true).is_ok());
        fs::write(repo.join("notes.txt"), "not tracked\n").unwrap();
        assert!(tree_state(&repo, true).is_ok(), "untracked files are left");
        fs::write(repo.join("tool.txt"), "changed\n").unwrap();
        let why = tree_state(&repo, false).unwrap_err();
        assert!(why.contains("uncommitted changes (tool.txt)"), "{why}");
        git_ok(&repo, &["checkout", "-q", "tool.txt"]);
        git_ok(&repo, &["checkout", "-q", "-b", "side"]);
        commit(&repo, "side.txt", "side\n");
        let why = tree_state(&repo, true).unwrap_err();
        assert!(why.contains("a release is of main"), "{why}");
        assert!(tree_state(&repo, false).is_ok());
    }

    /// What the preflight runs is what GitHub's two workflows run (`just
    /// check` with GP_SLOW_TESTS=1, `just check-web`), so a release can't
    /// start on a tree that fails them; a workflow that runs another
    /// recipe fails this. GitHub runs `just check` as jobs, a lane each
    /// (`just check-tests` and `just check-rust`, GitHub issue 117), the
    /// tests lane as shards 1/N to N/N, a job each, which together are
    /// the whole lane (GitHub issue 122;
    /// tool_gate's the_shards_are_every_test_run_each_in_exactly_one), and
    /// the justfile holds them to `just check`: the same first steps
    /// and the same two lanes, and no shard in `just check` itself. A push
    /// to main runs to its end, in a group of its own commit that nothing
    /// cancels. The refusals that cost seconds, the release's
    /// own cut among them, come before the checks that cost minutes, and
    /// the two that need a pushed main are the ones a push leaves out.
    #[test]
    fn the_preflight_runs_githubs_checks_with_the_slow_tests() {
        let all = checks("0.2.0");
        let names: Vec<&str> = all.iter().map(|c| c.name).collect();
        assert_eq!(names, ["tree", "origin", "cut-plan", "check", "check-web"]);
        let argv = |n: &str| match &all.iter().find(|c| c.name == n).unwrap().how {
            How::Run(a) => a.clone(),
            h => panic!("{h:?}"),
        };
        let check_yml = include_str!("../../../.github/workflows/check.yml");
        let web_yml = include_str!("../../../.github/workflows/check-web.yml");
        // The matrix: the rust lane once, and the tests lane as shards 1/N
        // to N/N of one N, each once, so the jobs are the whole of both.
        let matrix: Vec<(&str, &str)> = check_yml
            .lines()
            .skip_while(|l| l.trim() != "include:")
            .skip(1)
            .take_while(|l| {
                let l = l.trim();
                l.starts_with("- lane: ") || l.starts_with("shard: ")
            })
            .map(str::trim)
            .collect::<Vec<_>>()
            .chunks(2)
            .map(|c| {
                (
                    c[0].strip_prefix("- lane: ").expect("a lane"),
                    c[1].strip_prefix("shard: ")
                        .expect("a shard")
                        .trim_matches('"'),
                )
            })
            .collect();
        assert_eq!(matrix[0], ("rust", ""), "{matrix:?}");
        let shards: Vec<&str> = matrix[1..]
            .iter()
            .map(|(lane, shard)| {
                assert_eq!(*lane, "tests", "{matrix:?}");
                *shard
            })
            .collect();
        let n = shards.len();
        assert!(n >= 1, "{matrix:?}");
        let want: Vec<String> = (1..=n).map(|i| format!("{i}/{n}")).collect();
        assert_eq!(shards, want, "the tests lane's shards");
        assert_eq!(check_yml.matches("- lane: ").count(), 1 + n, "check.yml");
        assert_eq!(check_yml.matches("matrix:").count(), 1, "check.yml");
        assert!(
            check_yml.contains("run: just check-${{ matrix.lane }} ${{ matrix.shard }}\n"),
            "check.yml"
        );
        // No push to main is cancelled by the next, or waits in a queue
        // the next would take its place in.
        assert!(
            check_yml.contains(
                "group: check-${{ github.ref }}${{ github.ref == 'refs/heads/main' && github.event_name == 'push' && format('-{0}', github.sha) || '' }}\n  cancel-in-progress: false\n"
            ),
            "check.yml"
        );
        assert_eq!(check_yml.matches("cancel-in-progress").count(), 1);
        assert!(check_yml.contains("GP_SLOW_TESTS: \"1\""), "check.yml");
        // The two jobs are `just check`, lane by lane.
        let justfile = include_str!("../../../justfile");
        let recipe = |name: &str| -> Vec<&str> {
            // A recipe's first line, with or without the shard it takes.
            let heads = [format!("{name}:"), format!("{name} SHARD=\"\":")];
            let mut lines = justfile
                .lines()
                .skip_while(|l| !heads.iter().any(|h| l.starts_with(h)))
                .peekable();
            let first = lines.next().unwrap_or_else(|| panic!("no recipe {name}"));
            std::iter::once(first)
                .chain(lines.take_while(|l| l.starts_with("    ")))
                .collect()
        };
        let check = recipe("check").join("\n");
        assert!(check.starts_with("check: _check-first\n"), "{check}");
        assert!(
            check.contains("\"rust=just --no-deps _check-rust\""),
            "{check}"
        );
        assert!(
            check.contains("\"tests=just --no-deps _check-tests\""),
            "{check}"
        );
        assert_eq!(check.matches("just --no-deps").count(), 2, "{check}");
        // `just check` is the whole tests lane: it hands no shard on.
        assert!(
            !check.contains("SHARD") && !check.contains("shard"),
            "{check}"
        );
        let rust = recipe("check-rust").join("\n");
        assert!(rust.starts_with("check-rust: _check-first\n"), "{rust}");
        assert!(
            rust.contains("lane-rust just --no-deps _check-rust\n"),
            "{rust}"
        );
        let tests = recipe("check-tests").join("\n");
        // The shard is the recipe's argument, handed down to the runner
        // and to nothing else, and none unless one is given.
        let handed = "{{ if SHARD == \"\" { \"\" } else { quote(SHARD) } }}";
        assert!(
            tests.starts_with("check-tests SHARD=\"\": _hook-enabled\n"),
            "{tests}"
        );
        assert!(
            tests.contains(&format!(
                "lane-tests just --no-deps _check-tests {handed}\n"
            )),
            "{tests}"
        );
        // Nothing the tests lane runs comes from the first steps.
        let lane = recipe("_check-tests").join("\n");
        assert!(lane.starts_with("_check-tests SHARD=\"\":\n"), "{lane}");
        assert!(
            lane.ends_with(&format!(
                "exec scripts/check/step.sh test just --no-deps test {handed}"
            )),
            "{lane}"
        );
        let test = recipe("test").join("\n");
        assert!(test.starts_with("test SHARD=\"\":\n"), "{test}");
        assert!(
            test.contains(
                "--serial scripts/check/serial-tests.txt {{ if SHARD == \"\" { \"\" } else { \"--times scripts/check/test-times.tsv --shard \" + quote(SHARD) } }}"
            ),
            "{test}"
        );
        assert_eq!(test.matches("SHARD").count(), 3, "{test}");
        // No variable of the shell names a shard, so `just check` and
        // `just test` in any shell are the whole lane.
        assert!(!justfile.contains("GP_TEST_SHARD"));
        assert!(!lane.contains("{{gp}}") && !recipe("test").join("\n").contains("{{gp}}"));
        assert!(web_yml.contains("- run: just check-web\n"), "check-web.yml");
        assert_eq!(argv("check"), ["just", "check"]);
        assert_eq!(argv("check-web"), ["just", "check-web"]);
        assert_eq!(
            argv("cut-plan"),
            ["bash", "scripts/release/plan.sh", "0.2.0"]
        );
        let after: Vec<&str> = all
            .iter()
            .filter(|c| c.after_push)
            .map(|c| c.name)
            .collect();
        assert_eq!(after, ["origin", "cut-plan"]);

        // The slow tests are on, and a gate's variables left in the shell
        // don't make just check leave its tests out.
        let c = command_for(Path::new("/repo"), &argv("check"));
        let env = |k: &str| {
            c.get_envs()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned()))
        };
        assert_eq!(env("GP_SLOW_TESTS"), Some(Some("1".into())));
        assert_eq!(env("GP_GATE_RUNS_TESTS"), Some(None));
        assert_eq!(env("GP_GATE_RUN"), Some(None));
        assert_eq!(c.get_program(), "just");
        assert_eq!(c.get_current_dir(), Some(Path::new("/repo")));
    }

    /// A failed check is named with its failed step and test, the checks
    /// after it don't run, and the verdict refuses.
    #[test]
    fn a_failed_check_names_its_step_and_test_and_stops() {
        let said = "check-step: fmt 0.4 s\n\
            tests: rest failed; its output:\n\
            running 3 tests\n\
            test loop_train::tests::one ... ok\n\
            test tool_gate::tests::a_long_one ... FAILED\n\
            other::tests::terse --- FAILED\n\
            ---- gate::tests::third stdout ----\n\
            thread 'gate::tests::third' panicked at x.rs:1:1\n\
            check-step: test 91.0 s (failed)\n\
            check-step: lane-tests 91.2 s (failed)\n\
            error: Recipe `check` failed\n";
        let why = failure_words(said);
        assert_eq!(
            why,
            "step test, lane-tests failed; just test's run rest failed; the test(s) that failed: tool_gate::tests::a_long_one, other::tests::terse, gate::tests::third"
        );
        // Nothing it knows: the last lines stand in.
        assert_eq!(failure_words("one\n\ntwo\n"), "one / two", "the last lines");

        let mut ran: Vec<&'static str> = Vec::new();
        let mut run = |c: &Check| {
            ran.push(c.name);
            if c.name == "check" {
                Err(format!("just check failed after 91 s: {why}"))
            } else {
                Ok("fine".into())
            }
        };
        let done = preflight(&checks("auto"), false, &everything, &mut run, &mut |_| {});
        assert_eq!(ran, ["tree", "origin", "cut-plan", "check"]);
        assert_eq!(done[4].1, State::NotRun);
        let lines = result_lines(&done, false);
        assert!(
            lines[3].starts_with("FAIL     check: just check failed after 91 s: step test"),
            "{lines:?}"
        );
        assert!(
            lines[3].contains("tool_gate::tests::a_long_one"),
            "{lines:?}"
        );
        assert_eq!(lines[4], "NOT RUN  check-web: a check before it failed");
        assert!(
            lines[5].contains("refused: the check check failed"),
            "{lines:?}"
        );
    }

    /// A check this machine can't run is skipped with a line that names
    /// the missing program and says GitHub's run is then the only one; it
    /// doesn't refuse the release and is counted in the verdict. The dry
    /// run says the same and runs nothing.
    #[test]
    fn a_check_this_machine_cant_run_is_skipped_with_a_line() {
        let no_npx = |p: &str| p != "npx";
        let mut ran: Vec<&'static str> = Vec::new();
        let mut run = |c: &Check| {
            ran.push(c.name);
            Ok("fine".into())
        };
        let done = preflight(&checks("auto"), false, &no_npx, &mut run, &mut |_| {});
        assert_eq!(ran, ["tree", "origin"]);
        let lines = result_lines(&done, false);
        for i in [2, 3, 4] {
            assert!(
                lines[i].starts_with("SKIPPED ") && lines[i].contains("it needs npx, not on PATH"),
                "{lines:?}"
            );
            assert!(lines[i].contains("GitHub's run is then the only one"));
        }
        assert!(
            lines[5].contains("passed for a release: 2 check(s) passed, 3 skipped"),
            "{lines:?}"
        );

        let plan = plan_lines(&checks("0.2.0"), false, &no_npx).join("\n");
        assert!(
            plan.contains("would run: bash scripts/release/plan.sh 0.2.0 (needs bash, npx, gh)"),
            "{plan}"
        );
        assert!(
            plan.contains("would run: just check (needs just, cargo,"),
            "{plan}"
        );
        assert!(plan.contains("would be skipped: it needs npx"), "{plan}");
        let whole = plan_lines(&checks("auto"), false, &everything).join("\n");
        assert!(!whole.contains("would be skipped"), "{whole}");
        let push = plan_lines(&checks("auto"), true, &everything).join("\n");
        assert_eq!(
            push.matches("would be skipped: left out before a push")
                .count(),
            2
        );
    }

    /// docs/release.md names every check the preflight runs and both of
    /// its flags, so the page and the code can't part without this
    /// failing.
    #[test]
    fn the_release_doc_names_each_check_of_the_preflight() {
        let doc = include_str!("../../../docs/release.md");
        let part = doc
            .split("\n## The preflight\n")
            .nth(1)
            .expect("docs/release.md has the section The preflight")
            .split("\n## ")
            .next()
            .unwrap();
        for c in checks("auto") {
            assert!(
                part.contains(&format!("\n| {} | ", c.name)),
                "docs/release.md's table has no row {}",
                c.name
            );
        }
        for words in [
            "gp tool preflight --before-push",
            "gp tool preflight --dry-run",
            "GP_SLOW_TESTS=1",
            "SKIPPED",
        ] {
            assert!(part.contains(words), "docs/release.md lacks {words}");
        }
    }

    /// `just release` runs the preflight before it dispatches the
    /// workflow, so the release's refusals (the cut's dry run among them)
    /// come before any build job starts. The workflow file is rendered by
    /// chant, which puts its green check after the builds and has no
    /// setting for another order, so the order is held here.
    #[test]
    fn just_release_runs_the_preflight_before_it_dispatches() {
        let justfile = include_str!("../../../justfile");
        let recipe = justfile
            .split("\nrelease label=\"auto\":\n")
            .nth(1)
            .expect("the justfile has the recipe release")
            .split("\n\n")
            .next()
            .unwrap();
        let at = |what: &str| {
            recipe
                .find(what)
                .unwrap_or_else(|| panic!("just release has no {what}:\n{recipe}"))
        };
        assert!(at("person-only.sh") < at("tool preflight"));
        assert!(at("tool preflight") < at("gh workflow run release.yml"));
        assert!(recipe.contains("set -euo pipefail"), "a refusal stops it");
    }
}
