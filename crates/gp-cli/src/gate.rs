//! `gp model gate`: a patch to a game in the `games` repo, held to the
//! corpus. A worktree of the repo in the gate's home is put at the branch
//! tip and scored; the patch is applied there, the game's module built for
//! its hooks, the package scanned for what it must not hold, and the corpus
//! scored again on the patched game through the patched module. A patch that
//! leaves any clip worse fails, and what passes lands on the branch. Gates
//! waiting on one home are taken into one batch (`gate_queue`), settled by
//! halves when it fails, and a patch made on an older tip is merged onto it
//! three ways (docs/gate.md). The old gate's build of gp per commit is
//! gone: gp is the running binary, and a patch only ever reaches the game's
//! files.
//!
//! On a working copy with no git of its own (a folder from `gp game fetch`)
//! the gate keeps a private git of it in its home (`gate_copy`): the edits
//! since the last landed commit are the patch, and a landing is a commit
//! there. A tool patch is the other half (`tool_gate`), and shares the
//! apply, hook, tree and landing code here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail};
use clap::Args;
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;
use crate::clip_score::rom_of;
use crate::corpus_score::{CorpusCmd, lift_into};

/// Tries before giving up on a tip that keeps moving.
const TIP_TRIES: usize = 5;
/// How a line of the gate's says a regression it let pass.
const TOLERATED: &str = "tolerated: ";

#[derive(Args)]
pub struct GateArgs {
    /// The game's package folder in a checkout of the games repo. For a new
    /// game it may be a folder the tip doesn't have yet, which the patch
    /// creates with its package.toml.
    pub game: PathBuf,
    /// The patch: `git diff` output, or a `git format-patch` mail, which
    /// keeps its own message and author. It may only change the game's files.
    /// Left out for a working copy with no git of its own (the gate takes
    /// the edits since the last landed commit) and for --score-only.
    #[arg(long, conflicts_with = "import")]
    pub patch: Option<PathBuf>,
    /// Gate the clips the mechanic sessions have that the corpus hasn't, in
    /// place of a patch: `gp corpus import GAME --write` on the tip, with
    /// the person's sessions ($GP_HOME), gated as a patch. Nothing to
    /// import lands nothing.
    #[arg(long, conflicts_with = "score_only")]
    pub import: bool,
    /// The run in the gate's home the corpus's clips are made in.
    #[arg(long, default_value = "gate")]
    pub run: String,
    /// The branch to land on (default: the one checked out where GAME is).
    #[arg(long)]
    pub onto: Option<String>,
    /// The gate's own home (default: $GP_GATE_HOME, else ~/.gameprinter/gate).
    /// Its runs, scores, modules and worktree are kept there.
    #[arg(long)]
    pub home: Option<PathBuf>,
    /// The commit message, for a patch that isn't a format-patch mail.
    #[arg(long, short)]
    pub message: Option<String>,
    /// Say PASS or FAIL and land nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// A clip the patch removes from the corpus on purpose: its ID, or a
    /// pattern with `*`. A patch that removes a clip it doesn't name fails,
    /// since no score compares a clip that is gone.
    #[arg(long = "removes", value_name = "ID")]
    pub removes: Vec<String>,
    /// A clip already in the corpus whose recipe the patch changes on
    /// purpose (its presses, start, frames or any field but its name and
    /// why, or the presses files it reads): its ID, or a pattern with `*`.
    /// A patch that changes a clip it doesn't name fails: a clip made
    /// shorter or played another way can score as well as before while
    /// it holds less. With --import, the clips the import may change.
    #[arg(long = "replaces", value_name = "ID")]
    pub replaces: Vec<String>,
    /// A kind the patch leaves with no picture on purpose: a body in play
    /// that is meant to draw nothing, such as a box that only touches.
    /// Repeat it for each. The Pictures step, which fails a patch that
    /// leaves a kind with no picture in a game whose kinds all have one,
    /// doesn't count a kind named here and says so in its lines; a name
    /// that is no kind without a picture is said too and fails nothing.
    #[arg(long = "unseen", value_name = "KIND")]
    pub unseen: Vec<String>,
    /// With --import, import only this session's clips (repeat it for
    /// each), as `gp corpus import --session` does.
    #[arg(long = "session", value_name = "NAME", requires = "import")]
    pub sessions: Vec<String>,
    /// With --import, the corpus changelog's line, as `gp corpus import
    /// --says` (default: the clips added, changed and removed).
    #[arg(long, value_name = "LINE", requires = "import")]
    pub says: Option<String>,
    /// Score the tip and stop: no patch, nothing lands.
    #[arg(long, conflicts_with = "patch")]
    pub score_only: bool,
    /// Apply the patch only as it is. By default a patch that no longer
    /// applies on the tip is merged onto it three ways and the merge is
    /// gated. A gate with --no-rebase or --dry-run batches with no other.
    #[arg(long)]
    pub no_rebase: bool,
    /// The clip that shows what the change does: N (a clip of the step's
    /// row), ROW/N, or a corpus clip's id (rooftop.attract.001). Its card on
    /// the person's page gets LOOK AT IT, which sets the clip up on their
    /// screens. A dry run fails a corpus clip the page can't play (an arcade
    /// game's clip in NES buttons); gp_run refuses a card for a patch
    /// without it.
    #[arg(long)]
    pub clip: Option<String>,
    /// The frames of --clip to watch: A-B or A, from the clip's start.
    #[arg(long, requires = "clip")]
    pub frames: Option<String>,
    /// The pictures to watch --clip in: a theme's name, or game.
    #[arg(long, requires = "clip")]
    pub look: Option<String>,
    /// A card this patch was made on top of: its ask's id, repeated. gp
    /// serve's runner gives a game row's worker a tree of main with the
    /// game's pending model gate cards applied, so a patch made there may
    /// need them. The gate refuses the patch while one hasn't landed, and
    /// once one was refused or failed; the runner runs a YES to it only
    /// after they land. A dry run says which haven't landed and goes on.
    #[arg(long = "after", value_name = "ASK")]
    pub after: Vec<String>,
    /// What the person will see change in the game, in one plain sentence
    /// for someone who hasn't read the code: the question its card on their
    /// page asks (gp_run refuses a card without it). The gate itself reads
    /// nothing in it.
    #[arg(long, value_name = "SENTENCE")]
    pub see: Option<String>,
    /// The change shows only inside clips: a game played from power-on
    /// plays and looks as before (a clip that starts in the middle of play
    /// is set up right, say). gp serve's runner says yes to such a card
    /// itself, with no question to the person, once a dry run of its patch
    /// passed with no regression let pass (the owner's standing rule of
    /// 2026-11-22); the gate that lands it checks it as any other.
    #[arg(long)]
    pub clips_only: bool,
    /// Check only that the card's LOOK AT IT would play, and gate nothing:
    /// --clip is found and its log plays on the game's board and set,
    /// --frames are inside it, and the model as --patch leaves it builds.
    /// Exit 1 names each that failed. gp_run runs it before it shows a
    /// model gate card, and refuses the card when it fails.
    #[arg(long, requires_all = ["patch", "clip", "frames"])]
    pub card_check: bool,
}

/// Where the cards a patch stands on (`--after`) are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StandsOn {
    /// All landed (or gone, so nothing holds the patch), with a line for
    /// each one gone.
    Landed(Vec<String>),
    /// One or more still wait for the person, hold their yes or run: why.
    Waiting(String),
    /// One was refused, failed or ran out: why.
    Refused(String),
}

/// How [`StandsOn::Refused`]'s why begins, and so the line the runner fails
/// such a card with: the card fell with the card it stands on.
pub(crate) const FELL_WITH: &str = "it stands on card ";

/// Where the cards `ids` (asks in the person's home) stand at `now`.
pub(crate) fn stands_on(home: &Path, ids: &[String], now: u64) -> StandsOn {
    use gp_mcp::asks;
    let mut gone = Vec::new();
    let mut waiting = Vec::new();
    // A card replaced by another that holds its change (a pose approval's,
    // mechanic::approve_card) stands for the card that replaced it.
    // Each by its id or its short id (gp_mcp::asks::resolve).
    let mut todo: Vec<String> = ids
        .iter()
        .rev()
        .map(|i| asks::resolve_or(home, i))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(id) = todo.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let id = &id;
        let Some(a) = asks::read(home, id) else {
            gone.push(format!(
                "card {id} it stands on is gone, so nothing holds it back"
            ));
            continue;
        };
        let what = crate::serve::runner::card_what(&a);
        let ran = a["ran"]["state"].as_str();
        match (a["state"].as_str(), ran) {
            (Some("replaced"), _) => match a["replaced_by"].as_str() {
                Some(by) => todo.push(by.to_owned()),
                // Taken back by a card being made now.
                None => waiting.push(format!("{id} ({what})")),
            },
            (_, Some("landed" | "passed")) => {}
            (Some("used"), None) => {}
            (_, Some("failed")) => {
                return StandsOn::Refused(format!(
                    "{FELL_WITH}{id} ({what}), which failed: make the change again on main"
                ));
            }
            (Some("no"), _) => {
                return StandsOn::Refused(format!(
                    "{FELL_WITH}{id} ({what}), which the person said NO to: make the change again on main"
                ));
            }
            _ if asks::is_open(&a, now) || asks::is_yes(&a, now) => {
                waiting.push(format!("{id} ({what})"));
            }
            (Some("running"), _) => waiting.push(format!("{id} ({what})")),
            _ => {
                return StandsOn::Refused(format!(
                    "{FELL_WITH}{id} ({what}), which ran out with no answer: make the change again on main"
                ));
            }
        }
    }
    if waiting.is_empty() {
        StandsOn::Landed(gone)
    } else {
        StandsOn::Waiting(format!(
            "it stands on {} not landed yet: {}",
            if waiting.len() == 1 {
                "a card"
            } else {
                "cards"
            },
            waiting.join(", ")
        ))
    }
}

/// What every try reads.
struct Ctx {
    repo: PathBuf,
    /// The game's folder inside the repo.
    rel: PathBuf,
    /// A working copy the private git follows, for what a landing writes
    /// back to it.
    copy: Option<PathBuf>,
    /// The gate's worktree.
    tree: PathBuf,
    home: PathBuf,
    onto: String,
    run: String,
    /// Paths with `home` the gate's, so its runs stay out of the person's.
    paths: Paths,
    /// `gp game kit` output for this run.
    kit: PathBuf,
    kit_hash: String,
    /// A dry run's base when its patch stands on cards not landed yet
    /// (`--after`): the commit their own dry runs passed with, on top of
    /// the tip. The patch is applied and scored there, and its pass names
    /// that commit as its tip, so once those cards land (each a move of
    /// the branch to its dry run's commit) this one lands the same way,
    /// with no scoring again.
    stack_on: Option<String>,
}

/// `Err` with git's own words.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .with_context(|| format!("git {} in {} didn't run", args.join(" "), dir.display()))?;
    if !o.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// The gp file this gate runs, its links followed, found once: every gp
/// the gate starts is this one, so a gate running while the tool gate
/// publishes a new gp (moving `$GP_HOME/bin/gp`) finishes on the gp it
/// started on. A published build is kept for the next eight publishes.
pub(crate) fn this_gp() -> Result<PathBuf> {
    static GP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    if let Some(p) = GP.get() {
        return Ok(p.clone());
    }
    let exe = std::env::current_exe()?;
    let p = fs::canonicalize(&exe).unwrap_or(exe);
    Ok(GP.get_or_init(|| p).clone())
}

/// `gp` itself as a command, with the gate's home as its $GP_HOME.
fn self_cmd(c: &Path) -> Result<Command> {
    let mut cmd = Command::new(this_gp()?);
    cmd.env("GP_HOME", c);
    Ok(cmd)
}

/// The module for the game in folder `game`, built once for its hook code
/// and the kit; `None` for a game with no hooks.
fn module_at(c: &Ctx, game: &Path, lines: &mut Vec<String>) -> Result<Option<PathBuf>> {
    let Some(ext) = crate::package::hook_code(game)? else {
        return Ok(None);
    };
    let key = blake3::hash(format!("{ext}\n{}", c.kit_hash).as_bytes()).to_hex();
    let out = c.home.join("modules").join(format!("{key}.wasm"));
    if out.is_file() {
        lines.push(format!("module for hook code {} reused", &ext[..12]));
        return Ok(Some(out));
    }
    fs::create_dir_all(out.parent().expect("a parent"))?;
    let started = std::time::Instant::now();
    let tmp = out.with_extension("tmp");
    let o = self_cmd(&c.home)?
        .args(["game", "build"])
        .arg(game)
        .arg("--kit")
        .arg(&c.kit)
        .arg("-o")
        .arg(&tmp)
        .output()?;
    if !o.status.success() {
        bail!(
            "gp game build: {}{}",
            String::from_utf8_lossy(&o.stdout).trim(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    fs::rename(&tmp, &out)?;
    lines.push(format!(
        "module built for hook code {} in {} s",
        &ext[..12],
        started.elapsed().as_secs()
    ));
    Ok(Some(out))
}

/// The lifted assets for the game in `game`, by its asset map: a patch that
/// changes the map changes the lift.
fn assets_for(c: &Ctx, game: &Path, rom: &[u8]) -> Result<PathBuf> {
    let (_, map) = crate::corpus_score::asset_map(game, rom)?;
    let out = c
        .home
        .join("assets")
        .join(blake3::hash(map.as_bytes()).to_hex().as_str());
    lift_into(game, rom, &out)?;
    Ok(out)
}

/// The lines saying which clips a corpus score ran a second time because
/// the first try couldn't make or score them, and how each went (`reran`
/// in gp corpus score's JSON). None when it ran none again.
pub(crate) fn reran_lines(v: &Value, side: &str) -> Vec<String> {
    let Some(all) = v["reran"].as_array().filter(|a| !a.is_empty()) else {
        return Vec::new();
    };
    let mut out = vec![format!(
        "{side}: {} clips couldn't be made or scored at first and were run once more:",
        all.len()
    )];
    for r in all {
        let (id, first) = (
            r["id"].as_str().unwrap_or(""),
            r["first"].as_str().unwrap_or(""),
        );
        out.push(if r["ok"] == true {
            format!("  {id}: made and scored the second time (the first try: {first})")
        } else {
            format!(
                "  {id}: failed again: {} (the first try: {first})",
                r["error"].as_str().unwrap_or("")
            )
        });
    }
    out
}

/// How many scoring passes this gate made (each a `score NAME` step).
static SCORES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The model gate's steps: one JSON line per step, as the tool gate's
/// (`<gate home>/tool/steps.jsonl`). Its watch and gp loop health read it.
pub(crate) fn steps_file(home: &Path) -> PathBuf {
    home.join("steps.jsonl")
}

/// A score's rows, in the corpus's order, and the file holding its whole
/// JSON. The clips it ran a second time are said in `lines`.
#[allow(clippy::too_many_arguments)]
fn score(
    c: &Ctx,
    game: &Path,
    module: Option<&Path>,
    assets: &Path,
    reuse: Option<&Path>,
    remeasure: bool,
    name: &str,
    lines: &mut Vec<String>,
) -> Result<(Rows, PathBuf)> {
    let cmd = CorpusCmd::Score {
        game: game.to_owned(),
        run: c.run.clone(),
        module: module.map(Path::to_owned),
        model: None,
        assets: Some(assets.to_owned()),
        rom: None,
        only: Vec::new(),
        reuse: reuse.map(Path::to_owned),
        impact: false,
        stop_at_worse: false,
        write: None,
        remeasure: remeasure.then(|| game.to_owned()),
    };
    let t = std::time::Instant::now();
    let o = crate::corpus_score::run(&cmd, &c.paths);
    // One line per scoring pass: the count of these is what a landing
    // after a passing dry run, or a lock alone, must keep at none.
    let clips = o
        .as_ref()
        .ok()
        .and_then(|o| rows_of(&o.json))
        .map_or(0, |r| r.len());
    SCORES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::gate_hold::step(
        &format!("score {name}"),
        t.elapsed().as_secs_f64(),
        o.is_ok(),
        json!({"score": true, "clips": clips}),
    );
    let o = o?;
    lines.extend(reran_lines(&o.json, name));
    let dir = c.home.join("scores");
    fs::create_dir_all(&dir)?;
    let f = dir.join(format!("{name}-{}.json", c.run));
    fs::write(&f, serde_json::to_vec(&o.json)?)?;
    let rows = rows_of(&o.json).context("gp corpus score's record has no clips")?;
    Ok((rows, f))
}

/// The rows of a `gp corpus score` JSON, None when it has no clips.
fn rows_of(v: &Value) -> Option<Rows> {
    let clips = v["record"]["predicate"]["clips"].as_array()?;
    Some(
        clips
            .iter()
            .map(|v| (v["id"].as_str().unwrap_or("").to_owned(), Row::of(v)))
            .collect(),
    )
}

/// A dry run's pass, kept so the gate after the person's YES lands it
/// without scoring again (row workers-start-from-a-warm-build, the model
/// gate's counterpart of the tool gate's checks-run-once): the same patch
/// (its bytes, message and author, its --removes and --replaces), for the
/// same game and branch, passed on the same tip with the same gp and game
/// kit. Its commit stays in the repo's objects, on top of the tip, so
/// landing it gives what the gate would land. One file per patch in
/// `<gate home>/passed/`, used once.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DryPass {
    pub tip: String,
    pub gp: String,
    pub kit_hash: String,
    /// The commit the dry run made on the tip, which a landing moves to.
    pub commit: String,
    pub at: String,
    /// Whether its commit holds curves measured again.
    pub remeasured: bool,
    /// The regressions the dry run let pass, with their reasons.
    #[serde(default)]
    pub tolerated: Vec<String>,
}

/// What a patch's pass is kept by: the BLAKE3 of all that makes its
/// commit and verdict, but the tip, the gp and the kit (in [`DryPass`]).
fn pass_key(item: &Item, rel: &str, onto: &str) -> Option<String> {
    let diff = fs::read(&item.patch.diff).ok()?;
    let mut h = blake3::Hasher::new();
    let words = [
        rel.to_owned(),
        onto.to_owned(),
        item.message.clone().unwrap_or_default(),
        item.patch.message.clone().unwrap_or_default(),
        item.patch.author.clone().unwrap_or_default(),
        item.patch.date.clone().unwrap_or_default(),
        item.removes.join("\n"),
        item.replaces.join("\n"),
        item.unseen.join("\n"),
    ];
    for w in &words {
        h.update(&(w.len() as u64).to_le_bytes());
        h.update(w.as_bytes());
    }
    h.update(&diff);
    Some(h.finalize().to_hex()[..32].to_owned())
}

fn pass_file(home: &Path, key: &str) -> PathBuf {
    home.join("passed").join(format!("{key}.json"))
}

/// The gp this gate runs as a pass names it: its path with its size and
/// time, so a gp built again in place isn't taken for the one that passed.
fn gp_mark(gp: &Path) -> String {
    let m = fs::metadata(gp).ok();
    format!(
        "{} {} {}",
        gp.display(),
        m.as_ref().map_or(0, |m| m.len()),
        m.and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis())
    )
}

/// Why `kept` can't be landed as it is on `tip` with `gp` and `kit_hash`,
/// None when it can: the same tip, gp and kit, and its commit is in the
/// repo on top of the tip.
fn pass_differs(
    repo: &Path,
    kept: &DryPass,
    tip: &str,
    gp: &str,
    kit_hash: &str,
) -> Option<String> {
    if kept.tip != tip {
        return Some(format!(
            "the tip moved since ({} then, {} now)",
            short(&kept.tip),
            short(tip)
        ));
    }
    // The gp that ran the dry run isn't asked to be this one: a tool
    // landing publishes a new gp many times a day, and that voided every
    // waiting pass. The kit's hash names the code a score is made with.
    let _ = gp;
    if kept.kit_hash != kit_hash {
        return Some("the game kit changed since".into());
    }
    let commit = format!("{}^{{commit}}", kept.commit);
    if git(repo, &["cat-file", "-e", &commit]).is_err() {
        return Some("its commit is gone".into());
    }
    // The patch's commit, and one of curves measured again on it when the
    // dry run made one: either way on top of the tip.
    match git(repo, &["merge-base", "--is-ancestor", tip, &kept.commit]) {
        Ok(_) if kept.commit != tip => None,
        _ => Some("its commit isn't on the tip".into()),
    }
}

fn short(s: &str) -> &str {
    &s[..s.len().min(12)]
}

/// The scores a kept pass was made with: `KEY.tip.json` and `KEY.new.json`
/// beside its file.
fn pass_scores(f: &Path) -> (PathBuf, PathBuf) {
    (f.with_extension("tip.json"), f.with_extension("new.json"))
}

/// Keeps a dry run's pass of `item` on `tip` ([`DryPass`]), with the tip's
/// score and its own for the status a landing writes.
fn keep_pass(
    c: &Ctx,
    item: &Item,
    tip: &str,
    end: &State,
    tip_json: Option<&Path>,
    tolerated: Vec<String>,
) {
    let Some(key) = pass_key(item, &c.rel.to_string_lossy(), &c.onto) else {
        return;
    };
    let Ok(gp) = this_gp() else {
        return;
    };
    let kept = DryPass {
        tip: tip.to_owned(),
        gp: gp_mark(&gp),
        kit_hash: c.kit_hash.clone(),
        commit: end.commit.clone(),
        at: crate::open::now_rfc3339(),
        remeasured: end.remeasured,
        tolerated,
    };
    let f = pass_file(&c.home, &key);
    let (tip_file, new_file) = pass_scores(&f);
    if fs::create_dir_all(f.parent().unwrap_or(&c.home)).is_err() {
        return;
    }
    for (from, to) in [(tip_json, &tip_file), (Some(end.json.as_path()), &new_file)] {
        match from.filter(|p| p.is_file()) {
            Some(p) => {
                let _ = fs::copy(p, to);
            }
            None => {
                let _ = fs::remove_file(to);
            }
        }
    }
    if let Ok(b) = serde_json::to_vec(&kept) {
        let _ = fs::write(&f, b);
    }
    // Its commit's score, for a dry run stacked on it (`--after`), whose
    // tip that commit is.
    if !end.remeasured {
        keep_tip_file(c, &end.commit, &end.json, &end.rows);
    }
    // And by its patch's bytes, for a dry run stacked on it (`--after`),
    // with the same scores beside it, which the runner reads to see the
    // patch measured closer (passed_closer).
    if let Some(by) = pass_by_diff(&c.home, &item.patch.diff)
        && let Ok(b) = serde_json::to_vec(&kept)
    {
        let (by_tip, by_new) = pass_scores(&by);
        for (from, to) in [(&tip_file, &by_tip), (&new_file, &by_new)] {
            if fs::copy(from, to).is_err() {
                let _ = fs::remove_file(to);
            }
        }
        let _ = fs::write(by, b);
    }
}

/// A commit's score, kept for the next gate that finds it the tip
/// (docs/gate.md, "The tip's score, kept"): `<gate home>/tips/KEY.json`,
/// KEY the BLAKE3 of the game, the commit and the game kit's hash. A clip's
/// own score is cached by the model's whole text, and a patch's score keeps
/// the earlier rows of the clips its change can't move, so a landed commit
/// had no clip of its own cached: the first gate after a landing scored
/// every clip of the new tip again (86 clips in 514.7 s on 2026-11-23), the
/// tree its landing had just scored.
fn tip_file(c: &Ctx, commit: &str) -> PathBuf {
    let mut h = blake3::Hasher::new();
    for w in [&*c.rel.to_string_lossy(), commit, &c.kit_hash] {
        h.update(&(w.len() as u64).to_le_bytes());
        h.update(w.as_bytes());
    }
    c.home
        .join("tips")
        .join(format!("{}.json", &h.finalize().to_hex()[..32]))
}

/// How many commits' scores stay kept in `tips/`: the newest.
const TIPS_KEPT: usize = 32;

/// Keeps `json`, the score of `commit` with `rows`, for the next gate on it
/// ([`tip_file`]). A score with a clip that couldn't be made or scored isn't
/// kept: the next gate scores that tip again.
fn keep_tip(c: &Ctx, commit: &str, json: &[u8], rows: &Rows) {
    if commit.is_empty() || rows.is_empty() || rows.iter().any(|(_, r)| r.error.is_some()) {
        return;
    }
    let f = tip_file(c, commit);
    let Some(dir) = f.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    // Whole or not at all: written beside it and renamed over it.
    let tmp = f.with_extension(format!("tmp-{}", std::process::id()));
    if fs::write(&tmp, json).is_err() || fs::rename(&tmp, &f).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    let mut all: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, p) in all.into_iter().skip(TIPS_KEPT) {
        let _ = fs::remove_file(p);
    }
}

/// [`keep_tip`] from a score's file.
fn keep_tip_file(c: &Ctx, commit: &str, json: &Path, rows: &Rows) {
    if let Ok(b) = fs::read(json) {
        keep_tip(c, commit, &b, rows);
    }
}

/// The kept score of `commit` ([`tip_file`]): its rows and its bytes. None
/// when none is kept for this game, commit and kit.
fn kept_tip(c: &Ctx, commit: &str) -> Option<(Rows, Vec<u8>)> {
    let b = fs::read(tip_file(c, commit)).ok()?;
    let v: Value = serde_json::from_slice(&b).ok()?;
    let rows = rows_of(&v).filter(|r| !r.is_empty())?;
    Some((rows, b))
}

/// A package scan's baseline: the files of its needs-rewrite items by
/// count ([`rewrites`]) and its exit. All a try reads of the tip's scan.
type ScanBase = (BTreeMap<String, u64>, u8);

/// All that decides a package scan of a game's folder in the gate's tree.
/// The scan is a function of these alone (package/scan.rs reads the
/// folder, the ROMs found for the hashes its package names, the module
/// given, and no flag, variable or file outside the folder as the gate
/// calls it), so a scan kept under them is the scan that would be made
/// again. Each part is here because the scan's result can change with it:
struct ScanKey {
    /// The game's folder in the repo: two games have two scans.
    rel: String,
    /// The commit the tree is at: every tracked file of the folder.
    commit: String,
    /// What is on disk in the folder, each file's path and size
    /// ([`folder_mark`]). A commit doesn't say this: a picture kept in Git
    /// LFS is its pointer, a few lines of text, until LFS writes the
    /// picture, and the scan reads the file as it is.
    files: String,
    /// The rules the gp that scans goes by
    /// (`crate::package::scan::rules_mark`): the number of the scan's rules
    /// and the hash of the scan's own code. It was the gp file's path, size
    /// and time, which every tool landing changes whatever it touches, so
    /// each one threw every kept scan away and the next game landing
    /// scanned its tip again (GitHub issue 103).
    rules: String,
    /// The module compared with the ROMs, by its file's name, which is the
    /// hash of its hook code and kit ([`module_at`]); empty for none.
    module: String,
    /// Each ROM compared with, by the hash its package names it with and
    /// the hash of its bytes, sorted. A ROM added to the machine later is
    /// one more compared, and its items are new.
    roms: Vec<String>,
}

impl ScanKey {
    fn text(&self) -> String {
        let mut out = String::new();
        for part in [
            &self.rel,
            &self.commit,
            &self.files,
            &self.rules,
            &self.module,
            &self.roms.join(","),
        ] {
            out.push_str(&format!("{}:{part}\n", part.len()));
        }
        out
    }
}

/// Where the scan of `key` is kept: `<gate home>/scans/HASH.json`, beside
/// the kept scores (`tips/`).
fn scan_file(home: &Path, key: &ScanKey) -> PathBuf {
    let h = blake3::hash(key.text().as_bytes()).to_hex();
    home.join("scans").join(format!("{}.json", &h[..32]))
}

/// How many scans stay kept in `scans/`: the newest.
const SCANS_KEPT: usize = 32;

/// Keeps a scan's baseline under its key, for the next gate whose tip is
/// that commit ([`kept_scan`]). On 2026-12-01 each model gate scanned the
/// tip's folder for about 105 s to learn what the gate before it had just
/// learned of the same tree (GitHub issue 12). Whole or not at all:
/// written beside the file and renamed over it.
fn keep_scan(home: &Path, key: &ScanKey, base: &ScanBase) {
    let f = scan_file(home, key);
    let Some(dir) = f.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let v = json!({
        "key": key.text(),
        "commit": key.commit,
        "at": crate::open::now_rfc3339(),
        "rewrites": base.0,
        "exit": base.1,
    });
    let tmp = f.with_extension(format!("tmp-{}", std::process::id()));
    if fs::write(&tmp, v.to_string()).is_err() || fs::rename(&tmp, &f).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    let mut all: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, p) in all.into_iter().skip(SCANS_KEPT) {
        let _ = fs::remove_file(p);
    }
}

/// The kept scan of `key` ([`keep_scan`]). None when none is kept, when the
/// file doesn't read, or when anything in it is not as [`keep_scan`] writes
/// it (the whole key's text, each count a number, the exit a byte): the
/// gate then scans.
fn kept_scan(home: &Path, key: &ScanKey) -> Option<ScanBase> {
    let v: Value = serde_json::from_slice(&fs::read(scan_file(home, key)).ok()?).ok()?;
    (v["key"].as_str()? == key.text()).then_some(())?;
    let mut items = BTreeMap::new();
    for (file, n) in v["rewrites"].as_object()? {
        items.insert(file.clone(), n.as_u64()?);
    }
    Some((items, u8::try_from(v["exit"].as_u64()?).ok()?))
}

/// What is on disk under `dir`, for a scan's key: the hash of each file's
/// path and size, sorted. `.git` and `target` folders are left out, as the
/// scan leaves them out. None when the folder can't be walked.
fn folder_mark(dir: &Path) -> Option<String> {
    let mut all = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).ok()? {
            let e = e.ok()?;
            let kind = e.file_type().ok()?;
            let name = e.file_name();
            if kind.is_dir() {
                if name != ".git" && name != "target" {
                    stack.push(e.path());
                }
                continue;
            }
            let rel = e
                .path()
                .strip_prefix(dir)
                .ok()?
                .to_string_lossy()
                .into_owned();
            // A link is named, never followed.
            let size = if kind.is_symlink() {
                0
            } else {
                e.metadata().ok()?.len()
            };
            all.push(format!("{}:{rel}:{size}\n", rel.len()));
        }
    }
    all.sort();
    Some(blake3::hash(all.concat().as_bytes()).to_hex().to_string())
}

/// Whether a line of `git status --porcelain --ignored` is of a file the
/// scan never reads: an ignored `target` folder or a file inside one.
fn status_line_unread(line: &str) -> bool {
    line.strip_prefix("!! ")
        .is_some_and(|p| p.trim_matches('"').split('/').any(|part| part == "target"))
}

/// The key of a scan of the game in the gate's tree as it stands, with
/// `module`. None, and then no scan is kept or reused, when any part of it
/// can't be said: the folder holds a file its commit doesn't (changed,
/// untracked or ignored, but for `target` folders, which the scan skips),
/// the package or the ROMs don't read, the module has no name.
fn scan_key(c: &Ctx, game: &Path, module: Option<&Path>) -> Option<ScanKey> {
    scan_key_with(c, game, module, crate::package::scan::rules_mark())
}

/// [`scan_key`] with `rules` as the mark of the scan's rules.
fn scan_key_with(c: &Ctx, game: &Path, module: Option<&Path>, rules: &str) -> Option<ScanKey> {
    let rel = c.rel.to_string_lossy().into_owned();
    let commit = git(&c.tree, &["rev-parse", "HEAD"]).ok()?;
    let status = git(&c.tree, &["status", "--porcelain", "--ignored", "--", &rel]).ok()?;
    if status.lines().any(|l| !status_line_unread(l)) {
        return None;
    }
    let module = match module {
        Some(m) => m.file_name()?.to_string_lossy().into_owned(),
        None => String::new(),
    };
    let pkg = crate::package::Package::load(game).ok()?;
    let roms = crate::package::kept::rom_marks(&pkg, &c.paths.roms)?;
    Some(ScanKey {
        rel,
        commit,
        files: folder_mark(game)?,
        rules: rules.to_owned(),
        module,
        roms,
    })
}

/// The tip's scan, for a try to hold its patch to no new needs-rewrite
/// item: the one kept under the tree's key when there is one, else made
/// now (minutes for a game with large pictures) and kept. One `scan tip`
/// step either way; `kept: true` on a kept one, whose time is the reading
/// of the key and the file. This baseline is kept from one gate to the
/// next. The patched tree's scan, the guard on what lands, is never: it is
/// made in every run, once ([`patched_scan`]).
fn tip_scan(c: &Ctx, game: &Path, wasm: &[PathBuf], lines: &mut Vec<String>) -> Result<ScanBase> {
    let t = std::time::Instant::now();
    let key = scan_key(c, game, wasm.first().map(PathBuf::as_path));
    if let Some(key) = &key
        && let Some(base) = kept_scan(&c.home, key)
    {
        crate::gate_hold::step(
            "scan tip",
            t.elapsed().as_secs_f64(),
            true,
            json!({"kept": true}),
        );
        lines.push(format!(
            "the tip's scan kept from {}, read with no scanning",
            short(&key.commit)
        ));
        return Ok(base);
    }
    let scan = crate::gate_hold::timed("scan tip", || {
        crate::package::scan::run(game, &[], wasm, &c.paths)
    })?;
    let base = (rewrites(&scan.json), scan.exit);
    if let Some(key) = &key {
        keep_scan(&c.home, key, &base);
    }
    Ok(base)
}

