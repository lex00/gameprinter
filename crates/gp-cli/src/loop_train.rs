//! `gp loop hand-in` and `gp loop train` (issue 58, docs/loop.md "The
//! train"): the rows marked for the train build their whole work, test it
//! and hand their patch in; the train runs on the person's yes (the card
//! gp serve's runner raises once the queue is built, serve/train_card.rs,
//! or gp loop train run by hand), which stacks
//! the handed-in patches in the order they came on a scratch worktree of the
//! tip, drops any that does not apply (its row goes back to next with why),
//! runs the checks that fail fast, and gates the stack once: one tool gate
//! for the tools' patches, one model gate for each game's. Before each
//! tool gate a compile pass (cargo clippy, the gate's flags) places each
//! error on the patch that wrote its line and sends those rows back. A
//! failing stack is split in halves to find the
//! patch at fault, whose row goes back to next with the gate's words; the
//! leading part a dry run passed lands, and the rest is gated again.
//!
//! The hand-ins are kept under `$GP_HOME/work/loop/train/`, one
//! `ID.json` and `ID.patch` each, the ID starting with the time so the
//! order they came in is the order of the names. Rows are written through
//! the quest log's own locked writer (crate::mechanic::session::update_queue).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};

use crate::Outcome;
use crate::gate::git;
#[cfg(test)]
use crate::mechanic::session::write_queue;
use crate::mechanic::session::{queue_file, read_queue};

/// Where the hand-ins are kept.
pub(crate) fn train_dir(home: &Path) -> PathBuf {
    home.join("work").join("loop").join("train")
}

/// One handed-in patch.
#[derive(Clone, Debug)]
pub(crate) struct HandIn {
    /// The file stem under [`train_dir`]: the time, the game and the row.
    pub id: String,
    pub game: String,
    pub row: String,
    /// "tools" (gameprinter) or "games" (the game's repo).
    pub repo: String,
    /// The commit the patch was made on, when its tree said. Kept on file
    /// for whoever reads a hand-in; the train stacks on the tip as it is.
    #[cfg_attr(not(test), allow(dead_code))]
    pub tip: String,
    pub message: String,
    pub removes_test: Vec<String>,
    pub at_ms: u64,
    pub patch: PathBuf,
    /// The batch its row is in (crate::loop_batch), read from the quest
    /// log when the train runs.
    pub batch: Option<String>,
}

impl HandIn {
    fn name(&self) -> String {
        format!("{}/{}", self.game, self.row)
    }

    fn from_json(dir: &Path, v: &Value) -> Option<HandIn> {
        let id = v["id"].as_str()?.to_owned();
        Some(HandIn {
            patch: dir.join(format!("{id}.patch")),
            id,
            game: v["game"].as_str()?.to_owned(),
            row: v["row"].as_str()?.to_owned(),
            repo: v["repo"].as_str().unwrap_or("games").to_owned(),
            tip: v["tip"].as_str().unwrap_or("").to_owned(),
            message: v["message"].as_str().unwrap_or("").to_owned(),
            removes_test: v["removes_test"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            at_ms: v["at_ms"].as_u64().unwrap_or(0),
            batch: None,
        })
    }
}

/// The handed-in patches, in the order they came.
pub(crate) fn pending(home: &Path) -> Vec<HandIn> {
    let dir = train_dir(home);
    let mut out: Vec<HandIn> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| fs::read_to_string(&p).ok())
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .filter_map(|v| HandIn::from_json(&dir, &v))
        .filter(|h| h.patch.is_file())
        .collect();
    out.sort_by(|a, b| (a.at_ms, &a.id).cmp(&(b.at_ms, &b.id)));
    out
}

/// Sets row `row` of `game`'s quest log through `f`; Err when the log has
/// no such row.
fn set_row(
    paths: &gp_evidence::Paths,
    game: &str,
    row: &str,
    f: impl FnOnce(&mut serde_json::Map<String, Value>),
) -> Result<()> {
    let qf = queue_file(paths, game)?;
    crate::mechanic::session::update_queue(&qf, |q| {
        let Some(o) = q
            .iter_mut()
            .find(|r| r["mechanic"] == json!(row))
            .and_then(Value::as_object_mut)
        else {
            bail!("{game}'s quest log has no row {row}");
        };
        f(o);
        Ok(())
    })
}

/// `gp loop hand-in`: copies the patch and its message under
/// [`train_dir`] with the row, its repo, the tip it was made on and the
/// time, and sets the row in line, handed in. A row handed in again
/// replaces its earlier patch and goes to the end of the order.
#[cfg(test)]
pub(crate) fn hand_in(
    paths: &gp_evidence::Paths,
    game: &str,
    row: &str,
    patch: &Path,
    message: &str,
    removes_test: &[String],
) -> Result<Value> {
    hand_in_checked(paths, game, row, patch, message, removes_test, &mut |_| {
        Ok(())
    })
}

/// The compile check `gp loop hand-in` runs on the worker's tree: the
/// train's own clippy, `cargo clippy --workspace --all-targets -- -D
/// warnings`, as the worker's brief has it run first, so the tree's own
/// target folder is already built for it. A tree with no Cargo.toml
/// passes.
pub(crate) fn hand_in_compile(tree: &Path) -> std::result::Result<(), CompileFailure> {
    if !tree.join("Cargo.toml").is_file() {
        return Ok(());
    }
    let o = Command::new(std::env::var_os("GP_CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["clippy", "-q", "--workspace", "--all-targets"])
        .args(["--message-format=short", "--", "-D", "warnings"])
        .current_dir(tree)
        .env_remove("GP_STEP")
        .env_remove("GP_WORKER")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| CompileFailure {
            spots: Vec::new(),
            words: format!("cargo clippy didn't run: {e}"),
        })?;
    if o.status.success() {
        return Ok(());
    }
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    Err(CompileFailure {
        spots: compile_spots(&said, tree),
        words: last_lines(&said, 4),
    })
}

/// [`hand_in`] with the compile check given (`compile`, run on the patch's
/// worktree): a tools patch that changes Rust and fails it is refused with
/// the lints' files and lines, and nothing is handed in. On 2026-12-01
/// three of 30 hand-ins failed the train's clippy only after the owner's
/// yes (GitHub issue 85; the owner: hand-in runs clippy and refuses).
pub(crate) fn hand_in_checked(
    paths: &gp_evidence::Paths,
    game: &str,
    row: &str,
    patch: &Path,
    message: &str,
    removes_test: &[String],
    compile: &mut CompileCheck,
) -> Result<Value> {
    let qf = queue_file(paths, game)?;
    let q = read_queue(&qf);
    let Some(r) = q.iter().find(|r| r["mechanic"] == json!(row)) else {
        bail!("{game}'s quest log has no row {row}");
    };
    let repo = if r["repo"] == json!("tools") {
        "tools"
    } else {
        "games"
    };
    let text = fs::read_to_string(patch).with_context(|| format!("reading {}", patch.display()))?;
    if text.trim().is_empty() {
        bail!(
            "the patch {} is empty: git diff > FILE in your worktree",
            patch.display()
        );
    }
    if message.trim().is_empty() {
        bail!("a hand-in says what it changes (--message)");
    }
    // The tip the patch was made on: its worktree's HEAD.
    let tree = patch
        .canonicalize()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let tip = tree
        .as_ref()
        .and_then(|d| git(d, &["rev-parse", "HEAD"]).ok())
        .unwrap_or_default();
    let dir = train_dir(&paths.home);
    fs::create_dir_all(&dir)?;
    let waiting = pending(&paths.home);
    // A hand-in is the row's whole change from the tip. One that applies
    // neither on the tip nor on it with the hand-ins waiting before it is
    // refused here, and the row's earlier hand-in stays in line.
    if let Some(tree) = tree.as_ref().filter(|_| !tip.is_empty()) {
        let before: Vec<&HandIn> = waiting
            .iter()
            .filter(|h| h.repo == repo && !(h.game == game && h.row == row))
            .collect();
        let branch = if repo == "tools" {
            crate::in_progress::lands_on(&paths.home, crate::in_progress::MAIN)
        } else {
            crate::in_progress::MAIN.to_owned()
        };
        if let Err(why) = applies_on(tree, &branch, patch, &before, &dir) {
            bail!(
                "the patch {} doesn't apply on {branch}'s tip, nor on it with the hand-ins waiting before it: {why}. A hand-in is the row's whole change from the tip: in your worktree, `git add -A` then `git diff --cached START > FILE`, START being the commit the worktree began on (plain `git diff` leaves out what is staged or committed, so a second hand-in made that way holds only the last edit). Nothing was handed in{}",
                patch.display(),
                if waiting.iter().any(|h| h.game == game && h.row == row) {
                    "; the row's earlier hand-in stays in line"
                } else {
                    ""
                }
            );
        }
    }
    // The train's first check, here: a tools patch that changes Rust is
    // compiled with clippy in the tree it was made in.
    let rust = patch_files(&text).iter().any(|f| {
        let name = f.rsplit('/').next().unwrap_or(f);
        f.ends_with(".rs") || name == "Cargo.toml" || name == "Cargo.lock"
    });
    if repo == "tools"
        && rust
        && let Some(tree) = tree.as_ref().filter(|_| !tip.is_empty())
        && let Err(f) = compile(tree)
    {
        let what = if f.spots.is_empty() {
            f.words.clone()
        } else {
            f.spots
                .iter()
                .take(8)
                .map(|p| format!("{}:{}: {}", p.file, p.line, p.words))
                .collect::<Vec<_>>()
                .join("; ")
        };
        bail!(
            "the patch doesn't pass the train's first check (cargo clippy --workspace --all-targets -- -D warnings, run in {}): {what}. Fix these, run that clippy yourself until it is clean, make the patch again and hand it in. Nothing was handed in",
            tree.display()
        );
    }
    // The hand-in this one replaces is kept, under replaced/: on
    // 2026-12-01 a 642 byte second hand-in replaced a row's 29 KB patch,
    // which was deleted (GitHub issue 85).
    // While a train is landing, the row's earlier hand-in is left where
    // it is: the train holds its files by path, and moving them made its
    // next restack fail with "can't open patch" and set the row to next
    // (GitHub issue 85). The train settles the earlier one; this one
    // waits in line for the next train.
    let train_runs = landing(&paths.home);
    for old in waiting
        .into_iter()
        .filter(|h| !train_runs && h.game == game && h.row == row)
    {
        let kept = dir.join("replaced");
        fs::create_dir_all(&kept)?;
        for ext in ["patch", "json"] {
            let name = format!("{}.{ext}", old.id);
            let _ = fs::rename(dir.join(&name), kept.join(&name));
        }
    }
    let at = gp_mcp::asks::now_ms();
    let id = format!("{at:013}-{game}-{row}");
    fs::write(dir.join(format!("{id}.patch")), &text)?;
    let v = json!({
        "id": id,
        "game": game,
        "row": row,
        "repo": repo,
        "tip": tip,
        "message": message,
        "removes_test": removes_test,
        "at_ms": at,
    });
    fs::write(
        dir.join(format!("{id}.json")),
        serde_json::to_string_pretty(&v)?,
    )?;
    set_row(paths, game, row, |o| {
        o.insert("status".into(), json!("in line"));
        o.insert(
            "note".into(),
            json!(format!(
                "Handed in to the train: {}. gp loop train gates it with the other rows' patches.",
                first_line(message)
            )),
        );
        o.insert("train".into(), json!({"id": id, "at_ms": at}));
        o.remove("worker");
    })?;
    Ok(v)
}

/// Whether `patch` applies on `branch`'s tip in `tree`'s repository, or on
/// that tip with the hand-ins `before` applied first, in their order (a
/// tools row's worker may start from main plus the hand-ins that change
/// its files: serve/runner.rs, stack_hand_ins). Tried in an index file of
/// its own under `dir`, so no worktree or branch is touched. Err with
/// git's words. A repository with no such branch can't be asked: Ok.
fn applies_on(
    tree: &Path,
    branch: &str,
    patch: &Path,
    before: &[&HandIn],
    dir: &Path,
) -> std::result::Result<(), String> {
    let Ok(tip) = git(
        tree,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{branch}^{{commit}}"),
        ],
    ) else {
        return Ok(());
    };
    let index = dir.join(format!("hand-in-{}.index", std::process::id()));
    let run = |args: &[&str], file: Option<&Path>| -> (bool, String) {
        let mut c = Command::new("git");
        c.current_dir(tree).env("GIT_INDEX_FILE", &index).args(args);
        if let Some(f) = file {
            c.arg(f);
        }
        match c.output() {
            Ok(o) => (
                o.status.success(),
                String::from_utf8_lossy(&o.stderr).trim().to_owned(),
            ),
            Err(e) => (false, e.to_string()),
        }
    };
    let r = (|| {
        let (ok, said) = run(&["read-tree", &tip], None);
        if !ok {
            // The index couldn't be made: nothing to say of the patch.
            let _ = said;
            return Ok(());
        }
        let (ok, alone) = run(&["apply", "--cached", "--check"], Some(patch));
        if ok {
            return Ok(());
        }
        if before.is_empty() {
            return Err(first_line(&alone).to_owned());
        }
        for h in before {
            let _ = run(&["apply", "--cached"], Some(&h.patch));
        }
        let (ok, stacked) = run(&["apply", "--cached", "--check"], Some(patch));
        if ok {
            Ok(())
        } else {
            Err(first_line(&stacked).to_owned())
        }
    })();
    let _ = fs::remove_file(&index);
    r
}

/// `gp loop hand-out`: takes row `row`'s hand-in off the train, filed
/// under `train/off/` (kept, as a landed one is under `done/`), and parks
/// the row in line with why. `replaced_by` names the row whose hand-in on
/// the train redoes this one's work, which must be there; else `why` says
/// why. Row old-colour-bank-hand-in-off-the-train: on 2026-11-29 a hand-in
/// left on the train numbered colour banks the other way from the one that
/// replaced it, and nothing took it off but deleting its files or a train
/// run sending it back for a clash.
pub(crate) fn hand_out(
    paths: &gp_evidence::Paths,
    game: &str,
    row: &str,
    replaced_by: Option<&str>,
    why: Option<&str>,
) -> Result<Value> {
    let dir = train_dir(&paths.home);
    let _lock = lock_train(&dir, "hand-out")?;
    let on = pending(&paths.home);
    let Some(h) = on.iter().find(|h| h.game == game && h.row == row) else {
        bail!("no hand-in of {game}/{row} is on the train (gp loop train --dry-run lists them)");
    };
    let why = match (replaced_by, why.map(str::trim).filter(|w| !w.is_empty())) {
        (Some(other), _) => {
            let Some(by) = on.iter().find(|o| o.game == game && o.row == other) else {
                bail!(
                    "{game}/{other} has no hand-in on the train to replace {row}'s: hand that in first, or say --why"
                );
            };
            if by.id == h.id {
                bail!("a hand-in can't replace itself");
            }
            format!(
                "replaced by {other}'s hand-in ({}), taken off the train",
                by.id
            )
        }
        (None, Some(w)) => format!("taken off the train: {w}"),
        (None, None) => bail!("say why it comes off the train: --replaced-by ROW or --why WHY"),
    };
    let qf = queue_file(paths, game)?;
    crate::mechanic::session::update_queue(&qf, |q| {
        let Some(r) = q.iter_mut().find(|r| r["mechanic"] == json!(row)) else {
            bail!("{game}'s quest log has no row {row}");
        };
        crate::mechanic::park_row(r, &why, None);
        if let Some(o) = r.as_object_mut() {
            o.remove("train");
        }
        Ok(())
    })?;
    let off = dir.join("off");
    fs::create_dir_all(&off)?;
    for ext in ["json", "patch"] {
        let name = format!("{}.{ext}", h.id);
        fs::rename(dir.join(&name), off.join(&name))
            .with_context(|| format!("filing {name} under {}", off.display()))?;
    }
    Ok(json!({
        "id": h.id,
        "game": game,
        "row": row,
        "filed": off.join(format!("{}.patch", h.id)),
        "parked": why,
    }))
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("").trim()
}

/// Which gate a hand-in goes through: the tool gate, or the model gate of
/// its game.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    Tools,
    Game(String),
}

impl Group {
    fn of(h: &HandIn) -> Group {
        if h.repo == "tools" {
            Group::Tools
        } else {
            Group::Game(h.game.clone())
        }
    }

    fn words(&self) -> String {
        match self {
            Group::Tools => "the tool gate".into(),
            Group::Game(g) => format!("{g}'s model gate"),
        }
    }

    fn slug(&self) -> String {
        match self {
            Group::Tools => "tools".into(),
            Group::Game(g) => format!("game-{g}"),
        }
    }
}

/// The paths that make GitHub run `just check-web`
/// (.github/workflows/check-web.yml's paths, which a test holds to this
/// list): the page's files, the checks themselves, and everything a page
/// check could read, gp serve's whole source and the justfile among them.
/// A pattern's `**` is any path under it, its `*` any part of one name.
pub(crate) const CI_PAGE_PATHS: &[&str] = &[
    "scripts/web/**",
    "scripts/inspector/**",
    "editor/**",
    "mechanic/**",
    "crates/gp-play/**",
    "crates/gp-web/**",
    "crates/gp-web-*/**",
    "crates/gp-arcade-play/**",
    "crates/gp-cli/src/serve/**",
    "crates/gp-cli/src/mechanic/**",
    "justfile",
    ".github/workflows/check-web.yml",
];

/// The page's own files: a tools patch that changes one makes the train
/// run `just check-web` on its stack (row
/// train-runs-check-web-for-page-patches). Narrower than
/// [`CI_PAGE_PATHS`] on purpose (the owner, 2026-12-01, GitHub issue 85):
/// with GitHub's list, 14 of 30 hand-ins set off a check-web of about 4.5
/// minutes a stack and a half, nearly all for gp serve's Rust (the
/// runner, the cards, the train itself) or a justfile recipe, which the
/// tool gate's own tests hold. Here are what a browser runs and what
/// drives it: the page's scripts, styles and markup (mechanic/, editor/),
/// the page checks and the browser's driver (scripts/web/,
/// scripts/inspector/) and the crates built to wasm for the page (the
/// players and gp-web's), which nothing but check-web builds that way.
/// What only GitHub's list has still gets check-web after the push and in
/// the release's preflight (crate::tool_preflight). Every pattern here is
/// one of GitHub's, which a test holds, so the train never skips a file
/// GitHub would not check either.
pub(crate) const PAGE_PATHS: &[&str] = &[
    "scripts/web/**",
    "scripts/inspector/**",
    "editor/**",
    "mechanic/**",
    "crates/gp-play/**",
    "crates/gp-web/**",
    "crates/gp-web-*/**",
    "crates/gp-arcade-play/**",
];

/// One name of a path against one name of a pattern, `*` any run of
/// letters.
fn name_matches(pat: &str, name: &str) -> bool {
    match pat.split_once('*') {
        None => pat == name,
        Some((head, tail)) => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
    }
}