/// The patched tree's scan, the guard on what lands: one `scan patched`
/// step. The hook has just scanned the game's folder as the patches stage
/// it, when they change a file of the game's package, and kept what it found
/// for this run under the files it read, as git's index names them
/// ([`hook_keeping`]; the scan proves its copy against the index byte for
/// byte, package/kept.rs). When the folder in the gate's tree is those
/// files and nothing more ([`tree_is_its_index`]), and that scan passed by
/// the rules of this gp against the same ROMs, it is this tree's scan and is
/// not made again: only the module, which the hook's scan doesn't have, is
/// compared with the ROMs (`kept: true` on the step; 110 to 140 s of each
/// landing on 2026-12-02, GitHub issue 103). Otherwise the folder is scanned
/// in full, as before: when the hook scanned no such folder (a patch that
/// changes only a theme's own package), when its scan was of other files,
/// and when it can't be said (package/kept.rs `folder_key`). A scan that
/// failed is never read here: the hook refuses its patch before this.
///
/// The key is git's name of the files and not the bytes on disk. It was
/// the bytes at first, and the first landing after it (run 79681 on
/// 2026-12-03) took nothing: the hook's copy had six pictures that the
/// gate's tree held as their Git LFS pointers, left there by a three-way
/// merge. The tree keeps no pointer now (gate_lfs.rs, GitHub issue 127),
/// and the key stays what git calls the files.
fn patched_scan(
    c: &Ctx,
    game: &Path,
    wasm: &[PathBuf],
    lines: &mut Vec<String>,
) -> Result<crate::Outcome> {
    let t = std::time::Instant::now();
    let rel = scan_rel(c);
    let kept = tree_is_its_index(&c.tree, &rel)
        && crate::package::kept::folder_key(&c.tree, &rel, game, &c.paths.roms, scan_asker())
            .is_some_and(|key| crate::package::kept::passed(&folder_scans(&c.home), &key));
    if !kept {
        // The key's reading is in the step's time.
        let scan = crate::package::scan::run(game, &[], wasm, &c.paths);
        crate::gate_hold::step(
            "scan patched",
            t.elapsed().as_secs_f64(),
            scan.is_ok(),
            json!({}),
        );
        return scan;
    }
    let scan = crate::package::scan::run_modules(game, wasm, &c.paths);
    crate::gate_hold::step(
        "scan patched",
        t.elapsed().as_secs_f64(),
        scan.is_ok(),
        json!({"kept": true}),
    );
    if scan.is_ok() {
        lines.push(
            "the patched tree's scan is the hook's, of the same files; only the module is compared again"
                .into(),
        );
    }
    scan
}

/// Where a patch's last dry-run pass is kept by the patch's own bytes:
/// `<gate home>/passed/diff-HASH.json`.
pub(crate) fn pass_by_diff(home: &Path, diff: &Path) -> Option<PathBuf> {
    let b = fs::read(diff).ok()?;
    let h = blake3::hash(&b).to_hex()[..32].to_owned();
    Some(home.join("passed").join(format!("diff-{h}.json")))
}

/// When a dry run of `patch` passed with no regression let pass (its pass
/// kept by the patch's bytes in `gate_home`, [`pass_by_diff`]), else why
/// not: what lets the runner say yes to a `--clips-only` card itself.
pub(crate) fn passed_clean(gate_home: &Path, patch: &Path) -> std::result::Result<String, String> {
    let f = pass_by_diff(gate_home, patch).ok_or("its patch can't be read")?;
    let kept: DryPass = fs::read(&f)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("no dry run of its patch passed")?;
    if !kept.tolerated.is_empty() {
        return Err(format!(
            "its dry run let {} regression{} pass",
            kept.tolerated.len(),
            if kept.tolerated.len() == 1 { "" } else { "s" }
        ));
    }
    Ok(kept.at)
}

/// When a dry run of `patch` passed clean ([`passed_clean`]) and its score
/// was closer to the original than the tip's (the two kept beside its pass,
/// [`pass_scores`]), with the clips it brought closer, else why not: what
/// lets the runner say yes to a fix card itself (runner-yes-when-closer).
/// Its pass held every look the owner approved too, since a dry run that
/// draws one further from the original fails.
pub(crate) fn passed_closer(
    gate_home: &Path,
    patch: &Path,
) -> std::result::Result<(String, Vec<String>), String> {
    let at = passed_clean(gate_home, patch)?;
    let f = pass_by_diff(gate_home, patch).ok_or("its patch can't be read")?;
    let (tip, new) = pass_scores(&f);
    let read = |p: &Path| {
        fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| rows_of(&v))
            .filter(|r| !r.is_empty())
    };
    let (Some(tip), Some(new)) = (read(&tip), read(&new)) else {
        return Err("its dry run kept no scores to compare".into());
    };
    if let Some((_, w)) = worse_each(&tip, &new).into_iter().next() {
        return Err(format!("its dry run scored a clip worse ({w})"));
    }
    // Further in any way the gate lets pass (a clip short of its bars
    // losing frames together) is no fix measured closer either.
    if let Some(id) = closer_each(&new, &tip).into_iter().next() {
        return Err(format!("its dry run scored {id} further from the original"));
    }
    let closer = closer_each(&tip, &new);
    if closer.is_empty() {
        return Err("its dry run scored no clip closer to the original".into());
    }
    Ok((at, closer))
}

/// Every clip `new` holds closer to the original than `base`, by ID: one
/// that scores now and couldn't before, or that has more frames together
/// over as many frames or a longer stretch together, and isn't worse
/// otherwise. A clip only one of them has is never closer.
pub(crate) fn closer_each(base: &Rows, new: &Rows) -> Vec<String> {
    let longest = |r: &Row| r.longest.unwrap_or(0);
    base.iter()
        .filter_map(|(id, b)| {
            let (_, n) = new.iter().find(|(i, _)| i == id)?;
            let closer = match (&b.error, &n.error) {
                (Some(_), None) => true,
                (None, None) => {
                    let together = n.frames == b.frames && n.together > b.together;
                    let fewer = n.frames == b.frames && n.together < b.together;
                    (together || longest(n) > longest(b)) && !fewer && longest(n) >= longest(b)
                }
                _ => false,
            };
            (closer && clip_worse(id, b, n).is_none()).then(|| id.clone())
        })
        .collect()
}

/// The commit a dry run of a patch made on cards `after` (asks' ids, in
/// the order they were made) is stacked on: the newest of their dry runs'
/// commits, when every one of them has a pass kept, each sits on the one
/// before, and the first sits on `tip`. None, with why, when the stack
/// isn't whole: the dry run then runs on the tip as before.
pub(crate) fn stack_base(
    repo: &Path,
    gate_home: &Path,
    asks_home: &Path,
    after: &[String],
    tip: &str,
) -> std::result::Result<Option<String>, String> {
    let mut below = tip.to_owned();
    let mut top = None;
    for id in after {
        let id = &gp_mcp::asks::resolve_or(asks_home, id);
        let Some(ask) = gp_mcp::asks::read(asks_home, id) else {
            return Err(format!("card {id} isn't on file"));
        };
        // A card that landed is in the tip already.
        if ask["state"] == json!("used") && ask["ran"]["state"] != json!("failed") {
            continue;
        }
        let argv: Vec<&str> = ask["argv"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let Some(patch) = argv
            .iter()
            .position(|w| *w == "--patch")
            .and_then(|i| argv.get(i + 1))
        else {
            return Err(format!("card {id} names no patch"));
        };
        let kept: Option<DryPass> = pass_by_diff(gate_home, Path::new(patch))
            .and_then(|f| fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok());
        let Some(kept) = kept else {
            return Err(format!("card {id}'s dry run kept no pass"));
        };
        if kept.tip != below {
            return Err(format!(
                "card {id}'s dry run passed on {}, not on {}",
                short(&kept.tip),
                short(&below)
            ));
        }
        let commit = format!("{}^{{commit}}", kept.commit);
        if git(repo, &["cat-file", "-e", &commit]).is_err() {
            return Err(format!("card {id}'s commit is gone"));
        }
        below = kept.commit.clone();
        top = Some(kept.commit);
    }
    Ok(top)
}

/// The gate after the person's YES, for a patch whose dry run passed on
/// this very tip with this gp and kit ([`DryPass`]): the dry run's commit
/// lands, with no scoring again. None, with why in `lines` when a pass was
/// kept, when it can't: the gate then runs whole. A pass is used once.
fn reuse_pass(c: &Ctx, item: &Item, tip: &str, lines: &mut Vec<String>) -> Option<Outcome> {
    let key = pass_key(item, &c.rel.to_string_lossy(), &c.onto)?;
    let f = pass_file(&c.home, &key);
    let kept: DryPass = serde_json::from_slice(&fs::read(&f).ok()?).ok()?;
    let (tip_file, new_file) = pass_scores(&f);
    let by_diff = pass_by_diff(&c.home, &item.patch.diff);
    let forget = || {
        for p in [&f, &tip_file, &new_file] {
            let _ = fs::remove_file(p);
        }
        if let Some(p) = &by_diff {
            let (t, n) = pass_scores(p);
            for p in [p, &t, &n] {
                let _ = fs::remove_file(p);
            }
        }
    };
    let gp = gp_mark(&this_gp().ok()?);
    if let Some(why) = pass_differs(&c.repo, &kept, tip, &gp, &c.kit_hash) {
        lines.push(format!(
            "its dry run passed at {}, but {why}: scored again",
            kept.at
        ));
        forget();
        return None;
    }
    if let Err((why, _)) =
        crate::gate_hold::timed("land reused", || land(&c.repo, &c.onto, tip, &kept.commit))
    {
        lines.push(format!(
            "its dry run's commit {} didn't land ({why}): scored again",
            short(&kept.commit)
        ));
        forget();
        return None;
    }
    lines.push(format!(
        "its dry run passed on this tip at {} with this gp and kit: its commit {} landed with no scoring again",
        kept.at,
        short(&kept.commit)
    ));
    let read = |p: &Path| {
        fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| rows_of(&v))
            .unwrap_or_default()
    };
    let (tip_rows, new_rows) = (read(&tip_file), read(&new_file));
    if !tip_rows.is_empty() && !new_rows.is_empty() {
        lines.push(status_line(c, &kept.commit, &tip_rows, &new_rows));
    }
    // The landed commit is the next gate's tip, and this is its score.
    if !kept.remeasured {
        keep_tip_file(c, &kept.commit, &new_file, &new_rows);
    }
    forget();
    let line = format!("PASS: landed {} on {}", kept.commit, c.onto);
    let mut all = lines.clone();
    all.push(line);
    Some(Outcome {
        json: json!({
            "verdict": "PASS",
            "commit": kept.commit,
            "landed": kept.commit,
            "tip": tip,
            "batch": 1,
            "dry_run_reused": kept.at,
            "tolerated": kept.tolerated,
            "lines": all,
        }),
        text: all.join("\n"),
        exit: 0,
    })
}

/// A dry run of a patch whose dry run passed already on this very tip with
/// this kit ([`DryPass`]): that pass is its verdict, with no scoring again
/// (row dry-runs-dont-wait-behind-the-gate-lock: two workers of one row
/// stood in line for `gate.lock` with the same patch file, and the second
/// scored the same tree again). The pass stays kept for the landing. None
/// when no pass is kept or it doesn't hold here: the dry run then runs
/// whole. A failed dry run keeps nothing, so its patch runs again.
fn join_pass(c: &Ctx, item: &Item, tip: &str, lines: &mut Vec<String>) -> Option<Outcome> {
    let key = pass_key(item, &c.rel.to_string_lossy(), &c.onto)?;
    let f = pass_file(&c.home, &key);
    let kept: DryPass = serde_json::from_slice(&fs::read(&f).ok()?).ok()?;
    let gp = gp_mark(&this_gp().ok()?);
    if pass_differs(&c.repo, &kept, tip, &gp, &c.kit_hash).is_some() {
        return None;
    }
    let (tip_file, _) = pass_scores(&f);
    lines.push(format!(
        "a dry run of this same patch passed on this tip at {} with this kit: its pass (commit {}) is this one's, with no scoring again",
        kept.at,
        short(&kept.commit)
    ));
    lines.extend(kept.tolerated.iter().map(|t| format!("{TOLERATED}{t}")));
    let mut all = lines.clone();
    all.push("--dry-run: PASS, nothing lands".into());
    Some(Outcome {
        json: json!({
            "verdict": "PASS",
            "commit": kept.commit,
            "tip": tip,
            "tip_score": tip_file.is_file().then_some(tip_file),
            "batch": 1,
            "dry_run_joined": kept.at,
            "tolerated": kept.tolerated,
            "lines": all,
        }),
        text: all.join("\n"),
        exit: 0,
    })
}

/// The files of the package scan's needs-rewrite items, by count.
fn rewrites(v: &Value) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for part in v["parts"].as_array().into_iter().flatten() {
        for f in part["files"].as_array().into_iter().flatten() {
            let n = f["rewrite"].as_u64().unwrap_or(0);
            if n > 0 {
                out.insert(f["file"].as_str().unwrap_or("").to_owned(), n);
            }
        }
    }
    out
}

/// The tree at `commit`, clean, with each picture kept in Git LFS written
/// as the picture: a pointer an earlier merge left in the tree, which git
/// calls clean and no checkout writes again, is written from the LFS store
/// here, and one that can't be is an error (gate_lfs.rs, GitHub issue 127).
pub(crate) fn checkout(repo: &Path, tree: &Path, commit: &str) -> Result<()> {
    if tree.join(".git").exists() {
        let _ = git(tree, &["am", "--abort"]);
        let _ = git(tree, &["reset", "-q", "--hard"]);
        git(tree, &["checkout", "--detach", "--force", commit])?;
        // The gate's own tree: what an earlier patch added goes, in the
        // template or in gp's code.
        git(tree, &["clean", "-fdq"])?;
    } else {
        git(repo, &["worktree", "prune"])?;
        git(
            repo,
            &[
                "worktree",
                "add",
                "--detach",
                &tree.to_string_lossy(),
                commit,
            ],
        )?;
    }
    crate::gate_lfs::pictures(tree).map_err(anyhow::Error::msg)?;
    Ok(())
}

/// The tree back to its last commit, so a refused patch's files don't stay
/// on disk until the next gate. A pointer a refused three-way merge wrote
/// where a picture was is written as the picture again (gate_lfs.rs).
pub(crate) fn clean(tree: &Path) {
    let _ = git(tree, &["reset", "-q", "--hard"]);
    let _ = git(tree, &["clean", "-fdq"]);
    let _ = crate::gate_lfs::pictures(tree);
}

/// What stopped a gate for a cause outside its patch: git's lock in the
/// gate's tree, a checkout with uncommitted edits to the patch's files, a
/// landing git refused, a tip that kept moving. The gate's FAIL says so
/// (`not_the_patch` in its JSON) and gp serve's runner puts the person's
/// yes back and runs it again (docs/gate.md, "A yes kept"); only a failed
/// check or a patch that doesn't apply uses the yes.
#[derive(Debug)]
pub(crate) struct NotThePatch {
    pub phase: &'static str,
    pub why: String,
}

impl std::fmt::Display for NotThePatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.why)
    }
}

impl std::error::Error for NotThePatch {}

/// The phases of a FAIL whose cause is outside the patch: `ready` (it
/// can't land now: [`can_land`]), `checkout`, `land` and `tip`.
pub(crate) const NOT_THE_PATCH: &[&str] = &["ready", "checkout", "land", "tip"];

/// A gate's FAIL for a cause outside its patch, as its outcome.
pub(crate) fn not_the_patch_outcome(n: &NotThePatch) -> Outcome {
    let line = format!("FAIL ({}): {}", n.phase, n.why);
    Outcome {
        json: json!({"verdict": "FAIL", "phase": n.phase, "why": n.why,
            "not_the_patch": true, "lines": [line]}),
        text: line,
        exit: 1,
    }
}

/// A gate's result with an error it stopped on for a cause outside its
/// patch ([`NotThePatch`]) made its FAIL outcome; any other as it was.
pub(crate) fn kept_yes(r: Result<Outcome>) -> Result<Outcome> {
    match r {
        Err(e) => match e.downcast_ref::<NotThePatch>() {
            Some(n) => Ok(not_the_patch_outcome(n)),
            None => Err(e),
        },
        ok => ok,
    }
}

/// `checkout`, its failure one outside the patch: the tree was reset and
/// checked out before anything of the patch's was in it.
pub(crate) fn checkout_for_patch(repo: &Path, tree: &Path, commit: &str) -> Result<()> {
    checkout(repo, tree, commit).map_err(|e| {
        anyhow::Error::new(NotThePatch {
            phase: "checkout",
            why: format!(
                "the gate's tree {} couldn't be checked out: {e:#}",
                tree.display()
            ),
        })
    })
}

/// The worktree of `repo` where branch `onto` is checked out, if any.
pub(crate) fn checked_out_at(repo: &Path, onto: &str) -> Result<Option<PathBuf>> {
    let porcelain = git(repo, &["worktree", "list", "--porcelain"])?;
    let mut at: Option<PathBuf> = None;
    let mut cur: Option<PathBuf> = None;
    for l in porcelain.lines() {
        if let Some(p) = l.strip_prefix("worktree ") {
            cur = Some(PathBuf::from(p));
        } else if l == format!("branch refs/heads/{onto}") {
            at = cur.clone();
        }
    }
    Ok(at)
}

/// The files a patch file changes, by `git apply --numstat`.
pub(crate) fn patch_files(repo: &Path, diff: &Path) -> Vec<String> {
    git(repo, &["apply", "--numstat", &diff.to_string_lossy()])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split('\t').nth(2).map(str::to_owned))
        .collect()
}

/// What patch files write, file by file: each file's blob id after the
/// patch, as its `index OLD..NEW` line gives it (often abbreviated). A file
/// the patch takes away has none.
pub(crate) fn patch_blobs<'a>(
    diffs: impl IntoIterator<Item = &'a Path>,
) -> BTreeMap<String, String> {
    let mut made = BTreeMap::new();
    for diff in diffs {
        let text = fs::read(diff).unwrap_or_default();
        let mut cur: Option<String> = None;
        for l in String::from_utf8_lossy(&text).lines() {
            if let Some(rest) = l.strip_prefix("diff --git a/") {
                cur = rest.split_once(" b/").map(|(_, b)| b.to_owned());
            } else if let Some(ids) = l.strip_prefix("index ")
                && let Some(f) = cur.take()
            {
                let new = ids
                    .split_whitespace()
                    .next()
                    .and_then(|r| r.split_once(".."))
                    .map(|(_, n)| n);
                match new.filter(|n| !n.is_empty() && n.bytes().any(|b| b != b'0')) {
                    Some(n) => made.insert(f, n.to_owned()),
                    None => made.remove(&f),
                };
            }
        }
    }
    made
}

/// Whether the gate can use a yes now, before it touches its tree: Err
/// with why when git's `index.lock` is in the gate's `tree` (another git,
/// or a gate of another gp, works there), or, for a run that lands, when
/// the checkout where `onto` is checked out has uncommitted changes to
/// one of `files`, which its `git merge --ff-only` would refuse (issue
/// 45). An uncommitted file that is already what the patch writes
/// (`made`, [`patch_blobs`]) is not in the way: [`land`] takes it out just
/// before the merge writes the same bytes (row
/// trouble-card-failed-in-the-last-hour-users-alex-dbc1fc). A patch that
/// doesn't apply is the gate's own check, after this.
pub(crate) fn can_land(
    repo: &Path,
    tree: &Path,
    onto: &str,
    files: &[String],
    made: &BTreeMap<String, String>,
    lands: bool,
) -> std::result::Result<(), NotThePatch> {
    let ready = |why: String| NotThePatch {
        phase: "ready",
        why,
    };
    if tree.join(".git").exists() {
        let lock = git(
            tree,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-path",
                "index.lock",
            ],
        )
        .map(PathBuf::from);
        if let Ok(lock) = lock
            && lock.exists()
        {
            return Err(ready(format!(
                "git's {} is there: another git, or a gate of another gp, works in the gate's tree {}",
                lock.display(),
                tree.display()
            )));
        }
    }
    match lands
        .then(|| checkout_in_the_way(repo, onto, files, made))
        .flatten()
    {
        Some(why) => Err(ready(why)),
        None => Ok(()),
    }
}

/// What a dry run says first when its landing would stop at `ready` on
/// the checkout as it is now: the checkout where `onto` is checked out
/// has uncommitted changes to one of `files` that aren't what the patch
/// writes (`made`). The dry run goes on (they may be gone by the YES), and
/// the worker hears of it before the scoring.
pub(crate) fn landing_note(
    repo: &Path,
    onto: &str,
    files: &[String],
    made: &BTreeMap<String, String>,
) -> Option<String> {
    checkout_in_the_way(repo, onto, files, made).map(|why| {
        format!("note: {why}; its landing waits, keeping the YES and this dry run's pass, until they are committed or taken out of that checkout")
    })
}

/// The files of `files` the checkout `at` has uncommitted: changed against
/// HEAD, staged or not, and those there untracked, which a merge would
/// refuse to overwrite.
fn uncommitted(at: &Path, files: &[String]) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    let mut changed = vec!["diff", "HEAD", "--name-only", "--no-renames", "--"];
    changed.extend(files.iter().map(String::as_str));
    let mut untracked = vec!["ls-files", "--others", "--exclude-standard", "--"];
    untracked.extend(files.iter().map(String::as_str));
    let mut dirty: Vec<String> = [changed, untracked]
        .iter()
        .flat_map(|args| {
            git(at, args)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|l| !l.is_empty())
        .collect();
    dirty.sort();
    dirty.dedup();
    dirty
}

/// The blob id git would store for the checkout `at`'s file `f` as it is
/// there, through the repo's filters (a Git LFS picture is its pointer).
/// None when it isn't a file there.
fn worktree_blob(at: &Path, f: &str) -> Option<String> {
    at.join(f).is_file().then_some(())?;
    git(at, &["hash-object", &format!("--path={f}"), "--", f]).ok()
}

/// Why the checkout where `onto` is checked out can't take a landing that
/// changes `files`: its uncommitted changes to them, which `git merge
/// --ff-only` would refuse (issue 45). A file whose uncommitted copy is
/// already the blob the patch writes (`made`) is left out: [`land`] takes
/// it out of the way.
fn checkout_in_the_way(
    repo: &Path,
    onto: &str,
    files: &[String],
    made: &BTreeMap<String, String>,
) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let at = checked_out_at(repo, onto).ok()??;
    let dirty: Vec<String> = uncommitted(&at, files)
        .into_iter()
        .filter(|f| {
            !made.get(f).is_some_and(|want| {
                worktree_blob(&at, f).is_some_and(|have| have.starts_with(want.as_str()))
            })
        })
        .collect();
    if dirty.is_empty() {
        return None;
    }
    Some(format!(
        "{} has uncommitted changes to {}, {}",
        at.display(),
        dirty.join(", "),
        gp_mcp::asks::CHECKOUT_IN_THE_WAY
    ))
}

/// A failure's reason and the phase it failed in.
#[derive(Clone)]
pub(crate) struct Failed {
    pub why: String,
    pub phase: &'static str,
}

/// A patch file, read: the diff, and what a `git format-patch` mail
/// carries of its message and author.
pub(crate) struct Patch {
    pub diff: PathBuf,
    pub message: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
}