/// Whether `path` is under pattern `pat` of [`PAGE_PATHS`].
fn path_matches(pat: &str, path: &str) -> bool {
    let (mut p, mut f) = (pat.split('/'), path.split('/'));
    loop {
        match (p.next(), f.next()) {
            (Some("**"), Some(_)) => return true,
            (Some(a), Some(b)) if name_matches(a, b) => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

/// The files a patch changes, from its `diff --git a/X b/Y` lines (both
/// names, so a file moved out of the page counts too).
fn patch_files(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("diff --git a/") else {
            continue;
        };
        let (a, b) = rest.split_once(" b/").unwrap_or((rest, rest));
        for f in [a, b] {
            if !out.iter().any(|o| o == f) {
                out.push(f.to_owned());
            }
        }
    }
    out
}

/// The files under one of `paths`' patterns that `items`' patches change.
fn files_under(paths: &[&str], items: &[HandIn]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for h in items {
        let text = fs::read_to_string(&h.patch).unwrap_or_default();
        for f in patch_files(&text) {
            if paths.iter().any(|p| path_matches(p, &f)) && !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

/// The page's files (by [`PAGE_PATHS`]) that `items`' patches change.
fn page_files(items: &[HandIn]) -> Vec<String> {
    files_under(PAGE_PATHS, items)
}

/// The train's line for a stack that changes files GitHub's check-web
/// runs for ([`CI_PAGE_PATHS`]) and none of the page's own
/// ([`PAGE_PATHS`]), so the train runs no check-web: it says so, and
/// where those files do get it. None when the stack changes no such file.
fn left_to_github(items: &[HandIn]) -> Option<String> {
    let ci = files_under(CI_PAGE_PATHS, items);
    if ci.is_empty() {
        return None;
    }
    Some(format!(
        "just check-web is not run for {}: no page file by the train's list (loop_train.rs PAGE_PATHS). GitHub's check-web runs for it after the push, and gp tool preflight before a release",
        some_files(&ci)
    ))
}

/// Up to three of `files`, and how many more.
fn some_files(files: &[String]) -> String {
    let mut s = files.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if files.len() > 3 {
        s.push_str(&format!(" and {} more", files.len() - 3));
    }
    s
}

/// One call of the gate: the stack as one patch.
#[derive(Clone)]
pub(crate) struct Batch<'a> {
    pub group: &'a Group,
    /// The repo the gate lands in.
    pub repo: &'a Path,
    /// The branch it lands on, whose tip the stack was made on.
    pub branch: &'a str,
    pub patch: &'a Path,
    pub message: &'a str,
    pub removes_test: &'a [String],
    pub rows: Vec<String>,
    /// The batches its rows are in: the tool gate is told them (--batch),
    /// and refuses while a worker of one is live.
    pub batches: Vec<String>,
    /// A dry run, to find the patch at fault: lands nothing.
    pub dry_run: bool,
}

/// The gate: Ok with the commit it landed (or a pass, on a dry run), Err
/// with its words.
pub(crate) type Gate<'a> = dyn FnMut(&Batch) -> std::result::Result<String, String> + 'a;

/// `just check-web` on a stack's scratch worktree: Err with its words.
pub(crate) type WebCheck<'a> = dyn FnMut(&Path) -> std::result::Result<(), String> + 'a;

/// One error of the compile pass: its file (from the tree's top), line and
/// words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spot {
    pub file: String,
    pub line: u32,
    pub words: String,
}

/// A compile pass that failed: the errors it gave by file and line (none
/// when it said none), and its last words.
#[derive(Clone, Debug, Default)]
pub(crate) struct CompileFailure {
    pub spots: Vec<Spot>,
    pub words: String,
}

/// The compile pass on a stack's scratch worktree ([`real_compile`]).
pub(crate) type CompileCheck<'a> = dyn FnMut(&Path) -> std::result::Result<(), CompileFailure> + 'a;

/// What the train runs on a stack: the compile pass before each tool gate
/// of a stack that changes Rust, the gate, and `just check-web` after the
/// tool gate's dry pass when the tools' patches change the page (unless
/// `check_web` is off: `--no-check-web`).
pub(crate) struct Checks<'a> {
    pub compile: &'a mut CompileCheck<'a>,
    pub gate: &'a mut Gate<'a>,
    pub web: &'a mut WebCheck<'a>,
    pub check_web: bool,
    /// Up when the train is to stop (a SIGTERM or SIGINT, see
    /// [`watch_signals`]): no gate is started after it, and the rows not
    /// decided yet are held in line with their hand-ins.
    pub stop: &'a AtomicBool,
}

impl Checks<'_> {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

/// Whether a gate's failure, by its words, has a cause outside the patches:
/// a FAIL of a phase the gate marks so ([`crate::gate::NOT_THE_PATCH`]: it
/// can't land now, its checkout, the landing, the tip), of `batch` (a
/// worker of the stack's batch is live) or of `preflight` (this machine
/// lacks a tool), or a gate that didn't run or was ended. No row is sent
/// back for one and the stack isn't split to find a patch at fault: on
/// 2026-12-01 a train's own sent-back rows got workers, the gate refused
/// the other 26 hand-ins with FAIL (batch), and the train began splitting
/// them on that refusal (GitHub issue 85).
fn outside_the_patch(words: &str) -> bool {
    let phase = words
        .trim_start()
        .strip_prefix("FAIL (")
        .and_then(|r| r.split_once(')'))
        .map(|(p, _)| p);
    match phase {
        Some(p) => crate::gate::NOT_THE_PATCH.contains(&p) || matches!(p, "batch" | "preflight"),
        None => [" didn't run", " was ended", "logged no step"]
            .iter()
            .any(|w| words.contains(w)),
    }
}

/// What the train says of rows it holds for [`outside_the_patch`].
fn outside_words(group: &Group, words: &str) -> String {
    format!(
        "{} failed for a cause outside the patches, so no row goes back and the stack isn't split: {words}",
        group.words()
    )
}

/// Why the rows a stopped train hadn't decided stay in line.
const STOPPED: &str = "gp loop train was stopped (SIGTERM or SIGINT) before it decided this row: the gate it ran was ended";

/// What the train did to each row, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    Landed(String),
    Back(String),
    /// A dry run: it applies and would be gated by this gate.
    WouldGate(String),
    /// Kept in line with its hand-in, with why: its stack's patch was
    /// empty, so no gate was called.
    Held(String),
}

/// What a train did: each row's fate in the order they came, and the
/// lines that say what happened to whole stacks (why a gate failed them
/// first, a stack held).
pub(crate) struct Trained {
    pub fates: Vec<(HandIn, Fate)>,
    pub said: Vec<String>,
    /// Stopped by a signal before it was through.
    pub stopped: bool,
}

/// Where the train puts each row's fate the moment it is decided: the row
/// is set and its hand-in filed then (unless a dry run), and its line
/// printed, so a train stopped midway leaves each row it decided as it
/// decided it (row train-settles-as-it-goes: a train stopped by hand after
/// 3 hours had written no row's fate, as it settled them all at its end).
struct Ledger<'p> {
    paths: &'p gp_evidence::Paths,
    dir: PathBuf,
    dry_run: bool,
    fates: Vec<(HandIn, Fate)>,
    said: Vec<String>,
}

impl Ledger<'_> {
    fn fate(&mut self, h: HandIn, f: Fate) -> Result<()> {
        if !self.dry_run {
            settle(self.paths, &self.dir, &h, &f)?;
            say(&fate_line(&h, &f));
        }
        self.fates.push((h, f));
        Ok(())
    }

    fn say(&mut self, line: String) {
        if !self.dry_run {
            say(&line);
        }
        self.said.push(line);
    }
}

/// One line of the train's on stderr as it happens, flushed.
fn say(line: &str) {
    use std::io::Write as _;
    eprintln!("gp loop train: {line}");
    let _ = std::io::stderr().flush();
}

/// A stack on a scratch worktree of the tip.
struct Stack {
    tree: PathBuf,
    /// The branch the gate lands the stack on ([`tip_of`]).
    branch: String,
    tip: String,
    kept: Vec<HandIn>,
    /// The tree (git write-tree) after each of `kept` went on, in order.
    snaps: Vec<String>,
    dropped: Vec<(HandIn, String)>,
}

/// `git` in `dir` with its exit, stdout and stderr.
fn git_try(dir: &Path, args: &[&str]) -> (bool, String, String) {
    match Command::new("git").arg("-C").arg(dir).args(args).output() {
        Ok(o) => (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).trim().to_owned(),
        ),
        Err(e) => (
            false,
            String::new(),
            format!(
                "git {} in {} didn't run: {e}",
                args.join(" "),
                dir.display()
            ),
        ),
    }
}

/// The stack as it stands, kept as the index's tree (no commit is made on
/// the scratch worktree).
fn snapshot(tree: &Path) -> Result<String> {
    git(tree, &["add", "-A"])?;
    git(tree, &["write-tree"])
}

/// The scratch worktree back to snapshot `snap`.
fn reset(tree: &Path, snap: &str) {
    let _ = git_try(tree, &["read-tree", "--reset", "-u", snap]);
    let _ = git_try(tree, &["clean", "-fdq"]);
}

/// Removes the scratch worktree `tree` of `repo`, if it is there.
fn remove_tree(repo: &Path, tree: &Path) {
    if tree.exists() {
        let _ = git_try(
            repo,
            &["worktree", "remove", "--force", &tree.to_string_lossy()],
        );
        let _ = fs::remove_dir_all(tree);
    }
    let _ = git_try(repo, &["worktree", "prune"]);
}

/// Whether a version of a file only adds lines to `base`.
fn only_adds(base: &Path, other: &Path) -> bool {
    let o = Command::new("git")
        .args(["diff", "--no-index", "--numstat"])
        .arg(base)
        .arg(other)
        .output();
    let Ok(o) = o else { return false };
    String::from_utf8_lossy(&o.stdout).lines().all(|l| {
        l.split('\t')
            .nth(1)
            .is_some_and(|d| d.trim().parse::<u64>() == Ok(0))
    })
}

/// The conflicted files of a 3-way apply kept with both sides' lines, when
/// each side only added lines to the base there. Err with why not. A file
/// with no base, which the patch and a patch before it each create, is not
/// kept so: each side is a whole file, and both kept is a file neither row
/// wrote, its two texts one after the other (GitHub issue 92).
fn keep_both(tree: &Path, scratch: &Path) -> std::result::Result<(), String> {
    let (_, out, _) = git_try(tree, &["diff", "--name-only", "--diff-filter=U"]);
    let files: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
    if files.is_empty() {
        return Err("no conflicted file to merge".into());
    }
    fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    for f in &files {
        let (has_base, _, _) = git_try(tree, &["cat-file", "-e", &format!(":1:{f}")]);
        if !has_base {
            return Err(format!(
                "it changes the same file as a patch before it: each creates {f}"
            ));
        }
        let stage = |n: u8| {
            let (ok, text, _) = git_try(tree, &["show", &format!(":{n}:{f}")]);
            if ok { text } else { String::new() }
        };
        let (base, ours, theirs) = (
            scratch.join("base"),
            scratch.join("ours"),
            scratch.join("theirs"),
        );
        for (p, t) in [(&base, stage(1)), (&ours, stage(2)), (&theirs, stage(3))] {
            fs::write(p, t).map_err(|e| e.to_string())?;
        }
        if !only_adds(&base, &ours) || !only_adds(&base, &theirs) {
            return Err(format!(
                "it changes the same lines of {f} as a patch before it"
            ));
        }
        let o = Command::new("git")
            .args(["merge-file", "-p", "--union"])
            .arg(&ours)
            .arg(&base)
            .arg(&theirs)
            .output()
            .map_err(|e| e.to_string())?;
        fs::write(tree.join(f), &o.stdout).map_err(|e| e.to_string())?;
        let (ok, _, err) = git_try(tree, &["add", "--", f]);
        if !ok {
            return Err(err);
        }
    }
    let _ = fs::remove_dir_all(scratch);
    Ok(())
}

/// The name check (scripts/check/no-game-names.sh) on the stack, when the
/// tree has it: Err with its words.
fn names_check(tree: &Path) -> std::result::Result<(), String> {
    let script = tree.join("scripts/check/no-game-names.sh");
    if !script.is_file() {
        return Ok(());
    }
    match Command::new("bash").arg(&script).current_dir(tree).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "the name check fails: {}",
            last_lines(
                &format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                ),
                6
            )
        )),
        Err(e) => Err(format!("the name check didn't run: {e}")),
    }
}

/// Applies one hand-in on the stack at snapshot `snap` and moves `snap` on;
/// Err with why it doesn't apply, the tree as it was.
fn apply_one(tree: &Path, h: &HandIn, snap: &mut String) -> std::result::Result<(), String> {
    let patch = h.patch.to_string_lossy().into_owned();
    let (ok, _, err) = git_try(
        tree,
        &["apply", "--3way", "--whitespace=nowarn", patch.as_str()],
    );
    if !ok {
        let scratch = tree.with_extension("merge");
        if let Err(why) = keep_both(tree, &scratch) {
            reset(tree, snap);
            let _ = fs::remove_dir_all(&scratch);
            let why = if why == "no conflicted file to merge" {
                format!("it doesn't apply on the tip: {}", last_lines(&err, 4))
            } else {
                format!("it doesn't apply on the patches before it: {why}")
            };
            return Err(why);
        }
    }
    if let Err(why) = names_check(tree) {
        reset(tree, snap);
        return Err(why);
    }
    match snapshot(tree) {
        Ok(s) => {
            *snap = s;
            Ok(())
        }
        Err(e) => {
            reset(tree, snap);
            Err(format!("{e:#}"))
        }
    }
}

/// The tip of the branch the gate lands `repo`'s patches on (its branch,
/// or main when it is detached, as crate::gate::onto_branch picks), not
/// `repo`'s HEAD: a published gp is built in the tool gate's own tree,
/// a detached worktree whose HEAD each gate run moves to the commit it
/// tried. Stacked on that HEAD, a retry after a failed gate found the
/// stack in it already and handed the gate an empty patch (row
/// train-stack-patch-comes-out-empty). For the tools, main is the home's
/// in-progress branch while one is set, as the tool gate lands there
/// (crate::in_progress::onto): stacked on main, a hand-in made on the
/// branch didn't go on and was sent back (row
/// train-stacks-on-the-in-progress-branch). A branch the gate hasn't made
/// yet is made from main, so its tip is main's. The branch and its tip.
fn tip_of(home: &Path, group: &Group, repo: &Path) -> Result<(String, String)> {
    let onto = crate::gate::onto_branch(None, repo, false)?;
    let branch = match group {
        Group::Tools => crate::in_progress::lands_on(home, &onto),
        Group::Game(_) => onto.clone(),
    };
    let from = if crate::in_progress::has_branch(repo, &branch) {
        &branch
    } else {
        &onto
    };
    let tip = git(repo, &["rev-parse", from])?;
    Ok((branch, tip))
}

/// The name check ([`names_check`]) on the tip `repo`'s gate lands on, once
/// before any patch goes on, on a fresh scratch worktree `tree` it removes
/// after: Some with why when the tip fails it itself. The check runs on the
/// whole tree after each patch, so a tip that fails it sent every patch
/// back for a line none of them wrote (row
/// train-base-fails-the-name-check).
fn tip_fails_names(home: &Path, group: &Group, repo: &Path, tree: &Path) -> Result<Option<String>> {
    remove_tree(repo, tree);
    let (_, tip) = tip_of(home, group, repo)?;
    if let Some(p) = tree.parent() {
        fs::create_dir_all(p)?;
    }
    git(
        repo,
        &["worktree", "add", "--detach", &tree.to_string_lossy(), &tip],
    )?;
    let r = names_check(tree);
    remove_tree(repo, tree);
    Ok(r.err().map(|why| {
        format!(
            "the tip {} fails the name check before any patch goes on, so no row is sent back for it ({why}); fix the tip",
            &tip[..tip.len().min(8)]
        )
    }))
}

/// Stacks `items` in order on a fresh scratch worktree `tree` of the tip
/// `repo`'s gate lands on ([`tip_of`]).
fn stack(home: &Path, group: &Group, repo: &Path, tree: &Path, items: &[HandIn]) -> Result<Stack> {
    remove_tree(repo, tree);
    let (branch, tip) = tip_of(home, group, repo)?;
    if let Some(p) = tree.parent() {
        fs::create_dir_all(p)?;
    }
    git(
        repo,
        &["worktree", "add", "--detach", &tree.to_string_lossy(), &tip],
    )?;
    let mut snap = snapshot(tree)?;
    let mut s = Stack {
        tree: tree.to_path_buf(),
        branch,
        tip,
        kept: Vec::new(),
        snaps: Vec::new(),
        dropped: Vec::new(),
    };
    for h in items {
        match apply_one(tree, h, &mut snap) {
            Ok(()) => {
                s.kept.push(h.clone());
                s.snaps.push(snap.clone());
            }
            Err(why) => s.dropped.push((h.clone(), why)),
        }
    }
    Ok(s)
}

/// cargo fmt over a stack of gameprinter's (a tree with a Cargo.toml):
/// formatting is fixed on the stack, not sent back.
fn fmt_stack(tree: &Path) {
    if !tree.join("Cargo.toml").is_file() {
        return;
    }
    let ok = Command::new("cargo")
        .args(["fmt", "--all", "--check"])
        .current_dir(tree)
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok
        && Command::new("cargo")
            .args(["fmt", "--all"])
            .current_dir(tree)
            .status()
            .is_ok_and(|s| s.success())
    {
        let _ = snapshot(tree);
    }
}

/// What the stack changes on its tip, as one patch.
fn stack_diff(s: &Stack) -> Result<String> {
    git(&s.tree, &["add", "-A"])?;
    git(&s.tree, &["diff", "--binary", "--cached", &s.tip])
}

/// Why a stack whose patches all went on makes no change on the tip: the
/// gate isn't called with an empty patch, and its rows are held in line.
fn empty_words(group: &Group, s: &Stack) -> String {
    format!(
        "the stack of {} makes no change on the tip {}, and {} is not called with an empty patch: its work may be on the tip already",
        s.kept
            .iter()
            .map(HandIn::name)
            .collect::<Vec<_>>()
            .join(", "),
        &s.tip[..s.tip.len().min(8)],
        group.words()
    )
}

/// The stack as one patch and its message, written beside the hand-ins;
/// None when the patch is empty.
fn as_batch_files(dir: &Path, group: &Group, s: &Stack) -> Result<Option<(PathBuf, String)>> {
    let diff = stack_diff(s)?;
    if diff.trim().is_empty() {
        return Ok(None);
    }
    let file = dir.join(format!("stack-{}.patch", group.slug()));
    fs::write(&file, format!("{diff}\n"))?;
    let message = if s.kept.len() == 1 {
        s.kept[0].message.clone()
    } else {
        let names: Vec<String> = s.kept.iter().map(HandIn::name).collect();
        let mut m = format!(
            "{} rows' work gated as one patch by gp loop train: {}.",
            s.kept.len(),
            names.join(", ")
        );
        for h in &s.kept {
            m.push_str(&format!("\n\n{}: {}", h.name(), h.message.trim()));
        }
        m
    };
    Ok(Some((file, message)))
}

fn removes_of(items: &[HandIn]) -> Vec<String> {
    let mut r: Vec<String> = items
        .iter()
        .flat_map(|h| h.removes_test.iter().cloned())
        .collect();
    r.sort();
    r.dedup();
    r
}

/// Gates `items` stacked on `repo`'s tip. When the tools' patches change
/// the page ([`page_files`]) and `just check-web` is on, the tool gate
/// runs dry first, then `just check-web` on the stack, then (unless
/// `dry_run`) the tool gate lands it: a failure of either is the gate's.
/// The gate's answer is None when the stack's patch is empty: no gate is
/// called then. Unless `dry_run`, the rows whose patches don't go on are
/// sent back in `led` before the gate starts, so a train stopped in its
/// gate has set them. A `proved` stack, which a dry run (and its
/// check-web) just passed on this tip, is landed by the gate alone: the
/// gate lands the tree its dry run passed without checking it again.
#[allow(clippy::too_many_arguments)]
fn gate_items(
    dir: &Path,
    group: &Group,
    repo: &Path,
    tree: &Path,
    items: &[HandIn],
    dry_run: bool,
    proved: bool,
    checks: &mut Checks,
    led: &mut Ledger,
) -> Result<(Stack, Option<std::result::Result<String, String>>)> {
    let mut s = stack(&led.paths.home, group, repo, tree, items)?;
    if !dry_run {
        for (h, why) in s.dropped.drain(..) {
            led.fate(h, Fate::Back(why))?;
        }
    }
    if s.kept.is_empty() {
        return Ok((s, Some(Err("nothing applies".into()))));
    }
    fmt_stack(&s.tree);
    let Some((file, message)) = as_batch_files(dir, group, &s)? else {
        return Ok((s, None));
    };
    let removes = removes_of(&s.kept);
    let b = Batch {
        group,
        repo,
        branch: &s.branch,
        patch: &file,
        message: &message,
        removes_test: &removes,
        rows: s.kept.iter().map(HandIn::name).collect(),
        batches: {
            let mut b: Vec<String> = s.kept.iter().filter_map(|h| h.batch.clone()).collect();
            b.sort();
            b.dedup();
            b
        },
        dry_run,
    };
    let page = if *group == Group::Tools && !proved {
        page_files(&s.kept)
    } else {
        Vec::new()
    };
    if page.is_empty() {
        if *group == Group::Tools
            && !proved
            && let Some(line) = left_to_github(&s.kept)
        {
            eprintln!("gp loop train: {line}");
        }
        let r = (checks.gate)(&b);
        return Ok((s, Some(r)));
    }
    if !checks.check_web {
        eprintln!(
            "gp loop train: just check-web is not run (--no-check-web), though the stack changes {}",
            some_files(&page)
        );
        let r = (checks.gate)(&b);
        return Ok((s, Some(r)));
    }
    let dry = Batch {
        dry_run: true,
        ..b.clone()
    };
    let r = (checks.gate)(&dry).and_then(|pass| {
        eprintln!(
            "gp loop train: just check-web for {} (the stack changes {})",
            b.rows.join(", "),
            some_files(&page)
        );
        (checks.web)(&s.tree).map_err(|why| {
            format!(
                "just check-web fails on the stack (it changes {}): {why}",
                some_files(&page)
            )
        })?;
        if dry_run { Ok(pass) } else { (checks.gate)(&b) }
    });
    Ok((s, Some(r)))
}

/// The compile pass's command, as the train's lines name it.
const COMPILE: &str = "cargo clippy --workspace --all-targets -- -D warnings";

/// Whether a stack's patches change Rust (a .rs file or a Cargo file): only
/// such a stack gets the compile pass.
fn changes_rust(items: &[HandIn]) -> bool {
    items.iter().any(|h| {
        patch_files(&fs::read_to_string(&h.patch).unwrap_or_default())
            .iter()
            .any(|f| {
                let name = f.rsplit('/').next().unwrap_or(f);
                f.ends_with(".rs") || name == "Cargo.toml" || name == "Cargo.lock"
            })
    })
}

/// The errors of `cargo clippy --message-format=short` in `said`, by file
/// and line: `FILE:LINE:COL: error...` lines, a file under `tree` named
/// from its top.
fn compile_spots(said: &str, tree: &Path) -> Vec<Spot> {
    let top = format!("{}/", tree.to_string_lossy().trim_end_matches('/'));
    let mut out: Vec<Spot> = Vec::new();
    for l in said.lines().map(str::trim) {
        let mut parts = l.splitn(4, ':');
        let (Some(file), Some(line), Some(col), Some(rest)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(line), true) = (line.parse::<u32>(), col.parse::<u32>().is_ok()) else {
            continue;
        };
        let rest = rest.trim();
        if !rest.starts_with("error") {
            continue;
        }
        let spot = Spot {
            file: file.strip_prefix(&top).unwrap_or(file).to_owned(),
            line,
            words: rest.to_owned(),
        };
        if !out.contains(&spot) {
            out.push(spot);
        }
    }
    out
}