/// Reads a patch or a one-commit mail, whose diff goes to `work`. A mail
/// with several commits is refused: each lands through a gate of its own.
pub(crate) fn read_patch(file: &Path, work: &Path) -> Result<std::result::Result<Patch, String>> {
    let text = fs::read(file).with_context(|| file.display().to_string())?;
    let plain = Patch {
        diff: std::path::absolute(file)?,
        message: None,
        author: None,
        date: None,
    };
    if !text.starts_with(b"From ") {
        return Ok(Ok(plain));
    }
    let commits = String::from_utf8_lossy(&text)
        .lines()
        .filter(|l| l.starts_with("From ") && l.ends_with("Mon Sep 17 00:00:00 2001"))
        .count();
    if commits > 1 {
        return Ok(Err(format!(
            "the mail holds {commits} commits; land them one at a time"
        )));
    }
    fs::create_dir_all(work)?;
    let (msg, diff) = (work.join("mail-message"), work.join("mail-patch"));
    let o = Command::new("git")
        .arg("mailinfo")
        .arg(&msg)
        .arg(&diff)
        .stdin(fs::File::open(file)?)
        .output()?;
    if !o.status.success() {
        return Ok(Err(format!(
            "git mailinfo: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )));
    }
    let info = String::from_utf8_lossy(&o.stdout).into_owned();
    let field = |k: &str| {
        info.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}: ")).map(str::to_owned))
    };
    let body = fs::read_to_string(&msg).unwrap_or_default();
    let subject = field("Subject").unwrap_or_default();
    Ok(Ok(Patch {
        diff,
        message: Some(format!("{subject}\n\n{body}").trim().to_owned()),
        author: field("Author").map(|a| format!("{a} <{}>", field("Email").unwrap_or_default())),
        date: field("Date"),
    }))
}

/// Applies the diff on the clean tree, staged: as it is, else merged three
/// ways. A commit comes only after the checks pass.
pub(crate) fn apply(tree: &Path, diff: &Path) -> std::result::Result<(), String> {
    apply_how(tree, diff, true).map(|_| ())
}

/// [`apply`], saying how: `None` when the diff applied as it is, else how a
/// three-way merge went. With `rebase` false (`--no-rebase`) the diff must
/// apply as it is. A merge's conflicts are resolved where a file has a rule
/// (docs/gate.md, "Patch"): a generated file takes the tip's side, to be
/// written again; an append-only file keeps both sides' added rows; a
/// game's model.toml or fidelity.toml merges through its canonical text;
/// any file whose tip side holds the patch's change already takes the
/// tip's side ([`resolve_held`]). A conflict anywhere else fails, naming
/// the files, with the tree left clean.
///
/// A picture kept in Git LFS comes in a patch as its pointer (gate_lfs.rs,
/// GitHub issue 127). A patch whose pointer names a picture the LFS store
/// doesn't have is refused before anything is applied, with how to make it.
/// After the patch is on the tree, however it went on, every pointer left
/// where a picture belongs is written as the picture: `git apply --3way`
/// writes a merged pointer as it is.
pub(crate) fn apply_how(
    tree: &Path,
    diff: &Path,
    rebase: bool,
) -> std::result::Result<Option<String>, String> {
    let missing = crate::gate_lfs::not_in_store(tree, diff);
    if !missing.is_empty() {
        return Err(crate::gate_lfs::patch_words(tree, &missing));
    }
    let how = apply_merging(tree, diff, rebase);
    // Also after a merge that was refused and reset: the pointer it wrote
    // is a clean file to git, and the reset leaves it.
    let pictures = crate::gate_lfs::pictures(tree);
    let how = how?;
    if let Err(why) = pictures {
        let _ = git(tree, &["reset", "-q", "--hard"]);
        return Err(why);
    }
    Ok(how)
}

/// [`apply_how`]'s applying and merging, with whatever Git LFS pointers git
/// writes.
fn apply_merging(
    tree: &Path,
    diff: &Path,
    rebase: bool,
) -> std::result::Result<Option<String>, String> {
    let p = diff.to_string_lossy();
    if git(tree, &["apply", "--check", &p]).is_ok() || !rebase {
        git(tree, &["apply", "--index", &p]).map_err(|e| {
            format!(
                "the patch doesn't apply on the tip as it is: {}",
                format!("{e:#}").trim_start_matches("git apply --index ")
            )
        })?;
        return Ok(None);
    }
    if git(tree, &["apply", "--3way", &p]).is_ok() {
        return Ok(Some(
            "the patch didn't apply as it is on the tip; merged three ways cleanly".into(),
        ));
    }
    let unmerged = git(tree, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
    let left = resolve_conflicts(tree);
    if left.is_empty() && !unmerged.is_empty() {
        return Ok(Some(format!(
            "the patch didn't apply as it is on the tip; merged three ways, {}",
            merged_how(&unmerged)
        )));
    }
    let _ = git(tree, &["reset", "-q", "--hard"]);
    if left.is_empty() {
        Err("the patch doesn't apply on the tip, even three ways".into())
    } else {
        Err(format!(
            "a three-way merge conflicts in {}",
            left.join(", ")
        ))
    }
}

/// How a three-way merge's conflicts in `unmerged` (git's list) were
/// resolved, for the gate's line.
fn merged_how(unmerged: &str) -> String {
    let mut how = Vec::new();
    for f in unmerged.lines() {
        if crate::gate_append::APPEND_ONLY.contains(&f) {
            how.push(format!("{f} by its added rows"));
        } else if generated_file(f) {
            how.push(format!("{f} written again"));
        } else if canonical_file(f) {
            how.push(format!("{f} through its canonical form"));
        } else {
            how.push(format!(
                "{f} as the tip has it, which holds the patch's lines already"
            ));
        }
    }
    how.join(", ")
}

/// The files gp writes of itself, which a check holds to the code: the
/// tool repo's CLI.md (`gp self docs`).
pub(crate) fn generated_file(f: &str) -> bool {
    f == "CLI.md"
}

/// Writes CLI.md in a tool tree with `gp`, the build of that tree, after a
/// merge took the tip's side of it. Returns whether it changed; a tree with
/// no CLI.md has nothing to write. What it writes is staged.
pub(crate) fn regenerate(tree: &Path, gp: &Path) -> Result<bool> {
    if !tree.join("CLI.md").is_file() {
        return Ok(false);
    }
    let o = Command::new(gp)
        .current_dir(tree)
        .args(["self", "docs", "CLI.md"])
        .output()
        .with_context(|| format!("running {}", gp.display()))?;
    if !o.status.success() {
        bail!(
            "gp self docs fails: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    git(tree, &["add", "--", "CLI.md"])?;
    Ok(git(
        tree,
        &["diff", "--cached", "--quiet", "HEAD", "--", "CLI.md"],
    )
    .is_err())
}

/// After a three-way merge that conflicts: each conflicted file with a rule
/// resolved and staged. Returns the files still in conflict.
fn resolve_conflicts(tree: &Path) -> Vec<String> {
    let mut left: Vec<String> = git(tree, &["diff", "--name-only", "--diff-filter=U"])
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    // A generated file is written again from the merged code (the tool
    // gate's `regenerate`), so either side will do.
    left.retain(|f| {
        !(generated_file(f)
            && git(tree, &["checkout", "--ours", "--", f]).is_ok()
            && git(tree, &["add", "--", f]).is_ok())
    });
    left.retain(|f| {
        !(crate::gate_append::APPEND_ONLY.contains(&f.as_str()) && resolve_append_only(tree, f))
    });
    left.retain(|f| !(canonical_file(f) && resolve_canonical(tree, f)));
    left.retain(|f| !resolve_held(tree, f));
    left
}

/// Takes the tip's side of conflicted file `f` when it holds the patch's
/// change already: every line the patch adds to it, and none it takes
/// out. The same change landed on the tip another way, laid out otherwise
/// (row trouble-card-failed-in-the-last-hour-fail-patch-cfbfe0: a card's
/// picture lines were committed by hand, each under a comment, before the
/// card ran, and its merge failed on them while the records it brought
/// beside them were lost). False when a side can't be read or the tip
/// lacks a line of the patch's.
///
/// In a theme's made-from.txt a `placed NAME with FIGURE...` line counts
/// by its name alone ([`held_line`]): the figures a copy is held to are
/// the fit's to write again, and the tip's later ones stand (row
/// trouble-card-failed-in-the-last-hour-fail-patch-b33db4).
fn resolve_held(tree: &Path, f: &str) -> bool {
    let stage = |n: u8| git(tree, &["show", &format!(":{n}:{f}")]).ok();
    // A file both sides added has no base.
    let base = stage(1).unwrap_or_default();
    let (Some(ours), Some(theirs)) = (stage(2), stage(3)) else {
        return false;
    };
    // Lines are counted, so a line the patch adds that the file has
    // elsewhere already (a closing brace) must be there once more.
    let count = |t: &str| {
        let mut n: std::collections::BTreeMap<String, usize> = Default::default();
        for l in t.lines() {
            *n.entry(held_line(f, l)).or_default() += 1;
        }
        n
    };
    let (base, ours, theirs) = (count(&base), count(&ours), count(&theirs));
    let n = |m: &std::collections::BTreeMap<String, usize>, l: &str| m.get(l).copied().unwrap_or(0);
    let added = theirs
        .iter()
        .filter(|(l, k)| **k > n(&base, l))
        .all(|(l, k)| n(&ours, l) >= *k);
    let removed = base
        .iter()
        .filter(|(l, k)| n(&theirs, l) < **k)
        .all(|(l, _)| n(&ours, l) <= n(&theirs, l));
    added
        && removed
        && git(tree, &["checkout", "--ours", "--", f]).is_ok()
        && git(tree, &["add", "--", f]).is_ok()
}

/// Line `l` of conflicted file `f` as [`resolve_held`] counts it: in a
/// made-from.txt, a `placed NAME with FIGURE...` line is `placed NAME
/// with`, whatever figures it names; any other line is itself.
fn held_line(f: &str, l: &str) -> String {
    let made_from = f == "made-from.txt" || f.ends_with("/made-from.txt");
    match l.split_whitespace().collect::<Vec<_>>()[..] {
        ["placed", name, "with", ..] if made_from => format!("placed {name} with"),
        _ => l.to_owned(),
    }
}

/// Whether `f` is a game's model.toml or fidelity.toml (`GAME/model.toml`
/// in the games repo, `templates/GAME/model.toml` in the tool's), which
/// have one canonical text (`gp model fmt`).
pub(crate) fn canonical_file(f: &str) -> bool {
    let p: Vec<&str> = f.split('/').collect();
    let name = p.last().copied().unwrap_or("");
    (name == gp_model::MODEL_FILE || name == gp_contract::CONTRACT_FILE)
        && (p.len() == 2 || (p.len() == 3 && p[0] == "templates"))
}

/// The canonical text of a model.toml or fidelity.toml, or None when it
/// doesn't parse.
fn canonical_text(f: &str, text: &str) -> Option<String> {
    if f.ends_with(gp_model::MODEL_FILE) {
        gp_model::Model::parse(text).ok().map(|m| m.to_toml())
    } else {
        gp_contract::Contract::parse(text).ok().map(|c| c.to_toml())
    }
}

/// `text` written to the object store; its id.
fn blob(tree: &Path, text: &str) -> Option<String> {
    use std::io::Write as _;
    let mut c = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    c.stdin.take()?.write_all(text.as_bytes()).ok()?;
    let o = c.wait_with_output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// Merges a model.toml or fidelity.toml from its three stages through
/// their canonical texts, and stages the canonical result. A patch made on
/// another layout of the same model (a hand edit, or an older layout) then
/// merges by the facts it changes, one line each. False when a side doesn't
/// parse or the canonical texts conflict.
fn resolve_canonical(tree: &Path, f: &str) -> bool {
    let stage = |n: u8| git(tree, &["show", &format!(":{n}:{f}")]).ok();
    let (Some(base), Some(ours), Some(theirs)) = (stage(1), stage(2), stage(3)) else {
        return false;
    };
    let (Some(base), Some(ours), Some(theirs)) = (
        canonical_text(f, &base),
        canonical_text(f, &ours),
        canonical_text(f, &theirs),
    ) else {
        return false;
    };
    let (Some(b), Some(o), Some(t)) = (blob(tree, &base), blob(tree, &ours), blob(tree, &theirs))
    else {
        return false;
    };
    // merge-file exits with the number of conflicts: 0 is a clean merge.
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["merge-file", "-p", "--object-id", &o, &b, &t])
        .output()
    else {
        return false;
    };
    if out.status.code() != Some(0) {
        return false;
    }
    let Some(merged) = canonical_text(f, &String::from_utf8_lossy(&out.stdout)) else {
        return false;
    };
    fs::write(tree.join(f), merged).is_ok() && git(tree, &["add", "--", f]).is_ok()
}

/// Merges the append-only file `f` (docs/gate.md, "Append-only files") from
/// its three stages, keeping both sides' added rows in date order, and
/// stages it. False when a side changed or dropped a row the base has.
fn resolve_append_only(tree: &Path, f: &str) -> bool {
    let stages = git(tree, &["ls-files", "-u", "--", f]).unwrap_or_default();
    let id = |n: &str| {
        stages.lines().find_map(|l| {
            let mut w = l.split_whitespace();
            let (_, id, stage) = (w.next()?, w.next()?, w.next()?);
            (stage == n).then(|| id.to_owned())
        })
    };
    let (Some(base), Some(ours), Some(theirs)) = (id("1"), id("2"), id("3")) else {
        return false;
    };
    // merge-file exits with the number of conflicts, so its status says
    // nothing here; its output does.
    let Ok(o) = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args([
            "merge-file",
            "-p",
            "--diff3",
            &format!("--marker-size={}", crate::gate_append::MARKER),
            "--object-id",
            &ours,
            &base,
            &theirs,
        ])
        .output()
    else {
        return false;
    };
    let Some(merged) = crate::gate_append::resolve(&String::from_utf8_lossy(&o.stdout)) else {
        return false;
    };
    fs::write(tree.join(f), merged).is_ok() && git(tree, &["add", "--", f]).is_ok()
}

/// Runs `cmd` to its end as [`Command::output`] does, in a process group of
/// its own, and ends that whole group once `stop` says so: Err then. The
/// hook and the commit (whose hook runs inside it) go through here, with
/// the gate's watch as `stop`: a gate its watch stopped exited with its
/// commit's hook still running in its tree
/// (trouble-card-failed-in-the-last-hour-gate-model-23bc06).
fn output_unless_stopped(
    cmd: &mut Command,
    stop: impl Fn() -> bool,
) -> std::io::Result<std::process::Output> {
    use std::io::Read as _;
    use std::process::Stdio;
    let mut child = gp_mcp::proc::own_group(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let drain = |p: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut p) = p {
                let _ = p.read_to_end(&mut b);
            }
            b
        })
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as _));
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(std::process::Output {
                status,
                stdout: out.join().unwrap_or_default(),
                stderr: err.join().unwrap_or_default(),
            });
        }
        if stop() {
            gp_mcp::proc::stop_group(child.id(), std::time::Duration::from_secs(3));
            let _ = child.wait();
            // The readers are left to end with the pipes: a process outside
            // the group could hold one open.
            return Err(std::io::Error::other(format!(
                "stopped: {}",
                crate::gate_hold::why()
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// The ROM-blocking hook over what is staged in `tree`, before any build,
/// so a patch with a ROM's bytes is refused while nothing is committed. A
/// tip's hook: the patch can't change it. Its package scan runs `gp`.
pub(crate) fn hook(tree: &Path, gp: &Path) -> std::result::Result<(), String> {
    hook_keeping(tree, gp, None)
}

/// Where the hook's scans of a model gate's run are kept, for the same run
/// to read ([`patched_scan`]): `<gate home>/scans/folders`.
fn folder_scans(home: &Path) -> PathBuf {
    home.join("scans").join("folders")
}

/// The word of this run of the gate, which the scans kept for it are under
/// (package/kept.rs `FolderKey`): its process and the time it was first
/// asked for. No other run has it, so no other run's kept scan is read.
fn scan_asker() -> &'static str {
    static ASKER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ASKER.get_or_init(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        format!("{}-{nanos}", std::process::id())
    })
}

/// The game's folder as the repo has it, for git and for the hook's scan:
/// its path from the repo's top with `/` between its parts.
fn scan_rel(c: &Ctx) -> String {
    c.rel.to_string_lossy().replace('\\', "/")
}

/// Whether the folder `rel` of the gate's tree is the files its index holds
/// and nothing more, as git says: no file of it changed, staged apart from
/// its commit, untracked or ignored, but for `target` folders, which the
/// scan skips ([`status_line_unread`]). A picture in Git LFS that the tree
/// holds as its pointer is that file to git, and is so here.
fn tree_is_its_index(tree: &Path, rel: &str) -> bool {
    git(tree, &["status", "--porcelain", "--ignored", "--", rel])
        .is_ok_and(|s| s.lines().all(status_line_unread))
}

/// [`hook`], and with `keep` (a folder, an asker's word and the game's
/// folder in the repo) the hook's scan of that folder with `gp` keeps what
/// it found there, under the files it scanned (package/kept.rs). The hook
/// itself is the tip's and is not changed by this: it runs the same scans
/// and refuses on the same finds.
fn hook_keeping(
    tree: &Path,
    gp: &Path,
    keep: Option<(&Path, &str, &str)>,
) -> std::result::Result<(), String> {
    let mut cmd = Command::new(tree.join(".githooks/pre-commit"));
    cmd.current_dir(tree)
        .env("GP", gp)
        .env_remove(crate::package::kept::KEEP_DIR)
        .env_remove(crate::package::kept::KEEP_FOR)
        .env_remove(crate::package::kept::KEEP_REL);
    if let Some((dir, asker, rel)) = keep {
        cmd.env(crate::package::kept::KEEP_DIR, dir)
            .env(crate::package::kept::KEEP_FOR, asker)
            .env(crate::package::kept::KEEP_REL, rel);
    }
    let o = output_unless_stopped(&mut cmd, crate::gate_hold::stopping)
        .map_err(|e| format!("running the hook: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    Err(format!("{err}{out}").trim().to_owned())
}

/// Commits what is staged, through the hook.
pub(crate) fn commit(tree: &Path, message: &str, patch: &Patch, gp: &Path) -> Result<()> {
    commit_with(tree, message, patch, gp, true)
}

/// Commits what is staged with the hook skipped: only a model gate's patch
/// in a try's stack, whose hook [`stack_hook`] runs once over the stack
/// before anything of it can land (gate-runs-the-commit-hook-once-a-stack).
fn commit_in_stack(tree: &Path, message: &str, patch: &Patch, gp: &Path) -> Result<()> {
    commit_with(tree, message, patch, gp, false)
}

fn commit_with(tree: &Path, message: &str, patch: &Patch, gp: &Path, hooked: bool) -> Result<()> {
    let msg = patch.message.as_deref().unwrap_or(message);
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(tree)
        .args(["commit", "-q", "-m", msg])
        .env("GP", gp);
    if !hooked {
        cmd.arg("--no-verify");
    }
    if let Some(a) = &patch.author {
        cmd.arg("--author").arg(a);
    }
    if let Some(d) = &patch.date {
        cmd.arg("--date").arg(d);
    }
    let o = output_unless_stopped(&mut cmd, crate::gate_hold::stopping).context("git commit")?;
    if !o.status.success() {
        bail!(
            "git commit: {}{}",
            String::from_utf8_lossy(&o.stdout).trim(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(())
}

/// One patch of a gate's batch: its own, or one a waiting gate asked for
/// that this gate took into its batch (`gate_queue`).
pub(crate) struct Item {
    pub patch: Patch,
    /// The patch as its asker named it, for the lines.
    pub shown: String,
    pub message: Option<String>,
    /// The clips it removes on purpose (`--removes`).
    pub removes: Vec<String>,
    /// The clips already in the corpus it changes on purpose (`--replaces`).
    pub replaces: Vec<String>,
    /// The kinds it leaves with no picture on purpose (`--unseen`).
    pub unseen: Vec<String>,
    /// The files it changes, relative to the repo.
    pub files: Vec<String>,
}

/// How much of the gate a patch needs, by the files it changes
/// (docs/gate.md, "Lanes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lane {
    /// Files no score reads: Markdown, the game's approved.toml and its
    /// scoreboard.toml. The hook, then it lands.
    Free,
    /// Presentation: model.toml (its `present` sections, told apart once
    /// applied) and themes/. The picture measure and the corpus.
    Picture,
    /// Anything that can change behaviour: the no-regression rule.
    Behaviour,
}

/// A patch's lane from its files, relative to the repo; `rel` is the
/// game's folder.
pub(crate) fn lane_of(files: &[String], rel: &str) -> Lane {
    // Files no score reads. Markdown; and the game's approved.toml (a look
    // saved from the tip is what the tip draws, and it binds the patches
    // after it) and scoreboard.toml (which lines the page shows). A lock
    // used to score all the corpus to prove nothing changed: 155 to 1453 s.
    let free = |f: &String| {
        f.ends_with(".md")
            || f == &format!("{rel}/approved.toml")
            || f == &format!("{rel}/scoreboard.toml")
    };
    if files.iter().all(free) {
        Lane::Free
    } else if files.iter().all(|f| {
        free(f) || f == &format!("{rel}/model.toml") || f.starts_with(&format!("{rel}/themes/"))
    }) {
        Lane::Picture
    } else {
        Lane::Behaviour
    }
}

/// A state of the gate's tree that passed: the tip, or the tip with the
/// patches a batch has passed so far, each committed.
#[derive(Clone)]
struct State {
    commit: String,
    rows: Rows,
    /// The whole score of `rows`, which the next score reuses.
    json: PathBuf,
    /// The patches on top of the tip, by index into the batch, with their
    /// commits.
    commits: Vec<(usize, String)>,
    /// Whether a commit on top of the tip holds curves measured again.
    remeasured: bool,
}

/// How one try of a set of patches went.
enum Tried {
    Pass(State),
    /// The patch at this index fails on its own (doesn't apply, the hook
    /// refuses it, it removes a clip it doesn't name): it leaves the set.
    Item(usize, Failed),
    /// The set fails together; halving finds which patch.
    Fail(Failed),
}

/// A patch for people, in a batch's lines: "patch 2 (fix.patch): ".
fn who(items: &[Item], i: usize) -> String {
    if items.len() == 1 {
        String::new()
    } else {
        format!("patch {} ({}): ", i + 1, items[i].shown)
    }
}

/// One patch staged on the tree, before its commit: applied (merged onto
/// the tip when it no longer applies as it is), held to the game's folder,
/// and its removed and changed clips named. Its files, or why it is refused
/// and the phase. One step of the gate (`patch apply`): it reads the corpus
/// and every presses file a changed clip names, on the tip and as patched.
fn stage_item(
    tree: &Path,
    rel: &str,
    item: &Item,
    label: &str,
    rebase: bool,
    lines: &mut Vec<String>,
) -> Result<std::result::Result<Vec<String>, (String, &'static str)>> {
    match apply_how(tree, &item.patch.diff, rebase) {
        Ok(Some(how)) => lines.push(format!("{label}{how}")),
        Ok(None) => {}
        Err(why) => return Ok(Err((why, "patch"))),
    }
    let files: Vec<String> = git(tree, &["diff", "--cached", "--name-only", "HEAD"])?
        .lines()
        .map(str::to_owned)
        .collect();
    if files.is_empty() {
        // gp serve's runner ends a card on this FAIL as landed by main
        // (gp_mcp::asks::end_run).
        return Ok(Err((gp_mcp::asks::THERE_ALREADY.into(), "patch")));
    }
    if let Some(f) = files.iter().find(|f| !f.starts_with(&format!("{rel}/"))) {
        return Ok(Err((
            format!("the patch changes {f}, outside the game"),
            "patch",
        )));
    }
    let removed = removed_clips(tree, &files, |f| {
        git(tree, &["show", &format!("HEAD:{f}")]).ok()
    });
    if let Some(why) = unnamed_removals(&removed, &item.removes) {
        return Ok(Err((why, "removed clips")));
    }
    let changed = changed_clips(tree, &files, |f| {
        git(tree, &["show", &format!("HEAD:{f}")]).ok()
    });
    if let Some(why) = unnamed_changes(&changed, &item.replaces) {
        return Ok(Err((why, "changed clips")));
    }
    Ok(Ok(files))
}

/// `set`'s patches applied and committed on the clean tree in order, then
/// the hook once over the stack ([`stack_hook`]), so a ROM's bytes never
/// land: a stack the hook refuses fails before any build or score. Returns
/// their commits and files, or the patch that fails.
fn apply_items(
    c: &Ctx,
    a: &GateArgs,
    items: &[Item],
    set: &[usize],
    lines: &mut Vec<String>,
) -> Result<Applied> {
    let tree = &c.tree;
    let rel = c.rel.to_string_lossy().into_owned();
    let gp = this_gp()?;
    let base = git(tree, &["rev-parse", "HEAD"])?;
    let mut commits = Vec::new();
    let mut each = Vec::new();
    let mut all = Vec::new();
    let refuse = |i: usize, why: String, phase: &'static str| Ok(Err((i, Failed { why, phase })));
    for &i in set {
        let item = &items[i];
        let label = who(items, i);
        let staged = crate::gate_hold::timed_by(
            "patch apply",
            |r| matches!(r, Ok(Ok(_))),
            || stage_item(tree, &rel, item, &label, !a.no_rebase, lines),
        )?;
        let files = match staged {
            Ok(files) => files,
            Err((why, phase)) => return refuse(i, why, phase),
        };
        let msg = item
            .message
            .clone()
            .unwrap_or_else(|| "A patch, by gp model gate".into());
        // A step for each patch's commit: a gate that logs no step is
        // taken for hung (gate_hold's idle limit).
        let t = std::time::Instant::now();
        let committed = commit_in_stack(tree, &msg, &item.patch, &gp);
        crate::gate_hold::step(
            "patch commit",
            t.elapsed().as_secs_f64(),
            committed.is_ok(),
            json!({"patch": i + 1, "of": items.len()}),
        );
        if crate::gate_hold::stopping() {
            bail!("the gate stopped: {}", crate::gate_hold::why());
        }
        if let Err(e) = committed {
            return refuse(i, format!("{e:#}"), "commit");
        }
        commits.push((i, git(tree, &["rev-parse", "HEAD"])?));
        each.push(files.clone());
        all.extend(files);
    }
    let scans = folder_scans(&c.home);
    let scanned = scan_rel(c);
    if let Some((i, why)) = stack_hook(tree, &base, &commits, &each, items.len(), &|t| {
        hook_keeping(t, &gp, Some((&scans, scan_asker(), &scanned)))
    })? {
        return refuse(
            i,
            format!("the ROM-blocking hook refuses it: {why}"),
            "hook",
        );
    }
    Ok(Ok((commits, all)))
}

/// The ROM-blocking hook over a try's stack of commits on `base` (each
/// patch's, by index into the batch, with the files it changes): run once,
/// with HEAD at `base` and the stack's last tree staged, so it sees every
/// patch's change at once. It ran once a commit, three times a patch with
/// the early check and the hook inside git commit, 20 s to over two minutes
/// a run (gate-runs-the-commit-hook-once-a-stack). Each patch is hooked on
/// its own, with its parent as HEAD and its own tree staged, only when the
/// stack's run refuses (to name the patch at fault) or when two of its
/// patches change the same file (the later one's bytes hide the earlier's
/// from a run over the whole). Some(patch, why) for the first refused; one
/// the stack's run refuses that no patch alone is refused for is the last
/// patch's. The tree is left at the stack's last commit.
fn stack_hook(
    tree: &Path,
    base: &str,
    commits: &[(usize, String)],
    files: &[Vec<String>],
    of: usize,
    run_hook: &dyn Fn(&Path) -> std::result::Result<(), String>,
) -> Result<Option<(usize, String)>> {
    let Some((last, top)) = commits.last() else {
        return Ok(None);
    };
    let mut seen = BTreeSet::new();
    let overlap = files.iter().flatten().any(|f| !seen.insert(f));
    let stopped = || -> Result<()> {
        if crate::gate_hold::stopping() {
            let _ = git(tree, &["reset", "-q", top]);
            bail!("the gate stopped: {}", crate::gate_hold::why());
        }
        Ok(())
    };
    let mut whole = None;
    if !overlap {
        git(tree, &["reset", "-q", "--soft", base])?;
        let t = std::time::Instant::now();
        let hooked = run_hook(tree);
        git(tree, &["reset", "-q", "--soft", top])?;
        crate::gate_hold::step(
            "stack hook",
            t.elapsed().as_secs_f64(),
            hooked.is_ok(),
            json!({"patches": commits.len(), "of": of}),
        );
        // A hook its watch stopped says nothing of the patches.
        stopped()?;
        match hooked {
            Ok(()) => return Ok(None),
            Err(why) if commits.len() == 1 => return Ok(Some((*last, why))),
            Err(why) => whole = Some(why),
        }
    }
    let mut refused = None;
    let mut parent = base;
    for (i, c) in commits {
        git(tree, &["reset", "-q", c])?;
        git(tree, &["reset", "-q", "--soft", parent])?;
        let t = std::time::Instant::now();
        let hooked = run_hook(tree);
        crate::gate_hold::step(
            "patch hook",
            t.elapsed().as_secs_f64(),
            hooked.is_ok(),
            json!({"patch": i + 1, "of": of}),
        );
        stopped()?;
        if let Err(why) = hooked {
            refused = Some((*i, why));
            break;
        }
        parent = c;
    }
    git(tree, &["reset", "-q", top])?;
    Ok(refused.or(whole.map(|why| (*last, why))))
}

/// Each patch's commit, by index into the batch, and the files they
/// change; or the patch that fails on its own.
type Applied = std::result::Result<(Vec<(usize, String)>, Vec<String>), (usize, Failed)>;

/// One try of a set of patches on a state.
type TrySet<'a> = dyn FnMut(&State, &[usize], &mut Vec<String>) -> Result<Tried> + 'a;

/// What a try reads of the tip's own checks.
struct AtTip<'a> {
    scan_before: &'a (BTreeMap<String, u64>, u8),
    rom: &'a [u8],
}

/// What a free patch's lock that the tree it lands on already draws worse
/// fails with: it was measured on another build (the runner's lock retries
/// on these words, serve/runner.rs `lock_look`).
pub(crate) const STALE_LOCK: &str = "a look this patch locks isn't what this tip draws";

/// A try of patches no score reads: applied and committed through the
/// hook; the corpus keeps its rows. The looks they lock anew or again
/// (crate::approved::written) are measured on the tree they leave, and one
/// it already draws worse fails them ([`STALE_LOCK`]).
fn free_trial(
    c: &Ctx,
    a: &GateArgs,
    items: &[Item],
    base: &State,
    set: &[usize],
    rom: &[u8],
    lines: &mut Vec<String>,
) -> Result<Tried> {
    crate::gate_hold::timed("checkout base", || checkout(&c.repo, &c.tree, &base.commit))?;
    let rel = c.rel.to_string_lossy().into_owned();
    let file = format!("{rel}/{}", crate::approved::FILE);
    let before = git(&c.tree, &["show", &format!("HEAD:{file}")])
        .ok()
        .and_then(|t| crate::approved::parse(&t).ok())
        .unwrap_or_default();
    let (commits, _) = match apply_items(c, a, items, set, lines)? {
        Ok(x) => x,
        Err((i, f)) => return Ok(Tried::Item(i, f)),
    };
    lines.push(format!(
        "{}: no score reads them; the hook passes",
        what_of(set)
    ));
    let fail = |why: String, phase: &'static str| Ok(Tried::Fail(Failed { why, phase }));
    let game = c.tree.join(&c.rel);
    let now = match fs::read_to_string(c.tree.join(&file)) {
        Ok(t) => match crate::approved::parse(&t) {
            Ok(l) => l,
            Err(why) => return fail(why, "approved"),
        },
        Err(_) => Vec::new(),
    };
    let written = crate::approved::written(&before, &now);
    if !written.is_empty() {
        let module = match crate::gate_hold::timed("module patched", || module_at(c, &game, lines))
        {
            Ok(m) => m,
            Err(e) => return fail(format!("{e:#}"), "module"),
        };
        let assets = crate::gate_hold::timed("assets patched", || assets_for(c, &game, rom))?;
        // A step of its own (`locked looks`, crate::approved::check).
        let worse = crate::approved::check(
            &c.paths,
            &game,
            module.as_deref(),
            Some(assets.as_path()),
            &c.run,
            &written,
        );
        if let Some(w) = worse.first() {
            return fail(
                format!(
                    "{STALE_LOCK}, so it was measured on another build; measure it again on this tip: {w}"
                ),
                "approved",
            );
        }
        lines.push(format!(
            "{}: the {} looks it locks are drawn so on this tip",
            what_of(set),
            written.len()
        ));
    }
    let mut all = base.commits.clone();
    all.extend(commits);
    Ok(Tried::Pass(State {
        commit: git(&c.tree, &["rev-parse", "HEAD"])?,
        commits: all,
        ..base.clone()
    }))
}

/// A try of a set of patches on `base`: each applied and committed through
/// the hook, then the game as they leave it: its module built, the package
/// scanned, the model checked and in canonical form, no play-only ROM named
/// as a source, its themes, its hook code's tests when they changed, and
/// the corpus scored against `base`'s rows.
fn trial(
    c: &Ctx,
    a: &GateArgs,
    items: &[Item],
    base: &State,
    set: &[usize],
    at: &AtTip,
    lines: &mut Vec<String>,
) -> Result<Tried> {
    let tree = &c.tree;
    let game = tree.join(&c.rel);
    let rel = c.rel.to_string_lossy().into_owned();
    let started = std::time::Instant::now();
    // No score to compare with: the patch adds the game, and its score is
    // the game's first baseline.
    let first = base.json.as_os_str().is_empty();
    crate::gate_hold::timed("checkout base", || checkout(&c.repo, tree, &base.commit))?;
    let base_model = fs::read_to_string(game.join(gp_model::MODEL_FILE)).unwrap_or_default();
    let (commits, files) = match apply_items(c, a, items, set, lines)? {
        Ok(x) => x,
        Err((i, f)) => return Ok(Tried::Item(i, f)),
    };
    let fail = |why: String, phase: &'static str| Ok(Tried::Fail(Failed { why, phase }));
    // The card's clip must play on the person's page, as the patched tree
    // has it: a dry run (which batches with no other) says so before the
    // card goes up. A YES isn't refused for it.
    if a.dry_run
        && let Some(clip) = &a.clip
        && let Some(why) = crate::gate_hold::timed_by("clip plays", Option::is_none, || {
            crate::clip_score::unplayable_on_page(&game, clip)
        })
    {
        return fail(format!("--clip {}: {why}", clip.trim()), "clip");
    }
    // Built only for hook code and a kit no gate here built before
    // (module_at): a patch that changes no hook file reuses the tip's.
    let module = match crate::gate_hold::timed("module patched", || module_at(c, &game, lines)) {
        Ok(m) => m,
        Err(e) => return fail(format!("{e:#}"), "module"),
    };
    let wasm: Vec<PathBuf> = module.iter().cloned().collect();
    // Every file of the game's folder compared with the ROMs: minutes for a
    // game with large theme pictures, and no line said so (issue 12). The
    // step is patched_scan's own.
    let after = patched_scan(c, &game, &wasm, lines)?;
    let now = rewrites(&after.json);
    // This tree's scan is the next gate's tip scan once its commit lands:
    // kept under the commit the tree is at now, with every file of the
    // folder as that commit has it (scan_key says no otherwise). A curves
    // commit made after this is another commit, which has no scan kept.
    // The scan above ran in full; keeping it changes nothing of this try.
    crate::gate_hold::timed_by(
        "scan keep",
        |_| true,
        || {
            if let Some(key) = scan_key(c, &game, wasm.first().map(PathBuf::as_path)) {
                keep_scan(&c.home, &key, &(now.clone(), after.exit));
            }
        },
    );
    let new: Vec<String> = now
        .iter()
        .filter(|(f, n)| at.scan_before.0.get(*f).is_none_or(|b| *b < **n))
        .map(|(f, n)| format!("{f} ({n})"))
        .collect();
    if !new.is_empty() || (after.exit != 0 && at.scan_before.1 == 0) {
        let found: Vec<&str> = after
            .text
            .lines()
            .filter(|l| l.contains("NEEDS REWRITE"))
            .collect();
        return fail(
            format!(
                "gp package scan: new needs-rewrite items: {}{}",
                new.join("; "),
                found.join("; ")
            ),
            "package scan",
        );
    }
    let assets = crate::gate_hold::timed("assets patched", || assets_for(c, &game, at.rom))?;
    let checked = crate::gate_hold::timed_by("model check", ran_clean, || {
        crate::model::check(&game, Some(&assets))
    });
    let check = match checked {
        Ok(c) => c,
        Err(e) => return fail(format!("gp model check: {e:#}"), "model check"),
    };
    if check.exit != 0 {
        return fail(
            format!("gp model check: {}", check.text.trim()),
            "model check",
        );
    }
    // The models guard: model.toml and fidelity.toml in canonical form.
    let canonical =
        crate::gate_hold::timed_by("model fmt", ran_clean, || crate::model::fmt_check(&game));
    match canonical {
        Ok(o) if o.exit == 0 => {}
        Ok(o) => return fail(format!("gp model fmt --check: {}", o.text.trim()), "models"),
        Err(e) => return fail(format!("gp model fmt --check: {e:#}"), "models"),
    }
    let loads = crate::gate_hold::timed_by("loads", Vec::is_empty, || loads_problems(&game));
    if !loads.is_empty() {
        return fail(loads.join("; "), "loads");
    }
    let themes = crate::gate_hold::timed_by("themes", Vec::is_empty, || theme_problems(&game));
    if !themes.is_empty() {
        return fail(
            format!("the game's themes: {}", themes.join("; ")),
            "themes",
        );
    }
    // The Pictures step: a clean game's kinds keep their pictures. Only a
    // patch that changes the model is looked at.
    // A kind any patch of the try names with --unseen is let through.
    let unseen: Vec<String> = set
        .iter()
        .flat_map(|&i| items[i].unseen.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !unseen.is_empty() || files.iter().any(|f| f == &format!("{rel}/model.toml")) {
        let patched = fs::read_to_string(game.join(gp_model::MODEL_FILE)).unwrap_or_default();
        if let Some(why) = crate::gate_hold::timed_by("pictures", Option::is_none, || {
            pictures_problem(&rel, &base_model, &patched, &unseen, lines)
        }) {
            return fail(why, "pictures");
        }
    }
    // The data guard, for a game: its hook code's own tests, when it changed.
    if let Ok(Some(_)) = crate::package::hook_code(&game)
        && let Some(krate) = hook_crate(&game)
        && files
            .iter()
            .any(|f| f.starts_with(&format!("{rel}/{krate}/")) || f == &format!("{rel}/Cargo.lock"))
    {
        let tested = crate::gate_hold::timed_by("hook tests", ran_clean, || {
            crate::module::test_hooks(&game, &c.kit)
        });
        match tested {
            Ok(o) if o.exit == 0 => lines.push(o.text),
            Ok(o) => return fail(o.text, "hook tests"),
            Err(e) => return fail(format!("{e:#}"), "hook tests"),
        }
    }
    let rows = match score(
        c,
        &game,
        module.as_deref(),
        &assets,
        (!first).then_some(base.json.as_path()),
        true,
        "patched",
        lines,
    ) {
        Ok(x) => x,
        Err(e) => return fail(format!("gp corpus score: {e:#}"), "corpus"),
    };
    let (rows, json) = rows;
    let text_now = fs::read_to_string(game.join(gp_model::MODEL_FILE)).unwrap_or_default();
    let parts = changed_parts(&base_model, &text_now);
    // A patch to the model's presentation alone is held to the picture too.
    let picture = files
        .iter()
        .all(|f| f == &format!("{rel}/model.toml") || f.starts_with(&format!("{rel}/themes/")))
        && parts.as_ref().is_some_and(|p| {
            p.iter()
                .all(|x| x == "present" || x.starts_with("present."))
        });
    let baseline = if first {
        match first_baseline(&rows) {
            Ok(line) => Some(line),
            Err(w) => return fail(w, "corpus"),
        }
    } else {
        None
    };
    // A clip held worse fails the change, unless the game's tolerate.toml
    // names it with a reason; a tolerated one passes and is said.
    let tolerate = match tolerances(&game) {
        Ok(t) => t,
        Err(why) => return fail(why, "tolerate"),
    };
    if picture {
        let (fails, passes) = sort_out(picture_worse_each(&base.rows, &rows), &tolerate);
        if let Some(w) = first_of(&fails) {
            return fail(w, "picture");
        }
        lines.extend(passes.into_iter().map(|p| format!("{TOLERATED}{p}")));
    }
    let (fails, passes) = sort_out(worse_each(&base.rows, &rows), &tolerate);
    if let Some(w) = first_of(&fails) {
        return fail(w, "corpus");
    }
    lines.extend(passes.into_iter().map(|p| format!("{TOLERATED}{p}")));
    // A clip enters the corpus only when it plays together with the
    // original (owner, gate-refuses-failing-clips); a new game's first
    // baseline is what it is.
    if !first {
        let below = new_below_bar(&base.rows, &rows);
        if !below.is_empty() {
            return fail(refused_why(&below), NEW_CLIPS);
        }
    }
    // The looks the owner approved: every locked frame drawn no further from
    // the original, whatever the patch touches. No tolerance moves a lock;
    // only the owner's yes again does (gp mechanic approve).
    let looks = match crate::approved::read(&game) {
        Ok(l) => l,
        Err(why) => return fail(why, "approved"),
    };
    if !looks.is_empty() {
        // A step of its own (`locked looks`, crate::approved::check).
        let worse = crate::approved::check(
            &c.paths,
            &game,
            module.as_deref(),
            Some(assets.as_path()),
            &c.run,
            &looks,
        );
        if let Some(w) = first_of(&worse) {
            return fail(w, "approved");
        }
        lines.push(format!(
            "{}: the {} looks the owner approved are drawn as approved or closer to the original",
            what_of(set),
            looks.len()
        ));
    }
    // The curves measured again under a mapping the patch changed: the
    // corpus's new curves, version and record land with it, in a commit of
    // their own.
    let remeasured = !git(tree, &["status", "--porcelain", "--", &rel])?.is_empty();
    if remeasured {
        let corpus = fs::read_to_string(game.join("corpus.toml")).unwrap_or_default();
        let version = corpus
            .lines()
            .find_map(|l| l.trim().strip_prefix("version = "))
            .unwrap_or("")
            .trim_matches('"');
        let msg = format!(
            "{rel} corpus {version}: the curves measured again under the mapping as it now is (gp model gate)"
        );
        git(tree, &["add", "-A", "--", &rel])?;
        let plain = Patch {
            diff: PathBuf::new(),
            message: None,
            author: None,
            date: None,
        };
        let gp = this_gp()?;
        // Through the hook, so as long as a hook's run.
        crate::gate_hold::timed("curves commit", || commit(tree, &msg, &plain, &gp))?;
        lines.push(msg);
    }
    // Kept under its commit, since the next try reuses it as its base.
    let commit_now = git(tree, &["rev-parse", "HEAD"])?;
    let kept = c
        .home
        .join("scores")
        .join(format!("state-{}-{}.json", &commit_now[..12], c.run));
    fs::copy(&json, &kept)?;
    match baseline {
        Some(line) => {
            lines.push(format!(
                "{}: model check valid, package scan clean, every clip makes, in {} s",
                what_of(set),
                started.elapsed().as_secs()
            ));
            lines.push(format!("{rel}'s {line}, recorded at {}", kept.display()));
        }
        None => lines.push(format!(
            "{}: model check valid, package scan clean, corpus no worse ({} clips held) in {} s",
            what_of(set),
            rows.len(),
            started.elapsed().as_secs()
        )),
    }
    let mut all = base.commits.clone();
    all.extend(commits);
    Ok(Tried::Pass(State {
        commit: commit_now,
        rows,
        json: kept,
        commits: all,
        remeasured: base.remeasured || remeasured,
    }))
}

/// Whether a check ran and found nothing: what its step's `ok` says.
fn ran_clean(r: &Result<Outcome>) -> bool {
    matches!(r, Ok(o) if o.exit == 0)
}

/// The hook crate's folder a package names (`[hooks] crate`).
fn hook_crate(game: &Path) -> Option<String> {
    let text = fs::read_to_string(game.join("package.toml")).ok()?;
    let t: toml::Table = toml::from_str(&text).ok()?;
    Some(t.get("hooks")?.get("crate")?.as_str()?.to_owned())
}

/// The loads guard: a ROM the package loads only to play (a `[[rom.entry]]`
/// with a role other than `scored`, or a template.toml `[[loads]]`) named
/// as a source the corpus is scored on: template.toml's `[source]` id or
/// `accepts`, or corpus.toml's `[target]` game or rom. No tool may score,
/// gate or derive from one (the old scripts/check/ju_rom.py).
pub(crate) fn loads_problems(game: &Path) -> Vec<String> {
    let read = |f: &str| -> toml::Table {
        fs::read_to_string(game.join(f))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    };
    let (package, template, corpus) = (
        read("package.toml"),
        read("template.toml"),
        read("corpus.toml"),
    );
    let s = |v: Option<&toml::Value>| v.and_then(toml::Value::as_str).map(str::to_lowercase);
    let list = |v: Option<&toml::Value>| -> Vec<String> {
        v.and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_lowercase))
            .collect()
    };
    let mut play: BTreeSet<String> = BTreeSet::new();
    let entries = package
        .get("rom")
        .and_then(|r| r.get("entry"))
        .and_then(toml::Value::as_array);
    for e in entries.into_iter().flatten() {
        if e.get("role").and_then(toml::Value::as_str) != Some("scored") {
            play.extend(s(e.get("id")));
            play.extend(s(e.get("sha256")));
        }
    }
    for l in template
        .get("loads")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        play.extend(s(l.get("source")));
        play.extend(list(l.get("accepts")));
    }
    let mut named = Vec::new();
    if let Some(src) = template.get("source") {
        named.extend(s(src.get("id")).map(|v| ("template.toml [source] id", v)));
        named.extend(
            list(src.get("accepts"))
                .into_iter()
                .map(|v| ("template.toml [source] accepts", v)),
        );
    }
    if let Some(t) = corpus.get("target") {
        named.extend(s(t.get("game")).map(|v| ("corpus.toml [target] game", v)));
        named.extend(s(t.get("rom")).map(|v| ("corpus.toml [target] rom", v)));
    }
    named
        .into_iter()
        .filter(|(_, v)| play.contains(v))
        .map(|(w, v)| format!("{w} names {v}, a ROM the package loads only to play"))
        .collect()
}

/// Whether the model says what a kind draws: its entity has a `sprite` or a
/// `board_sprite`, or a state of its machine sets one (a kind seen only in
/// some of its states has a picture).
fn kind_has_picture(e: &gp_model::model::Entity) -> bool {
    let drawn =
        |e: &gp_model::model::Entity| e.core.sprite.is_some() || e.core.board_sprite.is_some();
    drawn(e)
        || e.core.machine.as_ref().is_some_and(|m| {
            m.states
                .keys()
                .any(|s| e.in_state(s).is_ok_and(|e| drawn(&e)))
        })
}

/// The model's kinds that are a body in play with nothing to draw it: one
/// with a component of an extension (it walks, flies, touches) and no
/// picture ([`kind_has_picture`]). A kind with no component is not listed:
/// it carries a hook, a clock or words and has nothing to show, and the
/// model has no field that says a kind is meant to be unseen, so that is
/// the only sign of one there is.
fn kinds_without_picture(m: &gp_model::Model) -> Vec<&str> {
    m.entities
        .iter()
        .filter(|(_, e)| {
            let bare = e.platformer == Default::default() && e.topdown == Default::default();
            !bare && !kind_has_picture(e)
        })
        .map(|(name, _)| name.as_str())
        .collect()
}

/// The Pictures step: no patch leaves a kind without a picture that had
/// one at the tip or wasn't there. An element added to a model comes with
/// its picture, read from the player's own ROM like the rest; a kind added
/// without one draws nothing of its own, and nobody notices until someone
/// plays that part of the game. A kind already without a picture at the
/// tip is not asked about again, so every game is held, for new ones only,
/// and a kind let through once changes nothing for later patches. A game
/// the patch adds and a tip whose model doesn't read are not held. The
/// words name each kind, what it lacks and the model path that gives it a
/// picture.
///
/// A kind named in `unseen` (`--unseen KIND`) is meant to draw nothing and
/// isn't counted, so the refusal is never a dead end for a box that only
/// touches: `lines` gets a line for each one named, found or not.
pub(crate) fn pictures_problem(
    game: &str,
    tip: &str,
    patched: &str,
    unseen: &[String],
    lines: &mut Vec<String>,
) -> Option<String> {
    let now = gp_model::Model::parse(patched).ok()?;
    let mut lacking = kinds_without_picture(&now);
    for k in unseen {
        if lacking.contains(&k.as_str()) {
            lines.push(format!("{k} draws nothing on purpose (--unseen)"));
        } else {
            lines.push(format!(
                "--unseen {k}: no kind of {game} by that name is without a picture as the patch leaves it, so it lets nothing through"
            ));
        }
    }
    lacking.retain(|k| !unseen.iter().any(|u| u == k));
    let tip = gp_model::Model::parse(tip).ok()?;
    let before = kinds_without_picture(&tip);
    lacking.retain(|k| !before.contains(k));
    if lacking.is_empty() {
        return None;
    }
    // A board-drawn game's bodies are the board's own sprites.
    let board = now
        .assets
        .values()
        .any(|s| s.kind == gp_model::model::AssetKind::BoardSprites);
    let each: Vec<String> = lacking
        .iter()
        .map(|k| {
            let was = match tip.entities.get(*k) {
                Some(e) if kind_has_picture(e) => "the patch takes its picture away",
                // It carried only a hook, a clock or words until now.
                Some(_) => "the patch makes it a body in play and gives it no picture",
                None => "the patch adds it without one",
            };
            let set = if board {
                format!(
                    "set entities.{k}.board_sprite (its `slot`, a board-sprites slot, and where its `picture` and `flags` bytes come from)"
                )
            } else {
                format!(
                    "set entities.{k}.sprite (its `slot`, a tiles slot, its `tiles` or `frame`, `width` and `palette`)"
                )
            };
            format!(
                "kind `{k}` has no picture ({was}): no entities.{k}.sprite, no entities.{k}.board_sprite, and no state of its machine sets one; {set}, or, if it is meant to draw nothing (a box that only touches), gate it again with --unseen {k}"
            )
        })
        .collect();
    Some(format!(
        "this change leaves {} of {game} with no picture, which the tip doesn't: {}. A kind comes with its picture, read from the player's own ROM like the rest; without one it draws nothing of its own, and nobody sees that until they play that part of the game",
        if each.len() == 1 { "a kind" } else { "kinds" },
        each.join("; ")
    ))
}

/// Patches for people: "patch 4", "patches 1-3".
fn what_of(set: &[usize]) -> String {
    let span = match set {
        [a] => (a + 1).to_string(),
        [a, .., b] => format!("{}-{}", a + 1, b + 1),
        [] => String::new(),
    };
    if set.len() == 1 {
        format!("patch {span}")
    } else {
        format!("patches {span}")
    }
}

/// Settles `set` on `base`: tried together, and when the set fails, split
/// in halves, the first settled, then the second on what the first left
/// passing. A first half that all passed means the failure is in the
/// second, so its verdict is carried there rather than tried again. Each
/// patch's verdict goes into `verdicts`; returns the state the passing
/// patches reach.
fn settle(
    base: &State,
    set: &[usize],
    known: Option<Failed>,
    verdicts: &mut [Option<std::result::Result<(), Failed>>],
    lines: &mut Vec<String>,
    try_set: &mut TrySet,
) -> Result<State> {
    if set.is_empty() {
        return Ok(base.clone());
    }
    let why = match known {
        Some(w) => w,
        None => match try_set(base, set, lines)? {
            Tried::Pass(s) => {
                for &i in set {
                    verdicts[i] = Some(Ok(()));
                }
                return Ok(s);
            }
            Tried::Item(i, f) => {
                lines.push(format!("{}FAIL ({}): {}", what_of(&[i]), f.phase, f.why));
                verdicts[i] = Some(Err(f));
                let rest: Vec<usize> = set.iter().copied().filter(|k| *k != i).collect();
                return settle(base, &rest, None, verdicts, lines, try_set);
            }
            Tried::Fail(f) => f,
        },
    };
    if let [only] = set {
        verdicts[*only] = Some(Err(why));
        return Ok(base.clone());
    }
    let (first, second) = set.split_at(set.len() / 2);
    lines.push(format!(
        "split: {} apart from {} ({}: {})",
        what_of(first),
        what_of(second),
        why.phase,
        why.why.lines().next().unwrap_or("")
    ));
    let mid = settle(base, first, None, verdicts, lines, try_set)?;
    let whole = first.iter().all(|i| matches!(verdicts[*i], Some(Ok(()))));
    settle(&mid, second, whole.then_some(why), verdicts, lines, try_set)
}

/// Whether `item`'s patch applies on `tip`, alone: the gate's tree checked
/// out there, the patch applied and the tree cleaned again. One step of the
/// gate (`patch applies`); the checkout is most of it when the tree was
/// left at another commit.
fn applies_on(
    c: &Ctx,
    item: &Item,
    tip: &str,
    rebase: bool,
) -> Result<std::result::Result<(), Failed>> {
    checkout_for_patch(&c.repo, &c.tree, tip)?;
    let early = apply_how(&c.tree, &item.patch.diff, rebase).map_err(|why| Failed {
        why,
        phase: "patch",
    });
    clean(&c.tree);
    Ok(early.map(|_| ()))
}

/// The gate's batch on the tip of the branch: each patch first alone on
/// the tip (it applies), then the Markdown-only ones on their own
/// checks, then the rest on top of them, settled by halves. Lands what
/// passed, all at once. A tip that moves before the landing runs the batch
/// again on the new tip. One outcome a patch, in order.
fn gate_batch(c: &Ctx, a: &GateArgs, items: &[Item], rom: &[u8]) -> Result<Vec<Outcome>> {
    let rel = c.rel.to_string_lossy().into_owned();
    let n = items.len();
    let mut said: Vec<String> = Vec::new();
    for attempt in 1..=TIP_TRIES {
        let tip = git(&c.repo, &["rev-parse", &c.onto])?;
        // A stacked dry run's base stands in for the tip all through: the
        // patch is applied and scored there, and its pass names it.
        let stacked = c
            .stack_on
            .as_ref()
            .filter(|b| {
                a.dry_run
                    && n == 1
                    && git(&c.repo, &["merge-base", "--is-ancestor", &tip, b]).is_ok()
            })
            .cloned();
        let branch_tip = tip.clone();
        let tip = stacked.clone().unwrap_or(tip);
        let mut lines = vec![if n == 1 {
            format!("gate: {} onto {} at {}", items[0].shown, c.onto, &tip[..12])
        } else {
            format!(
                "gate: a batch of {n} patches onto {} at {}: {}",
                c.onto,
                &tip[..12],
                items
                    .iter()
                    .map(|i| i.shown.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }];
        if stacked.is_some() {
            lines.push(format!(
                "stacked: {} is {}'s tip {} with the dry runs of the cards this patch stands on; once they land this one lands with no scoring again",
                short(&tip),
                c.onto,
                short(&branch_tip)
            ));
            crate::gate_hold::step("stacked", 0.0, true, json!({"on": tip, "tip": branch_tip}));
        }
        // Before the tree is touched: a lock in it, or a checkout to land
        // in with edits to the same files, keeps the yes (NotThePatch), and
        // the kept pass too, so it is checked before reuse_pass tries the
        // pass's merge (which forgets the pass when it fails). A dry run
        // says first that its landing would wait on that checkout.
        let files: Vec<String> = items.iter().flat_map(|i| i.files.clone()).collect();
        let made = patch_blobs(items.iter().map(|i| i.patch.diff.as_path()));
        crate::gate_hold::timed("ready", || {
            can_land(&c.repo, &c.tree, &c.onto, &files, &made, !a.dry_run)
        })?;
        if attempt == 1
            && a.dry_run
            && c.copy.is_none()
            && let Some(note) = landing_note(&c.repo, &c.onto, &files, &made)
        {
            eprintln!("gp model gate: {note}");
            lines.push(note);
        }
        // A dry run of a patch that passed a dry run on this very tip
        // takes that pass (join_pass).
        if attempt == 1
            && n == 1
            && a.dry_run
            && c.copy.is_none()
            && let Some(o) = join_pass(c, &items[0], &tip, &mut lines)
        {
            crate::gate_hold::step("joined", 0.0, true, json!({"tip": tip}));
            return Ok(vec![o]);
        }
        // A YES to a patch whose dry run passed on this tip lands its commit
        // with no scoring again (DryPass).
        if attempt == 1
            && n == 1
            && !a.dry_run
            && c.copy.is_none()
            && let Some(o) = reuse_pass(c, &items[0], &tip, &mut lines)
        {
            return Ok(vec![o]);
        }
        let mut verdicts: Vec<Option<std::result::Result<(), Failed>>> = vec![None; n];
        // Before any scoring: a patch that doesn't apply on the tip stops
        // here in seconds. The hook waits for the try's stack (stack_hook):
        // run here too, it was one more run a patch.
        for (i, item) in items.iter().enumerate() {
            let early = crate::gate_hold::timed_by(
                "patch applies",
                |r| matches!(r, Ok(Ok(()))),
                || applies_on(c, item, &tip, !a.no_rebase),
            )?;
            if let Err(f) = early {
                lines.push(format!("{}FAIL ({}): {}", who(items, i), f.phase, f.why));
                verdicts[i] = Some(Err(f));
            }
        }
        let live: Vec<usize> = (0..n).filter(|i| verdicts[*i].is_none()).collect();
        let (free, scored): (Vec<usize>, Vec<usize>) = live
            .iter()
            .partition(|i| lane_of(&items[**i].files, &rel) == Lane::Free);
        let start = State {
            commit: tip.clone(),
            rows: Rows::new(),
            json: PathBuf::new(),
            commits: Vec::new(),
            remeasured: false,
        };
        let mut free_try =
            |b: &State, set: &[usize], l: &mut Vec<String>| free_trial(c, a, items, b, set, rom, l);
        let mid = settle(
            &start,
            &free,
            None,
            &mut verdicts,
            &mut lines,
            &mut free_try,
        )?;
        let mut tip_json = None;
        let mut first = false;
        // The tip's rows, for the status file a landing writes.
        let mut tip_rows = Rows::new();
        let end = if scored.is_empty() {
            mid
        } else {
            // The tip scored, with what the free patches add (no score
            // reads it), as the base of the rest.
            crate::gate_hold::timed("checkout tip", || {
                checkout_for_patch(&c.repo, &c.tree, &mid.commit)
            })?;
            let started = std::time::Instant::now();
            let tree_game = c.tree.join(&c.rel);
            let (base, scan_before) = if !tree_game.join("package.toml").is_file() {
                // A new game: the tip has no score and no scan to keep to,
                // so the patch's score is the first baseline (`trial`).
                first = true;
                lines.push(format!(
                    "tip {}: no {rel} yet; the patch adds it, so its score is the game's first baseline",
                    &tip[..8]
                ));
                (mid, (BTreeMap::new(), 0))
            } else {
                let module = match crate::gate_hold::timed("module tip", || {
                    module_at(c, &tree_game, &mut lines)
                }) {
                    Ok(m) => m,
                    Err(e) => bail!("the tip's module doesn't build: {e:#}"),
                };
                // The tip's score kept by the gate that landed it, or that
                // scored it before (keep_tip); else scored, and kept.
                // The kept score's own clock: the module's step is not
                // counted in it a second time.
                let reading = std::time::Instant::now();
                let (rows, json) = match kept_tip(c, &tip) {
                    Some((rows, bytes)) => {
                        let dir = c.home.join("scores");
                        fs::create_dir_all(&dir)?;
                        let f = dir.join(format!("tip-{}.json", c.run));
                        fs::write(&f, bytes)?;
                        crate::gate_hold::step(
                            "score tip",
                            reading.elapsed().as_secs_f64(),
                            true,
                            json!({"kept": true, "clips": rows.len()}),
                        );
                        lines.push(format!(
                            "tip {}: {} clips, the score an earlier gate kept for this commit, read with no scoring",
                            &tip[..8],
                            rows.len()
                        ));
                        (rows, f)
                    }
                    None => {
                        let assets = crate::gate_hold::timed("assets tip", || {
                            assets_for(c, &tree_game, rom)
                        })?;
                        let (rows, json) = score(
                            c,
                            &tree_game,
                            module.as_deref(),
                            &assets,
                            None,
                            false,
                            "tip",
                            &mut lines,
                        )?;
                        lines.push(format!(
                            "tip {}: {} clips scored in {} s",
                            &tip[..8],
                            rows.len(),
                            started.elapsed().as_secs()
                        ));
                        keep_tip_file(c, &tip, &json, &rows);
                        (rows, json)
                    }
                };
                let wasm: Vec<PathBuf> = module.iter().cloned().collect();
                // The tip's needs-rewrite items, to hold the patch to no new
                // one: kept by the gate that scanned this tree before, else
                // a scan of the whole folder, as long as the patched tree's
                // (`scan patched`).
                let scan = tip_scan(c, &tree_game, &wasm, &mut lines)?;
                tip_json = Some(json.clone());
                tip_rows = rows.clone();
                (State { rows, json, ..mid }, scan)
            };
            let at = AtTip {
                scan_before: &scan_before,
                rom,
            };
            let mut try_set =
                |b: &State, set: &[usize], l: &mut Vec<String>| trial(c, a, items, b, set, &at, l);
            settle(
                &base,
                &scored,
                None,
                &mut verdicts,
                &mut lines,
                &mut try_set,
            )?
        };
        clean(&c.tree);
        let landed: std::result::Result<(), (String, bool)> = if a.dry_run || end.commits.is_empty()
        {
            Ok(())
        } else {
            crate::gate_hold::timed("land", || land(&c.repo, &c.onto, &tip, &end.commit))
        };
        match &landed {
            Err((why, true)) if attempt < TIP_TRIES => {
                said.extend(lines);
                said.push(format!("the tip moved: {why}; again (try {})", attempt + 1));
                continue;
            }
            Err((why, false)) => {
                return Err(NotThePatch {
                    phase: "land",
                    why: format!("couldn't land {}: {why}", end.commit),
                }
                .into());
            }
            _ => {}
        }
        if landed.is_ok() && !a.dry_run && !end.commits.is_empty() {
            crate::gate_hold::landed_batch(&end.commit);
        }
        if landed.is_ok()
            && !a.dry_run
            && end.remeasured
            && let Some(dir) = &c.copy
        {
            crate::gate_copy::write_back(&c.repo, &end.commit, dir)?;
            lines.push(format!(
                "the curves measured again are written to {}",
                dir.display()
            ));
        }
        if landed.is_ok() && !a.dry_run && !end.commits.is_empty() && !tip_rows.is_empty() {
            lines.push(status_line(c, &end.commit, &tip_rows, &end.rows));
        }
        // The landed commit is the next gate's tip: its score is the one
        // the batch ended on, or, when only patches no score reads landed,
        // the tip's kept score. Curves measured again are scored afresh.
        if landed.is_ok() && !a.dry_run && !end.commits.is_empty() && !end.remeasured {
            if end.json.is_file() {
                keep_tip_file(c, &end.commit, &end.json, &end.rows);
            } else if scored.is_empty()
                && let Some((rows, bytes)) = kept_tip(c, &tip)
            {
                keep_tip(c, &end.commit, &bytes, &rows);
            }
        }
        said.extend(lines);
        // A dry run's pass is kept for the gate after the YES (DryPass).
        if a.dry_run && n == 1 && c.copy.is_none() && end.commits.iter().any(|(k, _)| *k == 0) {
            let tolerated = said
                .iter()
                .filter_map(|l| l.strip_prefix(TOLERATED))
                .map(str::to_owned)
                .collect();
            keep_pass(c, &items[0], &tip, &end, tip_json.as_deref(), tolerated);
        }
        let outcomes = items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let mine = end.commits.iter().find(|(k, _)| *k == i).map(|(_, k)| k);
                let pre = if n == 1 {
                    String::new()
                } else {
                    format!("{}: ", item.shown)
                };
                let (line, json, exit) = match (&verdicts[i], mine, &landed) {
                    (Some(Err(f)), _, _) => (
                        format!("{pre}FAIL ({}): {}", f.phase, f.why),
                        json!({"verdict": "FAIL", "phase": f.phase, "why": f.why}),
                        1,
                    ),
                    (_, Some(k), _) if a.dry_run => (
                        format!("{pre}--dry-run: PASS, nothing lands"),
                        json!({"verdict": "PASS", "commit": k}),
                        0,
                    ),
                    (_, Some(k), Ok(())) => (
                        format!("{pre}PASS: landed {k} on {}", c.onto),
                        json!({"verdict": "PASS", "commit": k, "landed": end.commit}),
                        0,
                    ),
                    (_, Some(k), Err((why, _))) => (
                        format!("{pre}PASS, but not landed: {why}. Gate it again on the new tip"),
                        json!({"verdict": "PASS", "commit": k, "landed": false,
                            "phase": "tip", "not_the_patch": true}),
                        2,
                    ),
                    (_, None, _) => (
                        format!("{pre}FAIL (gate): no verdict"),
                        json!({"verdict": "FAIL", "phase": "gate", "why": "no verdict"}),
                        1,
                    ),
                };
                let mut json = json;
                if let Some(Err(f)) = &verdicts[i]
                    && f.phase == NEW_CLIPS
                {
                    json["refused"] = json!(refused_of(&f.why));
                }
                json["tip"] = json!(tip);
                json["tip_score"] = json!(tip_json);
                if first && mine.is_some() {
                    json["first_baseline"] = json!(end.json);
                }
                json["batch"] = json!(n);
                // The regressions the batch let pass, with their reasons.
                json["tolerated"] = json!(
                    said.iter()
                        .filter_map(|l| l.strip_prefix(TOLERATED))
                        .collect::<Vec<_>>()
                );
                let mut all = said.clone();
                all.push(line);
                json["lines"] = json!(all);
                Outcome {
                    json,
                    text: all.join("\n"),
                    exit,
                }
            })
            .collect();
        return Ok(outcomes);
    }
    unreachable!("the last try returns")
}

/// The branch to land on: `--onto`, else the one checked out in `repo`. A
/// detached checkout has none, so it must name one (a score-only run lands
/// nothing and doesn't care).
pub(crate) fn onto_branch(onto: Option<&str>, repo: &Path, any: bool) -> Result<String> {
    if let Some(b) = onto {
        return Ok(b.to_owned());
    }
    let b = git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if b == "HEAD" && !any {
        // A detached checkout (every worker's tree) lands on main: 31 dry
        // runs failed on this refusal in one day, each a round trip.
        if git(
            repo,
            &["rev-parse", "--verify", "--quiet", "refs/heads/main"],
        )
        .is_ok()
        {
            return Ok("main".to_owned());
        }
        bail!(
            "this checkout is detached and has no branch main, so name the branch to land on with --onto"
        );
    }
    Ok(b)
}

/// The gate's home, from `--home`, $GP_GATE_HOME, else ~/.gameprinter/gate,
/// made if missing and held outside any git work tree.
pub(crate) fn gate_home(home: Option<&Path>) -> Result<PathBuf> {
    let h = match home {
        Some(h) => h.to_owned(),
        None => match std::env::var_os("GP_GATE_HOME") {
            Some(h) => PathBuf::from(h),
            None => dirs_home()?.join(".gameprinter").join("gate"),
        },
    };
    let h = std::path::absolute(&h)?;
    fs::create_dir_all(&h)?;
    if let Some(r) = gp_evidence::paths::enclosing_git_work_tree(&h) {
        bail!(
            "the gate's home is inside the git work tree at {}",
            r.display()
        );
    }
    Ok(h)
}

pub(crate) fn run(a: &GateArgs, paths: &Paths) -> Result<Outcome> {
    if a.card_check {
        return crate::card_check::run(a, paths);
    }
    // A new game's folder may not be here yet: the patch creates it.
    let game = gp_evidence::paths::real_path(&a.game);
    let home = gate_home(a.home.as_deref())?;
    let gp = this_gp()?;
    let private = gp_evidence::paths::enclosing_git_work_tree(&game).is_none();
    if !game.is_dir() && (private || a.score_only) {
        bail!("{}: No such folder", a.game.display());
    }
    // A patch made on top of cards not landed (`--after`) lands after them:
    // refused while one waits, and once one was refused. A dry run on the
    // tip without them goes on, saying so.
    if !a.after.is_empty() {
        match stands_on(&paths.home, &a.after, gp_mcp::asks::now_ms()) {
            StandsOn::Refused(why) => bail!("{why}"),
            StandsOn::Waiting(why) if a.dry_run => eprintln!(
                "gp model gate: {why}; this dry run is stacked on their dry runs' commits when each kept its pass"
            ),
            StandsOn::Waiting(why) => {
                bail!(
                    "{why}: the patch lands after them (gp serve's runner runs its YES once they land)"
                )
            }
            StandsOn::Landed(gone) => {
                for l in gone {
                    eprintln!("gp model gate: {l}");
                }
            }
        }
    }
    let near = game
        .ancestors()
        .find(|d| d.is_dir())
        .context("no folder above the game")?
        .to_owned();
    // One model gate at a time on a home: they share the worktree. A tool
    // gate holds a lock of its own and runs beside it (gate_hold::Lane). A
    // gate that may share a batch takes a ticket first, so the gate holding
    // the lock can take its patch in (gate_queue).
    let lane = crate::gate_hold::Lane::Model;
    let lock = crate::gate_hold::open_lock(&home, lane)?;
    let what = if a.dry_run {
        "model gate dry run"
    } else {
        "model gate"
    };
    let mut copy = None;
    let mut ticket = None;
    // An --import's commit message, unless -m gives one.
    let mut import_msg = None;
    let (repo, rel, onto, tree, patch_file, _hold) = if private {
        if a.patch.is_some() {
            bail!(
                "{} has no git of its own: the gate takes your edits from the folder, so leave out --patch",
                game.display()
            );
        }
        let _waiter = crate::gate_hold::Waiter::start(&home, lane, a.dry_run);
        let turn = if a.dry_run {
            crate::gate_queue::take_turn(
                &lock,
                &lane.queue_home(&home),
                crate::gate_queue::Comer::DryRun,
            )?
        } else {
            lock.lock()?;
            crate::gate_queue::Turn::default()
        };
        let hold = crate::gate_hold::Hold::take(
            &home,
            lane,
            what,
            Some(&steps_file(&home)),
            a.dry_run,
            &turn,
        );
        match crate::gate_copy::open(&game, &home, &gp, a.message.as_deref())? {
            crate::gate_copy::Opened::Done(outcome) => return Ok(outcome),
            crate::gate_copy::Opened::Gate { repo, tree, diff } => {
                copy = Some(game.clone());
                (
                    repo,
                    PathBuf::from("game"),
                    "main".to_owned(),
                    tree,
                    diff,
                    hold,
                )
            }
        }
    } else {
        let repo = PathBuf::from(git(&near, &["rev-parse", "--show-toplevel"])?);
        let rel = game.strip_prefix(&repo)?.to_owned();
        let onto = onto_branch(a.onto.as_deref(), &repo, a.score_only)?;
        // A score-only run reads the checkout as it stands: it's made by
        // the tool gate for this one job and never changes.
        let tree = if a.score_only {
            repo.clone()
        } else {
            home.join("tree")
        };
        let file = if a.score_only {
            PathBuf::new()
        } else if a.import {
            let what = ImportWhat {
                removes: &a.removes,
                replaces: &a.replaces,
                sessions: &a.sessions,
                says: a.says.as_deref(),
            };
            match import_patch(&repo, &rel, &onto, &home, paths, &what)? {
                Imported::Nothing(o) => return Ok(o),
                Imported::Patch(f, msg) => {
                    import_msg = Some(msg);
                    f
                }
            }
        } else {
            a.patch.clone().context(
                "--patch is needed: give the diff to gate, or point the gate at a working copy with no git",
            )?
        };
        // While it waits, a holder that is gone or stuck past its watch is
        // cleared, and a dry run whose caller is gone leaves the line
        // (gate_hold::Waiter).
        let _waiter = crate::gate_hold::Waiter::start(&home, lane, a.dry_run);
        if !a.score_only && !a.dry_run && !a.no_rebase {
            let common = git(
                &repo,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )?;
            let req = crate::gate_queue::Request {
                patch: PathBuf::new(),
                shown: file.display().to_string(),
                message: a.message.clone().or(import_msg.clone()),
                repo: PathBuf::from(common),
                game: rel.to_string_lossy().into_owned(),
                onto: onto.clone(),
                run: a.run.clone(),
                removes: a.removes.clone(),
                replaces: a.replaces.clone(),
                unseen: a.unseen.clone(),
                from: crate::gate_hold::landing_from(),
            };
            ticket = Some(crate::gate_queue::Ticket::enter(
                &lane.queue_home(&home),
                req,
                &file,
            )?);
        }
        // Landings before dry runs, each oldest first (gate_queue::take_turn).
        let turn = match (&ticket, a.dry_run) {
            (_, true) => crate::gate_queue::take_turn(
                &lock,
                &lane.queue_home(&home),
                crate::gate_queue::Comer::DryRun,
            )?,
            (Some(t), false) => crate::gate_queue::take_turn(
                &lock,
                &lane.queue_home(&home),
                crate::gate_queue::Comer::Landing(t),
            )?,
            (None, false) => {
                lock.lock()?;
                crate::gate_queue::Turn::default()
            }
        };
        if let Some(t) = &ticket
            && let Some(o) = t.result()
        {
            return Ok(o);
        }
        let hold = crate::gate_hold::Hold::take(
            &home,
            lane,
            what,
            Some(&steps_file(&home)),
            a.dry_run,
            &turn,
        );
        (repo, rel, onto, tree, file, hold)
    };

    let kit = home.join("kit");
    let mut kit_cmd = self_cmd(&home)?;
    kit_cmd.args(["--json", "game", "kit", "-o"]).arg(&kit);
    let o = crate::gate_hold::timed("kit", || kit_cmd.output())?;
    if !o.status.success() {
        bail!("gp game kit: {}", String::from_utf8_lossy(&o.stderr).trim());
    }
    let kit_hash = serde_json::from_slice::<Value>(&o.stdout)
        .context("gp game kit gave no JSON")?["hash"]
        .as_str()
        .context("gp game kit gave no hash")?
        .to_owned();
    // A dry run of a patch made on cards not landed is stacked on their
    // dry runs' commits (stack_base), so it tests what will be there.
    let stack_on = if a.dry_run && !a.after.is_empty() && copy.is_none() && !a.score_only {
        let tip = git(&repo, &["rev-parse", &onto])?;
        let stacked = crate::gate_hold::timed("stack base", || {
            stack_base(&repo, &home, &paths.home, &a.after, &tip)
        });
        match stacked {
            Ok(top) => top,
            Err(why) => {
                eprintln!("gp model gate: not stacked ({why}): this dry run is on the tip");
                None
            }
        }
    } else {
        None
    };
    let c = Ctx {
        repo,
        rel,
        copy,
        tree,
        paths: Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: paths.roms.clone(),
        },
        home,
        onto,
        run: a.run.clone(),
        kit,
        kit_hash,
        stack_on,
    };
    let rom = if c.copy.is_none() && !a.score_only && !on_tip(&c.repo, &c.onto, &c.rel) {
        match crate::gate_hold::timed("rom", || new_game_rom(&c, a, &patch_file))? {
            Ok(rom) => rom,
            Err(why) => {
                return Ok(Outcome {
                    json: json!({"verdict": "FAIL", "phase": "patch", "why": why}),
                    text: format!("FAIL (patch): {why}"),
                    exit: 1,
                });
            }
        }
    } else {
        crate::gate_hold::timed("rom", || rom_of(&c.paths, &game, None))?
    };
    if a.score_only {
        return score_only(&c, &rom);
    }

    // The batch: this gate's patch, then the waiting ones it takes in.
    let reading = std::time::Instant::now();
    let claimed = ticket.as_ref().map(|t| t.claim()).unwrap_or_default();
    // Where the batch's patches came from, for the landed line.
    crate::gate_hold::set_batch_from(
        std::iter::once(crate::gate_hold::landing_from())
            .chain(claimed.iter().map(|(_, r)| {
                if r.from.is_empty() {
                    "unknown".to_owned()
                } else {
                    r.from.clone()
                }
            }))
            .collect(),
    );
    let mut items = Vec::new();
    let mut asked: Vec<Option<String>> = Vec::new();
    let mut early: Vec<(Option<String>, Outcome)> = Vec::new();
    let own = (
        None,
        patch_file.clone(),
        patch_file.display().to_string(),
        a.message.clone().or(import_msg),
        (a.removes.clone(), a.replaces.clone(), a.unseen.clone()),
    );
    let others = claimed.into_iter().map(|(name, r)| {
        (
            Some(name),
            r.patch,
            r.shown,
            r.message,
            (r.removes, r.replaces, r.unseen),
        )
    });
    for (k, (name, file, shown, message, (removes, replaces, unseen))) in
        std::iter::once(own).chain(others).enumerate()
    {
        let work = c.home.join("batch").join(k.to_string());
        let patch = match read_patch(&file, &work)? {
            Ok(p) => p,
            Err(why) => {
                early.push((
                    name,
                    Outcome {
                        json: json!({"verdict": "FAIL", "phase": "patch", "why": why}),
                        text: format!("FAIL (patch): {why}"),
                        exit: 1,
                    },
                ));
                continue;
            }
        };
        let files = patch_files(&c.repo, &patch.diff);
        items.push(Item {
            patch,
            shown,
            message,
            removes,
            replaces,
            unseen,
            files,
        });
        asked.push(name);
    }
    crate::gate_hold::step(
        "read patches",
        reading.elapsed().as_secs_f64(),
        true,
        json!({"patches": items.len()}),
    );
    let gate_started = std::time::Instant::now();
    let outcomes = if items.is_empty() {
        Vec::new()
    } else {
        match gate_batch(&c, a, &items, &rom) {
            Ok(o) => o,
            // A cause outside the patches stopped the batch: each patch's
            // gate is told so, and each yes is kept.
            Err(e) => match e.downcast_ref::<NotThePatch>() {
                Some(n) => items.iter().map(|_| not_the_patch_outcome(n)).collect(),
                None => return Err(e),
            },
        }
    };
    // What this run did, counted: the scoring passes it made. A landing
    // after its dry run passed, and a patch no score reads, make none.
    let scores = SCORES.load(std::sync::atomic::Ordering::Relaxed);
    // Every stretch of a gate is a step: `whole` is the seconds since the
    // lock was taken and `untimed` those of them no step logged, so a
    // stretch nobody timed shows as a number and is not guessed at.
    let mut record = json!({"scores": scores, "patches": items.len(), "dry_run": a.dry_run});
    if let Some((whole, untimed)) = crate::gate_hold::whole_and_untimed() {
        record["whole"] = json!(whole);
        record["untimed"] = json!(untimed);
    }
    crate::gate_hold::step(
        "gate",
        gate_started.elapsed().as_secs_f64(),
        outcomes.iter().all(|o| o.exit == 0),
        record,
    );
    // Something landed: the games' hand-ins waiting for the train are
    // tried on the new tip (stale-hand-ins-go-back-on-landing).
    let swept = match outcomes.iter().find_map(|o| o.json["landed"].as_str()) {
        Some(commit) if !a.dry_run && c.copy.is_none() => {
            crate::loop_train::sweep(&paths.home, &c.repo, &c.onto, "games", commit)
        }
        _ => Vec::new(),
    };
    let outcomes: Vec<Outcome> = outcomes
        .into_iter()
        .map(|mut o| {
            o.json["counts"] = json!({"scores": scores, "patches": items.len()});
            if !swept.is_empty() && o.json["landed"].is_string() {
                o.text = format!("{}\n{}", o.text, swept.join("\n"));
                o.json["hand_ins"] = json!(swept);
            }
            o
        })
        .collect();
    let mut mine = None;
    for (name, o) in asked.into_iter().zip(outcomes).chain(early) {
        match (&name, &ticket) {
            (Some(n), Some(t)) => t.answer(n, &o),
            _ => mine = Some(o),
        }
    }
    mine.context("the gate reached no outcome for its own patch")
}

/// Whether the tip of `onto` has the game in `rel` (its package.toml).
fn on_tip(repo: &Path, onto: &str, rel: &Path) -> bool {
    git(
        repo,
        &[
            "cat-file",
            "-e",
            &format!("{onto}:{}/package.toml", rel.to_string_lossy()),
        ],
    )
    .is_ok()
}

/// Why a patch can't add the game in `rel`, the tip having none: it must
/// create the game's package.toml. `files` are the patch's, relative to the
/// repo; that they are all in the game's folder is checked as for any patch.
pub(crate) fn new_game_problem(files: &[String], rel: &str) -> Option<String> {
    let package = format!("{rel}/package.toml");
    (!files.contains(&package)).then(|| {
        format!(
            "{rel} isn't on the tip, and the patch doesn't create {package}: a patch to a game that isn't there yet must add its package"
        )
    })
}

/// A new game's ROM, read from its package.toml as the patch writes it on
/// the tip; `Err` says in words why the patch can't add the game.
fn new_game_rom(
    c: &Ctx,
    a: &GateArgs,
    file: &Path,
) -> Result<std::result::Result<Vec<u8>, String>> {
    let patch = match read_patch(file, &c.home.join("batch").join("new"))? {
        Ok(p) => p,
        Err(why) => return Ok(Err(why)),
    };
    let files: Vec<String> = git(
        &c.repo,
        &["apply", "--numstat", &patch.diff.to_string_lossy()],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.split('\t').nth(2).map(str::to_owned))
    .collect();
    if let Some(why) = new_game_problem(&files, &c.rel.to_string_lossy()) {
        return Ok(Err(why));
    }
    let tip = git(&c.repo, &["rev-parse", &c.onto])?;
    checkout(&c.repo, &c.tree, &tip)?;
    let rom = match apply_how(&c.tree, &patch.diff, !a.no_rebase) {
        Ok(_) => rom_of(&c.paths, &c.tree.join(&c.rel), None),
        Err(why) => {
            clean(&c.tree);
            return Ok(Err(why));
        }
    };
    clean(&c.tree);
    rom.map(Ok)
}

/// A new game's first score, held to the one rule a game with no score on
/// the tip has: every clip makes, whatever its score. The line that gives it
/// as the game's first baseline, or the clips that don't make.
pub(crate) fn first_baseline(rows: &Rows) -> std::result::Result<String, String> {
    if rows.is_empty() {
        return Err("the corpus has no clips, so there is no first baseline".into());
    }
    let broken: Vec<String> = rows
        .iter()
        .filter_map(|(id, r)| r.error.as_ref().map(|e| format!("{id}: {e}")))
        .collect();
    if !broken.is_empty() {
        return Err(format!(
            "{} of {} clips don't make: {}",
            broken.len(),
            rows.len(),
            broken.join("; ")
        ));
    }
    let full = rows.iter().filter(|(_, r)| r.full()).count();
    let together: u64 = rows.iter().map(|(_, r)| r.together).sum();
    let frames: u64 = rows.iter().map(|(_, r)| r.frames).sum();
    Ok(format!(
        "first baseline: {} clips, {full} at 100%, {together}/{frames} frames together",
        rows.len()
    ))
}

/// `--score-only`: the tip scored, and nothing lands.
fn score_only(c: &Ctx, rom: &[u8]) -> Result<Outcome> {
    let tip = git(&c.repo, &["rev-parse", &c.onto])?;
    let started = std::time::Instant::now();
    let tree_game = c.tree.join(&c.rel);
    let mut lines = Vec::new();
    let module = match module_at(c, &tree_game, &mut lines) {
        Ok(m) => m,
        Err(e) => bail!("the tip's module doesn't build: {e:#}"),
    };
    let assets = assets_for(c, &tree_game, rom)?;
    let (tip_rows, tip_json) = score(
        c,
        &tree_game,
        module.as_deref(),
        &assets,
        None,
        false,
        "tip",
        &mut lines,
    )?;
    lines.push(format!(
        "tip {}: {} clips scored in {} s",
        &tip[..8],
        tip_rows.len(),
        started.elapsed().as_secs()
    ));
    keep_tip_file(c, &tip, &tip_json, &tip_rows);
    let clips: Vec<Value> = tip_rows.iter().map(|(_, r)| r.raw.clone()).collect();
    let reran = fs::read(&tip_json)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map_or(Value::Null, |v| v["reran"].clone());
    Ok(Outcome::ok(
        json!({"verdict": "SCORED", "tip": tip, "tip_score": tip_json, "clips": clips, "reran": reran}),
        lines.join("\n"),
    ))
}

fn dirs_home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("no home directory; give --home")
}

/// A corpus score's rows by clip, in the corpus's order.
pub(crate) type Rows = Vec<(String, Row)>;

#[derive(Clone, Default)]
pub(crate) struct Row {
    frames: u64,
    together: u64,
    error: Option<String>,
    bar_together: Option<bool>,
    bar_longest: Option<bool>,
    longest: Option<u64>,
    first: Option<(u64, u64, String)>,
    /// The row as gp corpus score gave it, for the status file.
    raw: Value,
}

impl Row {
    pub(crate) fn of(v: &Value) -> Self {
        let bar = |k: &str| v["bars"][k].as_bool();
        Self {
            frames: v["frames"].as_u64().unwrap_or(0),
            together: v["frames_together"].as_u64().unwrap_or(0),
            error: v["error"].as_str().map(str::to_owned),
            bar_together: bar("together"),
            bar_longest: bar("longest_stretch"),
            longest: v["stretches"]["longest_any"].as_u64(),
            first: v["first"].as_object().map(|f| {
                (
                    f.get("frame").and_then(Value::as_u64).unwrap_or(0),
                    f.get("original_frame").and_then(Value::as_u64).unwrap_or(0),
                    f.get("path")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                )
            }),
            raw: v.clone(),
        }
    }

    fn full(&self) -> bool {
        self.error.is_none() && self.frames > 0 && self.together == self.frames
    }
}

fn changed_parts(a: &str, b: &str) -> Option<Vec<String>> {
    let a: toml::Value = toml::from_str(a).ok()?;
    let b: toml::Value = toml::from_str(b).ok()?;
    let mut out = Vec::new();
    fn walk(
        a: Option<&toml::Value>,
        b: Option<&toml::Value>,
        at: &str,
        depth: usize,
        out: &mut Vec<String>,
    ) {
        if a == b {
            return;
        }
        match (a, b) {
            (Some(toml::Value::Table(x)), Some(toml::Value::Table(y))) if depth < 3 => {
                let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
                for k in keys {
                    let p = if at.is_empty() {
                        k.clone()
                    } else {
                        format!("{at}.{k}")
                    };
                    walk(x.get(k), y.get(k), &p, depth + 1, out);
                }
            }
            _ => out.push(at.to_owned()),
        }
    }
    walk(Some(&a), Some(&b), "", 0, &mut out);
    Some(out)
}

fn pairing_of(r: &Row) -> String {
    serde_json::from_value::<gp_interp::lockstep::Pairing>(r.raw["pairing"].clone())
        .map(|p| format!("; {}", p.says()))
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn worse(base: &Rows, new: &Rows) -> Option<String> {
    worse_each(base, new).into_iter().next().map(|(_, w)| w)
}

/// Every clip `new` holds worse than `base`, by ID, with how: a clip only
/// one of them has is never worse.
pub(crate) fn worse_each(base: &Rows, new: &Rows) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (id, b) in base {
        let Some((_, n)) = new.iter().find(|(i, _)| i == id) else {
            continue;
        };
        if let Some(w) = clip_worse(id, b, n) {
            out.push((id.clone(), w));
        }
    }
    out
}

fn clip_worse(id: &str, b: &Row, n: &Row) -> Option<String> {
    {
        let at = |r: &Row| match &r.first {
            Some((f, of, p)) => format!(
                ", first wrong at frame {f} of the clip (the original's {of}), {p}{}",
                pairing_of(r)
            ),
            None => String::new(),
        };
        if b.error.is_none()
            && let Some(e) = &n.error
        {
            return Some(format!("{id}: scored before, now can't be: {e}"));
        }
        if b.full() && !n.full() && n.raw["stopped"] == true {
            return Some(format!(
                "{id}: was 100% ({0}/{0} frames together), now splits{1}; its run stopped there",
                b.frames,
                at(n)
            ));
        }
        if b.full() && !n.full() {
            return Some(format!(
                "{id}: was 100% ({0}/{0} frames together), now {1}/{2}{3}",
                b.frames,
                n.together,
                n.frames,
                at(n)
            ));
        }
        if b.bar_together == Some(true) && n.bar_together == Some(false) {
            return Some(format!(
                "{id}: met the contract's together bar, now {}/{} frames{}",
                n.together,
                n.frames,
                at(n)
            ));
        }
        if b.bar_longest == Some(true) && n.bar_longest != Some(true) {
            return Some(format!(
                "{id}: met the contract's longest stretch ({} frames), now {} frames",
                b.longest.unwrap_or(0),
                n.longest.unwrap_or(0)
            ));
        }
    }
    None
}

/// The phase a gate fails in when a clip it would add to the corpus
/// doesn't play together with the original.
pub(crate) const NEW_CLIPS: &str = "new clips";

/// Whether a clip meets the bars the quest log counts
/// (`mechanic::scores::meets`): the contract's together and
/// longest-stretch bars where it sets them, else all of its frames
/// together straight through.
fn meets_bars(r: &Row) -> bool {
    if r.error.is_some() || r.frames == 0 {
        return false;
    }
    if r.bar_together.is_some() || r.bar_longest.is_some() {
        return r.bar_together != Some(false) && r.bar_longest != Some(false);
    }
    r.full()
}

/// The clips `new` has and `base` hasn't that don't meet the bars, each
/// with how far they play together.
pub(crate) fn new_below_bar(base: &Rows, new: &Rows) -> Vec<(String, String)> {
    new.iter()
        .filter(|(id, r)| !base.iter().any(|(b, _)| b == id) && !meets_bars(r))
        .map(|(id, r)| {
            let why = match &r.error {
                Some(e) => format!("can't be scored: {e}"),
                None => format!(
                    "{}/{} frames together straight through{}",
                    r.together,
                    r.frames,
                    match &r.first {
                        Some((f, of, p)) => format!(
                            ", first apart at frame {f} of the clip (the original's {of}), {p}"
                        ),
                        None => String::new(),
                    }
                ),
            };
            (id.clone(), why)
        })
        .collect()
}

/// The gate's why for clips held out of the corpus: a line saying the
/// rule, then a line `  ID: why` for each, which [`refused_of`] reads back.
fn refused_why(below: &[(String, String)]) -> String {
    let mut s = format!(
        "{} new clip{} {} play together with the original, and a clip enters the corpus only when it plays straight through at the bar; each waits on its quest-log row:",
        below.len(),
        if below.len() == 1 { "" } else { "s" },
        if below.len() == 1 { "doesn't" } else { "don't" }
    );
    for (id, why) in below {
        s.push_str(&format!("\n  {id}: {why}"));
    }
    s
}

/// The clips a [`NEW_CLIPS`] failure held out, as `{id, why}`.
pub(crate) fn refused_of(why: &str) -> Vec<Value> {
    why.lines()
        .skip(1)
        .filter_map(|l| l.strip_prefix("  ")?.split_once(": "))
        .map(|(id, why)| json!({"id": id, "why": why}))
        .collect()
}

#[cfg(test)]
fn picture_worse(base: &Rows, new: &Rows) -> Option<String> {
    picture_worse_each(base, new)
        .into_iter()
        .next()
        .map(|(_, w)| w)
}

/// Every clip whose picture `new` holds on fewer frames than `base`.
fn picture_worse_each(base: &Rows, new: &Rows) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (id, b) in base {
        let Some((_, n)) = new.iter().find(|(i, _)| i == id) else {
            continue;
        };
        for layer in ["sprites", "background"] {
            let (bs, bt) = (
                &b.raw["screen"][layer]["same"],
                &b.raw["screen"][layer]["total"],
            );
            let (ns, nt) = (
                &n.raw["screen"][layer]["same"],
                &n.raw["screen"][layer]["total"],
            );
            if let (Some(bs), Some(ns)) = (bs.as_u64(), ns.as_u64())
                && bt == nt
                && ns < bs
            {
                out.push((
                    id.clone(),
                    format!(
                        "{id}: the picture's {layer} is the same on {ns} of {} frames, {bs} before",
                        nt.as_u64().unwrap_or(0)
                    ),
                ));
                break;
            }
        }
    }
    out
}

/// The file in a game's folder that names the regressions the gate lets
/// pass, each with its reason (docs/gate.md, "Tolerated"):
///
/// ```toml
/// [[tolerate]]
/// clip = "rooftop.attract.*"
/// why = "the board's one-frame sprite lag (issue #42)"
/// ```
pub(crate) const TOLERATE_FILE: &str = "tolerate.toml";

/// A clip (an ID, or a pattern with `*`) the gate lets score worse, and
/// the stated reason: a known lag, a choice the owner made.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Tolerated {
    pub clip: String,
    pub why: String,
}