/// The compile pass the train runs: the gate's clippy (`just check`'s
/// flags, in the gate's profile) on the stack's scratch worktree, in the
/// train's own target folder under `dir` (kept from one train to the next,
/// so it stays built), its whole output in `dir/compile.log`. A tree with
/// no Cargo.toml passes. Ended when `stop` goes up.
pub(crate) fn real_compile(
    home: &Path,
    dir: &Path,
    tree: &Path,
    stop: &AtomicBool,
) -> std::result::Result<(), CompileFailure> {
    if !tree.join("Cargo.toml").is_file() {
        return Ok(());
    }
    let locked = home.join("bin/locked/cargo");
    let cargo = match std::env::var_os("GP_CARGO") {
        Some(p) => PathBuf::from(p),
        None if locked.is_file() => locked,
        None => PathBuf::from("cargo"),
    };
    say(&format!("the compile pass ({COMPILE})"));
    let o = output_until(
        Command::new(&cargo)
            .args(["clippy", "-q", "--workspace", "--all-targets", "--profile"])
            .arg(crate::tool_gate::PROFILE)
            .args(["--message-format=short", "--", "-D", "warnings"])
            .current_dir(tree)
            .env("CARGO_TARGET_DIR", dir.join("target-compile"))
            .env_remove("GP_STEP")
            .env_remove("GP_WORKER"),
        stop,
    )
    .map_err(|e| CompileFailure {
        spots: Vec::new(),
        words: format!("{} didn't run: {e}", cargo.display()),
    })?
    .ok_or_else(|| CompileFailure {
        spots: Vec::new(),
        words: "the compile pass was ended: the train was stopped".into(),
    })?;
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let _ = fs::write(dir.join("compile.log"), &said);
    if o.status.success() {
        return Ok(());
    }
    Err(CompileFailure {
        spots: compile_spots(&said, tree),
        words: last_lines(&said, 4),
    })
}

/// The stack's patches as commits, one a row, each on the one before and
/// the first on the tip (objects only: no branch moves), so that blame
/// names the row that wrote a line.
fn row_commits(s: &Stack) -> Result<Vec<String>> {
    let mut parent = s.tip.clone();
    let mut out = Vec::new();
    for (h, snap) in s.kept.iter().zip(&s.snaps) {
        let c = git(
            &s.tree,
            &[
                "-c",
                "user.name=gp loop train",
                "-c",
                "user.email=train@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit-tree",
                snap,
                "-p",
                &parent,
                "-m",
                &h.name(),
            ],
        )?;
        out.push(c.clone());
        parent = c;
    }
    Ok(out)
}