/// The game's tolerated regressions; none without the file. A tolerance
/// with no clip or no reason is refused, so every one says why.
pub(crate) fn tolerances(game: &Path) -> std::result::Result<Vec<Tolerated>, String> {
    let f = game.join(TOLERATE_FILE);
    let Ok(text) = fs::read_to_string(&f) else {
        return Ok(Vec::new());
    };
    let v: toml::Table =
        toml::from_str(&text).map_err(|e| format!("{TOLERATE_FILE}: {}", e.message()))?;
    let mut out = Vec::new();
    for (k, x) in &v {
        if k != "tolerate" {
            return Err(format!(
                "{TOLERATE_FILE}: `{k}` isn't known; it holds [[tolerate]] tables"
            ));
        }
        for (n, t) in x.as_array().into_iter().flatten().enumerate() {
            let get = |key: &str| {
                t.get(key)
                    .and_then(toml::Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned()
            };
            let (clip, why) = (get("clip"), get("why"));
            if clip.is_empty() || why.is_empty() {
                return Err(format!(
                    "{TOLERATE_FILE}: tolerance {} needs a clip and a why: a regression passes only for a stated reason",
                    n + 1
                ));
            }
            out.push(Tolerated { clip, why });
        }
    }
    Ok(out)
}

/// Regressions split into those that fail the change and those a
/// tolerance lets pass, each said with its reason.
pub(crate) fn sort_out(
    worse: Vec<(String, String)>,
    tolerated: &[Tolerated],
) -> (Vec<String>, Vec<String>) {
    let mut fails = Vec::new();
    let mut passes = Vec::new();
    for (id, w) in worse {
        match tolerated.iter().find(|t| matches(&t.clip, &id)) {
            Some(t) => passes.push(format!("{w}; tolerated: {}", t.why)),
            None => fails.push(w),
        }
    }
    (fails, passes)
}

/// The first regression, and how many more.
fn first_of(fails: &[String]) -> Option<String> {
    let w = fails.first()?;
    Some(match fails.len() {
        1 => w.clone(),
        n => format!(
            "{w} (and {} more clip{} worse)",
            n - 1,
            if n == 2 { "" } else { "s" }
        ),
    })
}

/// The clip IDs a `corpus.toml` names: a plan's `[[clip]]` table, or an
/// older file's `[recipes]`.
pub(crate) fn recipe_ids(text: &str) -> BTreeSet<String> {
    let Ok(v) = toml::from_str::<toml::Value>(text) else {
        return BTreeSet::new();
    };
    if let Some(clips) = v.get("clip").and_then(|c| c.as_array()) {
        return clips
            .iter()
            .filter_map(|c| c.get("id")?.as_str().map(str::to_owned))
            .collect();
    }
    v.get("recipes")
        .and_then(|r| r.as_table())
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default()
}

pub(crate) fn matches(pattern: &str, id: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == id;
    }
    let mut rest = id;
    for (i, p) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(p) else {
                return false;
            };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(p);
        } else {
            let Some(at) = rest.find(p) else {
                return false;
            };
            rest = &rest[at + p.len()..];
        }
    }
    true
}