/// The names an error's words give in backquotes (`foo`, `a::b::Foo`), each
/// as its last path part.
fn named(words: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in words.split('`').skip(1).step_by(2) {
        let last = n.rsplit("::").next().unwrap_or(n);
        let id: String = last
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if id.len() > 1 && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Whether `line` has `name` as a whole word.
fn has_word(line: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(name).any(|(i, _)| {
        !line[..i].chars().next_back().is_some_and(word)
            && !line[i + name.len()..].chars().next().is_some_and(word)
    })
}

/// Which of the stack's patches each error is at: the row whose commit
/// ([`row_commits`]) blame gives its line; for a line of the tip, the one
/// row whose patch took out or changed a line naming what the error names
/// (a function it renamed, a field it took away). Each row's index in
/// `s.kept` with its errors, in the stack's order, and the errors placed
/// on no row.
fn place(s: &Stack, spots: &[Spot]) -> (Vec<(usize, Vec<Spot>)>, Vec<Spot>) {
    let commits = row_commits(s).unwrap_or_default();
    let removed: Vec<Vec<String>> = s
        .kept
        .iter()
        .map(|h| {
            fs::read_to_string(&h.patch)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.starts_with('-') && !l.starts_with("---"))
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let mut placed: Vec<(usize, Vec<Spot>)> = Vec::new();
    let mut nowhere = Vec::new();
    for spot in spots {
        let by_blame = commits.last().and_then(|head| {
            let (ok, out, _) = git_try(
                &s.tree,
                &[
                    "blame",
                    "--porcelain",
                    "-L",
                    &format!("{0},{0}", spot.line),
                    head,
                    "--",
                    &spot.file,
                ],
            );
            let sha = out.split_whitespace().next().filter(|_| ok)?;
            commits.iter().position(|c| c == sha)
        });
        let at = by_blame.or_else(|| {
            let names = named(&spot.words);
            let rows: Vec<usize> = (0..s.kept.len())
                .filter(|&i| {
                    removed[i]
                        .iter()
                        .any(|l| names.iter().any(|n| has_word(l, n)))
                })
                .collect();
            (rows.len() == 1).then(|| rows[0])
        });
        match at {
            Some(i) => match placed.iter_mut().find(|(j, _)| *j == i) {
                Some((_, v)) => v.push(spot.clone()),
                None => placed.push((i, vec![spot.clone()])),
            },
            None => nowhere.push(spot.clone()),
        }
    }
    placed.sort_by_key(|(i, _)| *i);
    (placed, nowhere)
}

/// Up to three errors, and how many more.
fn some_spots(spots: &[Spot]) -> String {
    let mut s = spots
        .iter()
        .take(3)
        .map(|p| format!("{}:{}: {}", p.file, p.line, p.words))
        .collect::<Vec<_>>()
        .join("; ");
    if spots.len() > 3 {
        s.push_str(&format!(" and {} more", spots.len() - 3));
    }
    s
}

/// The compile pass on `items` stacked on `repo`'s tip, before a full tool
/// gate (row train-compile-pass-and-lands-proved: a train ran 3 hours of
/// full gates on halves of a stack that didn't compile and landed
/// nothing): the rows its errors are placed on ([`place`]), each with its
/// errors' words, to go back to next. None placed when the stack changes
/// no Rust, compiles, or fails with no error placed on a row: the gate
/// and its halves find that one.
fn compile_pass(
    repo: &Path,
    tree: &Path,
    items: &[HandIn],
    checks: &mut Checks,
    led: &mut Ledger,
) -> Result<Vec<(HandIn, String)>> {
    let s = stack(&led.paths.home, &Group::Tools, repo, tree, items)?;
    if s.kept.is_empty() || !changes_rust(&s.kept) {
        return Ok(Vec::new());
    }
    let Err(fail) = (checks.compile)(&s.tree) else {
        return Ok(Vec::new());
    };
    if checks.stopped() {
        return Ok(Vec::new());
    }
    let (placed, nowhere) = place(&s, &fail.spots);
    if placed.is_empty() {
        led.say(format!(
            "the compile pass ({COMPILE}) failed on the stack, on no row's line ({}): the gate finds the patch at fault",
            if nowhere.is_empty() {
                fail.words.clone()
            } else {
                some_spots(&nowhere)
            }
        ));
        return Ok(Vec::new());
    }
    let back: Vec<(HandIn, String)> = placed
        .into_iter()
        .map(|(i, spots)| {
            (
                s.kept[i].clone(),
                format!(
                    "it doesn't compile on the stack ({COMPILE}): {}",
                    some_spots(&spots)
                ),
            )
        })
        .collect();
    led.say(format!(
        "the compile pass ({COMPILE}) sent back {}{}",
        back.iter()
            .map(|(h, _)| h.name())
            .collect::<Vec<_>>()
            .join(", "),
        if nowhere.is_empty() {
            String::new()
        } else {
            format!("; on no row's line: {}", some_spots(&nowhere))
        }
    ));
    Ok(back)
}

/// Holds every row of `todo` in line with `why`: its hand-in stays for the
/// next train.
fn hold(led: &mut Ledger, todo: &mut Vec<HandIn>, why: String) -> Result<()> {
    if todo.is_empty() {
        return Ok(());
    }
    led.say(format!("{why}; its rows stay in line with their hand-ins"));
    for h in todo.drain(..) {
        led.fate(h, Fate::Held(why.clone()))?;
    }
    Ok(())
}

/// Lands `proved`, the leading part of a stack a dry run just passed on
/// this tip, with the gate alone (its pass is kept, so it isn't checked
/// again): its rows land, or are held in line with why when that landing
/// fails, is stopped or its patch comes out empty.
fn land_proved(
    dir: &Path,
    group: &Group,
    repo: &Path,
    tree: &Path,
    proved: &mut Vec<HandIn>,
    checks: &mut Checks,
    led: &mut Ledger,
) -> Result<()> {
    let (s, landed) = gate_items(dir, group, repo, tree, proved, false, true, checks, led)?;
    let names = s
        .kept
        .iter()
        .map(HandIn::name)
        .collect::<Vec<_>>()
        .join(", ");
    let empty = landed.is_none().then(|| empty_words(group, &s));
    let mut kept = s.kept;
    proved.clear();
    if checks.stopped() {
        return hold(led, &mut kept, STOPPED.to_owned());
    }
    match landed {
        Some(Ok(c)) => {
            led.say(format!(
                "{} passed a dry run of {names}, before the patch at fault: landed in {c}",
                group.words()
            ));
            for h in kept {
                led.fate(h, Fate::Landed(c.clone()))?;
            }
            Ok(())
        }
        Some(Err(w)) => hold(
            led,
            &mut kept,
            format!(
                "{} passed a dry run of {names} but failed to land it: {w}",
                group.words()
            ),
        ),
        None => hold(led, &mut kept, empty.unwrap_or_default()),
    }
}

/// The train for one gate's hand-ins: each row's fate, in their order, put
/// in `led` as it is decided. Its scratch worktree is removed however it
/// ends.
fn run_group(
    dir: &Path,
    group: &Group,
    repo: &Path,
    items: &[HandIn],
    dry_run: bool,
    checks: &mut Checks,
    led: &mut Ledger,
) -> Result<()> {
    let tree = dir.join(format!("stack-{}", group.slug()));
    let r = group_on(dir, group, repo, &tree, items, dry_run, checks, led);
    remove_tree(repo, &tree);
    r
}

#[allow(clippy::too_many_arguments)]
fn group_on(
    dir: &Path,
    group: &Group,
    repo: &Path,
    tree: &Path,
    items: &[HandIn],
    dry_run: bool,
    checks: &mut Checks,
    led: &mut Ledger,
) -> Result<()> {
    let mut todo = items.to_vec();
    if let Some(why) = tip_fails_names(&led.paths.home, group, repo, tree)? {
        return hold(led, &mut todo, why);
    }
    if dry_run {
        let mut s = stack(&led.paths.home, group, repo, tree, &todo)?;
        for (h, why) in s.dropped.drain(..) {
            led.fate(h, Fate::Back(why))?;
        }
        if !s.kept.is_empty() && stack_diff(&s)?.trim().is_empty() {
            let why = empty_words(group, &s);
            hold(led, &mut s.kept, why)?;
        }
        for h in s.kept {
            let page = if *group == Group::Tools {
                page_files(std::slice::from_ref(&h))
            } else {
                Vec::new()
            };
            let words = match (page.is_empty(), checks.check_web) {
                (true, _) => group.words(),
                (false, true) => format!(
                    "{}, then just check-web (it changes {})",
                    group.words(),
                    some_files(&page)
                ),
                (false, false) => format!(
                    "{} (it changes {}; just check-web is not run: --no-check-web)",
                    group.words(),
                    some_files(&page)
                ),
            };
            led.fate(h, Fate::WouldGate(words))?;
        }
        return Ok(());
    }
    // A gate a stop ended decides nothing: the rows it had are held.
    let stop_words = || STOPPED.to_owned();
    loop {
        if checks.stopped() {
            return hold(led, &mut todo, stop_words());
        }
        // One compile pass a round, before any full gate: the rows its
        // errors are placed on go back, and the rest is stacked again.
        if *group == Group::Tools {
            let back = compile_pass(repo, tree, &todo, checks, led)?;
            if checks.stopped() {
                return hold(led, &mut todo, stop_words());
            }
            if !back.is_empty() {
                for (h, why) in back {
                    todo.retain(|t| t.id != h.id);
                    led.fate(h, Fate::Back(why))?;
                }
                if todo.is_empty() {
                    return Ok(());
                }
                continue;
            }
        }
        let (s, r) = gate_items(dir, group, repo, tree, &todo, false, false, checks, led)?;
        let empty = r.is_none().then(|| empty_words(group, &s));
        todo = s.kept;
        if todo.is_empty() {
            return Ok(());
        }
        if checks.stopped() {
            return hold(led, &mut todo, stop_words());
        }
        let Some(r) = r else {
            return hold(led, &mut todo, empty.unwrap_or_default());
        };
        // Each row's fate gives only the last words it got: why the
        // whole stack failed is said once in the train's last lines.
        if let Err(w) = &r {
            led.say(format!(
                "{} failed the stack of {}: {w}",
                group.words(),
                todo.iter().map(HandIn::name).collect::<Vec<_>>().join(", ")
            ));
        }
        if let Err(w) = &r
            && outside_the_patch(w)
        {
            return hold(led, &mut todo, outside_words(group, w));
        }
        // A failed stack is not gated a second time as it is: the same
        // patches on the same tip fail the same way, and the blind second
        // try doubled the cost of every real failure (GitHub issue 85).
        // What follows finds the patch at fault with dry runs.
        match r {
            Ok(c) => {
                for h in todo.drain(..) {
                    led.fate(h, Fate::Landed(c.clone()))?;
                }
                return Ok(());
            }
            Err(words) if todo.len() == 1 => {
                return led.fate(todo.remove(0), Fate::Back(words));
            }
            Err(words) => {
                // Split in halves: todo[..good] passes, todo[..end] fails.
                let (mut good, mut end, mut why) = (0, todo.len(), words);
                while end - good > 1 {
                    let mid = good + (end - good) / 2;
                    let (s, half) = gate_items(
                        dir,
                        group,
                        repo,
                        tree,
                        &todo[..mid],
                        true,
                        false,
                        checks,
                        led,
                    )?;
                    if checks.stopped() {
                        return hold(led, &mut todo, stop_words());
                    }
                    match half {
                        Some(Ok(_)) => good = mid,
                        Some(Err(w)) if outside_the_patch(&w) => {
                            return hold(led, &mut todo, outside_words(group, &w));
                        }
                        Some(Err(w)) => {
                            end = mid;
                            why = w;
                        }
                        None => {
                            return hold(led, &mut todo, empty_words(group, &s));
                        }
                    }
                }
                let mut rest = todo.split_off(good + 1);
                let blamed = todo.remove(good);
                // The blamed patch is gated alone on the tip before its row
                // goes back, unless it was first in the stack (then the
                // failing dry run was it alone). One that passes alone is
                // not at fault by itself: it fails only on the patches
                // before it, so it is held in line with why, not sent back
                // to be made again as it is (GitHub issue 85: blame by
                // position sent back a row that only called what another
                // row renamed).
                let alone = if good == 0 {
                    None
                } else {
                    let (_, a) = gate_items(
                        dir,
                        group,
                        repo,
                        tree,
                        std::slice::from_ref(&blamed),
                        true,
                        false,
                        checks,
                        led,
                    )?;
                    if checks.stopped() {
                        todo.push(blamed);
                        todo.append(&mut rest);
                        return hold(led, &mut todo, stop_words());
                    }
                    a
                };
                match alone {
                    Some(Ok(_)) => {
                        let on = todo.iter().map(HandIn::name).collect::<Vec<_>>().join(", ");
                        led.fate(
                            blamed,
                            Fate::Held(format!(
                                "it passes alone on the tip and fails on the patches before it ({on}): held in line, not sent back. After those land, the next train tries it on the new tip; what failed with them: {why}"
                            )),
                        )?;
                    }
                    Some(Err(w)) if outside_the_patch(&w) => {
                        todo.push(blamed);
                        todo.append(&mut rest);
                        return hold(led, &mut todo, outside_words(group, &w));
                    }
                    _ => led.fate(blamed, Fate::Back(why))?,
                }
                // todo[..good] passed a dry run on this tip: it lands now,
                // its pass kept by the gate, and is not gated again with
                // the rest.
                if !todo.is_empty() {
                    land_proved(dir, group, repo, tree, &mut todo, checks, led)?;
                }
                if checks.stopped() {
                    return hold(led, &mut rest, stop_words());
                }
                todo = rest;
                if todo.is_empty() {
                    return Ok(());
                }
            }
        }
    }
}

/// Where each gate's patches land.
pub(crate) struct Repos {
    /// The gameprinter checkout.
    pub tools: Option<PathBuf>,
    /// The games checkout.
    pub games: Option<PathBuf>,
}

/// The lock a train holds on its folder for its whole run, dry or not, so
/// two trains never share a scratch worktree; Err saying so when another
/// train holds it. It is tried for a second first: a lock just let go
/// stays held while a child forked in that moment hasn't exec'd yet, and a
/// train that holds it runs for minutes.
fn lock_train(dir: &Path, what: &str) -> Result<fs::File> {
    fs::create_dir_all(dir)?;
    let file = dir.join("train.lock");
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&file)
        .with_context(|| format!("opening {}", file.display()))?;
    let mut tries = 0;
    while tries < 20 && f.try_lock().is_err() {
        tries += 1;
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // A train that lands waits for a holder that lands nothing: a dry run
    // (the runner makes one for the train's card), a landing's sweep or a
    // hand-out, each over in seconds to a few minutes. It used to give up
    // after a second, which cost the train its yes (GitHub issue 85). Two
    // landing trains still never run together.
    if tries == 20 && what == LANDING {
        let holder = || fs::read_to_string(&file).unwrap_or_default();
        let mut waited = Duration::ZERO;
        while !holder().starts_with(LANDING) && waited < LANDING_WAITS {
            if f.try_lock().is_ok() {
                tries = 0;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
            waited += Duration::from_millis(250);
        }
    }
    if tries == 20 {
        bail!(
            "another gp loop train is running on {} (it holds {}): this one did nothing; run it again once that one ends",
            dir.display(),
            file.display()
        );
    }
    // Who holds it, for [`landing`]: a line of `what` and this pid.
    let _ = f.set_len(0);
    let _ = (&f).write_all(format!("{what} {}\n", std::process::id()).as_bytes());
    Ok(f)
}

/// What the lock says while a train that lands holds it ([`lock_train`]).
const LANDING: &str = "landing";

/// How long a landing train waits for a dry run, a sweep or a hand-out
/// that holds the lock.
const LANDING_WAITS: Duration = Duration::from_secs(600);

/// Whether a `gp loop train` that lands (not a dry run, not a landing's
/// sweep) is running on `home` now. gp serve's runner starts no worker on
/// a tools row while one is (serve/runner.rs, standing): on 2026-12-01 a
/// train sent four rows back, the runner started workers on them within a
/// minute, and the tool gate refused the train's other 26 hand-ins because
/// a worker of their batch was live (GitHub issue 85).
pub(crate) fn landing(home: &Path) -> bool {
    let file = train_dir(home).join("train.lock");
    let Ok(f) = fs::File::open(&file) else {
        return false;
    };
    if f.try_lock_shared().is_ok() {
        let _ = f.unlock();
        return false;
    }
    fs::read_to_string(&file).is_ok_and(|t| t.starts_with(LANDING))
}

/// `gp loop train`: every hand-in's fate, in the order they came, each row
/// set to match (unless `dry_run`) as its fate is decided. Stopped
/// (`checks.stop`), it ends the gate it ran, removes its scratch worktree
/// and holds the rows it hadn't decided in line with their hand-ins.
#[cfg(test)]
pub(crate) fn train(
    paths: &gp_evidence::Paths,
    repos: &Repos,
    dry_run: bool,
    checks: &mut Checks,
) -> Result<Trained> {
    train_only(paths, repos, dry_run, checks, None)
}

/// Why a hand-in the train's card didn't list stays in line.
const AFTER_THE_CARD: &str = "it was handed in after this train's card was made, so the yes doesn't cover it: it stays in line for the next train";

/// [`train`] over the hand-ins named in `only` (their ids), when given:
/// the ones its card listed (`gp loop train --only ID`). A hand-in that
/// came after the card is held in line for the next train, so a yes covers
/// what the person was shown and nothing else (GitHub issue 85: a card
/// answered hours later ran whatever was in the folder by then).
pub(crate) fn train_only(
    paths: &gp_evidence::Paths,
    repos: &Repos,
    dry_run: bool,
    checks: &mut Checks,
    only: Option<&[String]>,
) -> Result<Trained> {
    let dir = train_dir(&paths.home);
    let _lock = lock_train(&dir, if dry_run { "dry run" } else { LANDING })?;
    let mut all = pending(&paths.home);
    let mut late: Vec<HandIn> = Vec::new();
    if let Some(only) = only {
        let (listed, rest): (Vec<HandIn>, Vec<HandIn>) =
            all.into_iter().partition(|h| only.contains(&h.id));
        all = listed;
        late = rest;
    }
    for h in &mut all {
        h.batch = crate::loop_batch::of_rows(&paths.home, &[(h.game.clone(), h.row.clone())]).pop();
    }
    let mut led = Ledger {
        paths,
        dir: dir.clone(),
        dry_run,
        fates: Vec::new(),
        said: Vec::new(),
    };
    hold(&mut led, &mut late, AFTER_THE_CARD.to_owned())?;
    // A batch is gated once it is built: its hand-ins wait in line while a
    // worker of it is live (row batch-rows-hand-in).
    let mut batches: Vec<String> = all.iter().filter_map(|h| h.batch.clone()).collect();
    batches.sort();
    batches.dedup();
    let at = crate::loop_batch::at_work(&paths.home, &batches, None);
    for b in &batches {
        let of_b: Vec<crate::loop_batch::AtWork> =
            at.iter().filter(|a| &a.batch == b).cloned().collect();
        if of_b.is_empty() {
            continue;
        }
        let (mut held, rest): (Vec<HandIn>, Vec<HandIn>) =
            all.into_iter().partition(|h| h.batch.as_ref() == Some(b));
        all = rest;
        hold(&mut led, &mut held, crate::loop_batch::words(&of_b))?;
    }
    let mut groups: Vec<Group> = all.iter().map(Group::of).collect();
    groups.sort();
    groups.dedup();
    for g in &groups {
        let mut items: Vec<HandIn> = all.iter().filter(|h| &Group::of(h) == g).cloned().collect();
        if !dry_run && checks.stopped() {
            hold(&mut led, &mut items, STOPPED.to_owned())?;
            continue;
        }
        let repo = match g {
            Group::Tools => repos.tools.as_deref(),
            Group::Game(_) => repos.games.as_deref(),
        };
        let Some(repo) = repo else {
            for h in items {
                led.fate(h, Fate::Back(format!("no checkout for {}", g.words())))?;
            }
            continue;
        };
        run_group(&dir, g, repo, &items, dry_run, checks, &mut led)?;
    }
    let Ledger {
        mut fates, said, ..
    } = led;
    // In the order they came.
    fates.sort_by(|a, b| (a.0.at_ms, &a.0.id).cmp(&(b.0.at_ms, &b.0.id)));
    Ok(Trained {
        fates,
        said,
        stopped: !dry_run && checks.stopped(),
    })
}

/// Sets a row as the train left it and files its hand-in away; a held
/// row stays in line with its hand-in where it was.
fn settle(paths: &gp_evidence::Paths, dir: &Path, h: &HandIn, f: &Fate) -> Result<()> {
    let set = set_row(paths, &h.game, &h.row, |o| {
        if !matches!(f, Fate::Held(_)) {
            o.remove("train");
        }
        match f {
            Fate::Held(why) => {
                o.insert("status".into(), json!("in line"));
                o.insert(
                    "note".into(),
                    json!(format!(
                        "gp loop train held it: {why}. Its hand-in is kept for the next train."
                    )),
                );
            }
            Fate::Landed(c) => {
                o.insert("status".into(), json!("done"));
                o.insert("commit".into(), json!(c));
                o.insert(
                    "note".into(),
                    json!(format!(
                        "Landed by gp loop train in {c}: {}",
                        first_line(&h.message)
                    )),
                );
            }
            Fate::Back(why) => {
                o.insert("status".into(), json!("next"));
                o.insert(
                    "note".into(),
                    json!(format!(
                        "gp loop train sent it back: {why}. Make the patch again on the tip, test it, and hand it in again."
                    )),
                );
            }
            Fate::WouldGate(_) => {}
        }
    });
    if let Err(e) = set {
        eprintln!("gp loop train: {}: {e}", h.name());
    }
    if matches!(f, Fate::Held(_) | Fate::WouldGate(_)) {
        return Ok(());
    }
    let done = dir.join("done");
    fs::create_dir_all(&done)?;
    for ext in ["json", "patch"] {
        let from = dir.join(format!("{}.{ext}", h.id));
        let _ = fs::rename(&from, done.join(format!("{}.{ext}", h.id)));
    }
    Ok(())
}

/// What a landing's look at one waiting hand-in found ([`sweep`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Swept {
    /// It still goes on the tip and changes something there.
    Applies,
    /// It no longer goes on the tip: why, naming the files and commits.
    Back(String),
    /// It goes on the tip and changes nothing: its work is there already.
    There,
}

/// Where the last landing's look at each repo's hand-ins is kept:
/// `{"tools": {"tip", "landed", "at_ms", "applies": [ID]}, "games": ...}`.
fn tried_file(dir: &Path) -> PathBuf {
    dir.join("tried.json")
}

/// The files of hand-in `h` (its patch `text`) that commits on the tip
/// moved since the tip it was made on, each with the last such commit:
/// `CLI.md (in a1b2c3d4 "subject")`. Files named in git's words `why`
/// first; when none is, every moved file of the patch.
fn moved_files(repo: &Path, h: &HandIn, tip: &str, text: &str, why: &str) -> Vec<String> {
    let range = if h.tip.is_empty() {
        None
    } else {
        Some(format!("{}..{tip}", h.tip))
    };
    let mut moved: Vec<(String, String)> = Vec::new();
    for f in patch_files(text) {
        let last = |r: &str| {
            let (ok, out, _) = git_try(repo, &["log", "-1", "--format=%h %s", r, "--", &f]);
            let out = out.trim().to_owned();
            (ok && !out.is_empty()).then_some(out)
        };
        let commit = match &range {
            Some(r) => last(r),
            None => None,
        };
        // A tip of a tree git no longer knows: the file's last commit.
        let commit = commit.or_else(|| {
            let known = range.is_some() && git_try(repo, &["cat-file", "-e", &h.tip]).0;
            if known { None } else { last(tip) }
        });
        if let Some(c) = commit {
            let (hash, subject) = c.split_once(' ').unwrap_or((c.as_str(), ""));
            let subject: String = subject.chars().take(60).collect();
            moved.push((f, format!("in {hash} \"{subject}\"")));
        }
    }
    let named: Vec<&(String, String)> = moved.iter().filter(|(f, _)| why.contains(f)).collect();
    let pick: Vec<&(String, String)> = if named.is_empty() {
        moved.iter().collect()
    } else {
        named
    };
    pick.into_iter()
        .map(|(f, c)| format!("{f} ({c})"))
        .collect()
}

/// Tries each of `items` on a fresh scratch worktree `tree` of commit `tip`
/// of `repo`, with the train's own apply (keep_both and the name check
/// included): alone on the tip, and, when that fails, on the stack of the
/// ones before it that went on, as the train stacks them (a hand-in made
/// on top of others applies only there). What each found, in their order.
fn try_each(repo: &Path, tree: &Path, tip: &str, items: &[HandIn]) -> Result<Vec<Swept>> {
    remove_tree(repo, tree);
    if let Some(p) = tree.parent() {
        fs::create_dir_all(p)?;
    }
    git(
        repo,
        &["worktree", "add", "--detach", &tree.to_string_lossy(), tip],
    )?;
    let base = snapshot(tree)?;
    let mut stacked = base.clone();
    let mut out = Vec::new();
    for h in items {
        // Alone is on the tip itself: the tree holds the stack (or the
        // last hand-in's own try) until it is put back (row
        // train-sweep-tries-each-alone-on-the-tip: a hand-in that went on
        // main cleanly was sent back for the lines of the one before it).
        reset(tree, &base);
        let mut snap = base.clone();
        let patch = h.patch.to_string_lossy().into_owned();
        let alone = apply_one(tree, h, &mut snap);
        // A patch the tip holds already goes back off it whole (a file it
        // makes that the tip has fails the 3-way apply).
        let there = alone.is_err() && git_try(tree, &["apply", "--reverse", "--check", &patch]).0;
        // The stack goes on as the train's would: from the tip, each
        // hand-in that goes on it in turn.
        reset(tree, &stacked);
        let mut on_stack = stacked.clone();
        let on_others = !there && apply_one(tree, h, &mut on_stack).is_ok();
        if on_others {
            stacked = on_stack;
        }
        let found = match alone {
            Err(_) if there => Swept::There,
            Err(_) if on_others => Swept::Applies,
            Err(why) => {
                let text = fs::read_to_string(&h.patch).unwrap_or_default();
                let moved = moved_files(repo, h, tip, &text, &why);
                // apply_one's words are for a stack: here it is alone.
                let why = why
                    .replace(" on the patches before it", "")
                    .replace(" as a patch before it", " as the tip");
                Swept::Back(if moved.is_empty() || why.starts_with("the name check") {
                    why
                } else {
                    format!(
                        "{} changed on the tip {} since it was made ({why})",
                        moved.join(", "),
                        &tip[..tip.len().min(8)]
                    )
                })
            }
            Ok(()) if snap == base => Swept::There,
            Ok(()) => Swept::Applies,
        };
        out.push(found);
    }
    remove_tree(repo, tree);
    Ok(out)
}

/// When something lands on `onto` of `repo` (commit `landed`), each hand-in
/// waiting for the train in that repo (`which`: "tools" or "games") is
/// tried alone on the new tip (row stale-hand-ins-go-back-on-landing: on
/// 2026-11-30, 16 of 40 tools hand-ins no longer applied on main while
/// their rows read handed in, and two changed nothing). One that no longer
/// applies goes back to next naming the files and the commits that moved
/// them, and one that changes nothing is closed as there already; both are
/// filed under `train/done/`. What still applies is kept in
/// [`tried_file`] for `gp loop health` ([`health_line`]). While a train
/// runs (it holds the train's lock, and lands through the gate that calls
/// this) nothing is tried: the train tries each hand-in itself. The lines
/// say what was done, for the gate's output.
pub(crate) fn sweep(
    home: &Path,
    repo: &Path,
    onto: &str,
    which: &str,
    landed: &str,
) -> Vec<String> {
    // The quest logs are read from the home alone (session::game_dir).
    let paths = &gp_evidence::Paths {
        store: home.join("store"),
        roms: home.join("roms"),
        home: home.to_path_buf(),
    };
    let waiting: Vec<HandIn> = pending(&paths.home)
        .into_iter()
        .filter(|h| h.repo == which)
        .collect();
    if waiting.is_empty() {
        return Vec::new();
    }
    // While the home has an in-progress branch the tools' hand-ins go on
    // it ([`tip_of`]): a landing on another branch moves nothing under
    // them (row train-stacks-on-the-in-progress-branch).
    let train_on = crate::in_progress::lands_on(&paths.home, crate::in_progress::MAIN);
    if which == "tools" && train_on != crate::in_progress::MAIN && onto != train_on {
        return vec![format!(
            "hand-ins: {} wait for the train on the in-progress branch {train_on}; a landing on {onto} doesn't move them",
            waiting.len()
        )];
    }
    let dir = train_dir(&paths.home);
    let Ok(_lock) = lock_train(&dir, "sweep") else {
        return vec![format!(
            "hand-ins: {} wait for the train in {which}; a train is running, so it tries them itself",
            waiting.len()
        )];
    };
    match sweep_locked(paths, &dir, repo, onto, which, landed) {
        Ok(l) => l,
        Err(e) => vec![format!(
            "hand-ins: the look at the {} waiting in {which} didn't run: {e:#}",
            waiting.len()
        )],
    }
}

fn sweep_locked(
    paths: &gp_evidence::Paths,
    dir: &Path,
    repo: &Path,
    onto: &str,
    which: &str,
    landed: &str,
) -> Result<Vec<String>> {
    // Read again under the lock: a train or a hand-out may have just
    // filed some away. A hand-in made on a commit `repo` doesn't have was
    // made in another repo (a gate landing in a copy's own git): it is
    // left as it is.
    let waiting: Vec<HandIn> = pending(&paths.home)
        .into_iter()
        .filter(|h| h.repo == which)
        .filter(|h| {
            h.tip.is_empty()
                || git_try(repo, &["cat-file", "-e", &format!("{}^{{commit}}", h.tip)]).0
        })
        .collect();
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let tip = git(repo, &["rev-parse", onto])?;
    let tree = dir.join(format!("sweep-{which}"));
    let found = try_each(repo, &tree, &tip, &waiting)?;
    let short = &landed[..landed.len().min(8)];
    // The sweep moves no row to next (the owner, 2026-12-01; GitHub issue
    // 85): a hand-in that no longer applies stays in line, marked stale
    // with why for gp loop health and the train's dry run, and only a
    // train sends its row back. On 2026-12-01 a stack landed as one commit
    // and the sweep sent six rows back whose work was in that commit.
    let (mut stale, mut there, mut applies) = (Vec::new(), Vec::new(), Vec::new());
    let mut stale_why = serde_json::Map::new();
    for (h, f) in waiting.iter().zip(&found) {
        match f {
            Swept::Applies => applies.push(h.id.clone()),
            Swept::Back(why) => {
                stale.push(h.name());
                stale_why.insert(
                    h.id.clone(),
                    json!(format!("since {short} landed on {onto}: {why}")),
                );
            }
            Swept::There => {
                there.push(h.name());
                settle_swept(paths, dir, h, short)?;
            }
        }
    }
    let mut tried: serde_json::Map<String, Value> = fs::read_to_string(tried_file(dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    tried.insert(
        which.into(),
        json!({"tip": tip, "landed": landed, "at_ms": gp_mcp::asks::now_ms(), "applies": applies, "stale": stale_why}),
    );
    fs::write(tried_file(dir), serde_json::to_string_pretty(&tried)?)?;
    let mut lines = vec![format!(
        "hand-ins: {} waited for the train in {which}; {} still apply on {short}",
        waiting.len(),
        applies.len()
    )];
    if !stale.is_empty() {
        lines.push(format!(
            "hand-ins that no longer apply on {short} (left in line, stale: the train sends such a row back, or its patch is handed in again): {}",
            stale.join(", ")
        ));
    }
    if !there.is_empty() {
        lines.push(format!(
            "hand-ins closed (they change nothing on the tip: their work is there): {}",
            there.join(", ")
        ));
    }
    Ok(lines)
}

/// Sets a row as [`sweep`] left it and files its hand-in under
/// `train/done/`: back to next, or done with its work on the tip already
/// (`Fate::Landed` with no commit).
fn settle_swept(paths: &gp_evidence::Paths, dir: &Path, h: &HandIn, landed: &str) -> Result<()> {
    let set = set_row(paths, &h.game, &h.row, |o| {
        o.remove("train");
        o.insert("status".into(), json!("done"));
        o.insert("commit".into(), json!(landed));
        o.insert(
            "note".into(),
            json!(format!(
                "Closed when {landed} landed: its hand-in changes nothing on the tip, so its work is there already ({}).",
                first_line(&h.message)
            )),
        );
    });
    if let Err(e) = set {
        eprintln!("gp loop train: {}: {e}", h.name());
    }
    let done = dir.join("done");
    fs::create_dir_all(&done)?;
    for ext in ["json", "patch"] {
        let from = dir.join(format!("{}.{ext}", h.id));
        let _ = fs::rename(&from, done.join(format!("{}.{ext}", h.id)));
    }
    Ok(())
}

/// `gp loop health`'s line for the train: how many hand-ins wait in each
/// repo, how many of them still applied on the tip when the last landing
/// tried them ([`sweep`]), and how many no landing has tried since they
/// came.
pub(crate) fn health_line(home: &Path) -> String {
    let waiting = pending(home);
    if waiting.is_empty() {
        return "The train: no hand-in waits".into();
    }
    let tried: Value = fs::read_to_string(tried_file(&train_dir(home)))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let mut applies = 0;
    let mut per: Vec<(String, usize)> = Vec::new();
    for h in &waiting {
        match per.iter_mut().find(|(r, _)| *r == h.repo) {
            Some((_, n)) => *n += 1,
            None => per.push((h.repo.clone(), 1)),
        }
        if tried[&h.repo]["applies"]
            .as_array()
            .is_some_and(|a| a.contains(&json!(h.id)))
        {
            applies += 1;
        }
    }
    per.sort();
    let n = waiting.len();
    let untried = n - applies;
    let repos = per
        .iter()
        .map(|(r, k)| format!("{k} {r}"))
        .collect::<Vec<_>>()
        .join(", ");
    let (s, verb) = if n == 1 { ("", "waits") } else { ("s", "wait") };
    let stale = waiting
        .iter()
        .filter(|h| tried[&h.repo]["stale"].get(&h.id).is_some())
        .count();
    let untried = untried - stale;
    let stale_words = if stale == 0 {
        String::new()
    } else {
        format!(
            ", {stale} no longer {} on it (stale: gp loop train --dry-run says why)",
            if stale == 1 { "applies" } else { "apply" }
        )
    };
    format!(
        "The train: {n} hand-in{s} {verb} ({repos}); {applies} applied on the tip at the last landing{stale_words}, {untried} not tried by one since they came"
    )
}

fn last_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" / ")
}

/// Runs `cmd` to its end as [`Command::output`] does, in a process group
/// of its own (unix), and ends that whole group (the gate and the cargo it
/// runs) when `stop` goes up: Ok(None) then. Row train-settles-as-it-goes:
/// a train stopped by hand left its tool gate running with no parent.
fn output_until(cmd: &mut Command, stop: &AtomicBool) -> std::io::Result<Option<Output>> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    fn drain(p: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut p) = p {
                let _ = p.read_to_end(&mut b);
            }
            b
        })
    }
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(Output {
                status,
                stdout: out.join().unwrap_or_default(),
                stderr: err.join().unwrap_or_default(),
            }));
        }
        if stop.load(Ordering::SeqCst) {
            // The readers are left to end with the pipes: one held open
            // by a process outside the group would never let them.
            end_group(&mut child);
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Ends `child` and its process group: SIGTERM, up to 5 s for it to go,
/// then SIGKILL to whatever of the group is left; reaped.
fn end_group(child: &mut Child) {
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, killpg};
        use nix::unistd::Pid;
        let group = i32::try_from(child.id()).map(Pid::from_raw).ok();
        if let Some(g) = group {
            let _ = killpg(g, Signal::SIGTERM);
            for _ in 0..50 {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = killpg(g, Signal::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Whether `gp loop train` was told to stop: set by [`watch_signals`].
static STOP: AtomicBool = AtomicBool::new(false);

/// Waits on a thread of its own for SIGTERM or SIGINT, blocked in this
/// thread and in the threads it starts (a child it spawns starts with none
/// blocked: std resets the mask): the first puts [`STOP`] up, so the train
/// ends its gate and settles; a second ends gp at once.
fn watch_signals() {
    #[cfg(unix)]
    {
        use nix::sys::signal::{SigSet, Signal};
        let mut set = SigSet::empty();
        set.add(Signal::SIGTERM);
        set.add(Signal::SIGINT);
        if set.thread_block().is_err() {
            return;
        }
        std::thread::spawn(move || {
            while let Ok(sig) = set.wait() {
                if STOP.swap(true, Ordering::SeqCst) {
                    say(&format!("{sig} again: ending now"));
                    std::process::exit(1);
                }
                say(&format!(
                    "{sig}: stopping: the gate it runs is ended, its scratch worktree removed, the rows it hasn't decided held in line (send it again to end at once)"
                ));
            }
        });
    }
}

/// The gate the train runs: this gp's tool gate or model gate on the
/// stack's patch, from the repo the gate lands in, ended when `stop` goes
/// up.
pub(crate) fn real_gate(b: &Batch, stop: &AtomicBool) -> std::result::Result<String, String> {
    let gp = crate::gate::this_gp().map_err(|e| {
        format!(
            "{} didn't run: this gp's own file isn't found: {e}",
            b.group.words()
        )
    })?;
    gate_with(&gp, b, stop)
}

/// [`real_gate`] with the gp file `gp`. A gate that can't start says the
/// command and the file or folder it missed, not the bare error of the
/// system (row train-sendback-no-such-file: rows came back with only "No
/// such file or directory (os error 2)").
fn gate_with(gp: &Path, b: &Batch, stop: &AtomicBool) -> std::result::Result<String, String> {
    let mut cmd = Command::new(gp);
    match b.group {
        Group::Tools => {
            cmd.args(["tool", "gate", "--patch"]).arg(b.patch);
            for t in b.removes_test {
                cmd.args(["--removes-test", t]);
            }
            for n in &b.batches {
                cmd.args(["--batch", n]);
            }
        }
        Group::Game(g) => {
            cmd.args(["model", "gate"])
                .arg(b.repo.join(g))
                .arg("--patch")
                .arg(b.patch);
        }
    }
    cmd.args(["--message", b.message]);
    if b.dry_run {
        cmd.arg("--dry-run");
    }
    say(&format!(
        "{}{} for {}",
        b.group.words(),
        if b.dry_run { " (dry run)" } else { "" },
        b.rows.join(", ")
    ));
    // The command as words, its message left out (it runs to paragraphs).
    let line = |c: &Command| {
        let mut words = vec![c.get_program().to_string_lossy().into_owned()];
        let mut args = c.get_args();
        while let Some(a) = args.next() {
            words.push(a.to_string_lossy().into_owned());
            if a == "--message" && args.next().is_some() {
                words.push("MESSAGE".into());
            }
        }
        words.join(" ")
    };
    let o = output_until(cmd.current_dir(b.repo), stop).map_err(|e| {
        let missing = if !gp.is_file() {
            format!("the gp file {} is not there", gp.display())
        } else if !b.repo.is_dir() {
            format!("the folder {} is not there", b.repo.display())
        } else {
            format!("in {}", b.repo.display())
        };
        format!(
            "{} didn't run ({missing}): `{}`: {e}",
            b.group.words(),
            line(&cmd)
        )
    })?;
    let Some(o) = o else {
        return Err(format!(
            "{} was ended: the train was stopped",
            b.group.words()
        ));
    };
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    if !o.status.success() {
        return Err(gate_failure(&said));
    }
    if b.dry_run {
        return Ok("passed".into());
    }
    // The branch it landed on, not the gate tree's HEAD (see tip_of): the
    // in-progress branch, while one is set, for the tools.
    git(b.repo, &["rev-parse", "--short", b.branch]).map_err(|e| format!("{e:#}"))
}

/// What a failed gate said, for a row's note: its first FAIL line, else
/// its last lines. A FAIL of the tests has more lines than the first, which
/// read "FAIL (tests): cargo test (rest) failed:" and named no test, so the
/// row's next worker ran every test to find which (GitHub issue 93): the
/// tests the gate's whole output says failed
/// ([`crate::tool_gate::failed_tests`]) that the line doesn't name already,
/// up to eight, and the files the gate kept the run's output in (its
/// [`crate::tool_gate::KEPT_IN`] lines) are said after it.
fn gate_failure(said: &str) -> String {
    let Some(fail) = said.lines().map(str::trim).find(|l| l.starts_with("FAIL")) else {
        return last_lines(said, 6);
    };
    if !fail.starts_with("FAIL (tests)") {
        return fail.to_owned();
    }
    let mut words = fail.trim_end_matches(':').to_owned();
    let tests: Vec<String> = crate::tool_gate::failed_tests(said)
        .into_iter()
        .map(|t| t.trim().to_owned())
        .filter(|t| !fail.contains(t.as_str()))
        .collect();
    if !tests.is_empty() {
        let more = match tests.len().saturating_sub(8) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        let shown = &tests[..tests.len().min(8)];
        words.push_str(&format!(
            "; the test{} that failed: {}{more}",
            if tests.len() == 1 { "" } else { "s" },
            shown.join(", ")
        ));
    }
    let logs: Vec<&str> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix(crate::tool_gate::KEPT_IN))
        .collect();
    if !logs.is_empty() {
        words.push_str(&format!("; the gate's log to read: {}", logs.join(", ")));
    }
    words
}

/// `just check-web` on the scratch worktree `tree`, with the train's own
/// cargo target folder under `dir` (kept from one train to the next, so it
/// stays built) and its whole output in `dir/check-web.log`. Err with the
/// failed steps (step.sh's `check-step: NAME S s (failed)` lines) or the
/// last lines, and the log's place. Ended when `stop` goes up.
pub(crate) fn real_check_web(
    dir: &Path,
    tree: &Path,
    stop: &AtomicBool,
) -> std::result::Result<(), String> {
    let log = dir.join("check-web.log");
    let o = output_until(
        Command::new("just")
            .arg("check-web")
            .current_dir(tree)
            .env("CARGO_TARGET_DIR", dir.join("target-web"))
            .env_remove("GP_STEP")
            .env_remove("GP_WORKER"),
        stop,
    )
    .map_err(|e| format!("just check-web didn't run: {e}"))?
    .ok_or_else(|| "just check-web was ended: the train was stopped".to_owned())?;
    let said = format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let _ = fs::write(&log, &said);
    if o.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} (its log: {})",
        web_failure(&said),
        log.display()
    ))
}