pub(crate) fn removed_clips(
    tree: &Path,
    files: &[String],
    old: impl Fn(&str) -> Option<String>,
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let corpora: BTreeSet<&String> = files
        .iter()
        .filter(|f| f.ends_with("/corpus.toml") || f.as_str() == "corpus.toml")
        .collect();
    for f in corpora {
        let Some(before) = old(f) else {
            continue;
        };
        let after = recipe_ids(&fs::read_to_string(tree.join(f)).unwrap_or_default());
        let gone: Vec<String> = recipe_ids(&before)
            .into_iter()
            .filter(|id| !after.contains(id))
            .collect();
        if !gone.is_empty() {
            out.push((f.clone(), gone));
        }
    }
    out
}

/// A clip's recipe as the gate compares it: its block's fields but its
/// name and why, and the contents of the presses files it names.
fn recipes(text: &str, read: &dyn Fn(&str) -> Option<String>) -> BTreeMap<String, String> {
    let Ok(v) = toml::from_str::<toml::Value>(text) else {
        return BTreeMap::new();
    };
    let Some(clips) = v.get("clip").and_then(|c| c.as_array()) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for c in clips {
        let Some(t) = c.as_table() else { continue };
        let Some(id) = t.get("id").and_then(toml::Value::as_str) else {
            continue;
        };
        let mut t = t.clone();
        t.remove("name");
        t.remove("why");
        let mut files = String::new();
        for k in ["start", "presses", "presses_file"] {
            if let Some(p) = t.get(k).and_then(toml::Value::as_str)
                && p.ends_with(".presses")
            {
                // Trailing whitespace aside: the tip's text comes from git
                // show, trimmed, and the tree's from disk.
                let body = read(p).unwrap_or_default();
                files.push_str(&format!("{p}\0{}\0", body.trim_end()));
            }
        }
        out.insert(id.to_owned(), format!("{t}\0{files}"));
    }
    out
}

/// The clips a patch changes that were in the corpus before it: by each
/// corpus.toml the patch changes (or whose game's inputs/ it changes),
/// the IDs in both whose recipe differs. `old` reads a file at the tip.
pub(crate) fn changed_clips(
    tree: &Path,
    files: &[String],
    old: impl Fn(&str) -> Option<String>,
) -> Vec<(String, Vec<String>)> {
    let mut corpora: BTreeSet<String> = BTreeSet::new();
    for f in files {
        if f.ends_with("/corpus.toml") || f == "corpus.toml" {
            corpora.insert(f.clone());
        } else if let Some((dir, _)) = f
            .split_once("/inputs/")
            .or_else(|| f.strip_prefix("inputs/").map(|_| ("", "")))
        {
            corpora.insert(if dir.is_empty() {
                "corpus.toml".to_owned()
            } else {
                format!("{dir}/corpus.toml")
            });
        }
    }
    let mut out = Vec::new();
    for f in corpora {
        let Some(before) = old(&f) else {
            continue;
        };
        let dir = f.strip_suffix("corpus.toml").unwrap_or_default().to_owned();
        let was = recipes(&before, &|p| old(&format!("{dir}{p}")));
        let now_text = fs::read_to_string(tree.join(&f)).unwrap_or_default();
        let now = recipes(&now_text, &|p| {
            fs::read_to_string(tree.join(format!("{dir}{p}"))).ok()
        });
        let changed: Vec<String> = was
            .iter()
            .filter(|(id, r)| now.get(*id).is_some_and(|n| n != *r))
            .map(|(id, _)| id.clone())
            .collect();
        if !changed.is_empty() {
            out.push((f, changed));
        }
    }
    out
}

/// The refusal for clips a patch changes that `--replaces` doesn't name.
pub(crate) fn unnamed_changes(
    changed: &[(String, Vec<String>)],
    allowed: &[String],
) -> Option<String> {
    let mut each = Vec::new();
    let mut n = 0;
    for (file, ids) in changed {
        let left: Vec<&str> = ids
            .iter()
            .filter(|id| !allowed.iter().any(|p| matches(p, id)))
            .map(String::as_str)
            .collect();
        if left.is_empty() {
            continue;
        }
        n += left.len();
        let more = if left.len() > 8 {
            format!(" and {} more", left.len() - 8)
        } else {
            String::new()
        };
        each.push(format!(
            "{} in {file}: {}{more}",
            left.len(),
            left[..left.len().min(8)].join(", ")
        ));
    }
    if each.is_empty() {
        return None;
    }
    Some(format!(
        "the patch changes {n} clip{} already in the corpus without naming {}: {}. A clip made shorter or played another way can score as well as before while it holds less, so a patch that means to change a clip's recipe names it: `--replaces ID` (repeated, or a pattern with `*`)",
        if n == 1 { "" } else { "s" },
        if n == 1 { "it" } else { "them" },
        each.join("; ")
    ))
}

pub(crate) fn unnamed_removals(
    removed: &[(String, Vec<String>)],
    allowed: &[String],
) -> Option<String> {
    let mut each = Vec::new();
    let mut n = 0;
    for (file, ids) in removed {
        let left: Vec<&String> = ids
            .iter()
            .filter(|id| !allowed.iter().any(|p| matches(p, id)))
            .collect();
        if left.is_empty() {
            continue;
        }
        n += left.len();
        let shown: Vec<&str> = left.iter().take(8).map(|s| s.as_str()).collect();
        let more = if left.len() > 8 {
            format!(" and {} more", left.len() - 8)
        } else {
            String::new()
        };
        each.push(format!(
            "{} from {file}: {}{more}",
            left.len(),
            shown.join(", ")
        ));
    }
    if each.is_empty() {
        return None;
    }
    Some(format!(
        "the patch removes {n} clip{} from the corpus without naming {}: {}. No score compares a clip that is gone, so a patch that means to remove clips names them: `--removes ID` (repeated, or a pattern such as `mosshop.hop-sweep.*`)",
        if n == 1 { "" } else { "s" },
        if n == 1 { "it" } else { "them" },
        each.join("; ")
    ))
}

/// The checkout `at`'s uncommitted files that are already what `commit`
/// has for them, of those `tip..commit` changes: taken out of the way, so
/// `git merge --ff-only` writes the same bytes back (row
/// trouble-card-failed-in-the-last-hour-users-alex-dbc1fc). Each comes back
/// with the bytes it had, for [`put_back`] when the merge fails.
fn take_out_identical(at: &Path, tip: &str, commit: &str) -> Vec<(String, Vec<u8>)> {
    let changes: Vec<String> = git(at, &["diff", "--name-only", "--no-renames", tip, commit])
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let mut taken = Vec::new();
    for f in uncommitted(at, &changes) {
        let want = git(
            at,
            &["rev-parse", "--verify", "-q", &format!("{commit}:{f}")],
        )
        .ok();
        let have = worktree_blob(at, &f);
        if want.is_none() || want != have {
            continue;
        }
        let Ok(bytes) = fs::read(at.join(&f)) else {
            continue;
        };
        let in_head = git(at, &["cat-file", "-e", &format!("HEAD:{f}")]).is_ok();
        let out = if in_head {
            git(at, &["checkout", "-q", "HEAD", "--", &f]).map(|_| ())
        } else {
            git(at, &["rm", "-q", "--cached", "--ignore-unmatch", "--", &f])
                .map(|_| ())
                .and_then(|()| fs::remove_file(at.join(&f)).map_err(Into::into))
        };
        if out.is_ok() {
            taken.push((f, bytes));
        }
    }
    taken
}

/// Writes back what [`take_out_identical`] took, after a merge that failed.
fn put_back(at: &Path, taken: &[(String, Vec<u8>)]) {
    for (f, bytes) in taken {
        let p = at.join(f);
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = fs::write(&p, bytes);
    }
}

/// Moves the branch from `tip` to `commit`: a fast-forward where it is
/// checked out, so that checkout follows; else the ref, if still at `tip`.
/// An uncommitted file of that checkout that is already what `commit` has
/// is taken out of the way first ([`take_out_identical`]).
pub(crate) fn land(
    repo: &Path,
    onto: &str,
    tip: &str,
    commit: &str,
) -> std::result::Result<(), (String, bool)> {
    let at = checked_out_at(repo, onto).map_err(|e| (format!("{e:#}"), false))?;
    let landed = match &at {
        Some(w) => {
            let taken = take_out_identical(w, tip, commit);
            let r = git(w, &["merge", "--ff-only", "-q", commit]);
            if r.is_err() {
                put_back(w, &taken);
            }
            r
        }
        None => git(
            repo,
            &["update-ref", &format!("refs/heads/{onto}"), commit, tip],
        ),
    };
    landed.map(|_| ()).map_err(|e| {
        let now = git(repo, &["rev-parse", onto]).unwrap_or_default();
        (format!("{e:#}"), now != tip)
    })
}

/// What's wrong with a game's themes, its open version's too: each file
/// against the SHA-256 its `theme.toml` records, and the rest of the theme's
/// own check. The player refuses a theme that fails these.
fn theme_problems(game: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for themes in [game.join("themes"), game.join("open/themes")] {
        let Ok(entries) = fs::read_dir(&themes) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(gp_theme::format::THEME_FILE).is_file())
            .collect();
        dirs.sort();
        for dir in dirs {
            match gp_theme::format::Theme::load(&dir) {
                Err(e) => problems.push(e),
                Ok(theme) => problems.extend(
                    theme
                        .check(&dir)
                        .into_iter()
                        .map(|(at, what)| format!("{}: {at}: {what}", dir.display())),
                ),
            }
        }
    }
    problems
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    /// A game holding one theme with one art file, its pin right.
    fn game(at: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(at);
        fs::create_dir_all(&dir).unwrap();
        let art = b"pix 1\nsize 1 1\na #000000\na\n";
        fs::write(dir.join("a.pix"), art).unwrap();
        fs::write(
            dir.join(gp_theme::format::THEME_FILE),
            format!(
                "format = \"0.1.3\"\nid = \"paper\"\ntitle = \"Paper\"\nlicense = \"CC0-1.0\"\nfor = [\"m\"]\n\n[[restyle]]\nslot = \"s\"\nentry = \"e\"\nfile = \"a.pix\"\norigin = \"generated\"\nlicense = \"CC0-1.0\"\nsha256 = \"{}\"\n",
                gp_theme::format::sha256_hex(art)
            ),
        )
        .unwrap();
        d
    }

    #[test]
    fn a_theme_whose_files_match_their_pins_passes() {
        for at in ["themes/paper", "open/themes/paper"] {
            let d = game(at);
            assert_eq!(theme_problems(d.path()), Vec::<String>::new());
        }
    }

    #[test]
    fn a_file_changed_without_its_pin_is_named() {
        for at in ["themes/paper", "open/themes/paper"] {
            let d = game(at);
            fs::write(d.path().join(at).join("a.pix"), b"changed").unwrap();
            let found = theme_problems(d.path());
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("a.pix has SHA-256"), "{found:?}");
        }
    }

    #[test]
    fn a_game_with_no_themes_has_no_problems() {
        let d = tempfile::tempdir().unwrap();
        assert!(theme_problems(d.path()).is_empty());
    }
}

/// The old gate's tests (game-printer's gate.rs), for what the game gate
/// and the tool gate keep of it: the no-regression rule and its failure
/// line, the picture rule, lanes, batches settled by halves, and three-way
/// merges with their rules for generated, append-only and canonical files.
#[cfg(test)]
mod tests {
    use super::*;

    /// A hook or commit the gate's watch stops ends with every process it
    /// started (a commit's hook is a grandchild), so none runs on in the
    /// gate's tree; one left alone runs to its end as `output` does.
    #[cfg(unix)]
    #[test]
    fn a_stopped_hook_leaves_no_process_running() {
        let d = tempfile::tempdir().unwrap();
        let pid = d.path().join("pid");
        let script = format!("sleep 60 & echo $! > {}; wait", pid.display());
        let t = std::time::Instant::now();
        let r = output_unless_stopped(Command::new("sh").args(["-c", &script]), || pid.is_file());
        assert!(r.is_err(), "a stopped command is an error");
        assert!(t.elapsed() < std::time::Duration::from_secs(30));
        let sleeper: u64 = fs::read_to_string(&pid).unwrap().trim().parse().unwrap();
        let gone = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while gp_mcp::proc::alive(sleeper) && std::time::Instant::now() < gone {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!gp_mcp::proc::alive(sleeper), "the grandchild still runs");

        let o = output_unless_stopped(
            Command::new("sh").args(["-c", "echo out; echo err >&2; exit 3"]),
            || false,
        )
        .unwrap();
        assert_eq!(o.status.code(), Some(3));
        assert_eq!(String::from_utf8_lossy(&o.stdout), "out\n");
        assert_eq!(String::from_utf8_lossy(&o.stderr), "err\n");
    }

    /// Row dry-runs-dont-wait-behind-the-gate-lock: a second dry run of the
    /// same patch on the same tip and kit takes the first's pass and scores
    /// nothing, leaving the pass for the landing; another patch, another
    /// kit or a tip that moved runs whole.
    #[test]
    fn a_second_dry_run_of_the_same_patch_joins_the_first() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        fs::create_dir_all(repo.join("g")).unwrap();
        let g = |args: &[&str]| {
            let mut v = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            v.extend_from_slice(args);
            git(&repo, &v).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("g/model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "a"]);
        let tip = g(&["rev-parse", "main"]);
        g(&["checkout", "-qb", "side"]);
        fs::write(repo.join("g/model.toml"), "a = 2\n").unwrap();
        g(&["commit", "-qam", "fix"]);
        let made = g(&["rev-parse", "side"]);
        g(&["checkout", "-q", "main"]);
        let home = d.path().join("gate");
        let ctx = |kit: &str| Ctx {
            repo: repo.clone(),
            rel: PathBuf::from("g"),
            copy: None,
            tree: repo.clone(),
            paths: Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: d.path().join("roms"),
            },
            home: home.clone(),
            onto: "main".into(),
            run: "gate".into(),
            kit: d.path().join("kit"),
            kit_hash: kit.into(),
            stack_on: None,
        };
        let c = ctx("kit1");
        let diff = d.path().join("fix.diff");
        fs::write(&diff, "diff --git a/g/model.toml b/g/model.toml\n").unwrap();
        let item = |message: &str| Item {
            patch: Patch {
                diff: diff.clone(),
                message: None,
                author: None,
                date: None,
            },
            shown: "fix.diff".into(),
            message: Some(message.into()),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            files: vec!["g/model.toml".into()],
        };
        let mut lines = Vec::new();
        assert!(
            join_pass(&c, &item("fix"), &tip, &mut lines).is_none(),
            "the first dry run has no pass to join"
        );
        let end = State {
            commit: made.clone(),
            rows: Rows::new(),
            json: PathBuf::new(),
            commits: vec![(0, made.clone())],
            remeasured: false,
        };
        keep_pass(&c, &item("fix"), &tip, &end, None, vec!["x: y".into()]);
        let o = join_pass(&c, &item("fix"), &tip, &mut lines).expect("the second joins");
        assert_eq!(o.exit, 0);
        assert_eq!(o.json["verdict"], json!("PASS"), "{}", o.text);
        assert_eq!(o.json["commit"], json!(made));
        assert_eq!(o.json["tolerated"], json!(["x: y"]));
        assert!(o.json.get("landed").is_none(), "a dry run lands nothing");
        assert!(o.text.contains("no scoring again"), "{}", o.text);
        assert!(
            o.text.ends_with("--dry-run: PASS, nothing lands"),
            "{}",
            o.text
        );
        assert_eq!(g(&["rev-parse", "main"]), tip, "nothing landed");
        // Another patch, another kit, a tip that moved: none joins.
        assert!(join_pass(&c, &item("another"), &tip, &mut Vec::new()).is_none());
        assert!(join_pass(&ctx("kit2"), &item("fix"), &tip, &mut Vec::new()).is_none());
        assert!(join_pass(&c, &item("fix"), &made, &mut Vec::new()).is_none());
        // The pass is still there for the gate after the YES.
        assert!(join_pass(&c, &item("fix"), &tip, &mut Vec::new()).is_some());
        assert!(reuse_pass(&c, &item("fix"), &tip, &mut Vec::new()).is_some());
        assert_eq!(g(&["rev-parse", "main"]), made, "its commit landed");
    }