/// What a failed `just check-web` said: its failed steps, else its last
/// lines.
fn web_failure(said: &str) -> String {
    let failed: Vec<&str> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("check-step: "))
        .filter(|l| l.ends_with("(failed)"))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    if failed.is_empty() {
        last_lines(said, 6)
    } else {
        format!("step {} failed", failed.join(", "))
    }
}

/// One line a row.
fn fate_line(h: &HandIn, f: &Fate) -> String {
    match f {
        Fate::Landed(c) => format!("{}  landed in {c}", h.name()),
        Fate::Back(why) => format!("{}  back to next: {why}", h.name()),
        Fate::WouldGate(g) => format!("{}  applies; {g} would gate it", h.name()),
        Fate::Held(why) => format!("{}  held in line: {why}", h.name()),
    }
}

/// `gp loop train` as a command.
pub(crate) fn run_train(
    paths: &gp_evidence::Paths,
    repo: Option<&Path>,
    dry_run: bool,
    check_web: bool,
    only: &[String],
) -> Result<Outcome> {
    let tools = repo
        .map(Path::to_path_buf)
        .or_else(|| crate::repo::built().filter(|r| r.join(".git").exists()))
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .filter(|d| d.join("crates/gp-cli").is_dir())
        });
    let repos = Repos {
        tools,
        games: crate::roms_cmd::games_dir(None),
    };
    let pending = pending(&paths.home);
    if pending.is_empty() {
        return Ok(Outcome::ok(
            json!({"rows": []}),
            "No patch is handed in: nothing to gate.".into(),
        ));
    }
    let dir = train_dir(&paths.home);
    if !dry_run {
        watch_signals();
    }
    let mut web = |tree: &Path| real_check_web(&dir, tree, &STOP);
    let mut gate = |b: &Batch| real_gate(b, &STOP);
    let mut compile = |tree: &Path| real_compile(&paths.home, &dir, tree, &STOP);
    let Trained {
        fates,
        said,
        stopped,
    } = train_only(
        paths,
        &repos,
        dry_run,
        &mut Checks {
            compile: &mut compile,
            gate: &mut gate,
            web: &mut web,
            check_web,
            stop: &STOP,
        },
        (!only.is_empty()).then_some(only),
    )?;
    let mut lines: Vec<String> = fates.iter().map(|(h, f)| fate_line(h, f)).collect();
    lines.extend(said.iter().cloned());
    if !check_web {
        lines.push(
            "just check-web is not run (--no-check-web): a tools patch that changes the page lands on the tool gate alone".into(),
        );
    }
    let rows: Vec<Value> = fates
        .iter()
        .map(|(h, f)| {
            let (fate, words) = match f {
                Fate::Landed(c) => ("landed", c),
                Fate::Back(w) => ("back", w),
                Fate::WouldGate(g) => ("would gate", g),
                Fate::Held(w) => ("held", w),
            };
            json!({"game": h.game, "row": h.row, "repo": h.repo, "fate": fate, "words": words})
        })
        .collect();
    let head = if dry_run {
        format!(
            "{} handed-in patches, in the order they came (a dry run: nothing is gated):",
            fates.len()
        )
    } else {
        format!("{} handed-in patches:", fates.len())
    };
    if stopped {
        lines.push(
            "stopped by a signal: the gate it ran is ended and its scratch worktree removed; the rows it decided are set, the rest held in line with their hand-ins for the next train".into(),
        );
    }
    // The in-progress branch is merged into main once no tools hand-in
    // waits for a train (crate::in_progress).
    if !dry_run
        && !stopped
        && let Some(tools) = repos.tools.as_deref()
    {
        let in_flight: Vec<String> = self::pending(&paths.home)
            .iter()
            .filter(|h| h.repo == "tools")
            .map(|h| format!("{}/{}", h.game, h.row))
            .collect();
        lines.extend(crate::in_progress::merge(&paths.home, tools, &in_flight));
    }
    // How it ended, as the last line: a card keeps a run's last lines
    // (gp_mcp::asks::outcome), so the count is what the person reads first.
    let end = ending(&fates, dry_run);
    if let Some(words) = &end.words {
        lines.push(words.clone());
    }
    let mut v = json!({"rows": rows, "said": said, "dry_run": dry_run, "check_web": check_web, "stopped": stopped, "lines": lines});
    // `landed`: the commit, so the card says landed and not passed.
    if let Some(c) = &end.landed {
        v["landed"] = json!(c);
    }
    let mut out = Outcome::ok(v, format!("{head}\n{}", lines.join("\n")));
    // A train that landed nothing did not do what its yes asked: it exits
    // 1, so its card reads failed and not done (GitHub issue 85: a train
    // that sent every row back showed as DONE).
    if stopped || end.nothing_landed {
        out.exit = 1;
    }
    Ok(out)
}

/// How a train ended, from its rows' fates.
struct Ending {
    /// One line counting what landed, went back and was held; None for a
    /// dry run, which lands nothing by design.
    words: Option<String>,
    /// The commit the last landed row landed in.
    landed: Option<String>,
    /// A train that was to land, landed no row and sent at least one
    /// back: it failed. One that only held its rows in line (a cause
    /// outside the patches, a batch still being built, hand-ins that came
    /// after its card) ends as before, with the count as its last line: a
    /// failed card is loop trouble, which gets a row and a worker, and a
    /// held train is not a fault for a worker to fix.
    nothing_landed: bool,
}