    /// A YES's gate lands the commit its dry run passed with on the same
    /// tip, gp and kit, once, with no scoring; another patch, or the same
    /// on a tip that moved, is scored again.
    #[test]
    fn a_yes_lands_its_passing_dry_runs_commit_without_scoring_again() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        fs::create_dir_all(repo.join("g")).unwrap();
        let g = |args: &[&str]| {
            let mut v = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            v.extend_from_slice(args);
            git(&repo, &v).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("g/model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "a"]);
        let tip = g(&["rev-parse", "main"]);
        // The dry run's commit on the tip, main left where it was.
        g(&["checkout", "-qb", "side"]);
        fs::write(repo.join("g/model.toml"), "a = 2\n").unwrap();
        g(&["commit", "-qam", "fix"]);
        let made = g(&["rev-parse", "side"]);
        g(&["checkout", "-q", "main"]);
        let home = d.path().join("gate");
        let c = Ctx {
            repo: repo.clone(),
            rel: PathBuf::from("g"),
            copy: None,
            tree: repo.clone(),
            paths: Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: d.path().join("roms"),
            },
            home: home.clone(),
            onto: "main".into(),
            run: "gate".into(),
            kit: d.path().join("kit"),
            kit_hash: "kit1".into(),
            stack_on: None,
        };
        let diff = d.path().join("fix.diff");
        fs::write(&diff, "diff --git a/g/model.toml b/g/model.toml\n").unwrap();
        let item = |message: &str| Item {
            patch: Patch {
                diff: diff.clone(),
                message: None,
                author: None,
                date: None,
            },
            shown: "fix.diff".into(),
            message: Some(message.into()),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            files: vec!["g/model.toml".into()],
        };
        let end = State {
            commit: made.clone(),
            rows: Rows::new(),
            json: PathBuf::new(),
            commits: vec![(0, made.clone())],
            remeasured: false,
        };
        keep_pass(&c, &item("fix"), &tip, &end, None, vec!["x: y".into()]);
        let mut lines = Vec::new();
        assert!(
            reuse_pass(&c, &item("another message"), &tip, &mut lines).is_none(),
            "another patch has no pass kept"
        );
        assert!(lines.is_empty());
        let o = reuse_pass(&c, &item("fix"), &tip, &mut lines).expect("its pass is used");
        assert_eq!(o.json["verdict"], json!("PASS"), "{}", o.text);
        assert_eq!(o.json["landed"], json!(made));
        assert_eq!(o.json["tolerated"], json!(["x: y"]));
        assert!(o.text.contains("no scoring again"), "{}", o.text);
        assert_eq!(g(&["rev-parse", "main"]), made, "its commit landed");
        assert!(
            reuse_pass(&c, &item("fix"), &made, &mut Vec::new()).is_none(),
            "a pass is used once"
        );
        // Kept on the old tip, asked on the new one: scored again, saying why.
        keep_pass(&c, &item("fix"), &tip, &end, None, Vec::new());
        let mut lines = Vec::new();
        assert!(reuse_pass(&c, &item("fix"), &made, &mut lines).is_none());
        assert!(lines[0].contains("the tip moved"), "{lines:?}");
        // A commit that isn't on the tip is never landed.
        let kept = DryPass {
            tip: made.clone(),
            gp: "gp".into(),
            kit_hash: "k".into(),
            commit: tip.clone(),
            at: String::new(),
            remeasured: false,
            tolerated: Vec::new(),
        };
        assert_eq!(
            pass_differs(&repo, &kept, &made, "gp", "k").as_deref(),
            Some("its commit isn't on the tip")
        );
        let gone = DryPass {
            commit: "0".repeat(40),
            ..kept.clone()
        };
        assert_eq!(
            pass_differs(&repo, &gone, &made, "gp", "k").as_deref(),
            Some("its commit is gone")
        );
        // Another gp alone doesn't void a pass (a tool landing publishes
        // one many times a day): it says what the same gp says. Another
        // kit, the code a score is made with, does.
        assert_eq!(
            pass_differs(&repo, &kept, &made, "another gp", "k"),
            pass_differs(&repo, &kept, &made, "gp", "k")
        );
        assert!(pass_differs(&repo, &kept, &made, "gp", "another kit").is_some());
        assert!(
            fs::read_dir(home.join("passed")).unwrap().next().is_none(),
            "a pass not used is dropped"
        );
    }

    /// docs/gate.md, "The tip's score, kept": the commit a YES lands keeps
    /// its dry run's score, so the next gate, finding it the
    /// tip, reads it instead of scoring every clip again; for this game and
    /// kit only, and never a score with a clip that couldn't be scored.
    #[test]
    fn a_landed_commit_keeps_its_score_for_the_next_gate() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        fs::create_dir_all(repo.join("g")).unwrap();
        let g = |args: &[&str]| {
            let mut v = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            v.extend_from_slice(args);
            git(&repo, &v).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("g/model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "a"]);
        let tip = g(&["rev-parse", "main"]);
        g(&["checkout", "-qb", "side"]);
        fs::write(repo.join("g/model.toml"), "a = 2\n").unwrap();
        g(&["commit", "-qam", "fix"]);
        let made = g(&["rev-parse", "side"]);
        g(&["checkout", "-q", "main"]);
        let home = d.path().join("gate");
        let ctx = |rel: &str, kit: &str| Ctx {
            repo: repo.clone(),
            rel: PathBuf::from(rel),
            copy: None,
            tree: repo.clone(),
            paths: Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: d.path().join("roms"),
            },
            home: home.clone(),
            onto: "main".into(),
            run: "gate".into(),
            kit: d.path().join("kit"),
            kit_hash: kit.into(),
            stack_on: None,
        };
        let c = ctx("g", "kit1");
        let score = |clips: Value| json!({"record": {"predicate": {"clips": clips}}});
        let new_score = d.path().join("patched.json");
        let v = score(json!([
            {"id": "g.a.001", "frames": 10, "frames_together": 10},
            {"id": "g.b.001", "frames": 20, "frames_together": 19},
        ]));
        fs::write(&new_score, serde_json::to_vec(&v).unwrap()).unwrap();
        let end = State {
            commit: made.clone(),
            rows: rows_of(&v).unwrap(),
            json: new_score.clone(),
            commits: vec![(0, made.clone())],
            remeasured: false,
        };
        let diff = d.path().join("fix.diff");
        fs::write(&diff, "diff --git a/g/model.toml b/g/model.toml\n").unwrap();
        let item = Item {
            patch: Patch {
                diff,
                message: None,
                author: None,
                date: None,
            },
            shown: "fix.diff".into(),
            message: Some("fix".into()),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            files: vec!["g/model.toml".into()],
        };
        assert!(kept_tip(&c, &made).is_none(), "nothing kept before");
        keep_pass(&c, &item, &tip, &end, None, Vec::new());
        // The kept copy outlives the pass, which is used once.
        let _ = fs::remove_file(tip_file(&c, &made));
        assert!(reuse_pass(&c, &item, &tip, &mut Vec::new()).is_some());
        assert_eq!(g(&["rev-parse", "main"]), made, "its commit landed");
        let (rows, bytes) = kept_tip(&c, &made).expect("the landed commit's score is kept");
        assert_eq!(
            rows.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            ["g.a.001", "g.b.001"]
        );
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), v);
        // The pass used, the scores kept by the patch's bytes went with it.
        assert!(passed_closer(&home, &item.patch.diff).is_err());
        // A pass kept with the tip's score has both by the patch's bytes,
        // which tell a clip it scored closer (runner-yes-when-closer).
        let tip_score = d.path().join("tip.json");
        let t = score(json!([
            {"id": "g.a.001", "frames": 10, "frames_together": 10},
            {"id": "g.b.001", "frames": 20, "frames_together": 15},
        ]));
        fs::write(&tip_score, serde_json::to_vec(&t).unwrap()).unwrap();
        keep_pass(&c, &item, &tip, &end, Some(&tip_score), Vec::new());
        let (_, closer) = passed_closer(&home, &item.patch.diff).expect("closer");
        assert_eq!(closer, ["g.b.001"]);
        // Another kit makes scores with other code, another game is
        // another score: neither reads it.
        assert!(kept_tip(&ctx("g", "kit2"), &made).is_none());
        assert!(kept_tip(&ctx("h", "kit1"), &made).is_none());
        // A score with a clip that couldn't be scored isn't kept.
        let broken = score(json!([{"id": "g.a.001", "error": "past its deadline"}]));
        keep_tip(
            &c,
            &tip,
            &serde_json::to_vec(&broken).unwrap(),
            &rows_of(&broken).unwrap(),
        );
        assert!(kept_tip(&c, &tip).is_none());
        // Only the newest are kept.
        for i in 0..TIPS_KEPT + 3 {
            keep_tip(&c, &format!("{i:040}"), &bytes, &rows);
        }
        assert_eq!(fs::read_dir(home.join("tips")).unwrap().count(), TIPS_KEPT);
    }

    #[test]
    fn a_pass_is_kept_by_all_that_makes_its_commit() {
        let d = tempfile::tempdir().unwrap();
        let diff = d.path().join("p.diff");
        fs::write(&diff, "x").unwrap();
        let item = Item {
            patch: Patch {
                diff: diff.clone(),
                message: None,
                author: None,
                date: None,
            },
            shown: String::new(),
            message: Some("m".into()),
            removes: Vec::new(),
            replaces: Vec::new(),
            unseen: Vec::new(),
            files: Vec::new(),
        };
        let k = pass_key(&item, "g", "main").unwrap();
        assert_eq!(pass_key(&item, "g", "main").unwrap(), k);
        assert_ne!(pass_key(&item, "g", "other").unwrap(), k);
        assert_ne!(pass_key(&item, "h", "main").unwrap(), k);
        let removes = Item {
            removes: vec!["g.a.001".into()],
            patch: Patch {
                diff: diff.clone(),
                message: None,
                author: None,
                date: None,
            },
            ..item
        };
        assert_ne!(pass_key(&removes, "g", "main").unwrap(), k);
        fs::write(&diff, "y").unwrap();
        let changed = Item {
            removes: Vec::new(),
            ..removes
        };
        assert_ne!(pass_key(&changed, "g", "main").unwrap(), k, "other bytes");
    }

    fn row(frames: u64, together: u64) -> Row {
        Row {
            frames,
            together,
            ..Row::default()
        }
    }

    /// A patch that shortens a clip already in the corpus, or changes the
    /// presses file it reads, fails unless --replaces names it; a new clip,
    /// a version step and a changed name or why don't need naming.
    #[test]
    fn a_changed_clip_needs_naming_and_a_new_one_doesnt() {
        let d = tempfile::tempdir().unwrap();
        let tree = d.path();
        let before = "[corpus]\nversion = \"1.0.0\"\n\n[[clip]]\nid = \"g.a.001\"\nname = \"A\"\nstart = \"inputs/a.start.presses\"\npresses = \"inputs/a.presses\"\nframes = 40\nlevel = \"x\"\n";
        // Trimmed, as the gate's git show gives them.
        let old = |f: &str| match f {
            "g/corpus.toml" => Some(before.trim().to_owned()),
            "g/inputs/a.presses" => Some("gp-presses 0\nframes 40".to_owned()),
            "g/inputs/a.start.presses" => Some("gp-presses 0\nframes 5".to_owned()),
            _ => None,
        };
        fs::create_dir_all(tree.join("g/inputs")).unwrap();
        fs::write(tree.join("g/inputs/a.presses"), "gp-presses 0\nframes 40\n").unwrap();
        fs::write(
            tree.join("g/inputs/a.start.presses"),
            "gp-presses 0\nframes 5\n",
        )
        .unwrap();
        let files = vec!["g/corpus.toml".to_owned()];
        // A new clip, a new version, another name and why: nothing to name.
        let added = before
            .replace("1.0.0", "1.1.0")
            .replace("name = \"A\"", "name = \"B\"\nwhy = \"w\"")
            + "\n[[clip]]\nid = \"g.b.001\"\nname = \"N\"\nframes = 3\n";
        fs::write(tree.join("g/corpus.toml"), &added).unwrap();
        assert!(changed_clips(tree, &files, old).is_empty());
        // Shorter, or a level dropped: named, or a FAIL.
        for now in [
            before.replace("frames = 40", "frames = 21"),
            before.replace("level = \"x\"\n", ""),
        ] {
            fs::write(tree.join("g/corpus.toml"), &now).unwrap();
            let changed = changed_clips(tree, &files, old);
            assert_eq!(
                changed,
                vec![("g/corpus.toml".to_owned(), vec!["g.a.001".to_owned()])]
            );
            let why = unnamed_changes(&changed, &[]).unwrap();
            assert!(
                why.contains("1 clip already in the corpus") && why.contains("--replaces"),
                "{why}"
            );
            assert_eq!(unnamed_changes(&changed, &["g.a.*".to_owned()]), None);
        }
        // Its presses file changed, corpus.toml as it was.
        fs::write(tree.join("g/corpus.toml"), before).unwrap();
        fs::write(
            tree.join("g/inputs/a.presses"),
            "gp-presses 0\nframes 40\nright@0-3\n",
        )
        .unwrap();
        let files = vec!["g/inputs/a.presses".to_owned()];
        assert_eq!(
            changed_clips(tree, &files, old),
            vec![("g/corpus.toml".to_owned(), vec!["g.a.001".to_owned()])]
        );
    }

    #[test]
    fn a_regression_passes_only_when_tolerated_with_a_reason() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(tolerances(d.path()), Ok(vec![]));
        fs::write(
            d.path().join(TOLERATE_FILE),
            "[[tolerate]]\nclip = \"g.lag.*\"\nwhy = \"the board's sprite lag\"\n",
        )
        .unwrap();
        let t = tolerances(d.path()).unwrap();
        assert_eq!(t[0].clip, "g.lag.*");
        let base: Rows = vec![
            ("g.lag.001".into(), row(10, 10)),
            ("g.a.001".into(), row(10, 10)),
        ];
        let new: Rows = vec![
            ("g.lag.001".into(), row(10, 9)),
            ("g.a.001".into(), row(10, 8)),
        ];
        assert_eq!(worse_each(&base, &new).len(), 2);
        let (fails, passes) = sort_out(worse_each(&base, &new), &t);
        assert_eq!(fails.len(), 1);
        assert!(fails[0].starts_with("g.a.001: was 100%"), "{fails:?}");
        assert!(
            passes[0].ends_with("tolerated: the board's sprite lag"),
            "{passes:?}"
        );
        let two = vec!["x".to_owned(), "y".to_owned()];
        assert_eq!(first_of(&two).unwrap(), "x (and 1 more clip worse)");
        // No reason, or a table it doesn't know: refused.
        for bad in [
            "[[tolerate]]\nclip = \"g.a.001\"\n",
            "[[tolerate]]\nclip = \"g.a.001\"\nwhy = \"  \"\n",
            "[[allow]]\nclip = \"g.a.001\"\nwhy = \"w\"\n",
        ] {
            fs::write(d.path().join(TOLERATE_FILE), bad).unwrap();
            assert!(tolerances(d.path()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_clip_that_leaves_100_or_loses_a_bar_fails_and_others_may_move() {
        let base: Rows = vec![("a".into(), row(10, 10)), ("b".into(), row(10, 5))];
        // b gets worse but was never at 100 and holds no bar: a pass.
        let ok: Rows = vec![("a".into(), row(10, 10)), ("b".into(), row(10, 3))];
        assert_eq!(worse(&base, &ok), None);
        let bad: Rows = vec![("a".into(), row(10, 9)), ("b".into(), row(10, 5))];
        assert!(worse(&base, &bad).unwrap().starts_with("a: was 100%"));
        let mut barred = base.clone();
        barred[1].1.bar_longest = Some(true);
        let mut lost = base.clone();
        lost[1].1.bar_longest = Some(false);
        assert!(worse(&barred, &lost).unwrap().contains("longest stretch"));
    }

    /// A clip enters the corpus only when it plays together with the
    /// original (owner, gate-refuses-failing-clips): a new clip below the
    /// bar is refused with why, and the why reads back as `refused`; a
    /// clip already in the corpus below the bar isn't new, so isn't.
    #[test]
    fn a_new_clip_below_the_bar_is_refused_with_why() {
        let base: Rows = vec![("g.old.001".into(), row(10, 5))];
        let mut split = row(400, 1);
        split.first = Some((1, 413, "entities.player[0].x".into()));
        let mut barred = row(10, 8);
        barred.bar_together = Some(true);
        let mut broken = row(10, 0);
        broken.error = Some("the recording ended early".into());
        let new: Rows = vec![
            ("g.old.001".into(), row(10, 5)),
            ("g.walk.001".into(), row(10, 10)),
            ("g.drink.001".into(), split),
            ("g.tip.001".into(), barred),
            ("g.die.001".into(), broken),
        ];
        let below = new_below_bar(&base, &new);
        let ids: Vec<&str> = below.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!(ids, ["g.drink.001", "g.die.001"]);
        let why = refused_why(&below);
        assert!(why.starts_with("2 new clips don't play together with the original"));
        let back = refused_of(&why);
        assert_eq!(
            back,
            vec![
                json!({"id": "g.drink.001", "why": "1/400 frames together straight through, first apart at frame 1 of the clip (the original's 413), entities.player[0].x"}),
                json!({"id": "g.die.001", "why": "can't be scored: the recording ended early"}),
            ]
        );
        assert!(new_below_bar(&new, &new).is_empty());
    }

    #[test]
    fn a_failure_line_gives_the_clips_frame_pairing() {
        let mut r = row(10, 9);
        r.first = Some((4, 1536, "entities.player[0].x".into()));
        assert_eq!(pairing_of(&r), "");
        r.raw = json!({"pairing": {"model": 1530, "original": 1533, "offset": 3,
            "lag": [], "last_offset": 3}});
        let base: Rows = vec![("a".into(), row(10, 10))];
        let w = worse(&base, &vec![("a".into(), r)]).unwrap();
        assert!(
            w.ends_with("the original's 1536), entities.player[0].x; model frame n is the original's n+3 (model 1530 = original 1533); no lag frames skipped"),
            "{w}"
        );
    }

    #[test]
    fn a_picture_is_worse_when_fewer_frames_are_the_same() {
        let with = |sprites: u64| {
            let mut r = row(10, 10);
            r.raw = json!({"screen": {"sprites": {"same": sprites, "total": 10},
                "background": {"same": 10, "total": 10}}});
            vec![("a".to_owned(), r)]
        };
        assert_eq!(picture_worse(&with(8), &with(9)), None);
        assert!(
            picture_worse(&with(8), &with(7))
                .unwrap()
                .contains("sprites")
        );
        // A clip with no picture measured on one side isn't compared.
        assert_eq!(
            picture_worse(&with(8), &vec![("a".into(), row(10, 10))]),
            None
        );
    }

    /// The Pictures step, on the template game (every kind of Moss Hop has
    /// a picture) and made-up kinds: a kind added with no picture fails a
    /// game whose kinds all have one, and the words name it and the path to
    /// set; a game whose tip already has such a kind is held for new ones
    /// only, one let through with --unseen included; a kind added with its
    /// picture passes, as does one with nothing to show.
    #[test]
    fn a_kind_with_no_picture_fails_a_game_whose_kinds_all_have_one() {
        let clean = include_str!("../../../templates/mosshop/model.toml");
        // The step with no kind named --unseen.
        let step = |game: &str, tip: &str, patched: &str| {
            pictures_problem(game, tip, patched, &[], &mut Vec::new())
        };
        // A body in play (it touches the player) with no picture.
        let unseen = |k: &str| {
            format!(
                "\n[entities.{k}]\nrole = \"enemy\"\nsize = [16, 16]\n\n[entities.{k}.contact]\notherwise = \"kill-player\"\n\n[entities.{k}.hitbox]\nh = 16\nw = 16\nx = 0\ny = 0\n"
            )
        };
        let sprite = |k: &str| {
            format!(
                "\n[entities.{k}.sprite]\npalette = 5\nslot = \"tiles\"\ntiles = [32, 33, 34, 35]\nwidth = 2\n"
            )
        };
        assert_eq!(step("mosshop", clean, clean), None);

        let why = step("mosshop", clean, &format!("{clean}{}", unseen("ghost")))
            .expect("a kind with no picture fails a clean game");
        assert!(why.contains("kind `ghost` has no picture"), "{why}");
        assert!(why.contains("the patch adds it without one"), "{why}");
        assert!(why.contains("set entities.ghost.sprite"), "{why}");
        assert!(
            !why.contains("`slug`") && !why.contains("`player`"),
            "{why}"
        );

        assert!(why.contains("gate it again with --unseen ghost"), "{why}");

        // Named with --unseen, the same kind is let through and the lines
        // say so; a name that is no kind without a picture is only a line.
        let mut lines = Vec::new();
        let named = ["ghost".to_owned(), "slug".to_owned(), "nobody".to_owned()];
        assert_eq!(
            pictures_problem(
                "mosshop",
                clean,
                &format!("{clean}{}", unseen("ghost")),
                &named,
                &mut lines
            ),
            None
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[0], "ghost draws nothing on purpose (--unseen)");
        assert!(
            lines[1].starts_with("--unseen slug: no kind of mosshop"),
            "{lines:?}"
        );
        assert!(
            lines[2].starts_with("--unseen nobody: no kind of mosshop"),
            "{lines:?}"
        );
        // It lets through only the kind it names.
        let two = format!("{clean}{}{}", unseen("ghost"), unseen("wall"));
        let why = pictures_problem("mosshop", clean, &two, &named[..1], &mut Vec::new())
            .expect("the kind not named still fails");
        assert!(
            why.contains("kind `wall`") && !why.contains("kind `ghost`"),
            "{why}"
        );

        // A kind already without a picture at the tip is not asked about
        // again: a patch that adds nothing new passes, and one that adds a
        // second fails naming only the new one.
        let tip = format!("{clean}{}", unseen("wall"));
        let other = tip.replace("Two screens wide", "Two screens across");
        assert_ne!(other, tip);
        assert_eq!(step("mosshop", &tip, &other), None);
        let more = format!("{tip}{}", unseen("ghost"));
        let why = step("mosshop", &tip, &more).expect("a second kind with no picture fails");
        assert!(
            why.contains("kind `ghost`") && !why.contains("`wall`"),
            "{why}"
        );
        // A kind let through with --unseen is then in the tip, and a later
        // patch that adds another still fails.
        let mut said = Vec::new();
        let wall = ["wall".to_owned()];
        assert_eq!(
            pictures_problem("mosshop", clean, &tip, &wall, &mut said),
            None
        );
        assert_eq!(said, ["wall draws nothing on purpose (--unseen)"]);
        assert!(step("mosshop", &tip, &more).is_some());

        // The kind comes with its picture, its own or one a state sets.
        let with = format!("{clean}{}{}", unseen("ghost"), sprite("ghost"));
        assert_eq!(step("mosshop", clean, &with), None);
        let in_state = format!(
            "{clean}{}\n[entities.ghost.machine]\ninitial = \"out\"\n\n[entities.ghost.machine.states.out]\n\n[entities.ghost.machine.states.seen.set.sprite]\npalette = 5\nslot = \"tiles\"\ntiles = [32, 33, 34, 35]\nwidth = 2\n",
            unseen("ghost")
        );
        assert_eq!(step("mosshop", clean, &in_state), None);

        // A kind with no component has nothing to show: a hook's carrier.
        let carrier = format!(
            "{clean}\n[entities.clock]\next = \"made_up_clock\"\nno_slot = true\nrole = \"npc\"\nsize = [1, 1]\n\n[entities.clock.hitbox]\nh = 1\nw = 1\nx = 0\ny = 0\n"
        );
        assert_eq!(step("mosshop", clean, &carrier), None);

        // A picture taken off a kind is the same step back.
        let start = clean
            .find("[entities.slug.sprite]")
            .expect("the slug's sprite");
        let end = start + clean[start..].find("\n[").expect("a table after it");
        let (mut bare, flat) = (
            format!("{}{}", &clean[..start], &clean[end + 1..]),
            "[entities.slug.machine.states.flat.set.sprite]",
        );
        let s = bare.find(flat).expect("the flat state's sprite");
        let e = s + bare[s..].find("\n[").expect("a table after it");
        bare.replace_range(s..=e, "");
        let why = step("mosshop", clean, &bare).expect("a picture taken off fails");
        assert!(why.contains("kind `slug` has no picture"), "{why}");
        assert!(why.contains("the patch takes its picture away"), "{why}");

        // A board-drawn game's kind is pointed at its board sprite; a game
        // the patch adds has no tip to hold it to.
        let board = "[model]\nschema = \"0.4\"\nname = \"made_up\"\ntitle = \"Made Up\"\nview = \"side\"\nframe_rate = \"60\"\nsystems = [\"rules\"]\n\n[model.extensions]\nplatformer = \"0.4\"\n\n[assets.sprites]\nkind = \"board-sprites\"\nrole = \"graphics\"\n\n[assets.sprites.from]\nsource = \"made_up\"\nasset = \"sprites\"\n\n[entities.player]\nrole = \"player\"\nsize = [16, 16]\n\n[entities.player.board_sprite]\nslot = \"sprites\"\npicture = { number = 1 }\n\n[entities.player.hitbox]\nh = 16\nw = 16\nx = 0\ny = 0\n\n[entities.player.contact]\notherwise = \"nothing\"\n";
        gp_model::Model::parse(board).expect("the made-up board model reads");
        let why = step("made_up", board, &format!("{board}{}", unseen("ghost")))
            .expect("a board game's kind with no picture fails");
        assert!(why.contains("set entities.ghost.board_sprite"), "{why}");
        assert_eq!(
            step("made_up", "", &format!("{board}{}", unseen("ghost"))),
            None
        );
    }

    /// The old test read the quest log's session from a clip ID too; the
    /// gate writes no status file now (the mechanic page's quest log has
    /// its own), so only the changed parts are left.
    #[test]
    fn changed_parts_are_read_from_the_texts() {
        let a = "[entities.player.jump]\nland_hold = 4\n[entities.enemy]\nsize = [8, 8]\n";
        let b = "[entities.player.jump]\nland_hold = 5\n[entities.enemy]\nsize = [8, 8]\n";
        assert_eq!(
            changed_parts(a, b).unwrap(),
            vec!["entities.player.jump".to_owned()]
        );
    }

    /// The stack a dry run stands on: the cards its patch was made on,
    /// each one's dry-run commit on the one before, the first on the tip.
    /// A row per case.
    #[test]
    fn a_dry_run_is_stacked_on_the_cards_it_stands_on() {
        let d = tempfile::tempdir().unwrap();
        let (repo, gate_home, asks_home) = (
            d.path().join("repo"),
            d.path().join("gate"),
            d.path().join("home"),
        );
        fs::create_dir_all(&repo).unwrap();
        let g = |args: &[&str]| {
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
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        g(&["init", "-q", "-b", "main"]);
        let commit = |text: &str| {
            fs::write(repo.join("a.txt"), text).unwrap();
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", text]);
            g(&["rev-parse", "HEAD"])
        };
        let (tip, one, two) = (commit("tip"), commit("one"), commit("two"));
        // A card with its patch file, and the pass its dry run kept.
        let card = |id: &str, state: &str, on: Option<(&str, &str)>| {
            let patch = d.path().join(format!("{id}.patch"));
            fs::write(&patch, format!("the patch of {id}")).unwrap();
            fs::create_dir_all(gp_mcp::asks::dir(&asks_home)).unwrap();
            fs::write(
                gp_mcp::asks::dir(&asks_home).join(format!("{id}.json")),
                json!({"id": id, "state": state, "argv": ["--patch", patch, "-m", "m"]})
                    .to_string(),
            )
            .unwrap();
            if let Some((base, commit)) = on {
                let kept = DryPass {
                    tip: base.into(),
                    gp: String::new(),
                    kit_hash: "k".into(),
                    commit: commit.into(),
                    at: "then".into(),
                    remeasured: false,
                    tolerated: Vec::new(),
                };
                let f = pass_by_diff(&gate_home, &patch).unwrap();
                fs::create_dir_all(f.parent().unwrap()).unwrap();
                fs::write(f, serde_json::to_vec(&kept).unwrap()).unwrap();
            }
        };
        let ids = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let base = |after: &[&str]| stack_base(&repo, &gate_home, &asks_home, &ids(after), &tip);
        card("1000000000001-aaaaaaaa", "yes", Some((&tip, &one)));
        card("1000000000002-bbbbbbbb", "open", Some((&one, &two)));
        card("1000000000003-cccccccc", "open", None);
        card("1000000000004-dddddddd", "open", Some((&tip, &two)));
        card("1000000000005-eeeeeeee", "used", None);
        // One card below: its commit. Two: the newer one's.
        assert_eq!(base(&["1000000000001-aaaaaaaa"]), Ok(Some(one.clone())));
        assert_eq!(
            base(&["1000000000001-aaaaaaaa", "1000000000002-bbbbbbbb"]),
            Ok(Some(two.clone()))
        );
        // A card that landed is in the tip: nothing to stand on.
        assert_eq!(base(&["1000000000005-eeeeeeee"]), Ok(None));
        // No pass kept, a pass on another base, a card not on file: not
        // stacked, with why.
        assert!(
            base(&["1000000000003-cccccccc"])
                .unwrap_err()
                .contains("kept no pass")
        );
        assert!(
            base(&["1000000000001-aaaaaaaa", "1000000000004-dddddddd"])
                .unwrap_err()
                .contains("passed on")
        );
        assert!(
            base(&["1000000000009-ffffffff"])
                .unwrap_err()
                .contains("isn't on file")
        );
    }

    #[test]
    fn a_patch_takes_the_lane_its_files_need() {
        let g = "mosshop";
        let lane = |fs: &[&str]| lane_of(&fs.iter().map(|f| f.to_string()).collect::<Vec<_>>(), g);
        assert_eq!(lane(&["mosshop/NOTES.md", "README.md"]), Lane::Free);
        // What scores nothing, a row per case: a lock, a scoreboard line,
        // both with notes. Each used to score the whole corpus.
        for free in [
            &["mosshop/approved.toml"][..],
            &["mosshop/scoreboard.toml"],
            &[
                "mosshop/approved.toml",
                "mosshop/scoreboard.toml",
                "mosshop/x.md",
            ],
        ] {
            assert_eq!(lane(free), Lane::Free, "{free:?}");
        }
        // Another game's lock isn't this game's, and a lock with a model
        // change scores as the model change does.
        assert_eq!(lane(&["other/approved.toml"]), Lane::Behaviour);
        assert_eq!(
            lane(&["mosshop/approved.toml", "mosshop/model.toml"]),
            Lane::Picture
        );
        assert_eq!(
            lane(&["mosshop/approved.toml", "mosshop/mapping.toml"]),
            Lane::Behaviour
        );
        assert_eq!(
            lane(&["mosshop/themes/kit/a.pix", "mosshop/x.md"]),
            Lane::Picture
        );
        assert_eq!(lane(&["mosshop/model.toml"]), Lane::Picture);
        assert_eq!(lane(&["mosshop/mapping.toml"]), Lane::Behaviour);
        assert_eq!(
            lane(&["mosshop/ext/src/lib.rs", "mosshop/x.md"]),
            Lane::Behaviour
        );
        assert_eq!(lane(&["other/model.toml"]), Lane::Behaviour);
    }

    /// A batch settled by a stand-in for the gate's try: patches in `bad`
    /// fail whenever they're in the tree, and a passing try commits its
    /// set. Returns each patch's verdict and the sets tried.
    fn settle_with(n: usize, bad: &[usize], unapplied: &[usize]) -> (Vec<bool>, Vec<Vec<usize>>) {
        let base = State {
            commit: "tip".into(),
            rows: Rows::new(),
            json: PathBuf::new(),
            commits: Vec::new(),
            remeasured: false,
        };
        let mut tried: Vec<Vec<usize>> = Vec::new();
        let mut try_set = |b: &State, set: &[usize], _: &mut Vec<String>| {
            tried.push(set.to_vec());
            if let Some(&i) = set.iter().find(|i| unapplied.contains(i)) {
                return Ok(Tried::Item(
                    i,
                    Failed {
                        why: "doesn't apply".into(),
                        phase: "patch",
                    },
                ));
            }
            if b.commits
                .iter()
                .map(|c| c.0)
                .chain(set.iter().copied())
                .any(|i| bad.contains(&i))
            {
                return Ok(Tried::Fail(Failed {
                    why: "worse".into(),
                    phase: "corpus",
                }));
            }
            let mut s = b.clone();
            s.commits.extend(set.iter().map(|&i| (i, format!("c{i}"))));
            Ok(Tried::Pass(s))
        };
        let mut verdicts = vec![None; n];
        let all: Vec<usize> = (0..n).collect();
        let end = settle(
            &base,
            &all,
            None,
            &mut verdicts,
            &mut Vec::new(),
            &mut try_set,
        )
        .unwrap();
        let passed: Vec<usize> = end.commits.iter().map(|c| c.0).collect();
        let pass: Vec<bool> = verdicts.iter().map(|v| matches!(v, Some(Ok(())))).collect();
        for (i, p) in pass.iter().enumerate() {
            assert_eq!(*p, passed.contains(&i), "patch {i}");
        }
        (pass, tried)
    }

    #[test]
    fn a_batch_lands_in_one_try_and_a_failure_is_found_by_halves() {
        // Six that pass: one try.
        let (pass, tried) = settle_with(6, &[], &[]);
        assert!(pass.iter().all(|p| *p));
        assert_eq!(tried, vec![vec![0, 1, 2, 3, 4, 5]]);
        // The fifth fails: the whole set, the first half, then the second
        // half is known to fail on top of it and isn't tried whole.
        let (pass, tried) = settle_with(6, &[4], &[]);
        assert_eq!(pass, [true, true, true, true, false, true]);
        assert_eq!(
            tried,
            vec![
                vec![0, 1, 2, 3, 4, 5],
                vec![0, 1, 2],
                vec![3],
                vec![4],
                vec![5]
            ]
        );
        // Three queued patches land in one run of the checks; with a bad
        // middle one, the other two land and it fails alone.
        let (pass, tried) = settle_with(3, &[], &[]);
        assert_eq!((pass, tried), (vec![true; 3], vec![vec![0, 1, 2]]));
        let (pass, tried) = settle_with(3, &[1], &[]);
        assert_eq!(pass, [true, false, true]);
        assert!(tried.len() <= 4, "{tried:?}");
        // One that doesn't apply drops out without a split.
        let (pass, tried) = settle_with(3, &[], &[1]);
        assert_eq!(pass, [true, false, true]);
        assert_eq!(tried, vec![vec![0, 1, 2], vec![0, 2]]);
        // Alone, a failing patch is tried once.
        let (pass, tried) = settle_with(1, &[0], &[]);
        assert_eq!((pass, tried.len()), (vec![false], 1));
    }

    /// A repository with `model.toml` of ten lines, committed, and a
    /// plain diff that changes its second line.
    fn repo_with_patch() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let run = |args: &[&str]| git(d, args).unwrap();
        run(&["init", "-q"]);
        run(&["config", "user.email", "gate@test"]);
        run(&["config", "user.name", "gate test"]);
        run(&["config", "commit.gpgsign", "false"]);
        run(&["config", "core.hooksPath", "/dev/null"]);
        let lines: Vec<String> = (0..10).map(|i| format!("a{i} = {i}")).collect();
        fs::write(d.join("model.toml"), lines.join("\n") + "\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "base"]);
        let mut changed = lines.clone();
        changed[1] = "a1 = 100".into();
        fs::write(d.join("model.toml"), changed.join("\n") + "\n").unwrap();
        let diff = run(&["diff"]) + "\n";
        run(&["checkout", "-q", "--", "model.toml"]);
        let patch = d.join("fix.patch");
        fs::write(&patch, diff).unwrap();
        (t, patch)
    }

    /// A try's stack of patches goes through the hook once, with every
    /// patch's change staged on the try's base; each patch alone only when
    /// that run refuses, to name the one at fault, or when two patches
    /// change the same file (gate-runs-the-commit-hook-once-a-stack).
    #[test]
    fn a_stack_goes_through_the_hook_once_and_each_patch_alone_only_to_find_the_refused_one() {
        let (t, _) = repo_with_patch();
        let d = t.path();
        let g = |args: &[&str]| git(d, args).unwrap();
        // Each patch's commit, by index into the batch, and its files.
        let stack = |files: &[&str]| -> (String, Vec<(usize, String)>, Vec<Vec<String>>) {
            let base = g(&["rev-parse", "HEAD"]);
            let mut commits = Vec::new();
            let mut each = Vec::new();
            for (i, f) in files.iter().enumerate() {
                fs::write(d.join(f), format!("patch {i}\n")).unwrap();
                g(&["add", "--", f]);
                g(&["commit", "-q", "-m", f]);
                commits.push((i, g(&["rev-parse", "HEAD"])));
                each.push(vec![f.to_string()]);
            }
            (base, commits, each)
        };
        // A made-up hook: the files staged against HEAD at each run, and a
        // refusal of any ROM image among them.
        let runs = std::cell::RefCell::new(Vec::<Vec<String>>::new());
        let hook = |t: &Path| -> std::result::Result<(), String> {
            let staged: Vec<String> = git(t, &["diff", "--cached", "--name-only"])
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect();
            runs.borrow_mut().push(staged.clone());
            match staged.iter().find(|f| f.ends_with(".nes")) {
                Some(f) => Err(format!("refusing {f}")),
                None => Ok(()),
            }
        };
        let left_at_top = |commits: &[(usize, String)]| {
            assert_eq!(g(&["rev-parse", "HEAD"]), commits.last().unwrap().1);
            assert_eq!(g(&["diff", "--cached", "--name-only"]), "");
        };

        // Three patches the hook passes: one run, over all three.
        let (base, commits, each) = stack(&["a.md", "b.md", "c.md"]);
        assert_eq!(
            stack_hook(d, &base, &commits, &each, 3, &hook).unwrap(),
            None
        );
        assert_eq!(*runs.borrow(), vec![vec!["a.md", "b.md", "c.md"]]);
        left_at_top(&commits);

        // One refused among three: the stack's run, then each alone until
        // the refused one, which is named.
        runs.borrow_mut().clear();
        let (base, commits, each) = stack(&["d.md", "rom.nes", "e.md"]);
        let refused = stack_hook(d, &base, &commits, &each, 3, &hook).unwrap();
        assert_eq!(refused, Some((1, "refusing rom.nes".to_owned())));
        assert_eq!(
            *runs.borrow(),
            vec![
                vec!["d.md", "e.md", "rom.nes"],
                vec!["d.md"],
                vec!["rom.nes"]
            ]
        );
        left_at_top(&commits);

        // Two patches to one file: the later one's bytes would hide the
        // earlier's, so each goes alone.
        runs.borrow_mut().clear();
        let (base, commits, each) = stack(&["f.md", "f.md"]);
        assert_eq!(
            stack_hook(d, &base, &commits, &each, 2, &hook).unwrap(),
            None
        );
        assert_eq!(*runs.borrow(), vec![vec!["f.md"], vec!["f.md"]]);
        left_at_top(&commits);

        // A patch alone: its one run says.
        runs.borrow_mut().clear();
        let (base, commits, each) = stack(&["other.nes"]);
        let refused = stack_hook(d, &base, &commits, &each, 1, &hook).unwrap();
        assert_eq!(refused, Some((0, "refusing other.nes".to_owned())));
        assert_eq!(runs.borrow().len(), 1);
        left_at_top(&commits);
    }

    /// A made-up game with no ROM, Moss Pond, that the tip of `games`
    /// doesn't have yet: a patch that creates its package adds it, and its
    /// first score passes when every clip makes; a patch that only touches
    /// the missing game fails in words.
    #[test]
    fn a_patch_may_add_a_game_the_tip_doesnt_have() {
        let (t, _) = repo_with_patch();
        let d = t.path();
        let g = |args: &[&str]| git(d, args).unwrap();
        let rel = Path::new("moss-pond");
        assert!(!on_tip(d, "HEAD", rel));
        fs::create_dir_all(d.join(rel)).unwrap();
        fs::write(
            d.join("moss-pond/package.toml"),
            "[package]\nid = \"moss-pond\"\n",
        )
        .unwrap();
        fs::write(d.join("moss-pond/corpus.toml"), "[[clip]]\nid = \"walk\"\n").unwrap();
        g(&["add", "-N", "moss-pond"]);
        let adds = d.join("adds.patch");
        fs::write(&adds, g(&["diff"]) + "\n").unwrap();
        g(&["rm", "-q", "-r", "--cached", "moss-pond"]);
        fs::remove_dir_all(d.join(rel)).unwrap();
        let files: Vec<String> = git(d, &["apply", "--numstat", &adds.to_string_lossy()])
            .unwrap()
            .lines()
            .filter_map(|l| l.split('\t').nth(2).map(str::to_owned))
            .collect();
        assert_eq!(new_game_problem(&files, "moss-pond"), None);
        assert_eq!(apply_how(d, &adds, true).unwrap(), None);
        g(&["commit", "-q", "-m", "Moss Pond"]);
        assert!(on_tip(d, "HEAD", rel));
        // Only a note in the game's folder: no package, so no game.
        let note = vec!["moss-pond/NOTES.md".to_owned()];
        let why = new_game_problem(&note, "moss-pond").unwrap();
        assert!(
            why.contains("doesn't create moss-pond/package.toml"),
            "{why}"
        );
        // The first score: every clip makes, whatever its score.
        let mut walk = row(100, 40);
        walk.raw = json!({"id": "walk"});
        let mut rows: Rows = vec![("walk".into(), walk), ("jump".into(), row(50, 50))];
        let line = first_baseline(&rows).unwrap();
        assert_eq!(
            line,
            "first baseline: 2 clips, 1 at 100%, 90/150 frames together"
        );
        // And later gates hold to it as usual.
        assert!(worse(&rows, &rows).is_none());
        rows[1].1.error = Some("the recording ended early".into());
        let why = first_baseline(&rows).unwrap_err();
        assert_eq!(
            why,
            "1 of 2 clips don't make: jump: the recording ended early"
        );
        assert!(first_baseline(&Rows::new()).is_err());
    }

    /// Moves the repository's tip: line `n` of model.toml becomes `text`.
    fn move_tip(d: &Path, n: usize, text: &str) {
        let body = fs::read_to_string(d.join("model.toml")).unwrap();
        let mut lines: Vec<&str> = body.lines().collect();
        lines[n] = text;
        fs::write(d.join("model.toml"), lines.join("\n") + "\n").unwrap();
        git(d, &["commit", "-q", "-am", "moved"]).unwrap();
    }

    #[test]
    fn a_patch_on_an_older_tip_is_merged_three_ways_or_fails_with_its_conflicts() {
        // As it is on its own tip.
        let (t, patch) = repo_with_patch();
        assert_eq!(apply_how(t.path(), &patch, true).unwrap(), None);
        // The tip moved far from the patch's lines: it still applies as
        // it is, with an offset.
        let (t, patch) = repo_with_patch();
        move_tip(t.path(), 8, "a8 = 80");
        assert_eq!(apply_how(t.path(), &patch, true).unwrap(), None);
        // The tip moved inside the hunk's context, so it only goes on by
        // a three-way merge.
        let (t, patch) = repo_with_patch();
        move_tip(t.path(), 4, "a4 = 40");
        assert!(apply_how(t.path(), &patch, false).is_err());
        git(t.path(), &["reset", "-q", "--hard"]).unwrap();
        let note = apply_how(t.path(), &patch, true).unwrap().unwrap();
        assert!(note.contains("merged three ways"), "{note}");
        let body = fs::read_to_string(t.path().join("model.toml")).unwrap();
        assert!(
            body.contains("a1 = 100\na2 = 2\na3 = 3\na4 = 40\n"),
            "{body}"
        );
        // The tip changed the same line: a conflict, by file, and the
        // tree is left clean.
        let (t, patch) = repo_with_patch();
        move_tip(t.path(), 1, "a1 = 7");
        let e = apply_how(t.path(), &patch, true).unwrap_err();
        assert!(e.contains("conflicts in model.toml"), "{e}");
        assert_eq!(
            git(t.path(), &["status", "--porcelain", "--untracked-files=no"]).unwrap(),
            ""
        );
    }

    /// Two patches that each change CLI.md conflict there; the merge takes
    /// the tip's side, which the tool gate writes again with the merged gp.
    #[test]
    fn a_conflict_in_a_generated_file_is_no_conflict() {
        let (t, _) = repo_with_patch();
        let d = t.path();
        let g = |args: &[&str]| git(d, args).unwrap();
        fs::write(d.join("CLI.md"), "a\n").unwrap();
        g(&["add", "CLI.md"]);
        g(&["commit", "-q", "-m", "page"]);
        fs::write(d.join("CLI.md"), "a\nc\n").unwrap();
        let diff = g(&["diff"]) + "\n";
        g(&["checkout", "-q", "--", "CLI.md"]);
        let patch = d.join("c.patch");
        fs::write(&patch, diff).unwrap();
        fs::write(d.join("CLI.md"), "a\nb\n").unwrap();
        g(&["commit", "-q", "-am", "b landed"]);
        let note = apply_how(d, &patch, true).unwrap().unwrap();
        assert!(note.contains("CLI.md written again"), "{note}");
        assert_eq!(fs::read_to_string(d.join("CLI.md")).unwrap(), "a\nb\n");
    }

    /// Row trouble-card-failed-in-the-last-hour-fail-patch-cfbfe0: a patch
    /// adds picture lines to a theme's list and a record beside it, and the
    /// same lines land on the tip first, laid out with a comment over each.
    /// The list conflicts, but the tip holds the patch's lines: it keeps the
    /// tip's side and the record comes in. A line the tip lacks, or one it
    /// has only as often as before the patch, is still a conflict.
    #[test]
    fn a_conflict_the_tip_holds_already_is_no_conflict() {
        let setup = |landed: &str| {
            let (t, _) = repo_with_patch();
            let d = t.path().to_path_buf();
            let g = |args: &[&str]| git(&d, args).unwrap();
            fs::create_dir_all(d.join("rooftop/theme")).unwrap();
            let list = d.join("rooftop/theme/art.txt");
            fs::write(&list, "pic a a.png\npic z z.png\n").unwrap();
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", "list"]);
            fs::write(
                &list,
                "pic a a.png\npic z z.png\npic b b.png\npic c c.png\n",
            )
            .unwrap();
            fs::write(d.join("rooftop/theme/b.json"), "{}\n").unwrap();
            g(&["add", "-A"]);
            let diff = g(&["diff", "--cached"]) + "\n";
            g(&["reset", "-q", "--hard"]);
            let patch = d.join("card.patch");
            fs::write(&patch, diff).unwrap();
            fs::write(&list, landed).unwrap();
            g(&["commit", "-q", "-am", "landed another way"]);
            (t, patch)
        };
        let both = "pic a a.png\npic z z.png\n\n# fitted\npic b b.png\n\n# fitted\npic c c.png\n";
        let (t, patch) = setup(both);
        let d = t.path();
        let note = apply_how(d, &patch, true).unwrap().unwrap();
        assert!(
            note.contains("rooftop/theme/art.txt as the tip has it"),
            "{note}"
        );
        assert_eq!(
            fs::read_to_string(d.join("rooftop/theme/art.txt")).unwrap(),
            both
        );
        assert_eq!(
            fs::read_to_string(d.join("rooftop/theme/b.json")).unwrap(),
            "{}\n"
        );
        // The tip has one of the two lines: a conflict, as before.
        let (t, patch) = setup("pic a a.png\npic z z.png\n\n# fitted\npic b b.png\n");
        let e = apply_how(t.path(), &patch, true).unwrap_err();
        assert!(e.contains("conflicts in rooftop/theme/art.txt"), "{e}");
        assert!(!t.path().join("rooftop/theme/b.json").exists());
    }

    /// Row trouble-card-failed-in-the-last-hour-fail-patch-b33db4: a card
    /// adds a pose's lines to a theme's made-from.txt, where its fit wrote
    /// a `placed NAME with` line again at the end with the figures it held
    /// to then, one of them changed. The same pose landed on the tip by hand first, with that
    /// line kept where it was and a figure taken off it. The tip holds the
    /// card's change: it keeps the tip's side and the card's record comes
    /// in. A tip that lacks the pose's own line is still a conflict.
    #[test]
    fn a_made_from_placed_with_line_the_tip_holds_otherwise_is_no_conflict() {
        let base = "gp-made-from 1\ncell sheet-01 A01 sprite-guest-01\n\
                    placed sprite-hand-24 with sprite-guest-01 sprite-guest-b1@3\n\
                    kept sprite-guest-24@3 (B01's; A02 shares it)\n";
        let card = "gp-made-from 1\ncell sheet-01 A01 sprite-guest-01\n\
                    kept sprite-guest-24@3 (B01's; A02 shares it)\n\
                    cell sheet-09 I01 sprite-guest-b1@3\nfit model sprite-guest-b1@3\n\
                    placed sprite-hand-24 with sprite-guest-01 sprite-guest-c1@3\n";
        let setup = |landed: &str| {
            let (t, _) = repo_with_patch();
            let d = t.path().to_path_buf();
            let g = |args: &[&str]| git(&d, args).unwrap();
            fs::create_dir_all(d.join("rooftop/theme")).unwrap();
            let made = d.join("rooftop/theme/made-from.txt");
            fs::write(&made, base).unwrap();
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", "record"]);
            fs::write(&made, card).unwrap();
            fs::write(d.join("rooftop/theme/I01.json"), "{}\n").unwrap();
            g(&["add", "-A"]);
            let diff = g(&["diff", "--cached"]) + "\n";
            g(&["reset", "-q", "--hard"]);
            let patch = d.join("card.patch");
            fs::write(&patch, diff).unwrap();
            fs::write(&made, landed).unwrap();
            g(&["commit", "-q", "-am", "landed by hand"]);
            (t, patch)
        };
        let by_hand = "gp-made-from 1\ncell sheet-01 A01 sprite-guest-01\n\
                       placed sprite-hand-24 with sprite-guest-01\n\
                       kept sprite-guest-24@3 (B01's; A02 shares it)\n\
                       cell sheet-09 I01 sprite-guest-b1@3\nfit model sprite-guest-b1@3\n";
        let (t, patch) = setup(by_hand);
        let d = t.path();
        let note = apply_how(d, &patch, true).unwrap().unwrap();
        assert!(
            note.contains("rooftop/theme/made-from.txt as the tip has it"),
            "{note}"
        );
        assert_eq!(
            fs::read_to_string(d.join("rooftop/theme/made-from.txt")).unwrap(),
            by_hand
        );
        assert_eq!(
            fs::read_to_string(d.join("rooftop/theme/I01.json")).unwrap(),
            "{}\n"
        );
        // The tip took the figure off but has no line of the pose: a
        // conflict, as before.
        let (t, patch) = setup(
            "gp-made-from 1\ncell sheet-01 A01 sprite-guest-01\n\
             placed sprite-hand-24 with sprite-guest-01\n\
             kept sprite-guest-24@3 (B01's; A02 shares it)\nfit model sprite-guest-b1@3\n",
        );
        let e = apply_how(t.path(), &patch, true).unwrap_err();
        assert!(
            e.contains("conflicts in rooftop/theme/made-from.txt"),
            "{e}"
        );
        assert!(!t.path().join("rooftop/theme/I01.json").exists());
        // Only made-from.txt reads such a line by its name.
        assert_eq!(held_line("a/art.txt", "placed x with y"), "placed x with y");
        assert_eq!(
            held_line("a/made-from.txt", "placed x with y z"),
            "placed x with"
        );
        assert_eq!(held_line("a/made-from.txt", "placed x y"), "placed x y");
    }

    /// CLI.md is written again with the tree's gp and staged; a second
    /// time there is nothing to write.
    #[test]
    fn the_generated_files_are_written_again_with_the_trees_gp() {
        let (t, _) = repo_with_patch();
        let d = t.path();
        let g = |args: &[&str]| git(d, args).unwrap();
        fs::write(d.join("CLI.md"), "cli\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "patch one"]);
        // A gp whose commands are a and b, as the merged code has them.
        let bin = tempfile::tempdir().unwrap();
        let gp = bin.path().join("gp");
        fs::write(&gp, "#!/bin/sh\nprintf 'a\\nb\\n' > \"$3\"\n").unwrap();
        gp_mcp::proc::make_executable(&gp).unwrap();
        assert!(regenerate(d, &gp).unwrap());
        assert_eq!(fs::read_to_string(d.join("CLI.md")).unwrap(), "a\nb\n");
        assert_eq!(g(&["diff", "--cached", "--name-only"]), "CLI.md");
        g(&["commit", "-q", "-m", "written"]);
        assert!(!regenerate(d, &gp).unwrap());
        assert!(generated_file("CLI.md"));
        assert!(!generated_file("docs/gate.md"));
    }

    /// Two patches made on one tip each append a dated row to the notes
    /// log (an append-only file) and change model.toml apart; the second,
    /// on the tip the first moved, merges with both rows kept in date
    /// order. A patch that changes a row the base has still conflicts.
    #[test]
    fn two_patches_appending_rows_to_an_append_only_file_keep_both() {
        let (t, _) = repo_with_patch();
        let d = t.path();
        let run = |args: &[&str]| git(d, args).unwrap();
        let log = d.join(crate::gate_append::APPEND_ONLY[0]);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let head = "## 5. Notes log\n\n| Date | Branch | Finding |\n|---|---|---|\n";
        let row = |date: &str, what: &str| format!("| {date} | lane | {what} |\n");
        let old = row("2026-11-02", "old");
        fs::write(&log, format!("{head}{old}")).unwrap();
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "log"]);
        let patch_of = |name: &str, line: usize, rows: &str| -> PathBuf {
            let body = fs::read_to_string(d.join("model.toml")).unwrap();
            let mut lines: Vec<String> = body.lines().map(str::to_owned).collect();
            lines[line] = format!("a{line} = {}", line * 100);
            fs::write(d.join("model.toml"), lines.join("\n") + "\n").unwrap();
            fs::write(&log, format!("{head}{old}{rows}")).unwrap();
            let diff = run(&["diff"]) + "\n";
            run(&["checkout", "-q", "--", "."]);
            let p = d.join(name);
            fs::write(&p, diff).unwrap();
            p
        };
        let (first_row, second_row) = (row("2026-11-04", "first"), row("2026-11-03", "second"));
        let first = patch_of("first.patch", 1, &first_row);
        let second = patch_of("second.patch", 8, &second_row);
        fs::write(&log, format!("{head}{}", row("2026-11-02", "changed"))).unwrap();
        let changes = run(&["diff"]) + "\n";
        run(&["checkout", "-q", "--", "."]);
        assert_eq!(apply_how(d, &first, true).unwrap(), None);
        run(&["commit", "-q", "-m", "first"]);
        let said = apply_how(d, &second, true).unwrap().unwrap();
        assert!(said.contains("by its added rows"), "{said}");
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            format!("{head}{old}{second_row}{first_row}")
        );
        let model = fs::read_to_string(d.join("model.toml")).unwrap();
        assert!(
            model.contains("a1 = 100\n") && model.contains("a8 = 800\n"),
            "{model}"
        );
        assert_eq!(run(&["diff", "--name-only", "--diff-filter=U"]), "");
        run(&["commit", "-q", "-m", "second"]);
        // A patch that changes the base's row conflicts, and the tree is
        // left clean.
        let p = d.join("changes.patch");
        fs::write(&p, changes).unwrap();
        let e = apply_how(d, &p, true).unwrap_err();
        assert!(e.contains("conflicts in docs/research"), "{e}");
        assert_eq!(run(&["status", "--porcelain", "--untracked-files=no"]), "");
    }

    /// A patch made on a model's hand-laid text (comments, another table
    /// order) merges onto a tip that made the text canonical: the three
    /// stages are merged through their canonical texts, so the patch lands
    /// as the facts it changes and the result is canonical. A patch whose
    /// fact clashes with the tip's still conflicts.
    #[test]
    fn a_patch_on_a_models_old_layout_merges_onto_its_canonical_text() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let run = |args: &[&str]| git(d, args).unwrap();
        run(&["init", "-q"]);
        run(&["config", "user.email", "gate@test"]);
        run(&["config", "user.name", "gate test"]);
        run(&["config", "commit.gpgsign", "false"]);
        run(&["config", "core.hooksPath", "/dev/null"]);
        let f = "g/model.toml";
        fs::create_dir_all(d.join("g")).unwrap();
        let old = "# A hand-laid model: a comment, and the counters before the header.\n\
                   [counters.lives]\nstart = 3\n\n[counters.score]\nstart = 2\n\n\
                   [model]\nschema = \"0.4\"\nname = \"g\"\ntitle = \"G\"\nsource = \"g\"\n\
                   view = \"side\"\nframe_rate = \"60\"\nsystems = [\"rules\"]\n";
        fs::write(d.join(f), old).unwrap();
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "base"]);
        let patch_of = |name: &str, from: &str, to: &str| -> PathBuf {
            fs::write(d.join(f), old.replace(from, to)).unwrap();
            let diff = run(&["diff"]) + "\n";
            run(&["checkout", "-q", "--", "."]);
            let p = d.join(name);
            fs::write(&p, diff).unwrap();
            p
        };
        let lives = patch_of("lives.patch", "start = 3", "start = 5");
        let clash = patch_of("clash.patch", "start = 2", "start = 7");
        // The tip: canonical, and the score's start changed.
        let canon = |text: &str| canonical_text(f, text).unwrap();
        let tip = canon(&old.replace("start = 2", "start = 1"));
        assert_ne!(tip, old);
        fs::write(d.join(f), &tip).unwrap();
        run(&["commit", "-q", "-am", "canonical"]);
        assert!(git(d, &["apply", "--check", &lives.to_string_lossy()]).is_err());
        let said = apply_how(d, &lives, true).unwrap().unwrap();
        assert!(
            said.contains("model.toml through its canonical form"),
            "{said}"
        );
        let merged = fs::read_to_string(d.join(f)).unwrap();
        assert_eq!(
            merged,
            canon(
                &old.replace("start = 3", "start = 5")
                    .replace("start = 2", "start = 1")
            )
        );
        assert_eq!(run(&["diff", "--name-only", "--diff-filter=U"]), "");
        run(&["commit", "-q", "-m", "lives"]);
        let e = apply_how(d, &clash, true).unwrap_err();
        assert!(e.ends_with("conflicts in g/model.toml"), "{e}");
        assert_eq!(run(&["status", "--porcelain", "--untracked-files=no"]), "");
        assert!(canonical_file("templates/mosshop/model.toml"));
        assert!(canonical_file("mosshop/fidelity.toml"));
        assert!(!canonical_file("mosshop/themes/model.toml"));
    }

    /// The loads guard: a ROM the package loads only to play, named as the
    /// corpus's target or the template's source, is refused; a game with
    /// one ROM scored and another only played passes.
    #[test]
    fn a_rom_loaded_only_to_play_is_never_a_source() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let (scored, played) = ("a".repeat(64), "b".repeat(64));
        fs::write(
            d.join("package.toml"),
            format!(
                "[[rom.entry]]\nid = \"g-scored\"\nrole = \"scored\"\nsha256 = \"{scored}\"\n\n[[rom.entry]]\nid = \"g-played\"\nrole = \"play\"\nsha256 = \"{played}\"\n"
            ),
        )
        .unwrap();
        fs::write(
            d.join("template.toml"),
            format!("[source]\nid = \"g-scored\"\naccepts = [\"{scored}\"]\n\n[[loads]]\nsource = \"g-played\"\naccepts = [\"{played}\"]\n"),
        )
        .unwrap();
        fs::write(
            d.join("corpus.toml"),
            format!("[target]\ngame = \"g-scored\"\nrom = \"{scored}\"\n"),
        )
        .unwrap();
        assert!(loads_problems(d).is_empty());
        fs::write(
            d.join("corpus.toml"),
            format!("[target]\ngame = \"g-scored\"\nrom = \"{played}\"\n"),
        )
        .unwrap();
        let p = loads_problems(d);
        assert_eq!(p.len(), 1);
        assert!(
            p[0].starts_with("corpus.toml [target] rom names bbbb"),
            "{p:?}"
        );
        fs::write(d.join("template.toml"), "[source]\nid = \"g-played\"\n").unwrap();
        assert_eq!(loads_problems(d).len(), 2);
    }
}

/// What `--import` imports: the clips it removes and may change
/// (`--removes`, `--replaces`), the sessions it reads (`--session`, empty:
/// all) and the changelog's line (`--says`).
struct ImportWhat<'a> {
    removes: &'a [String],
    replaces: &'a [String],
    sessions: &'a [String],
    says: Option<&'a str>,
}

/// What `--import` made: nothing to gate, or a patch and its message.
enum Imported {
    Nothing(Outcome),
    Patch(PathBuf, String),
}

/// `gp corpus import GAME --write` on the tip of `onto`, in a worktree of
/// its own under the gate's home, from the person's sessions
/// (`paths.home`): the result is a patch for the gate to take like any
/// other. The import removes only the clips `--removes` names; the same
/// names then let the removed-clips check pass. Ported from game-printer's
/// gate.rs; the plan keeps no curves here, so no run measures them.
fn import_patch(
    repo: &Path,
    rel: &Path,
    onto: &str,
    home: &Path,
    paths: &Paths,
    what: &ImportWhat,
) -> Result<Imported> {
    let game = repo
        .join(rel)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rel_s = rel.to_string_lossy().into_owned();
    let dir = home
        .join("work")
        .join("import")
        .join(format!("{game}-{}", std::process::id()));
    let tip = git(repo, &["rev-parse", onto])?;
    git(
        repo,
        &["worktree", "add", "--detach", &dir.to_string_lossy(), &tip],
    )?;
    let made = (|| -> Result<Imported> {
        let o = crate::corpus_import::run(
            &crate::corpus_import::Args {
                game: &game,
                template: Some(&dir.join(rel)),
                from: Some(&paths.home),
                write: true,
                says: what.says,
                date: None,
                remove: what.removes,
                replace: what.replaces,
                sessions: what.sessions,
            },
            paths,
        )?;
        let v = o.json;
        git(&dir, &["add", "-A", "--", &rel_s])?;
        // Untrimmed: a patch's last context line may be a lone space.
        let diff = String::from_utf8(
            Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(["diff", "--cached", "--binary"])
                .output()
                .context("running git diff")?
                .stdout,
        )?;
        if diff.trim().is_empty() {
            return Ok(Imported::Nothing(Outcome::ok(
                json!({"verdict": "PASS", "landed": false, "import": v}),
                "PASS: the corpus has every clip of the sessions; nothing to land".to_owned(),
            )));
        }
        let ids = |k: &str| {
            v[k].as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        };
        let mut what = Vec::new();
        for k in ["added", "changed", "removed"] {
            let i = ids(k);
            if !i.is_empty() {
                what.push(format!("{k} {i}"));
            }
        }
        if what.is_empty() {
            what.push("the corpus plan".into());
        }
        let msg = format!(
            "{game} corpus {}: {} (gp corpus import)",
            v["corpus"]["suggests"].as_str().unwrap_or(""),
            what.join("; ")
        );
        let file = home
            .join("work")
            .join("import")
            .join(format!("{game}-{}.patch", std::process::id()));
        fs::write(&file, diff)?;
        Ok(Imported::Patch(file, msg))
    })();
    let _ = git(
        repo,
        &["worktree", "remove", "--force", &dir.to_string_lossy()],
    );
    made
}

/// Writes the status file for a landed patch into the person's
/// `$GP_HOME` (not the gate's), and says where, or why not.
fn status_line(c: &Ctx, commit: &str, base: &Rows, new: &Rows) -> String {
    let tree_game = c.tree.join(&c.rel);
    let game = c.copy.clone().unwrap_or_else(|| c.repo.join(&c.rel));
    let home = match gp_evidence::Paths::from_env() {
        Ok(p) => p.home,
        Err(e) => return format!("status not written: {e:#}"),
    };
    let title = git(&c.tree, &["log", "-1", "--format=%s", commit]).unwrap_or_default();
    let when = git(&c.tree, &["log", "-1", "--format=%cI", commit]).unwrap_or_default();
    let hash = {
        let mut b = fs::read(tree_game.join(gp_model::MODEL_FILE)).unwrap_or_default();
        b.extend(fs::read(tree_game.join(gp_interp::mapping::MAPPING_FILE)).unwrap_or_default());
        gp_evidence::Hash::of(&b).to_string()
    };
    let name = game
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match write_status(&home, &name, commit, (&title, &when), &hash, base, new) {
        Ok(f) => format!("status: {}", f.display()),
        Err(e) => format!("status not written: {e:#}"),
    }
}

/// A clip ID's mechanic session and clip number: `mosshop.clear-1.001`.
fn session_of(id: &str) -> (String, Option<u64>) {
    let mut parts = id.rsplitn(2, '.');
    let n = parts.next().and_then(|n| n.parse().ok());
    let rest = parts.next().unwrap_or("");
    let session = rest.split_once('.').map_or(rest, |(_, s)| s);
    (session.to_owned(), n)
}

/// Frames together over frames, straight through, and in resync for the
/// long runs, summed over `rows`.
fn totals<'a>(rows: impl Iterator<Item = &'a Row>) -> (u64, u64, u64, u64) {
    let (mut t, mut f, mut rt, mut rf) = (0, 0, 0, 0);
    for r in rows {
        t += r.together;
        f += r.frames;
        if let (Some(a), Some(b)) = (
            r.raw["stretches"]["together"].as_u64(),
            r.raw["stretches"]["frames"].as_u64(),
        ) {
            rt += a;
            rf += b;
        }
    }
    (t, f, rt, rf)
}

fn pct(a: u64, b: u64) -> Value {
    match (a * 1000).checked_div(b) {
        None => Value::Null,
        Some(q) => json!((q as f64) / 10.0),
    }
}

fn together_json(t: u64, f: u64) -> Value {
    if f == 0 {
        Value::Null
    } else {
        json!({"together": t, "of": f, "pct": pct(t, f)})
    }
}