fn ending(fates: &[(HandIn, Fate)], dry_run: bool) -> Ending {
    if dry_run {
        return Ending {
            words: None,
            landed: None,
            nothing_landed: false,
        };
    }
    let count = |f: fn(&Fate) -> bool| fates.iter().filter(|(_, x)| f(x)).count();
    let landed_n = count(|f| matches!(f, Fate::Landed(_)));
    let back = count(|f| matches!(f, Fate::Back(_)));
    let held = count(|f| matches!(f, Fate::Held(_)));
    let landed = fates.iter().rev().find_map(|(_, f)| match f {
        Fate::Landed(c) if !c.is_empty() => Some(c.clone()),
        _ => None,
    });
    let rows = |n: usize| {
        if n == 1 {
            "1 row".to_owned()
        } else {
            format!("{n} rows")
        }
    };
    let mut parts = vec![format!("{} landed", rows(landed_n))];
    if back > 0 {
        parts.push(format!("{} sent back to next", rows(back)));
    }
    if held > 0 {
        parts.push(format!("{} held in line", rows(held)));
    }
    Ending {
        words: Some(format!("The train ended: {}.", parts.join(", "))),
        landed,
        nothing_landed: landed_n == 0 && back > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stop of a train no one stops.
    static NO_STOP: AtomicBool = AtomicBool::new(false);

    /// A made-up home with game rooftop's quest log, and a made-up repo
    /// whose file `list.txt` has the lines a..f.
    fn rig(d: &Path) -> (gp_evidence::Paths, PathBuf) {
        let home = d.join("home");
        let paths = gp_evidence::Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let q: Vec<Value> = ["one", "two", "three", "four"]
            .iter()
            .map(|r| json!({"mechanic": r, "status": "next", "repo": "tools", "note": "work"}))
            .collect();
        write_queue(&queue_file(&paths, "rooftop").unwrap(), &q).unwrap();
        let repo = d.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        fs::write(repo.join("list.txt"), "a\nb\nc\nd\ne\nf\n").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        git(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "base",
            ],
        )
        .unwrap();
        (paths, repo)
    }

    /// A patch made in a worktree of the repo's tip, as a worker makes
    /// it: `list.txt` as `body` and `other` files as given.
    fn patch_of(d: &Path, repo: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let wt = d.join(format!("wt-{name}"));
        git(
            repo,
            &["worktree", "add", "-q", "--detach", &wt.to_string_lossy()],
        )
        .unwrap();
        for (f, body) in files {
            if let Some(dir) = wt.join(f).parent() {
                fs::create_dir_all(dir).unwrap();
            }
            fs::write(wt.join(f), body).unwrap();
        }
        git(&wt, &["add", "-A"]).unwrap();
        let diff = git(&wt, &["diff", "--cached"]).unwrap();
        let p = wt.join("work.patch");
        fs::write(&p, format!("{diff}\n")).unwrap();
        p
    }

    fn hand(paths: &gp_evidence::Paths, row: &str, p: &Path) {
        hand_in(paths, "rooftop", row, p, &format!("{row}'s work"), &[]).unwrap();
        // Distinct times, so the order is the order of the calls.
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    fn row(paths: &gp_evidence::Paths, r: &str) -> Value {
        read_queue(&queue_file(paths, "rooftop").unwrap())
            .into_iter()
            .find(|x| x["mechanic"] == json!(r))
            .unwrap()
    }

    fn repos(repo: &Path) -> Repos {
        Repos {
            tools: Some(repo.to_path_buf()),
            games: None,
        }
    }

    /// The train with `gate` and a just check-web that passes.
    fn train_t(
        paths: &gp_evidence::Paths,
        repos: &Repos,
        dry_run: bool,
        gate: &mut Gate,
    ) -> Result<Vec<(HandIn, Fate)>> {
        train_said(paths, repos, dry_run, gate).map(|t| t.fates)
    }

    /// [`train_t`] with the train's last lines too.
    fn train_said(
        paths: &gp_evidence::Paths,
        repos: &Repos,
        dry_run: bool,
        gate: &mut Gate,
    ) -> Result<Trained> {
        let mut web = |_: &Path| Ok(());
        train(
            paths,
            repos,
            dry_run,
            &mut Checks {
                compile: &mut compiles,
                gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
    }

    /// A compile pass that passes.
    fn compiles(_: &Path) -> std::result::Result<(), CompileFailure> {
        Ok(())
    }

    /// GitHub's list is the one its check-web workflow runs on, push and
    /// pull request alike, so the two can't drift apart.
    #[test]
    fn the_ci_page_paths_are_check_web_workflow_s() {
        let wf = include_str!("../../../.github/workflows/check-web.yml");
        let mut lists: Vec<Vec<&str>> = Vec::new();
        let mut cur: Option<Vec<&str>> = None;
        for l in wf.lines() {
            let t = l.trim();
            if t == "paths:" {
                cur = Some(Vec::new());
            } else if let Some(c) = cur.as_mut() {
                match t.strip_prefix("- ") {
                    Some(p) => c.push(p.trim_matches('"')),
                    None => lists.extend(cur.take()),
                }
            }
        }
        lists.extend(cur);
        assert_eq!(lists.len(), 2, "push and pull_request each list paths");
        for l in &lists {
            assert_eq!(l.as_slice(), CI_PAGE_PATHS);
        }
    }

    /// The owner, 2026-12-01 (GitHub issue 85): the train runs just
    /// check-web only for the page's own files, a narrower list than
    /// GitHub's, since gp serve's Rust and the justfile set it off for 14
    /// of 30 hand-ins. Every pattern of the train's is one of GitHub's, so
    /// the lists can only differ the safe way: the train never skips a
    /// file for which GitHub would not run check-web either. A hand-in
    /// that changes only gp serve's source goes to the gate with no
    /// check-web, and the train says where it does get one; a page file
    /// beside it still runs it.
    #[test]
    fn the_train_runs_check_web_only_for_page_files() {
        for p in PAGE_PATHS {
            assert!(
                CI_PAGE_PATHS.contains(p),
                "{p} is no path of .github/workflows/check-web.yml: add it there too"
            );
        }
        assert!(PAGE_PATHS.len() < CI_PAGE_PATHS.len());
        let page = |f: &str| PAGE_PATHS.iter().any(|p| path_matches(p, f));
        let ci = |f: &str| CI_PAGE_PATHS.iter().any(|p| path_matches(p, f));
        for f in [
            "mechanic/screen.js",
            "mechanic/screen.css",
            "editor/src/main.ts",
            "scripts/web/check-mechanic.mjs",
            "scripts/inspector/fetch-browser.sh",
            "crates/gp-play/src/lib.rs",
            "crates/gp-web-player/src/lib.rs",
        ] {
            assert!(page(f) && ci(f), "{f}");
        }
        for f in [
            "crates/gp-cli/src/serve/runner.rs",
            "crates/gp-cli/src/mechanic/session.rs",
            "justfile",
            ".github/workflows/check-web.yml",
        ] {
            assert!(!page(f) && ci(f), "{f}");
        }

        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(
            d.path(),
            &repo,
            "one",
            &[("crates/gp-cli/src/serve/runner.rs", "one")],
        );
        hand(&paths, "one", &p);
        let said = left_to_github(&pending(&paths.home)).unwrap();
        assert!(
            said.starts_with("just check-web is not run for crates/gp-cli/src/serve/runner.rs"),
            "{said}"
        );
        assert!(said.contains("gp tool preflight"), "{said}");
        let mut gates = 0;
        let mut gate = |_: &Batch| {
            gates += 1;
            Ok("abc1234".to_owned())
        };
        let mut web = |_: &Path| -> std::result::Result<(), String> {
            panic!("check-web ran for a patch of gp serve's source alone")
        };
        let fates = train(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap()
        .fates;
        assert_eq!(gates, 1, "the landing gate alone");
        assert_eq!(fates[0].1, Fate::Landed("abc1234".into()));

        // With a page file on the stack, check-web runs as before.
        let p = patch_of(
            d.path(),
            &repo,
            "two",
            &[
                ("crates/gp-cli/src/serve/pages.rs", "two"),
                ("mechanic/screen.js", "two"),
            ],
        );
        hand(&paths, "two", &p);
        assert_eq!(left_to_github(&[]), None);
        let mut web_runs = 0;
        let mut web = |_: &Path| {
            web_runs += 1;
            Ok(())
        };
        let mut gate = |_: &Batch| Ok("def5678".to_owned());
        train(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap();
        assert_eq!(web_runs, 1);
    }

    #[test]
    fn page_paths_match_by_folder_and_name() {
        let page = |f: &str| PAGE_PATHS.iter().any(|p| path_matches(p, f));
        let ci = |f: &str| CI_PAGE_PATHS.iter().any(|p| path_matches(p, f));
        assert!(page("scripts/web/check-page.mjs"));
        assert!(page("crates/gp-web-player/src/lib.rs"));
        // gp serve's source and the justfile are GitHub's alone now.
        assert!(!page("crates/gp-cli/src/serve/page.rs"));
        assert!(ci("crates/gp-cli/src/serve/page.rs"));
        assert!(!page("justfile"));
        assert!(ci("justfile"));
        assert!(!ci("crates/gp-cli/src/loop_train.rs"));
        assert!(!ci("crates/gp-webby"));
        assert!(!ci("scripts/web"));
        assert!(!ci("docs/web.md"));
        let p = "diff --git a/scripts/web/a.mjs b/scripts/web/a.mjs\n--- a/x\n+++ b/x\ndiff --git a/old.txt b/editor/new.txt\n";
        assert_eq!(
            patch_files(p),
            ["scripts/web/a.mjs", "old.txt", "editor/new.txt"]
        );
    }

    /// Row train-sendback-no-such-file: a gate whose gp file is gone names
    /// that file and the command that missed it, not only "No such file or
    /// directory (os error 2)". Its row is held in line with its hand-in,
    /// not sent back: a gate that didn't run says nothing of the patch
    /// (GitHub issue 85).
    #[test]
    fn a_gate_that_cant_start_names_the_missing_file_and_its_command() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("one.txt", "one")]);
        hand(&paths, "one", &p);
        let gone = d.path().join("gone").join("gp");
        let mut gate = |b: &Batch| gate_with(&gone, b, &NO_STOP);
        let fates = train_t(&paths, &repos(&repo), false, &mut gate).unwrap();
        let Fate::Held(why) = &fates[0].1 else {
            panic!("held: {:?}", fates[0].1);
        };
        let gone = gone.display().to_string();
        assert!(why.contains(&gone), "names the gp file: {why}");
        assert!(
            why.contains("tool gate --patch"),
            "names the command: {why}"
        );
        assert!(!why.contains("one's work"), "leaves the message out: {why}");
        assert!(
            why.contains("os error 2"),
            "keeps the system's words: {why}"
        );
        assert_eq!(row(&paths, "one")["status"], json!("in line"));
        assert_eq!(pending(&paths.home).len(), 1, "its hand-in waits");
    }

    /// GitHub issue 93: a row the gate fails for a test goes back with the
    /// test's name and the gate's log in its note. The gate's FAIL line
    /// alone read "FAIL (tests): cargo test (rest) failed:", so the row's
    /// next worker ran every test to find which. The names are read from
    /// the gate's whole output, as cargo's quiet run words them, and a name
    /// the FAIL line has already is not said twice.
    #[cfg(unix)]
    #[test]
    fn a_row_sent_back_for_a_failing_test_names_the_test() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("one.txt", "one")]);
        hand(&paths, "one", &p);
        let log = "/made-up/gate/tool/logs/test-rest";
        let gp = d.path().join("gp");
        fs::write(
            &gp,
            format!(
                "#!/bin/sh\ncat <<'SAID'\ntool gate: step build: 3.0 s\nFAIL (tests): cargo test (rest) failed:\nrunning 2 tests\n. 1/2\nshelf::tests::holds_a_jar --- FAILED\nfailures:\n    shelf::tests::holds_a_jar\ntest result: FAILED. 1 passed; 1 failed; 0 ignored\n{}{log}.out and {log}.err\nSAID\nexit 1\n",
                crate::tool_gate::KEPT_IN
            ),
        )
        .unwrap();
        fs::set_permissions(&gp, fs::Permissions::from_mode(0o755)).unwrap();
        let mut gate = |b: &Batch| gate_with(&gp, b, &NO_STOP);
        let fates = train_t(&paths, &repos(&repo), false, &mut gate).unwrap();
        let Fate::Back(why) = &fates[0].1 else {
            panic!("sent back: {:?}", fates[0].1);
        };
        assert!(why.starts_with("FAIL (tests): cargo test (rest) failed"));
        let one = row(&paths, "one");
        assert_eq!(one["status"], "next");
        let note = one["note"].as_str().unwrap();
        assert!(
            note.contains("shelf::tests::holds_a_jar"),
            "names the test: {note}"
        );
        assert!(
            note.contains(&format!("{log}.out")),
            "names the gate's log: {note}"
        );
        assert!(!note.contains("failed:."), "no bare colon: {note}");

        // A FAIL line that names the test already has it once.
        let said = format!(
            "FAIL (tests): cargo test (rest) failed (shelf::tests::holds_a_jar):\nshelf::tests::holds_a_jar --- FAILED\n{}{log}.out and {log}.err\n",
            crate::tool_gate::KEPT_IN
        );
        let words = gate_failure(&said);
        assert_eq!(
            words.matches("shelf::tests::holds_a_jar").count(),
            1,
            "{words}"
        );
        assert!(words.contains(&format!("{log}.out")), "{words}");
        // A failure of another phase keeps its line as it is.
        assert_eq!(
            gate_failure(
                "tool gate: step fmt: 1.0 s\nFAIL (fmt): cargo fmt would change src/shelf.rs\n"
            ),
            "FAIL (fmt): cargo fmt would change src/shelf.rs"
        );
    }

    /// Row batch-rows-hand-in: a batch's hand-ins are held in line while a
    /// worker on another row of the batch is live, and the rest are gated;
    /// once none is, the batch is gated and the tool gate is told it.
    #[test]
    fn a_batch_waits_for_its_last_worker() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let f = queue_file(&paths, "rooftop").unwrap();
        let mut q = read_queue(&f);
        for r in q.iter_mut().take(2) {
            crate::loop_batch::mark(r.as_object_mut().unwrap(), "night-run");
        }
        write_queue(&f, &q).unwrap();
        for (r, file) in [("one", "one.txt"), ("three", "three.txt")] {
            let p = patch_of(d.path(), &repo, r, &[(file, r)]);
            hand(&paths, r, &p);
        }
        let w = gp_mcp::steps::workers_dir(&paths.home);
        fs::create_dir_all(&w).unwrap();
        let worker = |state: &str| {
            fs::write(
                w.join("s000000000002.json"),
                json!({"state": state, "pid": std::process::id(), "started_ms": 1,
                    "step": {"id": "s000000000002", "touches": ["row:rooftop/two"]}})
                .to_string(),
            )
            .unwrap();
        };
        worker("working");
        let told: std::cell::RefCell<Vec<Vec<String>>> = std::cell::RefCell::new(Vec::new());
        let mut gate = |b: &Batch| {
            told.borrow_mut().push(b.batches.clone());
            Ok("abc1234".to_owned())
        };
        let t = train_said(&paths, &repos(&repo), false, &mut gate).unwrap();
        let fate = |r: &str| t.fates.iter().find(|(h, _)| h.row == r).unwrap().1.clone();
        match fate("one") {
            Fate::Held(why) => {
                assert!(
                    why.contains("batch night-run is still being built"),
                    "{why}"
                );
                assert!(why.contains("rooftop/two"), "{why}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(fate("three"), Fate::Landed("abc1234".into()));
        assert_eq!(row(&paths, "one")["status"], "in line");
        assert!(
            row(&paths, "one")["note"]
                .as_str()
                .unwrap()
                .contains("held it")
        );
        assert_eq!(*told.borrow(), vec![Vec::<String>::new()]);
        // The last worker ended: the batch is gated, its name given.
        worker("done");
        let t = train_said(&paths, &repos(&repo), false, &mut gate).unwrap();
        assert_eq!(t.fates.len(), 1);
        assert_eq!(t.fates[0].1, Fate::Landed("abc1234".into()));
        assert_eq!(told.borrow().last().unwrap(), &vec!["night-run".to_owned()]);
    }

    /// A failed just check-web is named by its failed steps.
    #[test]
    fn a_failed_check_web_names_its_steps() {
        let said = "check-step: editor 3.0 s\nboom\ncheck-step: play-web 9.1 s (failed)\nerror: Recipe `check-web` failed\n";
        assert_eq!(web_failure(said), "step play-web failed");
        assert_eq!(web_failure("a\nb\n"), "a / b");
    }

    /// Row train-runs-check-web-for-page-patches: a tools patch that
    /// changes the page makes the train run just check-web on the stack,
    /// after the tool gate's dry pass and before it lands; a stack without
    /// one runs none. A check-web failure is the gate's:
    /// then the patch at fault found by halves, its row back to next with
    /// check-web's words while the rest land. --dry-run names the patches
    /// that would run it, and --no-check-web runs none.
    #[test]
    fn a_page_patch_runs_check_web_before_it_lands() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for (r, f) in [
            ("one", "one.txt"),
            ("two", "scripts/web/two.mjs"),
            ("three", "three.txt"),
        ] {
            let p = patch_of(d.path(), &repo, r, &[(f, r)]);
            hand(&paths, r, &p);
        }
        let mut gate_ok = |_: &Batch| Ok("abc1234".to_owned());
        let mut web_ok = |_: &Path| Ok(());

        // The dry run names the page patch and runs nothing.
        let mut web_runs = 0;
        let mut web = |_: &Path| {
            web_runs += 1;
            Ok(())
        };
        let fates = train(
            &paths,
            &repos(&repo),
            true,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate_ok,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap()
        .fates;
        assert_eq!(web_runs, 0);
        assert_eq!(fates[0].1, Fate::WouldGate("the tool gate".into()));
        assert_eq!(
            fates[1].1,
            Fate::WouldGate(
                "the tool gate, then just check-web (it changes scripts/web/two.mjs)".into()
            )
        );
        let fates = train(
            &paths,
            &repos(&repo),
            true,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate_ok,
                web: &mut web_ok,
                check_web: false,
                stop: &NO_STOP,
            },
        )
        .unwrap()
        .fates;
        assert!(
            matches!(&fates[1].1, Fate::WouldGate(w) if w.contains("just check-web is not run: --no-check-web")),
            "{fates:?}"
        );

        // A stack check-web fails because of two: the order of the calls,
        // and two goes back with check-web's words.
        let calls = std::cell::RefCell::new(Vec::<String>::new());
        let mut gate = |b: &Batch| {
            calls
                .borrow_mut()
                .push(format!("gate {} dry={}", b.rows.len(), b.dry_run));
            Ok("feed123".to_owned())
        };
        let mut web = |tree: &Path| {
            let has_two = tree.join("scripts/web/two.mjs").is_file();
            calls.borrow_mut().push(format!("web two={has_two}"));
            if has_two {
                Err("step play-web failed".to_owned())
            } else {
                Ok(())
            }
        };
        let fates = train(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap()
        .fates;
        let calls = calls.into_inner();
        // The stack: dry pass, check-web fails. It is not tried again as
        // it is.
        assert_eq!(calls[..2], ["gate 3 dry=true", "web two=true"]);
        // The halves run as dry runs; a half without two runs no check-web.
        // Two, blamed, is tried alone on the tip and fails check-web there
        // too, so it goes back. One, which a dry run passed before two,
        // lands by the gate alone; three, after two, lands in a gate of
        // its own, with no check-web.
        assert_eq!(
            calls[2..],
            [
                "gate 1 dry=true",
                "gate 2 dry=true",
                "web two=true",
                "gate 1 dry=true",
                "web two=true",
                "gate 1 dry=false",
                "gate 1 dry=false"
            ]
        );
        assert!(!calls.iter().any(|c| c == "web two=false"), "{calls:?}");
        let two = &fates.iter().find(|(h, _)| h.row == "two").unwrap().1;
        assert!(
            matches!(two, Fate::Back(w) if w.contains("just check-web fails on the stack (it changes scripts/web/two.mjs): step play-web failed")),
            "{two:?}"
        );
        for r in ["one", "three"] {
            assert_eq!(row(&paths, r)["status"], "done");
        }
        assert_eq!(row(&paths, "two")["status"], "next");

        // Handed in again with check-web passing: dry pass, check-web,
        // then the landing.
        let p = patch_of(
            d.path(),
            &repo,
            "two-again",
            &[("scripts/web/two.mjs", "2")],
        );
        hand(&paths, "two", &p);
        let calls = std::cell::RefCell::new(Vec::<String>::new());
        let mut gate = |b: &Batch| {
            calls.borrow_mut().push(format!("gate dry={}", b.dry_run));
            Ok("cafe456".to_owned())
        };
        let mut web = |_: &Path| {
            calls.borrow_mut().push("web".to_owned());
            Ok(())
        };
        train(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap();
        assert_eq!(
            calls.into_inner(),
            ["gate dry=true", "web", "gate dry=false"]
        );
        assert_eq!(row(&paths, "two")["status"], "done");

        // --no-check-web: the gate alone.
        let p = patch_of(
            d.path(),
            &repo,
            "two-third",
            &[("scripts/web/two.mjs", "3")],
        );
        hand(&paths, "two", &p);
        let mut web_never = |_: &Path| -> std::result::Result<(), String> {
            panic!("check-web ran with --no-check-web")
        };
        let mut gates = 0;
        let mut gate = |_: &Batch| {
            gates += 1;
            Ok("beef789".to_owned())
        };
        train(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut gate,
                web: &mut web_never,
                check_web: false,
                stop: &NO_STOP,
            },
        )
        .unwrap();
        assert_eq!(gates, 1);
    }

    /// A hand-in keeps the patch, its message, repo and tip under the
    /// train's folder and sets the row in line, handed in.
    #[test]
    fn a_hand_in_keeps_the_patch_and_sets_the_row_in_line() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("new.txt", "x\n")]);
        hand(&paths, "one", &p);
        let h = pending(&paths.home);
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].row.as_str(), h[0].repo.as_str()), ("one", "tools"));
        assert_eq!(h[0].tip, git(&repo, &["rev-parse", "HEAD"]).unwrap());
        assert!(fs::read_to_string(&h[0].patch).unwrap().contains("new.txt"));
        let r = row(&paths, "one");
        assert_eq!(r["status"], "in line");
        assert!(
            r["note"]
                .as_str()
                .unwrap()
                .contains("Handed in to the train")
        );
        // A second hand-in of the row replaces the first, which is kept
        // under replaced/.
        let first = h[0].id.clone();
        hand(&paths, "one", &p);
        assert_eq!(pending(&paths.home).len(), 1);
        let kept = train_dir(&paths.home).join("replaced");
        assert!(kept.join(format!("{first}.patch")).is_file());
        assert!(kept.join(format!("{first}.json")).is_file());
        assert!(hand_in(&paths, "rooftop", "nope", &p, "m", &[]).is_err());
    }

    /// GitHub issue 85: a tools hand-in that changes Rust is compiled
    /// with clippy before it is taken. One that fails is refused with the
    /// lint's file and line and nothing is handed in; one that passes, a
    /// patch with no Rust in it, and a game's patch are taken.
    #[test]
    fn a_hand_in_that_fails_clippy_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("src/one.rs", "fn one() {}\n")]);
        let mut ran = 0;
        let mut lint = |_: &Path| {
            ran += 1;
            Err(CompileFailure {
                spots: vec![Spot {
                    file: "src/one.rs".into(),
                    line: 1,
                    words: "error: function `one` is never used".into(),
                }],
                words: String::new(),
            })
        };
        let e = hand_in_checked(&paths, "rooftop", "one", &p, "one's work", &[], &mut lint)
            .unwrap_err();
        let e = format!("{e:#}");
        assert!(
            e.contains("src/one.rs:1: error: function `one` is never used"),
            "{e}"
        );
        assert!(e.contains("Nothing was handed in"), "{e}");
        assert_eq!(ran, 1);
        assert!(pending(&paths.home).is_empty());
        assert_eq!(row(&paths, "one")["status"], "next");
        // Clean, it is taken.
        hand_in_checked(&paths, "rooftop", "one", &p, "one's work", &[], &mut |_| {
            Ok(())
        })
        .unwrap();
        assert_eq!(pending(&paths.home).len(), 1);
        // A patch with no Rust in it is not compiled at all.
        let words = patch_of(d.path(), &repo, "two", &[("notes.txt", "words\n")]);
        let mut never = |_: &Path| -> std::result::Result<(), CompileFailure> {
            panic!("a words-only patch is not compiled")
        };
        hand_in_checked(
            &paths,
            "rooftop",
            "two",
            &words,
            "two's words",
            &[],
            &mut never,
        )
        .unwrap();
        assert_eq!(pending(&paths.home).len(), 2);
    }

    /// GitHub issue 85: a second hand-in that holds only the last edit
    /// (plain `git diff` with the work staged or committed) is refused,
    /// since it applies on nothing, and the row's first hand-in stays in
    /// line. A patch made on another row's waiting hand-in is taken.
    #[test]
    fn a_hand_in_that_does_not_apply_on_the_tip_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("new.txt", "x\ny\nz\n")]);
        hand(&paths, "one", &p);
        let first = pending(&paths.home)[0].id.clone();
        // The worker's tree has the work staged; it edits one line more
        // and hands in plain `git diff`: only that line, on a file the
        // tip doesn't have.
        let wt = p.parent().unwrap();
        fs::write(wt.join("new.txt"), "x\ny\nZ\n").unwrap();
        let small = wt.join("small.patch");
        fs::write(
            &small,
            format!("{}\n", git(wt, &["diff", "--", "new.txt"]).unwrap()),
        )
        .unwrap();
        let e = hand_in(&paths, "rooftop", "one", &small, "the lint fix", &[]).unwrap_err();
        let e = format!("{e:#}");
        assert!(e.contains("doesn't apply on main's tip"), "{e}");
        assert!(e.contains("git diff --cached START"), "{e}");
        assert!(e.contains("earlier hand-in stays in line"), "{e}");
        let on = pending(&paths.home);
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].id, first);
        // Row two's worker started from the tip with one's hand-in in its
        // tree, and its patch changes one's file: it applies on the tip
        // with one's hand-in, and is taken.
        let wt2 = d.path().join("wt-two");
        git(
            &repo,
            &["worktree", "add", "-q", "--detach", &wt2.to_string_lossy()],
        )
        .unwrap();
        git(&wt2, &["apply", "--index", &p.to_string_lossy()]).unwrap();
        commit_all(&wt2, "one's hand-in");
        fs::write(wt2.join("new.txt"), "x\ny\nz\ntwo\n").unwrap();
        let p2 = wt2.join("work.patch");
        fs::write(
            &p2,
            format!("{}\n", git(&wt2, &["diff", "--", "new.txt"]).unwrap()),
        )
        .unwrap();
        hand(&paths, "two", &p2);
        assert_eq!(pending(&paths.home).len(), 2);
    }

    /// A hand-in another row's redoes comes off the train: it is filed
    /// under off/, the train no longer lists or gates it, and its row is
    /// parked as replaced. It needs the other's hand-in on the train, or
    /// words saying why.
    #[test]
    fn a_replaced_hand_in_comes_off_the_train_and_its_row_is_parked() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p1 = patch_of(d.path(), &repo, "one", &[("1.txt", "one")]);
        let p2 = patch_of(d.path(), &repo, "two", &[("2.txt", "two")]);
        hand(&paths, "one", &p1);
        let e = hand_out(&paths, "rooftop", "one", Some("two"), None).unwrap_err();
        assert!(e.to_string().contains("no hand-in on the train"), "{e}");
        hand(&paths, "two", &p2);
        assert!(hand_out(&paths, "rooftop", "one", None, None).is_err());
        assert!(hand_out(&paths, "rooftop", "one", Some("one"), None).is_err());
        assert!(hand_out(&paths, "rooftop", "three", None, Some("x")).is_err());
        assert_eq!(pending(&paths.home).len(), 2);
        let id = pending(&paths.home)[0].id.clone();
        let v = hand_out(&paths, "rooftop", "one", Some("two"), None).unwrap();
        assert_eq!(v["id"], json!(id));
        let left = pending(&paths.home);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].row, "two");
        let off = train_dir(&paths.home).join("off");
        assert!(off.join(format!("{id}.patch")).is_file());
        assert!(off.join(format!("{id}.json")).is_file());
        let r = row(&paths, "one");
        assert_eq!(r["status"], "in line");
        assert!(r.get("train").is_none());
        assert!(crate::mechanic::is_parked(&r));
        assert!(
            r["parked"]
                .as_str()
                .unwrap()
                .starts_with("replaced by two's hand-in"),
            "{r}"
        );
        // Off the train, it isn't there to take off again; the train gates
        // the other alone.
        assert!(hand_out(&paths, "rooftop", "one", None, Some("x")).is_err());
        let mut gated = Vec::new();
        train_t(&paths, &repos(&repo), false, &mut |b: &Batch| {
            gated.push(b.message.to_owned());
            Ok("abc1234".into())
        })
        .unwrap();
        assert!(!gated.is_empty());
        assert!(gated.iter().all(|m| !m.contains("one's work")), "{gated:?}");
        assert_eq!(row(&paths, "one")["status"], "in line");
        assert_eq!(row(&paths, "two")["status"], "done");
    }

    /// Three handed-in patches stack in the order they came and gate once,
    /// as one patch with every row's message; each row is done with the
    /// commit, and the hand-ins are filed away.
    #[test]
    fn three_patches_stack_in_order_and_gate_once() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for (r, f) in [("one", "1.txt"), ("two", "2.txt"), ("three", "3.txt")] {
            let p = patch_of(d.path(), &repo, r, &[(f, r)]);
            hand(&paths, r, &p);
        }
        let mut calls: Vec<(Vec<String>, String, bool)> = Vec::new();
        let mut gate = |b: &Batch| {
            let diff = fs::read_to_string(b.patch).unwrap();
            assert!(["1.txt", "2.txt", "3.txt"].iter().all(|f| diff.contains(f)));
            calls.push((b.rows.clone(), b.message.to_owned(), b.dry_run));
            Ok("c0ffee1".to_owned())
        };
        let fates = train_t(&paths, &repos(&repo), false, &mut gate).unwrap();
        assert_eq!(calls.len(), 1, "gated once");
        assert_eq!(
            calls[0].0,
            ["rooftop/one", "rooftop/two", "rooftop/three"],
            "in the order they came"
        );
        assert!(calls[0].1.contains("rooftop/two: two's work"));
        assert!(!calls[0].2);
        assert!(
            fates
                .iter()
                .all(|(_, f)| f == &Fate::Landed("c0ffee1".into()))
        );
        for r in ["one", "two", "three"] {
            let r = row(&paths, r);
            assert_eq!(
                (r["status"].as_str(), r["commit"].as_str()),
                (Some("done"), Some("c0ffee1"))
            );
        }
        assert!(pending(&paths.home).is_empty());
        // The scratch worktree is gone.
        assert!(!train_dir(&paths.home).join("stack-tools").exists());
    }

    /// A patch that does not apply on the tip is dropped and its row goes
    /// back to next with why; the rest gate. A dry run says the same and
    /// changes nothing.
    #[test]
    fn a_patch_that_does_not_apply_goes_back_to_next() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("1.txt", "one")]);
        hand(&paths, "one", &p);
        // A patch on a file the tip doesn't have.
        let bad = d.path().join("bad.patch");
        fs::write(
            &bad,
            "diff --git a/gone.txt b/gone.txt\n--- a/gone.txt\n+++ b/gone.txt\n@@ -1 +1 @@\n-was\n+now\n",
        )
        .unwrap();
        hand(&paths, "two", &bad);
        let mut dry_calls = 0;
        let fates = train_t(&paths, &repos(&repo), true, &mut |_: &Batch| {
            dry_calls += 1;
            Ok("x".into())
        })
        .unwrap();
        assert_eq!(dry_calls, 0, "a dry run gates nothing");
        assert_eq!(fates[0].1, Fate::WouldGate("the tool gate".into()));
        assert!(matches!(&fates[1].1, Fate::Back(w) if w.contains("doesn't apply")));
        assert_eq!(row(&paths, "two")["status"], "in line");
        assert_eq!(pending(&paths.home).len(), 2);

        let mut rows = Vec::new();
        let fates = train_t(&paths, &repos(&repo), false, &mut |b: &Batch| {
            rows.push(b.rows.clone());
            Ok("abc1234".into())
        })
        .unwrap();
        assert_eq!(rows, [["rooftop/one"]]);
        assert_eq!(fates[0].1, Fate::Landed("abc1234".into()));
        let two = row(&paths, "two");
        assert_eq!(two["status"], "next");
        assert!(
            two["note"].as_str().unwrap().contains("doesn't apply"),
            "{two}"
        );
    }

    /// Row train-base-fails-the-name-check: a tip that fails the name check
    /// itself holds every row in line, dry run or not, and the train says
    /// the tip fails once; no gate is called and no row goes back. Once the
    /// tip passes, a patch that adds a name still goes back.
    #[test]
    fn a_tip_that_fails_the_name_check_sends_no_row_back() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let check = repo.join("scripts/check/no-game-names.sh");
        fs::create_dir_all(check.parent().unwrap()).unwrap();
        fs::write(
            &check,
            "#!/bin/bash\ncd \"$(dirname \"$0\")/../..\"\nif git grep --untracked -nI hilltop -- '*.txt'; then echo 'no-game-names: names hilltop' >&2; exit 1; fi\n",
        )
        .unwrap();
        fs::write(repo.join("base.txt"), "hilltop\n").unwrap();
        commit_all(&repo, "a base that names hilltop");
        let one = patch_of(d.path(), &repo, "one", &[("one.txt", "one")]);
        let two = patch_of(d.path(), &repo, "two", &[("two.txt", "hilltop again")]);
        hand(&paths, "one", &one);
        hand(&paths, "two", &two);

        for dry in [true, false] {
            let mut calls = 0;
            let t = train_said(&paths, &repos(&repo), dry, &mut |_: &Batch| {
                calls += 1;
                Ok("x".into())
            })
            .unwrap();
            assert_eq!(calls, 0, "no gate is called on a tip that fails");
            assert_eq!(t.fates.len(), 2);
            for (h, f) in &t.fates {
                assert!(
                    matches!(f, Fate::Held(w) if w.contains("fails the name check before any patch")),
                    "{}: {f:?}",
                    h.row
                );
            }
            assert_eq!(t.said.len(), 1, "{:?}", t.said);
            assert!(t.said[0].contains("base.txt:1:hilltop"), "{:?}", t.said);
            for r in ["one", "two"] {
                assert_eq!(row(&paths, r)["status"], "in line");
            }
            assert_eq!(pending(&paths.home).len(), 2);
        }

        fs::remove_file(repo.join("base.txt")).unwrap();
        commit_all(&repo, "the base names no game");
        let fates = train_t(&paths, &repos(&repo), true, &mut |_: &Batch| Ok("x".into())).unwrap();
        assert_eq!(fates[0].1, Fate::WouldGate("the tool gate".into()));
        assert!(
            matches!(&fates[1].1, Fate::Back(w) if w.contains("two.txt:1:hilltop")),
            "{:?}",
            fates[1].1
        );
    }

    /// Two patches that only added lines at the same place of a file keep
    /// both additions; two that change the same line don't, and the later
    /// one goes back.
    #[test]
    fn two_additions_at_one_place_keep_both() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let one = patch_of(
            d.path(),
            &repo,
            "one",
            &[("list.txt", "a\nb\nc\nONE\nd\ne\nf\n")],
        );
        let two = patch_of(
            d.path(),
            &repo,
            "two",
            &[("list.txt", "a\nb\nc\nTWO\nd\ne\nf\n")],
        );
        let three = patch_of(
            d.path(),
            &repo,
            "three",
            &[("list.txt", "a\nB\nc\nd\ne\nf\n")],
        );
        let four = patch_of(
            d.path(),
            &repo,
            "four",
            &[("list.txt", "a\nBEE\nc\nd\ne\nf\n")],
        );
        for (r, p) in [
            ("one", &one),
            ("two", &two),
            ("three", &three),
            ("four", &four),
        ] {
            hand(&paths, r, p);
        }
        let mut got = String::new();
        let fates = train_t(&paths, &repos(&repo), false, &mut |b: &Batch| {
            got = fs::read_to_string(b.patch).unwrap();
            Ok("feed123".into())
        })
        .unwrap();
        assert!(got.contains("+ONE") && got.contains("+TWO"), "{got}");
        assert!(got.contains("+B\n"), "{got}");
        let f: Vec<&Fate> = fates.iter().map(|(_, f)| f).collect();
        assert_eq!(f[0], &Fate::Landed("feed123".into()));
        assert_eq!(f[1], &Fate::Landed("feed123".into()));
        assert_eq!(f[2], &Fate::Landed("feed123".into()));
        assert!(
            matches!(f[3], Fate::Back(w) if w.contains("same lines of list.txt")),
            "{f:?}"
        );
    }

    /// GitHub issue 92: two hand-ins that each create the same new file are
    /// not kept both, as two additions to a list are. The second goes back
    /// as changing the same file as a patch before it, and the dry run says
    /// so too; before, it went on the stack and the file landed with both
    /// texts one after the other.
    #[test]
    fn two_hand_ins_that_create_the_same_file_do_not_stack() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let one = patch_of(
            d.path(),
            &repo,
            "one",
            &[("notes/attic.md", "# The attic\n\nOne's account of it.\n")],
        );
        let two = patch_of(
            d.path(),
            &repo,
            "two",
            &[("notes/attic.md", "# Attic\n\nTwo wrote this instead.\n")],
        );
        hand(&paths, "one", &one);
        hand(&paths, "two", &two);
        let clash = |f: &Fate| {
            matches!(f, Fate::Back(w) if w.contains("the same file as a patch before it")
                && w.contains("notes/attic.md"))
        };

        let fates = train_t(&paths, &repos(&repo), true, &mut |_: &Batch| Ok("x".into())).unwrap();
        assert_eq!(fates[0].1, Fate::WouldGate("the tool gate".into()));
        assert!(clash(&fates[1].1), "the dry run says so: {:?}", fates[1].1);
        assert!(
            !fate_line(&fates[1].0, &fates[1].1).contains("applies"),
            "the dry run's line: {}",
            fate_line(&fates[1].0, &fates[1].1)
        );
        assert_eq!(row(&paths, "two")["status"], "in line");
        assert_eq!(pending(&paths.home).len(), 2, "a dry run changes nothing");

        let mut got = String::new();
        let mut rows = Vec::new();
        let fates = train_t(&paths, &repos(&repo), false, &mut |b: &Batch| {
            got = fs::read_to_string(b.patch).unwrap();
            rows.push(b.rows.clone());
            Ok("feed123".into())
        })
        .unwrap();
        assert_eq!(rows, [["rooftop/one"]], "only the first is on the stack");
        assert!(got.contains("+One's account of it."), "{got}");
        assert!(!got.contains("Two wrote this instead."), "{got}");
        assert_eq!(fates[0].1, Fate::Landed("feed123".into()));
        assert!(clash(&fates[1].1), "{:?}", fates[1].1);
        let two = row(&paths, "two");
        assert_eq!(two["status"], "next");
        assert!(
            two["note"].as_str().unwrap().contains("notes/attic.md"),
            "{two}"
        );
    }

    /// A stack the gate fails is split in halves to
    /// find the patch at fault: its row goes back to next with the gate's
    /// words, and the rest land.
    #[test]
    fn a_failing_patch_is_found_by_halves_and_the_rest_land() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for r in ["one", "two", "three", "four"] {
            let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
            hand(&paths, r, &p);
        }
        let mut calls: Vec<(usize, bool)> = Vec::new();
        let fates = train_t(&paths, &repos(&repo), false, &mut |b: &Batch| {
            calls.push((b.rows.len(), b.dry_run));
            if b.rows.iter().any(|r| r == "rooftop/three") {
                Err("FAIL test: three broke it".into())
            } else {
                Ok("1a2b3c4".into())
            }
        })
        .unwrap();
        // The whole stack once (no second try as it is: GitHub issue 85),
        // its halves as dry runs, three alone on the tip before it goes
        // back, then one and two (which a dry run passed) land, and four
        // after three.
        assert_eq!(
            calls,
            [
                (4, false),
                (2, true),
                (3, true),
                (1, true),
                (2, false),
                (1, false)
            ]
        );
        let three = &fates.iter().find(|(h, _)| h.row == "three").unwrap().1;
        assert_eq!(three, &Fate::Back("FAIL test: three broke it".into()));
        for r in ["one", "two", "four"] {
            assert_eq!(row(&paths, r)["status"], "done");
        }
        let t = row(&paths, "three");
        assert_eq!(t["status"], "next");
        assert!(t["note"].as_str().unwrap().contains("three broke it"));
    }

    /// GitHub issue 85: a train runs only the hand-ins its card listed.
    /// One that came after the card is held in line for the next train,
    /// with its row untouched, and the listed ones land.
    #[test]
    fn a_hand_in_that_came_after_the_card_waits_for_the_next_train() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for r in ["one", "two"] {
            let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
            hand(&paths, r, &p);
        }
        // The card is made now: it lists one and two.
        let listed: Vec<String> = pending(&paths.home).into_iter().map(|h| h.id).collect();
        let p = patch_of(d.path(), &repo, "three", &[("three.txt", "three")]);
        hand(&paths, "three", &p);
        let mut rows_gated: Vec<String> = Vec::new();
        let mut web = |_: &Path| Ok(());
        let t = train_only(
            &paths,
            &repos(&repo),
            false,
            &mut Checks {
                compile: &mut compiles,
                gate: &mut |b: &Batch| {
                    rows_gated.extend(b.rows.iter().cloned());
                    Ok("1a2b3c4".into())
                },
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
            Some(&listed),
        )
        .unwrap();
        assert_eq!(rows_gated, ["rooftop/one", "rooftop/two"]);
        let three = &t.fates.iter().find(|(h, _)| h.row == "three").unwrap().1;
        assert!(
            matches!(three, Fate::Held(w) if w.contains("after this train's card")),
            "{three:?}"
        );
        assert_eq!(row(&paths, "one")["status"], "done");
        assert_eq!(row(&paths, "three")["status"], "in line");
        let left: Vec<String> = pending(&paths.home).into_iter().map(|h| h.row).collect();
        assert_eq!(left, ["three"]);
    }

    /// A gate that fails for a cause outside the patches (here the batch
    /// refusal of 2026-12-01) sends no row back and is not split in
    /// halves: one gate call, and every row stays in line with its
    /// hand-in.
    #[test]
    fn a_failure_outside_the_patches_holds_every_row() {
        for words in [
            "FAIL (batch): batch b is still being built: a worker is at work on rooftop/five",
            "FAIL (ready): the checkout has uncommitted changes to one.txt",
            "the tool gate didn't run (the gp file /no/gp is not there): `gp tool gate`: gone",
        ] {
            let d = tempfile::tempdir().unwrap();
            let (paths, repo) = rig(d.path());
            for r in ["one", "two", "three", "four"] {
                let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
                hand(&paths, r, &p);
            }
            let mut calls = 0;
            let t = train_said(&paths, &repos(&repo), false, &mut |_: &Batch| {
                calls += 1;
                Err(words.into())
            })
            .unwrap();
            assert_eq!(calls, 1, "{words}");
            assert_eq!(pending(&paths.home).len(), 4, "{words}");
            for (h, f) in &t.fates {
                assert!(
                    matches!(f, Fate::Held(w) if w.contains("outside the patches") && w.contains(words)),
                    "{}: {f:?}",
                    h.row
                );
                assert_eq!(row(&paths, &h.row)["status"], "in line", "{}", h.row);
            }
        }
        assert!(!outside_the_patch("FAIL (tests): cargo test failed"));
        assert!(!outside_the_patch("FAIL test: three broke it"));
        assert!(outside_the_patch(
            "FAIL (tip): the tip fails its own checks"
        ));
        assert!(outside_the_patch(
            "FAIL (preflight): just check needs node on PATH"
        ));
    }

    /// GitHub issue 85: a landing train waits for a dry run that holds
    /// the lock and then takes it; it is still refused at once while
    /// another landing train holds it.
    #[test]
    fn a_landing_train_waits_for_a_dry_run() {
        let d = tempfile::tempdir().unwrap();
        let dir = train_dir(d.path());
        let dry = lock_train(&dir, "dry run").unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1800));
            drop(dry);
        });
        let began = std::time::Instant::now();
        let got = lock_train(&dir, LANDING);
        assert!(got.is_ok(), "{:?}", got.err());
        assert!(began.elapsed() >= Duration::from_millis(1500), "it waited");
        t.join().unwrap();
        // Another landing train: refused within a second or so.
        let began = std::time::Instant::now();
        let e = lock_train(&dir, LANDING).unwrap_err();
        assert!(format!("{e:#}").contains("another gp loop train is running"));
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    /// GitHub issue 85: a hand-in made while a train is landing leaves the
    /// row's earlier hand-in, which the train holds, where it is.
    #[test]
    fn a_hand_in_during_a_train_leaves_the_trains_patches() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("one.txt", "one")]);
        hand(&paths, "one", &p);
        let first = pending(&paths.home)[0].clone();
        let held = lock_train(&train_dir(&paths.home), LANDING).unwrap();
        hand(&paths, "one", &p);
        assert!(first.patch.is_file(), "the train's patch is where it was");
        let on = pending(&paths.home);
        assert_eq!(on.len(), 2, "both wait: the train settles the first");
        assert!(!train_dir(&paths.home).join("replaced").exists());
        drop(held);
        // With no train landing, a new hand-in replaces as before.
        let mut tries = 0;
        while landing(&paths.home) && tries < 40 {
            tries += 1;
            std::thread::sleep(Duration::from_millis(50));
        }
        hand(&paths, "one", &p);
        assert_eq!(pending(&paths.home).len(), 1);
    }

    /// A landing train's lock says so, and a dry run's or a sweep's
    /// doesn't: the runner starts no tools row during the first only.
    #[test]
    fn the_lock_says_when_a_landing_train_holds_it() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        assert!(!landing(home), "no lock file yet");
        let held = lock_train(&train_dir(home), LANDING).unwrap();
        assert!(landing(home));
        drop(held);
        // A lock just let go stays held while a child another test forked
        // in that moment hasn't exec'd yet ([`lock_train`]).
        let mut tries = 0;
        while landing(home) && tries < 40 {
            tries += 1;
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!landing(home), "the lock is free, whatever the file says");
        let dry = lock_train(&train_dir(home), "dry run").unwrap();
        assert!(!landing(home), "a dry run lands nothing");
        drop(dry);
    }

    fn commit_all(tree: &Path, message: &str) {
        git(tree, &["add", "-A"]).unwrap();
        git(
            tree,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                message,
            ],
        )
        .unwrap();
    }

    /// GitHub issue 85: a train that lands no row is not a train that
    /// passed. Its end says how many rows landed, went back and were held,
    /// its JSON names the landed commit only when a row landed, and it
    /// counts as failed when none did.
    #[test]
    fn a_train_that_lands_nothing_exits_nonzero() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for r in ["one", "two", "three"] {
            let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
            hand(&paths, r, &p);
        }
        let on = pending(&paths.home);
        let none: Vec<(HandIn, Fate)> = vec![
            (on[0].clone(), Fate::Back("FAIL (tests): broke".into())),
            (on[1].clone(), Fate::Held("waits".into())),
        ];
        let e = ending(&none, false);
        assert!(e.nothing_landed);
        assert_eq!(e.landed, None);
        assert_eq!(
            e.words.as_deref(),
            Some("The train ended: 0 rows landed, 1 row sent back to next, 1 row held in line.")
        );
        let some: Vec<(HandIn, Fate)> = vec![
            (on[0].clone(), Fate::Landed("1a2b3c4".into())),
            (on[1].clone(), Fate::Landed("5d6e7f8".into())),
            (on[2].clone(), Fate::Back("FAIL (tests): broke".into())),
        ];
        let e = ending(&some, false);
        assert!(!e.nothing_landed);
        assert_eq!(e.landed.as_deref(), Some("5d6e7f8"));
        assert_eq!(
            e.words.as_deref(),
            Some("The train ended: 2 rows landed, 1 row sent back to next.")
        );
        // Only held: nothing landed and nothing failed. Its last line
        // says so and it is not a failed card.
        let held: Vec<(HandIn, Fate)> = vec![(on[0].clone(), Fate::Held("waits".into()))];
        let e = ending(&held, false);
        assert!(!e.nothing_landed);
        assert_eq!(
            e.words.as_deref(),
            Some("The train ended: 0 rows landed, 1 row held in line.")
        );
        // A dry run lands nothing by design, and says no such line.
        let e = ending(&none, true);
        assert!(!e.nothing_landed && e.words.is_none());
    }

    /// The tool gate tries a stack in a worktree of its own: a detached
    /// worktree of main whose HEAD the gate moves to the commit it tried.
    /// After a failing first gate, the next stack the train makes (a dry
    /// run of the first hand-in) is still stacked on main's tip, not on
    /// that HEAD, and the train's last lines say why the first gate
    /// failed. The stack is not gated a second time as it is (GitHub
    /// issue 85). Here every later gate passes, so the patch the halves
    /// blame passes alone on the tip: it is held in line, not sent back,
    /// and the ones before it land.
    #[test]
    fn a_failed_stack_is_not_gated_twice() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for r in ["one", "two", "three"] {
            let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
            hand(&paths, r, &p);
        }
        let gate_tree = d.path().join("gate-tree");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &gate_tree.to_string_lossy(),
            ],
        )
        .unwrap();
        let mut texts: Vec<(usize, bool, String)> = Vec::new();
        let trained = train_said(&paths, &repos(&gate_tree), false, &mut |b: &Batch| {
            texts.push((
                b.rows.len(),
                b.dry_run,
                fs::read_to_string(b.patch).unwrap(),
            ));
            if texts.len() > 1 {
                return Ok("abc1234".into());
            }
            // The gate's trial: the stack committed in its tree, then a
            // check that fails.
            git(&gate_tree, &["apply", &b.patch.to_string_lossy()]).unwrap();
            commit_all(&gate_tree, "tried");
            Err("FAIL (clippy): one lint".into())
        })
        .unwrap();
        let shape: Vec<(usize, bool)> = texts.iter().map(|t| (t.0, t.1)).collect();
        assert_eq!(
            shape,
            [(3, false), (1, true), (2, true), (1, true), (2, false)],
            "the stack once, the halves, the blamed one alone, the proved part"
        );
        // The first half's patch is one's alone, made on main's tip: it
        // adds one.txt as a new file, which the gate tree's HEAD has.
        assert!(texts[1].2.contains("one.txt"), "{}", texts[1].2);
        assert!(!texts[1].2.contains("two.txt"), "{}", texts[1].2);
        assert!(texts[1].2.contains("new file mode"), "{}", texts[1].2);
        let fate = |r: &str| &trained.fates.iter().find(|(h, _)| h.row == r).unwrap().1;
        assert_eq!(fate("one"), &Fate::Landed("abc1234".into()));
        assert_eq!(fate("two"), &Fate::Landed("abc1234".into()));
        assert!(
            matches!(fate("three"), Fate::Held(w) if w.contains("passes alone on the tip") && w.contains("one lint")),
            "{:?}",
            fate("three")
        );
        assert_eq!(row(&paths, "three")["status"], "in line");
        assert!(
            trained.said[0].starts_with("the tool gate failed the stack of rooftop/one, rooftop/two, rooftop/three: FAIL (clippy): one lint"),
            "{:?}",
            trained.said
        );
        assert!(
            !trained.said.iter().any(|l| l.contains("tried once more")),
            "{:?}",
            trained.said
        );
    }

    /// A stack whose patches all go on but change nothing on the tip (its
    /// work landed already) calls no gate: its rows stay in line with
    /// their hand-ins in place, and the train says why. A dry run says
    /// the same.
    #[test]
    fn an_empty_stack_calls_no_gate_and_stays_in_line() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let body = "A\nb\nc\nd\ne\nf\n";
        let p = patch_of(d.path(), &repo, "one", &[("list.txt", body)]);
        hand(&paths, "one", &p);
        // The same change lands on main some other way.
        fs::write(repo.join("list.txt"), body).unwrap();
        commit_all(&repo, "by hand");
        for dry in [true, false] {
            let trained = train_said(&paths, &repos(&repo), dry, &mut |_: &Batch| {
                panic!("a gate was called with an empty stack")
            })
            .unwrap();
            assert!(
                matches!(&trained.fates[0].1, Fate::Held(w) if w.contains("makes no change on the tip")),
                "{:?}",
                trained.fates
            );
            assert_eq!(trained.said.len(), 1, "{:?}", trained.said);
            assert!(trained.said[0].contains("its rows stay in line"));
            assert_eq!(pending(&paths.home).len(), 1, "the hand-in is kept");
            let r = row(&paths, "one");
            assert_eq!(r["status"], "in line");
            assert!(r["train"].is_object(), "{r}");
        }
        assert!(
            row(&paths, "one")["note"]
                .as_str()
                .unwrap()
                .contains("gp loop train held it")
        );
    }

    /// While one train holds the train's folder, a second (dry or not)
    /// says so and does nothing: no gate, no scratch worktree, the rows
    /// and hand-ins as they were.
    #[test]
    fn a_second_train_is_refused_while_one_runs() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("1.txt", "one")]);
        hand(&paths, "one", &p);
        let dir = train_dir(&paths.home);
        let held = lock_train(&dir, LANDING).unwrap();
        for dry in [true, false] {
            let e = train_t(&paths, &repos(&repo), dry, &mut |_: &Batch| {
                panic!("a gate was called beside another train")
            })
            .expect_err("refused");
            assert!(
                e.to_string().contains("another gp loop train is running"),
                "{e}"
            );
            assert!(!dir.join("stack-tools").exists());
            assert_eq!(pending(&paths.home).len(), 1);
            assert_eq!(row(&paths, "one")["status"], "in line");
        }
        drop(held);
        let fates = train_t(&paths, &repos(&repo), false, &mut |_: &Batch| {
            Ok("abc1234".into())
        })
        .unwrap();
        assert_eq!(fates[0].1, Fate::Landed("abc1234".into()));
    }

    /// A commit on the repo's main with `files`: its hash.
    fn land_on_main(repo: &Path, files: &[(&str, &str)], message: &str) -> String {
        for (f, body) in files {
            fs::write(repo.join(f), body).unwrap();
        }
        git(repo, &["add", "-A"]).unwrap();
        git(
            repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                message,
            ],
        )
        .unwrap();
        git(repo, &["rev-parse", "HEAD"]).unwrap()
    }

    /// Row stale-hand-ins-go-back-on-landing: when something lands, a
    /// waiting hand-in it clashes with goes back to next naming the file
    /// and the commit, with no train run; one whose work landed (a line it
    /// changes, a file it makes) is closed; one that still applies waits,
    /// as does one that applies only on the hand-ins before it. gp loop
    /// health counts them.
    #[test]
    fn a_landing_that_moved_a_hand_ins_lines_sends_no_row_back() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let one = patch_of(
            d.path(),
            &repo,
            "one",
            &[("list.txt", "a\nb\nC\nd\ne\nf\n")],
        );
        let two = patch_of(d.path(), &repo, "two", &[("two.txt", "two\n")]);
        let three = patch_of(
            d.path(),
            &repo,
            "three",
            &[("list.txt", "a\nb\nc\nd\ne\nF\n")],
        );
        let four = patch_of(d.path(), &repo, "four", &[("four.txt", "four\n")]);
        // Made on top of four's: it applies only after four's, as the
        // train stacks them.
        let five = d.path().join("five.patch");
        fs::write(
            &five,
            "diff --git a/four.txt b/four.txt\n--- a/four.txt\n+++ b/four.txt\n@@ -1 +1,2 @@\n four\n+five\n",
        )
        .unwrap();
        let mut q = read_queue(&queue_file(&paths, "rooftop").unwrap());
        q.push(json!({"mechanic": "five", "status": "next", "repo": "tools", "note": "work"}));
        write_queue(&queue_file(&paths, "rooftop").unwrap(), &q).unwrap();
        for (r, p) in [
            ("one", &one),
            ("two", &two),
            ("three", &three),
            ("four", &four),
            ("five", &five),
        ] {
            hand(&paths, r, p);
        }
        assert!(health_line(&paths.home).contains("5 hand-ins wait (5 tools); 0 applied"));
        let landed = land_on_main(
            &repo,
            &[("list.txt", "a\nb\nx\nd\ne\nF\n"), ("two.txt", "two\n")],
            "moves line c",
        );
        let lines = sweep(&paths.home, &repo, "main", "tools", &landed).join("\n");
        assert!(
            lines.contains("5 waited for the train in tools; 2 still apply"),
            "{lines}"
        );
        assert!(
            lines.contains("left in line, stale") && lines.contains("): rooftop/one"),
            "{lines}"
        );
        assert!(!lines.contains("sent back"), "{lines}");
        assert!(lines.contains("rooftop/two, rooftop/three"), "{lines}");

        // The sweep moves no row to next: one's hand-in no longer applies,
        // and it stays in line with its hand-in, marked stale with why.
        let r = row(&paths, "one");
        assert_eq!(r["status"], "in line");
        assert!(r.get("train").is_some());
        let tried: Value =
            serde_json::from_str(&fs::read_to_string(tried_file(&train_dir(&paths.home))).unwrap())
                .unwrap();
        let why = tried["tools"]["stale"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .and_then(Value::as_str)
            .unwrap()
            .to_owned();
        assert!(why.contains("list.txt"), "names the file: {why}");
        assert!(why.contains(&landed[..7]), "names the commit: {why}");
        assert!(why.contains("moves line c"), "{why}");
        for r in ["two", "three"] {
            let r = row(&paths, r);
            assert_eq!(r["status"], "done");
            assert_eq!(r["commit"], json!(&landed[..8]));
            assert!(
                r["note"]
                    .as_str()
                    .unwrap()
                    .contains("changes nothing on the tip")
            );
        }
        assert_eq!(row(&paths, "four")["status"], "in line");
        assert_eq!(row(&paths, "five")["status"], "in line");
        let left: Vec<String> = pending(&paths.home).into_iter().map(|h| h.row).collect();
        assert_eq!(left, ["one", "four", "five"]);
        let done = train_dir(&paths.home).join("done");
        assert_eq!(fs::read_dir(&done).unwrap().count(), 4, "two filed away");
        assert!(!train_dir(&paths.home).join("sweep-tools").exists());

        assert_eq!(
            health_line(&paths.home),
            "The train: 3 hand-ins wait (3 tools); 2 applied on the tip at the last landing, 1 no longer applies on it (stale: gp loop train --dry-run says why), 0 not tried by one since they came"
        );
        let again = patch_of(
            d.path(),
            &repo,
            "one-again",
            &[("list.txt", "a\nb\nC\nd\ne\nF\n")],
        );
        hand(&paths, "one", &again);
        assert!(
            health_line(&paths.home).ends_with("3 hand-ins wait (3 tools); 2 applied on the tip at the last landing, 1 not tried by one since they came"),
            "{}",
            health_line(&paths.home)
        );
    }

    /// Row train-sweep-tries-each-alone-on-the-tip: two hand-ins that
    /// change the same line, each made on the tip, both apply alone on it;
    /// the second isn't tried on the first and sent back for its lines.
    #[test]
    fn the_sweep_tries_each_hand_in_alone_on_the_tip() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let one = patch_of(
            d.path(),
            &repo,
            "one",
            &[("list.txt", "a\nb\nC\nd\ne\nf\n")],
        );
        let two = patch_of(
            d.path(),
            &repo,
            "two",
            &[("list.txt", "a\nb\nX\nd\ne\nf\n")],
        );
        hand(&paths, "one", &one);
        hand(&paths, "two", &two);
        let tip = git(&repo, &["rev-parse", "main"]).unwrap();
        let items = pending(&paths.home);
        assert_eq!(items.len(), 2);
        let found = try_each(&repo, &d.path().join("sweep"), &tip, &items).unwrap();
        assert_eq!(found, [Swept::Applies, Swept::Applies]);
    }

    /// While a train runs it lands through the gate, which calls the
    /// sweep: the sweep then leaves every hand-in to the train.
    #[test]
    fn sweep_leaves_the_hand_ins_to_a_running_train() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(
            d.path(),
            &repo,
            "one",
            &[("list.txt", "a\nb\nC\nd\ne\nf\n")],
        );
        hand(&paths, "one", &p);
        let landed = land_on_main(&repo, &[("list.txt", "a\nb\nx\nd\ne\nf\n")], "moves c");
        let held = lock_train(&train_dir(&paths.home), LANDING).unwrap();
        let lines = sweep(&paths.home, &repo, "main", "tools", &landed);
        assert!(lines[0].contains("a train is running"), "{lines:?}");
        assert_eq!(row(&paths, "one")["status"], "in line");
        assert_eq!(pending(&paths.home).len(), 1);
        drop(held);
        // A games landing leaves the tools' hand-ins alone.
        assert!(sweep(&paths.home, &repo, "main", "games", &landed).is_empty());
        assert_eq!(pending(&paths.home).len(), 1);
    }

    /// Row train-stacks-on-the-in-progress-branch: while the home has an
    /// in-progress branch ahead of main, a tools hand-in made on it (a line
    /// only the branch holds) goes on the branch's tip and lands through
    /// the train, not back for a clash with main; a landing on another
    /// branch leaves it waiting, and one on the branch tries it there.
    #[test]
    fn a_hand_in_made_on_the_in_progress_branch_lands_through_the_train() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let main = git(&repo, &["rev-parse", "main"]).unwrap();
        git(&repo, &["branch", "batch", "main"]).unwrap();
        git(&repo, &["branch", "other", "main"]).unwrap();
        let on_batch = d.path().join("wt-batch");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                &on_batch.to_string_lossy(),
                "batch",
            ],
        )
        .unwrap();
        let ahead = land_on_main(&on_batch, &[("list.txt", "a\nb\nC\nd\ne\nf\n")], "C");
        crate::in_progress::set(&paths.home, "batch").unwrap();
        // The hand-in is made in a worker tree of the branch.
        let wt = d.path().join("wt-one");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "batch",
            ],
        )
        .unwrap();
        fs::write(wt.join("list.txt"), "a\nb\nC2\nd\ne\nf\n").unwrap();
        let p = wt.join("work.patch");
        fs::write(&p, format!("{}\n", git(&wt, &["diff"]).unwrap())).unwrap();
        hand(&paths, "one", &p);

        // A landing on another branch moves nothing under it.
        let lines = sweep(&paths.home, &repo, "other", "tools", &main);
        assert!(
            lines[0].contains("wait for the train on the in-progress branch batch"),
            "{lines:?}"
        );
        assert_eq!(row(&paths, "one")["status"], "in line");
        // A landing on the branch tries it there: it applies.
        let lines = sweep(&paths.home, &repo, "batch", "tools", &ahead);
        assert!(lines[0].contains("1 still apply"), "{lines:?}");
        assert_eq!(pending(&paths.home).len(), 1);

        let mut seen = Vec::new();
        let mut gate = |b: &Batch| {
            let diff = fs::read_to_string(b.patch).unwrap();
            seen.push((b.branch.to_owned(), diff.contains("+C2")));
            Ok("c0ffee1".to_owned())
        };
        let fates = train_t(&paths, &repos(&repo), false, &mut gate).unwrap();
        assert_eq!(
            fates[0].1,
            Fate::Landed("c0ffee1".into()),
            "it lands, not back for a clash with main"
        );
        assert_eq!(seen, [("batch".to_owned(), true)], "gated on batch");
        assert_eq!(row(&paths, "one")["status"], "done");
        assert_eq!(git(&repo, &["rev-parse", "main"]).unwrap(), main);
    }

    /// A hand-in made on a commit the landing's repo doesn't have (a gate
    /// landing in another repo) is left waiting.
    #[test]
    fn sweep_leaves_a_hand_in_made_in_another_repo() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(
            d.path(),
            &repo,
            "one",
            &[("list.txt", "a\nb\nC\nd\ne\nf\n")],
        );
        hand(&paths, "one", &p);
        let h = pending(&paths.home).remove(0);
        let file = train_dir(&paths.home).join(format!("{}.json", h.id));
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        v["tip"] = json!("0123456789abcdef0123456789abcdef01234567");
        fs::write(&file, v.to_string()).unwrap();
        let landed = land_on_main(&repo, &[("list.txt", "a\nb\nx\nd\ne\nf\n")], "moves c");
        assert!(sweep(&paths.home, &repo, "main", "tools", &landed).is_empty());
        assert_eq!(row(&paths, "one")["status"], "in line");
        assert_eq!(pending(&paths.home).len(), 1);
    }

    /// Row train-settles-as-it-goes: a train stopped after its first row
    /// is sent back leaves that row in next with its reason, set the
    /// moment it was decided (before the stop); the gate it ran (a gp that
    /// sleeps) is ended, its scratch worktree is gone, and the row it was
    /// gating stays in line with its hand-in for the next train.
    #[cfg(unix)]
    #[test]
    fn a_stopped_train_leaves_what_it_decided_and_no_gate_or_tree() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let bad = d.path().join("bad.patch");
        fs::write(
            &bad,
            "diff --git a/gone.txt b/gone.txt\n--- a/gone.txt\n+++ b/gone.txt\n@@ -1 +1 @@\n-was\n+now\n",
        )
        .unwrap();
        hand(&paths, "one", &bad);
        let p = patch_of(d.path(), &repo, "two", &[("2.txt", "two")]);
        hand(&paths, "two", &p);
        let pid_file = d.path().join("gate.pid");
        let gp = d.path().join("gp");
        fs::write(
            &gp,
            format!(
                "#!/bin/sh\necho $$ > '{}.tmp'\nmv '{0}.tmp' '{0}'\nexec sleep 60\n",
                pid_file.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&gp, fs::Permissions::from_mode(0o755)).unwrap();
        let stop = AtomicBool::new(false);
        let started = std::time::Instant::now();
        let (trained, one_at_stop) = std::thread::scope(|s| {
            // Stopped once the gate runs, as by hand.
            let stopper = s.spawn(|| {
                while !pid_file.is_file() && started.elapsed() < Duration::from_secs(30) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                let one = row(&paths, "one");
                stop.store(true, Ordering::SeqCst);
                one
            });
            let mut gate = |b: &Batch| gate_with(&gp, b, &stop);
            let mut web = |_: &Path| Ok(());
            let t = train(
                &paths,
                &repos(&repo),
                false,
                &mut Checks {
                    compile: &mut compiles,
                    gate: &mut gate,
                    web: &mut web,
                    check_web: true,
                    stop: &stop,
                },
            );
            (t, stopper.join().unwrap())
        });
        let trained = trained.unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the gate was ended, not waited for"
        );
        assert!(trained.stopped);
        assert_eq!(
            one_at_stop["status"], "next",
            "one was set when it was sent back, before the stop: {one_at_stop}"
        );
        let one = row(&paths, "one");
        assert_eq!(one["status"], "next");
        assert!(
            one["note"].as_str().unwrap().contains("doesn't apply"),
            "{one}"
        );
        let two = row(&paths, "two");
        assert_eq!(two["status"], "in line");
        assert!(two["train"].is_object(), "{two}");
        assert!(two["note"].as_str().unwrap().contains("stopped"), "{two}");
        let left = pending(&paths.home);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].row, "two");
        // No gate process.
        let pid = fs::read_to_string(&pid_file).unwrap();
        let alive = Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "the gate {} still runs", pid.trim());
        // No scratch worktree.
        assert!(!train_dir(&paths.home).join("stack-tools").exists());
        let trees = git(&repo, &["worktree", "list", "--porcelain"]).unwrap();
        assert!(!trees.contains("stack-tools"), "{trees}");
    }

    /// The train with compile pass `compile` and `gate`, check-web passing.
    fn train_compiled(
        paths: &gp_evidence::Paths,
        repo: &Path,
        compile: &mut CompileCheck,
        gate: &mut Gate,
    ) -> Trained {
        let mut web = |_: &Path| Ok(());
        train(
            paths,
            &repos(repo),
            false,
            &mut Checks {
                compile,
                gate,
                web: &mut web,
                check_web: true,
                stop: &NO_STOP,
            },
        )
        .unwrap()
    }

    /// Row train-compile-pass-and-lands-proved: a stack of five tools
    /// patches, two of which don't compile, gets one compile pass a round
    /// before any full gate. Two's error is on a line its own patch wrote
    /// (blame); four's is on a line of the tip that calls a function four
    /// renamed, so it is four's. Both go back with their errors, the next
    /// round compiles, and the other three land in one full gate.
    #[test]
    fn a_stack_that_doesnt_compile_sends_back_its_rows_and_gates_the_rest_once() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        fs::write(
            repo.join("lib.rs"),
            "fn helper() {}\nfn main() { helper(); }\n",
        )
        .unwrap();
        commit_all(&repo, "a tip with a helper");
        for (r, f, body) in [
            ("one", "one.rs", "fn one() {}\n"),
            ("two", "two.rs", "fn two() {}\nBROKEN\n"),
            ("three", "three.txt", "three\n"),
            ("four", "lib.rs", "fn other() {}\nfn main() { helper(); }\n"),
        ] {
            let p = patch_of(d.path(), &repo, r, &[(f, body)]);
            hand(&paths, r, &p);
        }
        let mut rounds = 0;
        let mut compile = |tree: &Path| {
            rounds += 1;
            let mut spots = Vec::new();
            if fs::read_to_string(tree.join("two.rs")).is_ok_and(|t| t.contains("BROKEN")) {
                spots.push(Spot {
                    file: "two.rs".into(),
                    line: 2,
                    words: "error: expected item, found `BROKEN`".into(),
                });
            }
            if !fs::read_to_string(tree.join("lib.rs"))
                .unwrap()
                .contains("fn helper")
            {
                spots.push(Spot {
                    file: "lib.rs".into(),
                    line: 2,
                    words: "error[E0425]: cannot find function `helper` in this scope".into(),
                });
            }
            if spots.is_empty() {
                Ok(())
            } else {
                Err(CompileFailure {
                    spots,
                    words: "error: could not compile".into(),
                })
            }
        };
        let mut gates: Vec<(Vec<String>, bool)> = Vec::new();
        let t = train_compiled(&paths, &repo, &mut compile, &mut |b: &Batch| {
            gates.push((b.rows.clone(), b.dry_run));
            Ok("5afe123".into())
        });
        assert_eq!(rounds, 2, "one compile pass a round");
        assert_eq!(
            gates,
            [(
                vec!["rooftop/one".to_owned(), "rooftop/three".to_owned()],
                false
            )],
            "one full gate for the rest"
        );
        let fate = |r: &str| t.fates.iter().find(|(h, _)| h.row == r).unwrap().1.clone();
        assert!(
            matches!(fate("two"), Fate::Back(w) if w.contains("doesn't compile on the stack") && w.contains("two.rs:2: error: expected item")),
            "{:?}",
            fate("two")
        );
        assert!(
            matches!(fate("four"), Fate::Back(w) if w.contains("lib.rs:2: error[E0425]: cannot find function `helper`")),
            "{:?}",
            fate("four")
        );
        for r in ["one", "three"] {
            assert_eq!(fate(r), Fate::Landed("5afe123".into()));
        }
        assert_eq!(row(&paths, "two")["status"], "next");
        assert_eq!(row(&paths, "four")["status"], "next");
        assert!(
            t.said
                .iter()
                .any(|l| l.contains("compile pass")
                    && l.contains("sent back rooftop/two, rooftop/four")),
            "{:?}",
            t.said
        );
    }

    /// A compile error on no row's line (nor naming what a row took out)
    /// sends no row back: the full gate and its halves find the patch at
    /// fault. A stack that changes no Rust gets no compile pass.
    #[test]
    fn a_compile_error_on_no_rows_line_is_left_to_the_gate() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        let p = patch_of(d.path(), &repo, "one", &[("one.rs", "fn one() {}\n")]);
        hand(&paths, "one", &p);
        let mut compile = |_: &Path| {
            Err(CompileFailure {
                spots: vec![Spot {
                    file: "/elsewhere/dep.rs".into(),
                    line: 3,
                    words: "error: in a dependency".into(),
                }],
                words: String::new(),
            })
        };
        let mut gates = 0;
        let t = train_compiled(&paths, &repo, &mut compile, &mut |_: &Batch| {
            gates += 1;
            Err("FAIL (clippy)".into())
        });
        assert_eq!(gates, 1, "the stack, once");
        assert_eq!(t.fates[0].1, Fate::Back("FAIL (clippy)".into()));
        assert!(
            t.said.iter().any(|l| l.contains("on no row's line")),
            "{:?}",
            t.said
        );

        let p = patch_of(d.path(), &repo, "two", &[("two.txt", "two\n")]);
        hand(&paths, "two", &p);
        let mut never = |_: &Path| -> std::result::Result<(), CompileFailure> {
            panic!("a compile pass on a stack with no Rust")
        };
        let t = train_compiled(&paths, &repo, &mut never, &mut |_: &Batch| {
            Ok("abc1234".into())
        });
        assert_eq!(t.fates[0].1, Fate::Landed("abc1234".into()));
    }

    /// clippy's short lines give the compile pass its errors' files and
    /// lines, a path in the tree named from its top; warnings, notes and
    /// lines with no place are not errors on a line.
    #[test]
    fn the_compile_pass_reads_its_errors_places() {
        let tree = Path::new("/t/stack-tools");
        let said = "crates/a/src/x.rs:12:5: error: unused variable: `y`\n\
            /t/stack-tools/crates/b/src/z.rs:3:1: error[E0425]: cannot find value `q` in this scope\n\
            crates/a/src/x.rs:9:1: warning: something\n\
            error: could not compile `a` (lib) due to 2 previous errors\n\
            crates/a/src/x.rs:12:5: error: unused variable: `y`\n";
        let spots = compile_spots(said, tree);
        assert_eq!(
            spots,
            [
                Spot {
                    file: "crates/a/src/x.rs".into(),
                    line: 12,
                    words: "error: unused variable: `y`".into()
                },
                Spot {
                    file: "crates/b/src/z.rs".into(),
                    line: 3,
                    words: "error[E0425]: cannot find value `q` in this scope".into()
                },
            ]
        );
        assert_eq!(
            named("error[E0599]: no method named `go` found for struct `a::Thing`"),
            ["go", "Thing"]
        );
        assert!(has_word("-fn helper() {}", "helper"));
        assert!(!has_word("-fn helpers() {}", "helper"));
    }

    /// Row train-compile-pass-and-lands-proved: when the halves find the
    /// patch at fault, the leading part a dry run passed before it lands
    /// with the very patch that dry run passed (the gate keeps that pass,
    /// so it isn't checked again), and only the rest after the fault is
    /// gated again.
    #[test]
    fn a_leading_part_a_dry_run_proved_lands_and_is_not_gated_again() {
        let d = tempfile::tempdir().unwrap();
        let (paths, repo) = rig(d.path());
        for r in ["one", "two", "three", "four"] {
            let p = patch_of(d.path(), &repo, r, &[(&format!("{r}.txt"), r)]);
            hand(&paths, r, &p);
        }
        let mut calls: Vec<(Vec<String>, bool, String)> = Vec::new();
        let t = train_said(&paths, &repos(&repo), false, &mut |b: &Batch| {
            calls.push((
                b.rows.iter().map(|r| r.replace("rooftop/", "")).collect(),
                b.dry_run,
                fs::read_to_string(b.patch).unwrap(),
            ));
            if b.rows.iter().any(|r| r == "rooftop/three") {
                Err("FAIL test: three broke it".into())
            } else if b.dry_run {
                Ok("passed".into())
            } else {
                Ok(format!("land{}", calls.len()))
            }
        })
        .unwrap();
        let shape: Vec<(Vec<&str>, bool)> = calls
            .iter()
            .map(|(r, dry, _)| (r.iter().map(String::as_str).collect(), *dry))
            .collect();
        assert_eq!(
            shape,
            [
                (vec!["one", "two", "three", "four"], false),
                (vec!["one", "two"], true),
                (vec!["one", "two", "three"], true),
                (vec!["three"], true),
                (vec!["one", "two"], false),
                (vec!["four"], false),
            ]
        );
        assert_eq!(
            calls[4].2, calls[1].2,
            "it lands the patch its dry run passed"
        );
        let fate = |r: &str| t.fates.iter().find(|(h, _)| h.row == r).unwrap().1.clone();
        assert_eq!(fate("one"), Fate::Landed("land5".into()));
        assert_eq!(fate("two"), Fate::Landed("land5".into()));
        assert_eq!(
            fate("three"),
            Fate::Back("FAIL test: three broke it".into())
        );
        assert_eq!(fate("four"), Fate::Landed("land6".into()));
        assert!(
            t.said
                .iter()
                .any(|l| l.contains("passed a dry run of rooftop/one, rooftop/two")),
            "{:?}",
            t.said
        );
    }
}