/// The scoring status the mechanic page and `gp mechanic queue` read:
/// `$GP_HOME/work/refine/<game>/status.json`, written to a temporary file
/// and renamed, with the last five merges. Ported from game-printer's
/// gate.rs.
pub(crate) fn write_status(
    home: &Path,
    game: &str,
    commit: &str,
    (title, at): (&str, &str),
    hash: &str,
    base: &Rows,
    new: &Rows,
) -> Result<PathBuf> {
    let dir = home.join("work").join("refine").join(game);
    fs::create_dir_all(&dir)?;
    let file = dir.join("status.json");
    let old: Value = fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let clip_json = |id: &str, r: &Row| -> Value {
        let (session, n) = session_of(id);
        let start = r.raw["start"].as_u64();
        let st = &r.raw["stretches"];
        json!({
            "id": id,
            "mechanic": session,
            "clip": n,
            "start": start,
            "frames": r.frames,
            "straight": together_json(r.together, r.frames),
            "resync": together_json(st["together"].as_u64().unwrap_or(0), st["frames"].as_u64().unwrap_or(0)),
            "longest_exact": st["longest_any"].as_u64().map(|f| json!({"frames": f, "from": Value::Null})),
            "first_split": r.first.as_ref().map(|(f, of, p)| json!({
                "frame": of, "clip_frame": f, "what": format!("{p} apart"), "paths": [p], "owner": Value::Null})),
            "draws": Value::Null,
            "bars": r.raw["bars"].clone(),
        })
    };
    let mut sessions: Vec<String> = Vec::new();
    for (id, _) in new {
        let s = session_of(id).0;
        if !sessions.contains(&s) {
            sessions.push(s);
        }
    }
    let row_pct = |rows: &Rows, s: &str| {
        let (t, f, _, _) = totals(
            rows.iter()
                .filter(|(i, _)| session_of(i).0 == s)
                .map(|(_, r)| r),
        );
        pct(t, f)
    };
    let rows: Vec<Value> = sessions
        .iter()
        .map(|s| {
            let mine: Vec<(&String, &Row)> = new
                .iter()
                .filter(|(i, _)| &session_of(i).0 == s)
                .map(|(i, r)| (i, r))
                .collect();
            let (t, f, rt, rf) = totals(mine.iter().map(|(_, r)| *r));
            let best = mine
                .iter()
                .filter_map(|(i, r)| {
                    r.raw["stretches"]["longest_any"]
                        .as_u64()
                        .map(|l| (l, session_of(i).1))
                })
                .max_by_key(|(l, _)| *l);
            json!({
                "mechanic": s,
                "straight": together_json(t, f),
                "resync": together_json(rt, rf),
                "longest_exact": best.map(|(l, n)| json!({"frames": l, "clip": n, "from": Value::Null})),
                "clips": mine.iter().map(|(i, _)| session_of(i).1).collect::<Vec<_>>(),
            })
        })
        .collect();
    let (bt, bf, brt, brf) = totals(base.iter().map(|(_, r)| r));
    let (nt, nf, nrt, nrf) = totals(new.iter().map(|(_, r)| r));
    let mut moved = serde_json::Map::new();
    for s in &sessions {
        let (b, n) = (row_pct(base, s), row_pct(new, s));
        if b != n {
            moved.insert(s.clone(), json!({"before": b, "after": n}));
        }
    }
    let mut merges = vec![json!({
        "commit": &commit[..8.min(commit.len())],
        "title": title,
        "at": at,
        "before": {"straight_pct": pct(bt, bf), "resync_pct": pct(brt, brf)},
        "after": {"straight_pct": pct(nt, nf), "resync_pct": pct(nrt, nrf)},
        "rows": moved,
    })];
    if let Some(a) = old["merges"].as_array() {
        merges.extend(a.iter().take(4).cloned());
    }
    let status = json!({
        "game": game,
        "version": old["version"].as_u64().unwrap_or(0) + 1,
        "model": {"commit": &commit[..8.min(commit.len())], "hash": hash},
        "rows": rows,
        "clips": new.iter().map(|(i, r)| clip_json(i, r)).collect::<Vec<_>>(),
        "merges": merges,
    });
    let tmp = dir.join("status.json.tmp");
    fs::write(
        &tmp,
        format!("{}\n", serde_json::to_string_pretty(&status)?),
    )?;
    fs::rename(&tmp, &file)?;
    Ok(file)
}

#[cfg(test)]
mod step_tests {
    /// The text of gate.rs's function `name`, to its closing brace.
    fn body(name: &str) -> &'static str {
        let src = include_str!("gate.rs");
        let at = [format!("\nfn {name}("), format!("\npub(crate) fn {name}(")]
            .iter()
            .find_map(|head| src.find(head.as_str()))
            .unwrap_or_else(|| panic!("gate.rs has no fn {name}"));
        let end = src[at..].find("\n}\n").expect("the function ends");
        &src[at..at + end]
    }

    /// The calls of `slow` in the function `name` that no step is around:
    /// a call counts as timed when `gate_hold::timed` is on its line or on
    /// one of the three before it with no statement ending between.
    fn untimed_calls(name: &str, slow: &[&str]) -> Vec<String> {
        let lines: Vec<&str> = body(name).lines().collect();
        let mut out = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for call in slow {
                // The name as a whole word: `land(` is not `can_land(`.
                let called = line.match_indices(call).any(|(at, _)| {
                    !line[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                });
                if !called {
                    continue;
                }
                let mut timed = line.contains("gate_hold::timed");
                for back in lines[n.saturating_sub(3)..n].iter().rev() {
                    if timed || back.trim_end().ends_with(';') {
                        break;
                    }
                    timed = back.contains("gate_hold::timed");
                }
                if !timed {
                    out.push(format!("{name}: {}", line.trim()));
                }
            }
        }
        out
    }

    /// Issue 12: a landing of 441 s had about 220 s in two package scans no
    /// step timed, and they were taken for a build of the game's module.
    ///
    /// Two halves. The recorder: pieces run as steps leave no remainder,
    /// and a piece run outside any step shows as one, so the gate record's
    /// `untimed` says what no step covers. The landing path: each piece of
    /// it that can take long is called inside a step, read from this file's
    /// own text. It doesn't prove a real gate's steps add up (no test here
    /// runs one with a ROM); the `untimed` of a real run's gate record does,
    /// and a piece added later that is not in the list below is caught only
    /// there.
    #[test]
    fn every_stretch_of_a_model_gate_is_a_timed_step() {
        use std::time::{Duration, Instant};
        let mut cover = crate::gate_hold::Covered::start();
        for ms in [30, 20, 40] {
            let t = Instant::now();
            std::thread::sleep(Duration::from_millis(ms));
            cover.add(t.elapsed().as_secs_f64());
        }
        let (whole, untimed) = cover.whole_and_untimed();
        assert!(whole >= 0.09, "the whole is the three pieces: {whole}");
        assert!(
            (0.0..0.05).contains(&untimed),
            "pieces all run as steps leave nothing untimed: {untimed}"
        );
        std::thread::sleep(Duration::from_millis(120));
        let (_, untimed) = cover.whole_and_untimed();
        assert!(
            untimed >= 0.12,
            "a piece outside any step shows as untimed: {untimed}"
        );

        // The pieces of a landing that read the tree, run a process or
        // play the game. `score` and crate::approved::check log a step of
        // their own, and so do a patch's commit and the hook.
        let slow = [
            "module_at(",
            "scan::run(",
            "assets_for(",
            "model::check(",
            "fmt_check(",
            "loads_problems(",
            "theme_problems(",
            "pictures_problem(",
            "test_hooks(",
            "unplayable_on_page(",
            "checkout(",
            "checkout_for_patch(",
            "apply_how(",
            "applies_on(",
            "stage_item(",
            "removed_clips(",
            "changed_clips(",
            "can_land(",
            "land(",
            "commit(",
            "stack_base(",
            "new_game_rom(",
            "rom_of(",
            "kit_cmd.output(",
        ];
        let mut bare = Vec::new();
        for name in [
            "run",
            "gate_batch",
            "trial",
            "free_trial",
            "apply_items",
            "tip_scan",
        ] {
            bare.extend(untimed_calls(name, &slow));
        }
        assert!(bare.is_empty(), "called outside any step: {bare:#?}");
        // The check itself sees a bare call.
        assert!(!untimed_calls("applies_on", &slow).is_empty());
        for (name, step) in [
            ("score", "gate_hold::step("),
            ("stack_hook", "\"stack hook\""),
            ("apply_items", "\"patch commit\""),
            ("run", "record[\"untimed\"]"),
        ] {
            assert!(body(name).contains(step), "{name} logs {step}");
        }
        assert!(include_str!("approved.rs").contains("\"locked looks\""));
        // Each of the two scans that went untimed has its step.
        assert!(body("gate_batch").contains("tip_scan("));
        assert!(body("tip_scan").contains("timed(\"scan tip\""));
        assert!(body("trial").contains("patched_scan("));
        assert_eq!(body("patched_scan").matches("\"scan patched\"").count(), 2);
        // Both of its scans are before the step is logged.
        let scan = body("patched_scan");
        for call in ["scan::run(", "scan::run_modules("] {
            let at = scan.find(call).expect(call);
            assert!(scan[at..].contains("gate_hold::step("), "{call}");
        }
    }
}

#[cfg(test)]
mod scan_keep_tests {
    use super::*;

    fn key() -> ScanKey {
        ScanKey {
            rel: "rooftop".into(),
            commit: "1111111111111111111111111111111111111111".into(),
            files: "aaaa".into(),
            rules: "1:0123".into(),
            module: "abcd.wasm".into(),
            roms: vec!["r1=h1".into(), "r2=h2".into()],
        }
    }

    /// The tip's scan is a memo: read back only under the very key it was
    /// kept with. Made-up keys and a made-up baseline in a made-up home; no
    /// scan runs here and no ROM is read, so this holds the keeping and the
    /// reading, not that [`scan_key`] names all a real scan reads (that is
    /// read from package/scan.rs and said on [`ScanKey`]).
    #[test]
    fn a_tips_scan_is_kept_and_reused_only_for_the_same_tip_tools_and_roms() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let base: ScanBase = (
            BTreeMap::from([
                ("model.toml".to_owned(), 2),
                ("ext/src/lib.rs".to_owned(), 1),
            ]),
            1,
        );
        assert!(kept_scan(home, &key()).is_none(), "nothing kept before");
        keep_scan(home, &key(), &base);
        assert_eq!(kept_scan(home, &key()), Some(base.clone()), "the same key");
        // Any part of the key changed finds nothing, so the gate scans.
        let changed: Vec<(&str, ScanKey)> = vec![
            (
                "the tip's commit",
                ScanKey {
                    commit: "2222222222222222222222222222222222222222".into(),
                    ..key()
                },
            ),
            (
                "the number of the scan's rules",
                ScanKey {
                    rules: "2:0123".into(),
                    ..key()
                },
            ),
            (
                "the scan's own code",
                ScanKey {
                    rules: "1:0124".into(),
                    ..key()
                },
            ),
            (
                "the module",
                ScanKey {
                    module: "abce.wasm".into(),
                    ..key()
                },
            ),
            (
                "no module",
                ScanKey {
                    module: String::new(),
                    ..key()
                },
            ),
            (
                "a ROM's bytes",
                ScanKey {
                    roms: vec!["r1=h1".into(), "r2=h9".into()],
                    ..key()
                },
            ),
            (
                "a ROM fewer",
                ScanKey {
                    roms: vec!["r1=h1".into()],
                    ..key()
                },
            ),
            (
                "a ROM more",
                ScanKey {
                    roms: vec!["r1=h1".into(), "r2=h2".into(), "r3=h3".into()],
                    ..key()
                },
            ),
            (
                "the files on disk",
                ScanKey {
                    files: "aaab".into(),
                    ..key()
                },
            ),
            (
                "the game",
                ScanKey {
                    rel: "moss-hop".into(),
                    ..key()
                },
            ),
        ];
        for (what, k) in &changed {
            assert!(kept_scan(home, k).is_none(), "{what} changed: scan again");
        }
        // Parts never run into each other.
        let joined = ScanKey {
            rel: "rooftop\n40".into(),
            ..key()
        };
        assert_ne!(joined.text(), key().text());
        // A kept file that doesn't read, or isn't what keep_scan writes,
        // is no kept scan.
        let f = scan_file(home, &key());
        for bad in [
            "not json".to_owned(),
            "{}".to_owned(),
            json!({"key": key().text(), "rewrites": {"model.toml": "2"}, "exit": 0}).to_string(),
            json!({"key": key().text(), "rewrites": {"model.toml": 2}, "exit": 999}).to_string(),
            json!({"key": key().text(), "rewrites": [], "exit": 0}).to_string(),
            json!({"key": key().text(), "rewrites": {}}).to_string(),
            json!({"key": "another", "rewrites": {}, "exit": 0}).to_string(),
        ] {
            fs::write(&f, &bad).unwrap();
            assert!(kept_scan(home, &key()).is_none(), "{bad}");
        }
        fs::write(&f, [0xff, 0xfe, 0x00]).unwrap();
        assert!(kept_scan(home, &key()).is_none(), "bytes that are no text");
        // Kept again, it reads again; no half-written file is left.
        keep_scan(home, &key(), &base);
        assert_eq!(kept_scan(home, &key()), Some(base));
        let left: Vec<String> = fs::read_dir(home.join("scans"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.iter().all(|n| n.ends_with(".json")), "{left:?}");

        // The files on disk: a file added, or one of another size (an LFS
        // pointer where the picture was), is another mark; a target folder
        // is not read.
        let g = t.path().join("game");
        fs::create_dir_all(g.join("themes/dusk")).unwrap();
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        fs::write(g.join("themes/dusk/sky.png"), [7u8; 400]).unwrap();
        let mark = folder_mark(&g).unwrap();
        fs::create_dir_all(g.join("ext/target")).unwrap();
        fs::write(g.join("ext/target/built"), "x").unwrap();
        assert_eq!(folder_mark(&g).unwrap(), mark, "target is skipped");
        fs::write(g.join("themes/dusk/sky.png"), "version https://git-lfs\n").unwrap();
        assert_ne!(folder_mark(&g).unwrap(), mark, "a pointer for the picture");
        fs::write(g.join("themes/dusk/sky.png"), [7u8; 400]).unwrap();
        assert_eq!(folder_mark(&g).unwrap(), mark);
        fs::write(g.join("notes.txt"), "").unwrap();
        assert_ne!(folder_mark(&g).unwrap(), mark, "a file added");
        assert!(folder_mark(&t.path().join("none")).is_none());

        // A tree with anything its commit doesn't hold has no key, but for
        // an ignored target folder.
        assert!(status_line_unread("!! rooftop/ext/target/"));
        assert!(status_line_unread("!! rooftop/ext/target/debug/x"));
        for held in [
            "!! rooftop/.DS_Store",
            "?? rooftop/new.toml",
            " M rooftop/model.toml",
            "!! rooftop/targets/x",
        ] {
            assert!(!status_line_unread(held), "{held}");
        }
    }

    /// The gate's side of the one patched scan, on a made-up game's folder
    /// that names no ROM in a made-up repo, with a real scan: a pass kept
    /// for this run under the files the tree's index holds is taken, and
    /// what the gate then reads of it (the needs-rewrite items by file and
    /// the exit) is what the full scan of the same folder gives. Anything
    /// else kept is passed over and the folder is scanned: a pass of
    /// another tree, of other rules, for another run, and a scan that
    /// failed. So is a tree that is not its index's files: one with a file
    /// changed, untracked or ignored. A folder whose full scan fails is
    /// seen to fail whatever is kept for other files.
    #[test]
    fn the_patched_scan_takes_the_hooks_pass_of_the_same_files_and_no_other() {
        use crate::package::kept;
        let d = tempfile::tempdir().unwrap();
        let tree = d.path().join("tree");
        let game = tree.join("rooftop");
        fs::create_dir_all(game.join("themes/dusk")).unwrap();
        let g = |args: &[&str]| {
            let mut v = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            v.extend_from_slice(args);
            git(&tree, &v).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(
            game.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(game.join("model.toml"), "a = 1\n").unwrap();
        fs::write(game.join("themes/dusk/sky.png"), [7u8, 0xff, 0xfe, 9]).unwrap();
        fs::create_dir_all(game.join("ext")).unwrap();
        fs::write(game.join("ext/notes.txt"), "our notes\n").unwrap();
        fs::write(tree.join(".gitignore"), "*.log\ntarget/\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "a"]);
        let home = d.path().join("gate");
        let c = Ctx {
            repo: d.path().join("tree"),
            rel: PathBuf::from("rooftop"),
            copy: None,
            tree: d.path().join("tree"),
            paths: Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: d.path().join("roms"),
            },
            home: home.clone(),
            onto: "main".into(),
            run: "gate".into(),
            kit: d.path().join("kit"),
            kit_hash: "kit1".into(),
            stack_on: None,
        };
        let scans = folder_scans(&home);
        assert_eq!(scans, home.join("scans/folders"));
        let taken = "the patched tree's scan is the hook's";
        let scan = |lines: &mut Vec<String>| {
            let o = patched_scan(&c, &game, &[], lines).unwrap();
            (rewrites(&o.json), o.exit)
        };
        let key = |asker: &str, rules: &str| {
            kept::folder_key_with(&tree, "rooftop", &game, &c.paths.roms, asker, rules).unwrap()
        };
        assert_eq!(scan_rel(&c), "rooftop");
        let rules = crate::package::scan::rules_mark();
        let full = crate::package::scan::run(&game, &[], &[], &c.paths).unwrap();
        let full = (rewrites(&full.json), full.exit);
        assert_eq!(full, (BTreeMap::new(), 0), "the made-up folder passes");

        // Nothing kept: scanned.
        let mut lines = Vec::new();
        assert_eq!(scan(&mut lines), full);
        assert!(lines.is_empty(), "{lines:?}");

        // Kept for another run, by other rules, or as failed: scanned.
        kept::keep(&scans, &key("another-run", rules), 0, 0);
        kept::keep(&scans, &key(scan_asker(), "0:other"), 0, 0);
        kept::keep(&scans, &key(scan_asker(), rules), 1, 2);
        assert_eq!(scan(&mut lines), full);
        assert!(lines.is_empty(), "{lines:?}");

        // This run's pass of these files by these rules: taken, and the
        // same to the gate as the full scan.
        kept::keep(&scans, &key(scan_asker(), rules), 0, 0);
        assert!(tree_is_its_index(&tree, "rooftop"));
        assert_eq!(scan(&mut lines), full);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with(taken), "{lines:?}");
        // An ignored target folder, which the scan skips, changes nothing.
        lines.clear();
        fs::create_dir_all(game.join("ext/target")).unwrap();
        fs::write(game.join("ext/target/built"), "x").unwrap();
        assert_eq!(scan(&mut lines), full);
        assert_eq!(lines.len(), 1, "{lines:?}");

        // A tree that is not its index's files is scanned, the pass still
        // kept: a byte changed at the same size, a file the index doesn't
        // hold, a file git ignores.
        let sky = game.join("themes/dusk/sky.png");
        let not_taken = |what: &str| {
            let mut lines = Vec::new();
            assert!(!tree_is_its_index(&tree, "rooftop"), "{what}");
            assert_eq!(scan(&mut lines), full, "{what}");
            assert!(lines.is_empty(), "{what}: {lines:?}");
        };
        fs::write(&sky, [7u8, 0xff, 0xfe, 8]).unwrap();
        // Git's own check goes by a file's size and time first, so the
        // index is told to look again, as any git command of the gate's
        // does.
        g(&["update-index", "-q", "--really-refresh"]);
        not_taken("a byte changed");
        fs::write(&sky, [7u8, 0xff, 0xfe, 9]).unwrap();
        fs::write(game.join("new.toml"), "b = 1\n").unwrap();
        not_taken("an untracked file");
        fs::remove_file(game.join("new.toml")).unwrap();
        fs::write(game.join("run.log"), "x").unwrap();
        not_taken("an ignored file");
        fs::remove_file(game.join("run.log")).unwrap();
        // The change staged or committed: the index's files are others, so
        // the key is another and the pass is not this tree's.
        fs::write(&sky, [7u8, 0xff, 0xfe, 8]).unwrap();
        g(&["add", "-A"]);
        not_taken("a change staged");
        g(&["commit", "-qm", "b"]);
        let mut lines = Vec::new();
        assert!(tree_is_its_index(&tree, "rooftop"));
        assert_eq!(scan(&mut lines), full);
        assert!(lines.is_empty(), "another commit's files: {lines:?}");

        // A tree that fails its scan (roms.toml names no ROM its package
        // names) fails here with the first tree's pass still kept.
        fs::write(
            game.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n\n[[rom.entry]]\nid = \"main\"\nrole = \"scored\"\nsha256 = \"00\"\n",
        )
        .unwrap();
        fs::write(game.join("roms.toml"), "").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "c"]);
        let (_, exit) = scan(&mut lines);
        assert_eq!(exit, 1);
        assert!(lines.is_empty(), "{lines:?}");
    }

    /// The hook's process is told where to keep its scans and for whom only
    /// by a model gate's stack: read from this file's own text, since the
    /// hook is the games repo's and no test here runs one.
    #[test]
    fn only_a_model_gates_stack_asks_the_hook_to_keep_its_scans() {
        let src = include_str!("gate.rs");
        let body = |name: &str| {
            let at = src
                .find(&format!("\nfn {name}("))
                .or_else(|| src.find(&format!("\npub(crate) fn {name}(")))
                .unwrap_or_else(|| panic!("no fn {name}"));
            &src[at..at + src[at..].find("\n}\n").unwrap()]
        };
        assert!(body("hook").contains("hook_keeping(tree, gp, None)"));
        let keeping = body("hook_keeping");
        // What the gate's own process was given is never passed on.
        assert!(keeping.contains(".env_remove(crate::package::kept::KEEP_DIR)"));
        assert!(keeping.contains(".env_remove(crate::package::kept::KEEP_FOR)"));
        assert!(keeping.contains(".env_remove(crate::package::kept::KEEP_REL)"));
        assert!(body("apply_items").contains("Some((&scans, scan_asker(), &scanned))"));
        // The gate reads a kept scan only for a tree git says is its index.
        assert!(body("patched_scan").contains("let kept = tree_is_its_index(&c.tree, &rel)"));
        // The word of a run is the same through the run and names its
        // process.
        assert_eq!(scan_asker(), scan_asker());
        assert!(scan_asker().starts_with(&format!("{}-", std::process::id())));
    }

    /// The key of a real tree, made by [`scan_key`] in a made-up repo with a
    /// made-up package that names no ROM: it is the same for the same tree
    /// and rules, names nothing of the gp file that runs (so a tool landing
    /// that leaves the scan's code alone leaves the kept scan), and is
    /// another for other rules and for another tree.
    #[test]
    fn a_scans_key_holds_the_scans_rules_and_the_tree_and_nothing_of_the_gp_file() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        let game = repo.join("g");
        fs::create_dir_all(&game).unwrap();
        let g = |args: &[&str]| {
            let mut v = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
            v.extend_from_slice(args);
            git(&repo, &v).unwrap()
        };
        g(&["init", "-q", "-b", "main"]);
        fs::write(game.join("package.toml"), "[package]\nname = \"g\"\n").unwrap();
        fs::write(game.join("model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "a"]);
        let home = d.path().join("gate");
        let c = Ctx {
            repo: repo.clone(),
            rel: PathBuf::from("g"),
            copy: None,
            tree: repo.clone(),
            paths: Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: d.path().join("roms"),
            },
            home: home.clone(),
            onto: "main".into(),
            run: "gate".into(),
            kit: d.path().join("kit"),
            kit_hash: "kit1".into(),
            stack_on: None,
        };
        let module = d.path().join("abcd.wasm");
        let key = |rules: &str| scan_key_with(&c, &game, Some(&module), rules).unwrap();
        let base: ScanBase = (BTreeMap::from([("model.toml".to_owned(), 1)]), 1);
        let first = key("1:0123");
        assert_eq!(first.rules, "1:0123");
        assert_eq!(first.commit, g(&["rev-parse", "HEAD"]));
        assert_eq!(first.module, "abcd.wasm");
        keep_scan(&home, &first, &base);

        // The gate's own key has this gp's mark of the scan's rules, and is
        // the same each time it is made.
        let own = scan_key(&c, &game, Some(&module)).unwrap();
        assert_eq!(own.rules, crate::package::scan::rules_mark());
        assert_eq!(
            own.text(),
            scan_key(&c, &game, Some(&module)).unwrap().text()
        );
        // Nothing of the gp file that runs is in it: not its path, nor its
        // size and time as a pass names them. Another build of gp is
        // another file, size and time, and the same key.
        let gp = this_gp().unwrap();
        let mark = gp_mark(&gp);
        for text in [own.text(), first.text()] {
            assert!(!text.contains(&mark), "{text}");
            assert!(!text.contains(&*gp.to_string_lossy()), "{text}");
            let name = gp.file_name().unwrap().to_string_lossy().into_owned();
            assert!(!text.contains(&name), "{text}");
        }
        let src = include_str!("gate.rs");
        let at = src.find("\nfn scan_key_with(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        for gone in ["gp_mark", "this_gp", "current_exe"] {
            assert!(!body.contains(gone), "scan_key_with reads {gone}");
        }
        assert!(body.contains("rules: rules.to_owned(),"));
        let at = src.find("\nfn scan_key(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(
            body.ends_with("scan_key_with(c, game, module, crate::package::scan::rules_mark())"),
            "{body}"
        );

        // The same tree and rules: the kept scan is read.
        assert_eq!(kept_scan(&home, &key("1:0123")), Some(base.clone()));
        // Other rules, by the number or by the code: scan again.
        assert!(kept_scan(&home, &key("2:0123")).is_none());
        assert!(kept_scan(&home, &key("1:0124")).is_none());
        // Another module: scan again.
        let other = scan_key_with(&c, &game, Some(&d.path().join("abce.wasm")), "1:0123");
        assert!(kept_scan(&home, &other.unwrap()).is_none());
        // A file the commit does not hold: no key at all.
        fs::write(game.join("notes.txt"), "x").unwrap();
        assert!(scan_key_with(&c, &game, Some(&module), "1:0123").is_none());
        // Another tree, the file committed: another key, even with a file
        // of the same size changed and no file more.
        g(&["add", "-A"]);
        g(&["commit", "-qm", "b"]);
        let second = key("1:0123");
        assert_ne!(
            (&second.commit, &second.files),
            (&first.commit, &first.files)
        );
        assert!(kept_scan(&home, &second).is_none());
        fs::write(game.join("model.toml"), "a = 2\n").unwrap();
        g(&["commit", "-qam", "c"]);
        let third = key("1:0123");
        assert_eq!(third.files, second.files, "the same paths and sizes");
        assert_ne!(third.commit, second.commit);
        assert!(kept_scan(&home, &third).is_none());
        // The first tree again (its commit checked out) reads its scan.
        g(&["checkout", "-q", &first.commit]);
        assert_eq!(kept_scan(&home, &key("1:0123")), Some(base));
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    fn row(id: &str, together: u64, frames: u64) -> (String, Row) {
        let first = (together < frames).then(
            || json!({"frame": together, "original_frame": together + 100, "path": "player.x"}),
        );
        (
            id.to_owned(),
            Row::of(&json!({
                "frames": frames, "frames_together": together, "start": 50,
                "stretches": {"together": together, "frames": frames, "longest_any": together},
                "first": first, "bars": {"together": together == frames},
            })),
        )
    }

    /// The status file a landing writes: a row for each mechanic, each
    /// clip with its first split, the merge with the scores before and
    /// after, and the earlier merges kept; and the quest log reads it.
    #[test]
    fn a_landing_writes_the_status_the_quest_log_reads() {
        let d = tempfile::tempdir().unwrap();
        let base = vec![
            row("mosshop.walk.001", 100, 100),
            row("mosshop.jump.001", 40, 80),
        ];
        let new = vec![
            row("mosshop.walk.001", 100, 100),
            row("mosshop.jump.001", 80, 80),
        ];
        let f = write_status(
            d.path(),
            "mosshop",
            "0123456789ab",
            ("Jump fixed", "2026-11-12"),
            "h",
            &base,
            &new,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["model"]["commit"], "01234567");
        assert_eq!(v["rows"][1]["mechanic"], "jump");
        assert_eq!(v["rows"][1]["straight"]["pct"], 100.0);
        assert_eq!(v["merges"][0]["rows"]["jump"]["before"], 50.0);
        assert!(v["merges"][0]["rows"].get("walk").is_none());
        let f = write_status(
            d.path(),
            "mosshop",
            "fedcba98",
            ("Again", "2026-11-12"),
            "h",
            &new,
            &base,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(
            (v["version"].as_u64(), v["merges"].as_array().unwrap().len()),
            (Some(2), 2)
        );
        assert_eq!(v["clips"][1]["first_split"]["what"], "player.x apart");
    }
}

#[cfg(test)]
mod kept_yes_tests {
    use super::*;

    /// A model gate that stopped for a cause outside its patch (its tree's
    /// checkout, the landing) ends in a FAIL saying so, which keeps the
    /// person's yes; any other error stays an error.
    #[test]
    fn a_stop_outside_the_patch_is_a_fail_that_keeps_the_yes() {
        let stop = NotThePatch {
            phase: "land",
            why: "couldn't land abc: local changes would be overwritten".into(),
        };
        let o = kept_yes(Err(stop.into())).unwrap();
        assert_eq!(o.exit, 1);
        assert_eq!(o.json["verdict"], "FAIL");
        assert_eq!(o.json["phase"], "land");
        assert_eq!(o.json["not_the_patch"], true);
        assert!(
            o.text.starts_with("FAIL (land): couldn't land abc"),
            "{}",
            o.text
        );
        let other = kept_yes(Err(anyhow::anyhow!("the tip's module doesn't build")));
        assert!(other.is_err());
        // A tree that isn't a checkout yet can always be used.
        let d = tempfile::tempdir().unwrap();
        assert!(
            can_land(
                d.path(),
                &d.path().join("tree"),
                "main",
                &[],
                &BTreeMap::new(),
                true
            )
            .is_ok()
        );
    }

    /// A checkout where the branch is checked out, with an uncommitted
    /// change to a file the patch changes: the landing stops at `ready`,
    /// and a dry run goes on with a note saying so first.
    #[test]
    fn a_dirty_checkout_stops_the_landing_and_notes_the_dry_run() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path();
        let g = |args: &[&str]| {
            let o = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(repo)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        g(&["init", "-q", "-b", "main"]);
        fs::create_dir_all(repo.join("rooftop")).unwrap();
        fs::write(repo.join("rooftop/triage.toml"), "").unwrap();
        fs::write(repo.join("rooftop/model.toml"), "").unwrap();
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "one"]);
        let tree = repo.join("tree");
        let none = BTreeMap::new();
        let both = [
            "rooftop/model.toml".to_owned(),
            "rooftop/triage.toml".to_owned(),
        ];
        let model = ["rooftop/model.toml".to_owned()];
        assert!(can_land(repo, &tree, "main", &both, &none, true).is_ok());
        assert!(landing_note(repo, "main", &both, &none).is_none());
        fs::write(repo.join("rooftop/triage.toml"), "[[item]]\n").unwrap();
        let stop = can_land(repo, &tree, "main", &both, &none, true).unwrap_err();
        assert_eq!(stop.phase, "ready");
        assert!(
            stop.why
                .contains("uncommitted changes to rooftop/triage.toml"),
            "{}",
            stop.why
        );
        // The runner keeps the yes waiting on it for a day, not three
        // minutes (row trouble-card-failed-in-the-last-hour-users-alex-981dc2).
        assert!(gp_mcp::asks::kept_tries(&stop.why) > gp_mcp::asks::KEPT_TRIES);
        // A dry run isn't stopped; it hears of it.
        assert!(can_land(repo, &tree, "main", &both, &none, false).is_ok());
        let note = landing_note(repo, "main", &both, &none).unwrap();
        assert!(
            note.starts_with("note: ") && note.contains("rooftop/triage.toml"),
            "{note}"
        );
        // A patch that leaves the changed file alone lands.
        assert!(can_land(repo, &tree, "main", &model, &none, true).is_ok());
        assert!(landing_note(repo, "main", &model, &none).is_none());
        // A file the patch adds, there untracked, is in the way too.
        fs::write(repo.join("rooftop/new.toml"), "").unwrap();
        let added = ["rooftop/new.toml".to_owned()];
        assert!(
            landing_note(repo, "main", &added, &none)
                .unwrap()
                .contains("rooftop/new.toml")
        );
    }

    /// A checkout holding uncommitted copies that are already what the
    /// patch writes, a tracked file changed and an added file untracked:
    /// they aren't in the way, and the landing fast-forwards over them,
    /// leaving the checkout clean on the landed commit. A copy that
    /// differs still stops it (row
    /// trouble-card-failed-in-the-last-hour-users-alex-dbc1fc).
    #[test]
    fn a_checkout_holding_what_the_patch_writes_lands() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        let side = d.path().join("side");
        fs::create_dir_all(repo.join("rooftop")).unwrap();
        let g = |dir: &Path, args: &[&str]| -> String {
            let o = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(dir)
                .output()
                .unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        g(&repo, &["init", "-q", "-b", "main"]);
        fs::write(repo.join("rooftop/model.toml"), "").unwrap();
        fs::write(repo.join("rooftop/triage.toml"), "").unwrap();
        g(&repo, &["add", "."]);
        g(&repo, &["commit", "-q", "-m", "one"]);
        let tip = g(&repo, &["rev-parse", "HEAD"]);
        // The landing's commit, made beside the checkout.
        g(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &side.to_string_lossy(),
                "HEAD",
            ],
        );
        fs::write(side.join("rooftop/model.toml"), "speed = 2\n").unwrap();
        fs::write(side.join("rooftop/new.toml"), "hop = 1\n").unwrap();
        fs::write(side.join("rooftop/triage.toml"), "[[item]]\n").unwrap();
        g(&side, &["add", "."]);
        g(&side, &["commit", "-q", "-m", "two"]);
        let commit = g(&side, &["rev-parse", "HEAD"]);
        let patch = d.path().join("two.patch");
        fs::write(
            &patch,
            g(&side, &["diff", "--binary", &tip, &commit]) + "\n",
        )
        .unwrap();
        let made = patch_blobs([patch.as_path()]);
        assert_eq!(made.len(), 3, "{made:?}");
        let files: Vec<String> = made.keys().cloned().collect();
        let tree = d.path().join("tree");

        // The checkout already has two of them as the patch writes them,
        // and a third its own way.
        fs::write(repo.join("rooftop/model.toml"), "speed = 2\n").unwrap();
        fs::write(repo.join("rooftop/new.toml"), "hop = 1\n").unwrap();
        fs::write(repo.join("rooftop/triage.toml"), "[[other]]\n").unwrap();
        let stop = can_land(&repo, &tree, "main", &files, &made, true).unwrap_err();
        assert_eq!(stop.phase, "ready");
        assert!(
            stop.why.contains("rooftop/triage.toml")
                && !stop.why.contains("model.toml")
                && !stop.why.contains("new.toml"),
            "{}",
            stop.why
        );
        // Without what the patch writes, every copy is in the way.
        let all = can_land(&repo, &tree, "main", &files, &BTreeMap::new(), true).unwrap_err();
        assert!(all.why.contains("rooftop/new.toml"), "{}", all.why);

        // All three as the patch writes them: nothing in the way, and it lands.
        fs::write(repo.join("rooftop/triage.toml"), "[[item]]\n").unwrap();
        assert!(can_land(&repo, &tree, "main", &files, &made, true).is_ok());
        assert!(landing_note(&repo, "main", &files, &made).is_none());
        land(&repo, "main", &tip, &commit).unwrap();
        assert_eq!(g(&repo, &["rev-parse", "HEAD"]), commit);
        assert_eq!(g(&repo, &["status", "--porcelain"]), "");
        assert_eq!(
            fs::read_to_string(repo.join("rooftop/new.toml")).unwrap(),
            "hop = 1\n"
        );
    }
}
