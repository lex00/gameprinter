//! The pose editor's APPROVE brought into the games repo (row
//! approve-writes-into-the-repo-theme). APPROVE fits the picked candidate
//! into the page's copy of the theme (`$GP_HOME/work/themes/ID`), which no
//! landing reads; the game's `GAME/themes/ID` in the games repo is the
//! theme that ships and the one loop workers land on. So each approval
//! also raises a model gate card whose patch, made on a worktree of the
//! games tip (with the approval cards still waiting applied first, and
//! named as `--after`), brings what the approval wrote:
//!
//! - each file fit wrote, changed or took away under the copy's `theme/`,
//!   whole (Git LFS stores a picture as the repo's attributes say);
//! - for `art.txt` and `made-from.txt`, only the lines fit changed: the
//!   repo's `pic NAME` lines for a picture the fit drew become the copy's,
//!   other lines fit took out go and those it added are put at the end,
//!   and the rest of the repo's file stays as it is. The repo's own lines
//!   stay whatever the fit did (row pose-approve-reverts-landed-theme-lines):
//!   a picture's pic lines the copy didn't have before the fit (landed
//!   after the copy was staged) or that draw a picture other than the
//!   fit's own `art/NAME.png` (placed by hand), and in `made-from.txt`
//!   every line but the record lines fit writes again (its notes, a pose's
//!   `kept` line), which fit drops whatever they say; fit's own notes at
//!   its top don't come in;
//! - the pose's record from the run folder, under `GAME/themes/ID-src/pose-run/`:
//!   `poses/CELL.toml`, `CELL.candidates.jsonl`, `CELL.refs.json`,
//!   `CELL/frame.json`, and the picked picture as `kept/SHA.png`, where
//!   the repo keeps every approved pose's picture (from the run's
//!   `kept/SHA.png`, or its candidate `poses/CELL/SHA.png`). The
//!   original's own pictures (`original.png`, `ref-*.png`) stay out;
//! - the run's prompt layers as they stand at the approval, to the same
//!   place (`prompts/theme.toml`, `prompts/scenes/*.toml`,
//!   `prompts/characters/*.toml`, `prompts/history.jsonl`; not the drafts),
//!   and each picture of the run's `refs/` the pose's references file
//!   names (its face, its extra pictures), so the repo's copy of a layered
//!   pose's record composes the prompt its picture was made with (GitHub
//!   issue 112). A layer saved with no approval comes with the next
//!   approval's card;
//! - each picture the approval's recipe names by hash (the record's
//!   `[approved_recipe]`; GitHub issue 114) that the repo doesn't have yet,
//!   as `kept/SHA.png`: the look the picture was made with, the pose's own
//!   earlier picture sent as `@own`, a file of the run's `refs/` as it was
//!   when sent. A picture of the original's own art (its frame, its
//!   outline, another pose's original) is named in the recipe by its hash
//!   and never brought.
//!
//! The card's message says what the patch changes of what the game draws
//! (GitHub issue 124): how many of the theme's picture files that art.txt
//! draws it changes, and each element record of the theme's source folder
//! that takes one of the card's poses by an earlier picture
//! (`pose:CELL@SHA`) or reads a theme file the patch writes
//! (`theme:FILE`), which waits to be built again. When no picture art.txt
//! draws changes, the message says the game draws what it drew, and never
//! that the approved picture comes into the theme.
//!
//! The card is no question for the person (row
//! approval-cards-one-a-pose-on-the-loops-yes): they approved the picture
//! in the editor, and it changes no play. It is raised holding the loop's
//! own yes (`answered_by` the loop, `waits_for_person` false), so the page
//! lists it with what is landing, and the runner holds it [`SETTLE_MS`]
//! (`settles_ms`) before it runs it. A new approval takes back the theme's
//! approval cards the runner hasn't started (state `replaced`, with
//! `replaced_by`) and holds what they held: their patches go on first and
//! a pose approved again keeps only its latest picked picture. So the
//! theme has one card waiting, holding each pose's latest approval, and
//! approvals made close together land in one gate.
//!
//! | File | What |
//! |---|---|
//! | `$GP_HOME/work/theme-approvals/GAME/ID/CELL-MS.patch` | One card's patch, the card's `--patch` |

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::Digest as _;

/// The text files whose lines are brought one by one, not whole.
const BY_LINE: [&str; 2] = ["art.txt", "made-from.txt"];

/// The copy's `theme/` folder before fit wrote into it.
#[derive(Debug, Default)]
pub(crate) struct Before {
    /// Each file by its path under `theme/`, with its sha256.
    shas: BTreeMap<String, String>,
    /// [`BY_LINE`]'s files' text.
    texts: BTreeMap<String, String>,
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// Every file under `dir`, by its `/`-separated path below it.
fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(r) = p.strip_prefix(dir) {
                out.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

impl Before {
    /// The copy whose root (holding `theme/`) is `copy`, as it is now.
    pub(crate) fn of(copy: &Path) -> Before {
        let theme = copy.join("theme");
        let mut b = Before::default();
        for f in files(&theme) {
            let Ok(bytes) = fs::read(theme.join(&f)) else {
                continue;
            };
            if BY_LINE.contains(&f.as_str()) {
                b.texts
                    .insert(f.clone(), String::from_utf8_lossy(&bytes).into_owned());
            }
            b.shas.insert(f, sha_hex(&bytes));
        }
        b
    }
}

/// `pic NAME` of a line, when it is a `pic` line.
fn pic_key(l: &str) -> Option<&str> {
    let mut w = l.split_whitespace();
    (w.next() == Some("pic")).then(|| w.next()).flatten()
}

/// The `pic NAME` lines of `text` for picture `k`.
fn pic_lines<'t>(text: &'t str, k: &str) -> Vec<&'t str> {
    text.lines().filter(|l| pic_key(l) == Some(k)).collect()
}

/// The picture file a `pic NAME FILE ...` line draws.
fn pic_file(l: &str) -> Option<&str> {
    l.split_whitespace().nth(2)
}

/// Whether the repo's pic lines for picture `k` are the theme's own, kept
/// over what the fit drew for it (row pose-approve-reverts-landed-theme-lines):
/// lines the copy didn't have before the fit (landed in the repo after the
/// copy was staged), or a line drawing a picture that isn't the fit's own
/// `art/NAME.png` (placed by hand, as a picture the board draws over a
/// figure is, even where a cell's record still names it).
fn repos_own(repo: &str, before: &str, k: &str) -> bool {
    let r = pic_lines(repo, k);
    let fits = crate::theme_fit_large::art_file(&k.replace('@', "-bank"));
    !r.is_empty() && (r != pic_lines(before, k) || r.iter().any(|l| pic_file(l) != Some(&fits)))
}

/// A line of made-from.txt that `gp theme fit --large` writes again on
/// each fit, keeping it or changing it. It drops every other line (the
/// theme's notes, the `kept` lines of poses not fitted now) whatever they
/// say, so those aren't taken out of the repo.
fn fit_rewrites(l: &str) -> bool {
    matches!(
        l.split_whitespace().next(),
        Some("made-with" | "sheets" | "cell" | "fit" | "picture" | "placed" | "hand")
    )
}

/// The repo's `repo` text of theme file `file` with the lines fit changed
/// from `before` to `after` (in the copy) put in, as the module says, but
/// for the repo's own lines ([`repos_own`], [`fit_rewrites`]); in
/// made-from.txt the notes fit writes at its top don't come in.
pub(crate) fn merge_lines(file: &str, repo: &str, before: &str, after: &str) -> String {
    let record = file == "made-from.txt" && !repo.trim().is_empty();
    let was: BTreeSet<&str> = before.lines().collect();
    let now: BTreeSet<&str> = after.lines().collect();
    let added: Vec<&str> = after
        .lines()
        .filter(|l| !was.contains(l))
        .filter(|l| !record || !(l.trim().is_empty() || l.starts_with('#')))
        .collect();
    let gone: BTreeSet<&str> = before
        .lines()
        .filter(|l| !now.contains(l))
        .filter(|l| !record || fit_rewrites(l))
        .collect();
    // The pictures whose pic lines fit changed: the repo's lines for them
    // become the copy's, where the repo's first one was, unless they are
    // the repo's own.
    let changed: BTreeSet<&str> = added
        .iter()
        .chain(gone.iter())
        .filter_map(|l| pic_key(l))
        .collect();
    let held: BTreeSet<&str> = changed
        .iter()
        .copied()
        .filter(|k| repos_own(repo, before, k))
        .collect();
    let keys: BTreeSet<&str> = changed.difference(&held).copied().collect();
    let copy_lines = |k: &str| -> Vec<&str> { pic_lines(after, k) };
    let mut out: Vec<&str> = Vec::new();
    let mut placed: BTreeSet<&str> = held.clone();
    for l in repo.lines() {
        if pic_key(l).is_some_and(|k| held.contains(k)) {
            out.push(l);
            continue;
        }
        if let Some(k) = pic_key(l).filter(|k| keys.contains(k)) {
            if placed.insert(k) {
                out.extend(copy_lines(k));
            }
            continue;
        }
        if gone.contains(l) {
            continue;
        }
        out.push(l);
    }
    let have: BTreeSet<&str> = out.iter().copied().collect();
    for l in added {
        if have.contains(l) {
            continue;
        }
        match pic_key(l) {
            Some(k) if placed.contains(k) => {}
            Some(k) => {
                placed.insert(k);
                out.extend(copy_lines(k));
            }
            None => out.push(l),
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// What one approval is: whose, where it was fitted and where it goes.
pub(crate) struct Approval<'a> {
    pub home: &'a Path,
    /// The game's name, as the card names it.
    pub game: &'a str,
    /// The game's folder in the games checkout.
    pub game_dir: &'a Path,
    /// The theme's id: `GAME/themes/ID` in the repo.
    pub theme: &'a str,
    /// The copy fit wrote into (holding `theme/`), and it before the fit.
    pub copy: &'a Path,
    pub before: &'a Before,
    /// The pose editor's run folder, the cell and the picked candidate.
    pub run: &'a Path,
    pub cell: &'a str,
    pub sha: &'a str,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    crate::gate::git(dir, args)
}

/// What `git diff` is asked for a patch, so a person's own diff settings
/// (an external diff, a text conversion, other prefixes) cannot change
/// the patch.
pub(crate) const DIFF: [&str; 6] = [
    "diff",
    "--binary",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// git's output as the bytes it wrote. A patch is kept so: trimming it
/// takes the last hunk's blank context line, and `git apply` then calls
/// the patch corrupt.
pub(crate) fn git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let o = std::process::Command::new("git")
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
    Ok(o.stdout)
}

/// How long the runner holds an approval's card before it runs it, so
/// approvals made close together go in one card.
pub(crate) const SETTLE_MS: u64 = 2 * 60 * 1000;

/// A card's `--patch`.
fn card_patch_path(a: &Value) -> Option<PathBuf> {
    let argv = a["argv"].as_array()?;
    let i = argv.iter().position(|v| v == "--patch")?;
    Some(PathBuf::from(argv.get(i + 1)?.as_str()?))
}

/// The approval cards of `game` still waiting (open, holding a yes or
/// running), oldest first, with their patches.
fn waiting(home: &Path, game: &str) -> Vec<(String, PathBuf)> {
    let ours = approvals_dir(home);
    crate::serve::runner::pending_cards(home, game, gp_mcp::asks::now_ms())
        .into_iter()
        .filter_map(|a| {
            let p = card_patch_path(&a)?;
            p.starts_with(&ours)
                .then(|| (a["id"].as_str().unwrap_or_default().to_owned(), p))
        })
        .collect()
}

fn approvals_dir(home: &Path) -> PathBuf {
    home.join("work").join("theme-approvals")
}

/// An approval card taken back for a new one to hold.
struct Taken {
    id: String,
    patch: PathBuf,
    /// The poses it held.
    poses: Vec<String>,
}

/// The poses a card holds: its `approval` mark's, else (a card raised
/// before the mark) the cell its patch's name begins with.
fn poses_of(a: &Value, patch: &Path) -> Vec<String> {
    if let Some(v) = a["approval"]["poses"].as_array() {
        return v
            .iter()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect();
    }
    let stem = patch
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem.rsplit_once('-') {
        Some((cell, ms)) if ms.bytes().all(|b| b.is_ascii_digit()) => vec![cell.to_owned()],
        _ => Vec::new(),
    }
}

/// Takes back the approval cards of `game`'s theme `theme` the runner
/// hasn't started (open, or holding a yes not yet claimed), oldest first:
/// each is `replaced` under its lock, so the runner can't claim it after.
fn take_back(home: &Path, game: &str, theme: &str) -> Vec<Taken> {
    let ours = approvals_dir(home).join(game).join(theme);
    let now = gp_mcp::asks::now_ms();
    let mut out = Vec::new();
    for c in crate::serve::runner::pending_cards(home, game, now) {
        let (Some(id), Some(patch)) = (c["id"].as_str(), card_patch_path(&c)) else {
            continue;
        };
        if !patch.starts_with(&ours) {
            continue;
        }
        let took = gp_mcp::asks::update(home, id, |v| {
            let state = v["state"].as_str().unwrap_or_default().to_owned();
            let waits = v["ran"].is_null()
                && (gp_mcp::asks::is_open(v, now) || gp_mcp::asks::is_yes(v, now));
            if !waits {
                return Ok(false);
            }
            v["state"] = json!("replaced");
            v["replaced_from"] = json!(state);
            v["replaced_ms"] = json!(now);
            Ok(true)
        });
        if took == Ok(true) {
            out.push(Taken {
                id: id.to_owned(),
                poses: poses_of(&c, &patch),
                patch,
            });
        }
    }
    out
}

/// Gives a card taken back that no new card holds its state again.
fn give_back(home: &Path, id: &str) {
    let _ = gp_mcp::asks::update(home, id, |v| {
        if v["state"] == json!("replaced") && v["replaced_by"].is_null() {
            v["state"] = v["replaced_from"].clone();
            if let Some(o) = v.as_object_mut() {
                o.remove("replaced_from");
                o.remove("replaced_ms");
            }
        }
        Ok(())
    });
}

/// Takes out of the worktree's pose record `src_rel` the picked picture of
/// an earlier approval of `cell` that a card taken back brought: the one
/// its `poses/CELL.toml` picks now, when it isn't `sha` and the tree
/// `base` doesn't have it. It is at `kept/SHA.png`, or for a card raised
/// before the repo kept picks there, `poses/CELL/SHA.png`.
fn drop_old_picks(wt: &Path, src_rel: &str, base: &str, cell: &str, sha: &str) -> Result<()> {
    let c = gp_mcp::pose::safe(cell);
    let src = wt.join(src_rel);
    let Ok(text) = fs::read_to_string(src.join(format!("poses/{c}.toml"))) else {
        return Ok(());
    };
    let old = toml::from_str::<toml::Table>(&text)
        .ok()
        .and_then(|t| t.get("picked")?.as_str().map(str::to_owned))
        .unwrap_or_default();
    if old.is_empty() || old == sha {
        return Ok(());
    }
    let o = gp_mcp::pose::safe(&old);
    for rel in [format!("kept/{o}.png"), format!("poses/{c}/{o}.png")] {
        let path = src.join(&rel);
        let in_base = git(wt, &["cat-file", "-e", &format!("{base}:{src_rel}/{rel}")]).is_ok();
        if path.is_file() && !in_base {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The pose record's files, each as (its path below the run folder, its
/// path below the repo's `pose-run`). The picked picture goes to
/// `kept/SHA.png`, where the repo keeps every approved pose's picture
/// (row last-call-pose-cards-keep-picked-picture), from the run's `kept/`
/// when the run kept it there, else from the pose's candidates.
fn record_files(run: &Path, cell: &str, sha: &str) -> Vec<(String, String)> {
    let c = gp_mcp::pose::safe(cell);
    let s = gp_mcp::pose::safe(sha);
    let kept = format!("kept/{s}.png");
    let picked = [kept.clone(), format!("poses/{c}/{s}.png")]
        .into_iter()
        .find(|f| run.join(f).is_file())
        .map(|f| (f, kept));
    [
        format!("poses/{c}.toml"),
        format!("poses/{c}.candidates.jsonl"),
        format!("poses/{c}.refs.json"),
        format!("poses/{c}/frame.json"),
    ]
    .into_iter()
    .chain(layer_files(run))
    .chain(sent_refs(run, cell))
    .filter(|f| run.join(f).is_file())
    .map(|f| (f.clone(), f))
    .chain(picked)
    .collect()
}

/// The run's prompt layers as they stand (gp_mcp::layers), by their paths
/// below the run folder: `prompts/theme.toml`, each scene's and character's
/// file and the history of saves. A layered pose's record names a scene
/// and a character and keeps only its own words, so without these the
/// repo's copy of the record composes no prompt (GitHub issue 112). The
/// drafts (`prompts/drafts.json`) are words being tried and stay home.
pub(crate) fn layer_files(run: &Path) -> Vec<String> {
    let mut out = vec![
        "prompts/theme.toml".to_owned(),
        "prompts/history.jsonl".to_owned(),
    ];
    for sub in ["scenes", "characters"] {
        let mut names: Vec<String> =
            fs::read_dir(gp_mcp::pose::real_dir(&run.join("prompts").join(sub)))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.ends_with(".toml"))
                .collect();
        names.sort();
        out.extend(names.into_iter().map(|n| format!("prompts/{sub}/{n}")));
    }
    out
}

/// The tag of a reference that is the original game's own sprite.
const ORIG: &str = "orig";

/// Every record of the run folder `run`, by its file's name.
pub(crate) fn records(run: &Path) -> Vec<gp_mcp::pose::Record> {
    let mut names: Vec<String> = fs::read_dir(gp_mcp::pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_owned))
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|n| gp_mcp::pose::read(run, n))
        .collect()
}

/// The sha256 of each picture a record of the run names as the original
/// game's own art: a reference of an approved recipe tagged `orig`, or
/// one made from the original ([`gp_mcp::pose::SentRef::of_the_original`]).
/// By the owner's decision no such picture is kept in the games repo, so
/// the approval brings no file with one of these hashes, whatever names it.
pub(crate) fn originals(run: &Path) -> BTreeSet<String> {
    records(run)
        .into_iter()
        .filter_map(|r| r.approved_recipe?.references.get().cloned())
        .flatten()
        .filter(|x| x.tag == ORIG || x.of_the_original())
        .map(|x| x.sha256)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Whether `file` is a picture whose bytes one of `originals` names.
pub(crate) fn is_original(file: &Path, originals: &BTreeSet<String>) -> bool {
    file.extension().is_some_and(|e| e == "png")
        && fs::read(file).is_ok_and(|b| originals.contains(&sha_hex(&b)))
}

/// The pictures of the run's own `refs/` folder the pose's calls send, as
/// its references file names them (`poses/CELL.refs.json`): its face, and
/// each extra picture `TAG=NAME.png`. Only a PNG's plain file name counts,
/// as the pose editor takes them.
fn sent_refs(run: &Path, cell: &str) -> Vec<String> {
    let f = gp_mcp::pose::refs_path(run, cell);
    let v: Value = fs::read_to_string(f)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let plain = |n: &str| {
        !n.is_empty() && n.ends_with(".png") && !n.contains(['/', '\\']) && !n.starts_with('.')
    };
    let mut names: Vec<&str> = v["face"].as_str().into_iter().collect();
    names.extend(
        v["extra"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e.as_str()?.split_once('='))
            // A picture sent as the original's is never brought.
            .filter(|(tag, _)| *tag != ORIG && *tag != "outline")
            .map(|x| x.1),
    );
    let mut out: Vec<String> = Vec::new();
    for n in names.into_iter().filter(|n| plain(n)) {
        let rel = format!("refs/{n}");
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    out
}

/// The pictures the pose's approved recipe names by hash (its record's
/// `[approved_recipe]`) that a repo may keep: the look the approved picture
/// was made with, the pose's own earlier picture sent as `@own`, and a file
/// of the run's `refs/`, each as (where the run has those bytes, its place
/// below the repo's `pose-run`: `kept/SHA.png`). A picture of the
/// original's own art ([`gp_mcp::pose::SentRef::of_the_original`]) or one
/// kept outside the run is left out: the recipe names it by hash only. One
/// whose bytes the run no longer has is left out too (`gp theme pose
/// recipe-check` says which).
pub(crate) fn recipe_pictures(run: &Path, cell: &str) -> Vec<(String, String)> {
    let refs = gp_mcp::pose::read(run, cell)
        .and_then(|r| r.approved_recipe)
        .and_then(|a| a.references.get().cloned())
        .unwrap_or_default();
    let is = |rel: &str, sha: &str| fs::read(run.join(rel)).is_ok_and(|b| sha_hex(&b) == sha);
    let mut out: Vec<(String, String)> = Vec::new();
    for x in refs {
        if x.of_the_original() || !matches!(x.from.as_str(), "look" | "own" | "file") {
            continue;
        }
        let s = gp_mcp::pose::safe(&x.sha256);
        let kept = format!("kept/{s}.png");
        let from = [
            kept.clone(),
            format!(
                "poses/{}/{}.png",
                gp_mcp::pose::safe(&x.pose),
                gp_mcp::pose::safe(&x.candidate)
            ),
            x.file.clone(),
        ]
        .into_iter()
        .find(|f| !f.is_empty() && is(f, &x.sha256));
        if let Some(f) = from
            && !out.iter().any(|(_, to)| *to == kept)
        {
            out.push((f, kept));
        }
    }
    out
}

/// Writes the approved pose's record from the run into `src` (a theme's
/// pose run in a checkout's working tree): its record's files and the
/// pictures its recipe names that `src` lacks, never the original's own
/// art. The paths written, below `src`.
fn record_into(a: &Approval, src: &Path) -> Result<Vec<String>> {
    let originals = originals(a.run);
    let mut written = Vec::new();
    for (from, to) in record_files(a.run, a.cell, a.sha)
        .into_iter()
        .chain(recipe_pictures(a.run, a.cell))
    {
        let at = src.join(&to);
        let bytes = fs::read(a.run.join(&from))?;
        if is_original(&a.run.join(&from), &originals) || fs::read(&at).is_ok_and(|b| b == bytes) {
            continue;
        }
        if let Some(d) = at.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&at, bytes)?;
        written.push(to);
    }
    Ok(written)
}

/// Raises the approval's model gate card: `{ask, patch, files, after,
/// holds}` (`holds`, the cards it took back and holds), or null when the
/// approval changed nothing the repo doesn't have.
pub(crate) fn raise(a: &Approval) -> Result<Value> {
    let root = PathBuf::from(git(a.game_dir, &["rev-parse", "--show-toplevel"])?);
    let game_dir = a
        .game_dir
        .canonicalize()
        .unwrap_or(a.game_dir.to_path_buf());
    let rel = game_dir
        .strip_prefix(root.canonicalize().unwrap_or(root.clone()))
        .context("the game's folder isn't in its git checkout")?
        .to_string_lossy()
        .replace('\\', "/");
    let theme_rel = format!("{rel}/themes/{}", a.theme);
    let src_rel = gp_mcp::pose::source_run(Path::new(&format!("{rel}/themes/{}-src", a.theme)))
        .to_string_lossy()
        .replace('\\', "/");
    // The theme the page shows is the checkout's own (staged as shipped):
    // the fit wrote its pictures there, and no patch could bring them a
    // second time. The pose's record goes beside them, into the checkout's
    // working tree, so one commit there lands the approval (GitHub issue
    // 266: such an approval left the record in the home alone, and no
    // command carried a pose approved again with another picture).
    if a.copy
        .canonicalize()
        .is_ok_and(|c| c.starts_with(root.canonicalize().unwrap_or(root.clone())))
    {
        let written = record_into(a, &root.join(&src_rel))?;
        return Ok(json!({
            "in_checkout": true,
            "written": written,
            "note": format!(
                "{} was fitted into the games checkout itself, and its record was written beside it under {src_rel}. No patch: commit the checkout's changes of {theme_rel} and {src_rel} to land it.",
                a.cell
            ),
        }));
    }
    if !root.join(&theme_rel).join("theme").is_dir() {
        bail!("{theme_rel} isn't in the games repo, so the approval stays in your copy only");
    }

    let dir = approvals_dir(a.home).join(a.game).join(a.theme);
    fs::create_dir_all(&dir)?;
    // A name of its own, which the card's id comes from: two approvals of
    // a pose in one millisecond would be one card.
    let mut made = gp_mcp::asks::now_ms();
    let mut name = format!("{}-{made}", gp_mcp::pose::safe(a.cell));
    while dir.join(format!("{name}.patch")).exists() || dir.join(format!(".tree-{name}")).exists() {
        made += 1;
        name = format!("{}-{made}", gp_mcp::pose::safe(a.cell));
    }
    let wt = dir.join(format!(".tree-{name}"));
    let w = wt.to_string_lossy().into_owned();
    // The theme's cards the runner hasn't started: this one holds them.
    let taken = take_back(a.home, a.game, a.theme);
    let out = (|| -> Result<Value> {
        git(&root, &["worktree", "add", "--detach", &w, "HEAD"])?;
        // The approval cards still running or held go on first: this one
        // stands on them, as the art.txt lines they add do.
        let mut after = Vec::new();
        for (id, p) in waiting(a.home, a.game) {
            let ps = p.to_string_lossy().into_owned();
            if git(&wt, &["apply", "--index", "--binary", &ps]).is_ok() {
                after.push(id);
            }
        }
        let base = git(&wt, &["write-tree"])?;
        // Then those taken back, which this card holds; one whose patch no
        // longer applies is given back to wait as it was.
        let mut holds = Vec::new();
        let mut poses: Vec<String> = Vec::new();
        for t in &taken {
            let ps = t.patch.to_string_lossy().into_owned();
            if git(&wt, &["apply", "--index", "--binary", &ps]).is_ok() {
                holds.push(t.id.clone());
                poses.extend(t.poses.iter().cloned());
            } else {
                give_back(a.home, &t.id);
            }
        }
        drop_old_picks(&wt, &src_rel, &base, a.cell, a.sha)?;
        let (changed, carried) = bring(a, &wt.join(&theme_rel), &wt.join(&src_rel))?;
        let records = carried.records.clone();
        git(&wt, &["add", "-A", "--", &theme_rel, &src_rel])?;
        let top = git(&wt, &["write-tree"])?;
        let mut args: Vec<&str> = DIFF.to_vec();
        args.extend([
            base.as_str(),
            top.as_str(),
            "--",
            theme_rel.as_str(),
            src_rel.as_str(),
        ]);
        let diff = git_bytes(&wt, &args)?;
        if diff.iter().all(u8::is_ascii_whitespace) {
            return Ok(Value::Null);
        }
        let patch = dir.join(format!("{name}.patch"));
        fs::write(&patch, &diff)?;
        poses.retain(|p| p != a.cell);
        poses.push(a.cell.to_owned());
        let lands = landing(&wt, &theme_rel, &src_rel, &base, &top, &poses)?;
        let ask = card(a, &patch, &after, changed.len(), &poses, &lands, &carried)?;
        Ok(json!({
            "ask": ask,
            "patch": patch,
            "files": changed,
            "records": records,
            "carried": carried,
            "after": after,
            "holds": holds,
            "drawn": lands.drawn,
            "undrawn": lands.undrawn,
            "waiting": lands.waiting,
        }))
    })();
    let _ = git(&root, &["worktree", "remove", "--force", &w]);
    let _ = fs::remove_dir_all(&wt);
    let _ = git(&root, &["worktree", "prune"]);
    // The cards taken back name the card that holds them, or wait again
    // when none was made.
    let by = out.as_ref().ok().and_then(|v| v["ask"].as_str());
    for t in &taken {
        let held = out.as_ref().is_ok_and(|v| {
            v["holds"]
                .as_array()
                .is_some_and(|h| h.contains(&json!(t.id)))
        });
        match by {
            Some(by) if held => {
                let _ = gp_mcp::asks::mark(a.home, &t.id, "replaced_by", json!(by));
            }
            _ => give_back(a.home, &t.id),
        }
    }
    out
}

/// What a card's patch changes of what the game draws.
#[derive(Debug, Default, PartialEq, Eq)]
struct Landing {
    /// The picture files of `theme/` the patch writes or takes away that
    /// art.txt draws, by their paths below `theme/`.
    drawn: Vec<String>,
    /// Those it writes that no line of art.txt draws: a fitted part the
    /// theme draws through another picture.
    undrawn: Vec<String>,
    /// Each element record that waits to be built again, as `ID (why)`.
    waiting: Vec<String>,
}

/// What the worktree's tree `top` changes from `base` of what the game
/// draws, for a card holding the approvals of `poses`: the picture files
/// under the theme's `theme/` by whether the worktree's art.txt draws
/// them, and the element records of the theme's source folder there that
/// name one of `poses` by another picture than the pose's record picks
/// now, or read a theme file the patch writes. An art.txt that can't be
/// read counts every picture as drawn.
fn landing(
    wt: &Path,
    theme_rel: &str,
    src_rel: &str,
    base: &str,
    top: &str,
    poses: &[String],
) -> Result<Landing> {
    let under = format!("{theme_rel}/theme/");
    let names = git(wt, &["diff", "--name-only", base, top, "--", &under])?;
    let pictures: Vec<String> = names
        .lines()
        .filter_map(|l| l.trim().strip_prefix(&under))
        .filter(|f| crate::theme_look::is_picture(f))
        .map(str::to_owned)
        .collect();
    let theme = wt.join(theme_rel).join("theme");
    let draws: Option<BTreeSet<String>> = fs::read_to_string(theme.join("art.txt"))
        .ok()
        .and_then(|t| gp_present::art::ArtRules::read(&t).ok())
        .map(|r| r.files().into_iter().collect());
    let (drawn, undrawn): (Vec<String>, Vec<String>) = pictures
        .iter()
        .cloned()
        .partition(|f| draws.as_ref().is_none_or(|d| d.contains(f)));
    let run = wt.join(src_rel);
    let picks: BTreeMap<&str, String> = poses
        .iter()
        .filter_map(|c| Some((c.as_str(), gp_mcp::pose::read(&run, c)?.picked)))
        .filter(|(_, p)| !p.is_empty())
        .collect();
    let mut waiting = Vec::new();
    let src = run.parent().unwrap_or(&run);
    for r in gp_mcp::element::read_all(src).0 {
        let mut why: Vec<String> = Vec::new();
        for (what, from) in crate::theme_catalogue::froms(&r) {
            if let Some((cell, sha)) = from.strip_prefix("pose:").and_then(|x| x.split_once('@')) {
                if let Some(now) = picks.get(cell).filter(|now| now.as_str() != sha) {
                    why.push(names_earlier(&what, cell, sha, now));
                }
                continue;
            }
            let file = from
                .strip_prefix("theme:")
                .or_else(|| from.strip_prefix("element:")?.split_once('#').map(|x| x.1));
            if let Some(f) = file.filter(|f| pictures.iter().any(|p| p == f)) {
                why.push(format!("its {what} reads theme/{f}, which this writes"));
            }
        }
        if !why.is_empty() {
            waiting.push(format!("{} ({})", r.id, why.join("; ")));
        }
    }
    Ok(Landing {
        drawn,
        undrawn,
        waiting,
    })
}

/// Why a record waits to be built again when its `what` names pose
/// `cell` by the picture `sha` and the pose's picked picture is `now`.
fn names_earlier(what: &str, cell: &str, sha: &str, now: &str) -> String {
    let short = |s: &str| gp_mcp::pose::sha12(s).to_owned();
    format!(
        "its {what} names pose {cell}'s earlier picture {}, not {}",
        short(sha),
        short(now)
    )
}

/// What is built from pose `cell` as the folders stand now, for the pose
/// editor's page (GitHub issue 129): what an approval's card says of one
/// landing ([`landing`]), said of the pose at any time. Reads only.
///
/// `names` are the pose's game pictures. `drawn` are the files of
/// `theme_dir` that art.txt's `pic` lines draw for them, the pose's own
/// fitted file or another the theme draws in its place (`lines` names
/// the element record that builds one), and `undrawn` the fitted files
/// of those pictures there that no line of art.txt draws. `records` are the element records of the source folder `src`
/// that name the pose (`pose:CELL@SHA`) or read one of those files, each
/// with the files it builds; one `waits` when it names another picture
/// than the pose's record in `run` picks now, or when a file it reads has
/// other bytes than the record keeps for it, and `waiting` lists those as
/// a card does, `ID (why)`. A record built from such a record is not
/// followed. `line` and `lines` say it all for the page, and `notes` what
/// could not be read.
pub(crate) fn built_from(
    run: &Path,
    cell: &str,
    names: &[String],
    theme_dir: Option<&Path>,
    src: Option<&Path>,
) -> Value {
    let short = |s: &str| gp_mcp::pose::sha12(s).to_owned();
    let body = |n: &str| n.split_once('@').map_or(n, |(b, _)| b).to_owned();
    let mut notes: Vec<String> = Vec::new();
    let mut drawn: Vec<String> = Vec::new();
    let mut undrawn: Vec<String> = Vec::new();
    // art.txt read as the rules it is (`ArtRules`), as an approval's
    // landing reads it: a line's words are not split by hand.
    let art = theme_dir.and_then(|d| Some((d, fs::read_to_string(d.join("art.txt")).ok()?)));
    match art.map(|(d, t)| (d, gp_present::art::ArtRules::read(&t))) {
        Some((dir, Ok(rules))) => {
            let all = rules.files();
            let by_build = rules
                .pics
                .iter()
                .map(|p| (&p.build, &p.art.art))
                .chain(rules.also.iter().map(|p| (&p.build, &p.art.art)))
                .chain(rules.timed.iter().map(|p| (&p.build, &p.art.art)))
                .chain(rules.region_pics.iter().map(|(_, p)| (&p.build, &p.art.art)))
                .chain(rules.region_timed.iter().map(|(_, p)| (&p.build, &p.art.art)));
            for (build, file) in by_build {
                if names.contains(&body(build)) && !drawn.contains(file) {
                    drawn.push(file.clone());
                }
            }
            for n in names {
                let f = crate::theme_fit_large::art_file(n);
                if dir.join(&f).is_file() && !all.contains(&f) && !undrawn.contains(&f) {
                    undrawn.push(f);
                }
            }
        }
        Some((_, Err(e))) => notes.push(format!(
            "the theme's art.txt does not read ({e}), so the pictures the theme draws for this pose are not listed"
        )),
        None => notes.push(
            "the theme's art.txt was not found, so the pictures the theme draws for this pose are not listed"
                .to_owned(),
        ),
    }
    let picked = gp_mcp::pose::read(run, cell)
        .map(|r| r.picked)
        .unwrap_or_default();
    let mut records: Vec<Value> = Vec::new();
    let mut waiting: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    // The record that builds each file, for the drawn files' line.
    let mut builds: BTreeMap<String, String> = BTreeMap::new();
    match src.filter(|s| s.is_dir()) {
        Some(src) => {
            for r in gp_mcp::element::read_all(src).0 {
                for o in &r.outputs {
                    builds.entry(o.file.clone()).or_insert_with(|| r.id.clone());
                }
                let mut uses = false;
                let mut why: Vec<String> = Vec::new();
                for (what, from, sha) in crate::theme_catalogue::takes(&r) {
                    if let Some((c, named)) =
                        from.strip_prefix("pose:").and_then(|x| x.split_once('@'))
                    {
                        if c == cell {
                            uses = true;
                            if !picked.is_empty() && picked != named {
                                why.push(names_earlier(&what, cell, named, &picked));
                            }
                        }
                        continue;
                    }
                    let file = from
                        .strip_prefix("theme:")
                        .or_else(|| from.strip_prefix("element:")?.split_once('#').map(|x| x.1));
                    let Some(f) = file.filter(|f| drawn.iter().chain(&undrawn).any(|p| p == f))
                    else {
                        continue;
                    };
                    uses = true;
                    let now = theme_dir
                        .and_then(|d| fs::read(d.join(f)).ok())
                        .map(|b| sha_hex(&b));
                    if let Some(now) = now.filter(|n| sha != gp_mcp::element::UNKNOWN && n != sha) {
                        why.push(format!(
                            "its {what} reads theme/{f}, which changed since the record was built: recorded {}, now {}",
                            short(sha),
                            short(&now)
                        ));
                    }
                }
                if !uses {
                    continue;
                }
                let files: Vec<&str> = r.outputs.iter().map(|o| o.file.as_str()).collect();
                if why.is_empty() {
                    current.push(r.id.clone());
                } else {
                    waiting.push(format!("{} ({})", r.id, why.join("; ")));
                }
                records.push(json!({
                    "id": r.id,
                    "files": files,
                    "waits": !why.is_empty(),
                    "why": why,
                }));
            }
        }
        None => notes.push(
            "the theme's source folder was not found, so no element record was read".to_owned(),
        ),
    }
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let line = if drawn.is_empty() && undrawn.is_empty() && records.is_empty() {
        String::new()
    } else {
        let mut parts = vec![format!(
            "{}{}",
            count(records.len(), "element record", "element records"),
            match waiting.len() {
                0 => String::new(),
                1 => ", 1 waits for a rebuild".to_owned(),
                n => format!(", {n} wait for a rebuild"),
            }
        )];
        parts.push(format!(
            "art.txt draws {} for it",
            count(drawn.len(), "file", "files")
        ));
        if !undrawn.is_empty() {
            parts.push(format!(
                "{} no line draws",
                count(undrawn.len(), "fitted file", "fitted files")
            ));
        }
        format!("BUILT FROM THIS POSE: {}", parts.join("; "))
    };
    let mut lines: Vec<String> = Vec::new();
    if !drawn.is_empty() {
        lines.push(format!(
            "art.txt draws for its game pictures: {}",
            drawn
                .iter()
                .map(|f| match builds.get(f) {
                    Some(id) => format!("{f} (element {id} builds it)"),
                    None => f.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !undrawn.is_empty() {
        lines.push(format!(
            "fitted, and drawn by no line of art.txt: {}",
            undrawn.join(", ")
        ));
    }
    for r in &records {
        let list = |k: &str| -> Vec<&str> {
            r[k].as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect()
        };
        let (files, why) = (list("files"), list("why"));
        let id = r["id"].as_str().unwrap_or_default();
        lines.push(if why.is_empty() {
            format!("up to date: element {id} ({})", files.join(", "))
        } else {
            format!(
                "waits for a rebuild: element {id} ({}): {}",
                files.join(", "),
                why.join("; ")
            )
        });
    }
    lines.extend(notes.iter().cloned());
    json!({
        "drawn": drawn,
        "undrawn": undrawn,
        "records": records,
        "current": current,
        "waiting": waiting,
        "notes": notes,
        "line": line,
        "lines": lines,
    })
}

/// Writes the approval into the worktree's theme folder `theme` and pose
/// run `src`; the paths it wrote or took away, below the theme folder,
/// and what it carried beside the approved pose's own files
/// ([`crate::theme_pose_carry::carry`]).
fn bring(
    a: &Approval,
    theme: &Path,
    src: &Path,
) -> Result<(Vec<String>, crate::theme_pose_carry::Carried)> {
    let from = a.copy.join("theme");
    let mut changed = Vec::new();
    let now: BTreeMap<String, Vec<u8>> = files(&from)
        .into_iter()
        .filter_map(|f| Some((f.clone(), fs::read(from.join(&f)).ok()?)))
        .collect();
    for (f, bytes) in &now {
        if a.before.shas.get(f) == Some(&sha_hex(bytes)) {
            continue;
        }
        let to = theme.join("theme").join(f);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d)?;
        }
        if BY_LINE.contains(&f.as_str()) {
            let repo = fs::read_to_string(&to).unwrap_or_default();
            let was = a.before.texts.get(f).map_or("", String::as_str);
            fs::write(
                &to,
                merge_lines(f, &repo, was, &String::from_utf8_lossy(bytes)),
            )?;
        } else {
            fs::write(&to, bytes)?;
        }
        changed.push(format!("theme/{f}"));
    }
    for f in a.before.shas.keys().filter(|f| !now.contains_key(*f)) {
        let to = theme.join("theme").join(f);
        if !BY_LINE.contains(&f.as_str()) && to.is_file() {
            fs::remove_file(&to)?;
            changed.push(format!("theme/{f}"));
        }
    }
    // No picture a record names as the original's own art comes in.
    let originals = originals(a.run);
    for (from, to) in record_files(a.run, a.cell, a.sha) {
        if is_original(&a.run.join(&from), &originals) {
            continue;
        }
        let to = src.join(&to);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d)?;
        }
        fs::copy(a.run.join(&from), &to)?;
    }
    // The pictures the recipe names, where the repo doesn't have them.
    for (from, to) in recipe_pictures(a.run, a.cell) {
        let to = src.join(&to);
        if to.is_file() || is_original(&a.run.join(&from), &originals) {
            continue;
        }
        if let Some(d) = to.parent() {
            fs::create_dir_all(d)?;
        }
        fs::copy(a.run.join(&from), &to)?;
    }
    // The rest of what the two places keep apart (GitHub issue 129): the
    // other poses' records of the same approvals, the pictures they name
    // and the run's whole files.
    let carried = crate::theme_pose_carry::carry(a.run, src, Some(a.cell), false, true)?;
    Ok((changed, carried))
}

/// The model gate card for `patch`, holding the approvals of `poses` (this
/// one's last), raised holding the loop's own yes: its id.
fn card(
    a: &Approval,
    patch: &Path,
    after: &[String],
    n: usize,
    poses: &[String],
    lands: &Landing,
    carried: &crate::theme_pose_carry::Carried,
) -> Result<String> {
    let records = &carried.records;
    let earlier: Vec<&str> = poses
        .iter()
        .map(String::as_str)
        .filter(|p| *p != a.cell)
        .collect();
    let also = match earlier.len() {
        0 => String::new(),
        _ => format!(
            ", with the approvals of {} made before it whose cards it replaces",
            earlier.join(", ")
        ),
    };
    // What the game draws after it: said from the patch, never assumed.
    let none_drawn = lands.drawn.is_empty();
    let lead = if none_drawn {
        format!(
            "{}: pose {} approved in the pose editor: its record comes into themes/{}-src/pose-run{also}, and no picture file that art.txt draws changes in themes/{}",
            a.game, a.cell, a.theme, a.theme
        )
    } else {
        format!(
            "{}: pose {} approved in the pose editor comes into themes/{}{also}",
            a.game, a.cell, a.theme
        )
    };
    let parts = match lands.undrawn.len() {
        0 => String::new(),
        k => format!(
            " {k} of the pictures written {} no line of art.txt draws, the pose's fitted part{} the theme draws through another picture: {}.",
            if k == 1 { "is one" } else { "are ones" },
            if k == 1 { "" } else { "s" },
            lands.undrawn.join(", ")
        ),
    };
    let wait = match lands.waiting.len() {
        0 => String::new(),
        k => format!(
            " {k} element record{} built from {} {} to be built again, and until then the game draws the picture {} made before: {}. `gp theme element check {} {}` names each as changed. Next for a record that names an earlier picture of a pose: `gp theme element repoint {} {}` lists them, and with `--write` names the pose's pick in each before the build.",
            if k == 1 { "" } else { "s" },
            if poses.len() == 1 {
                "the pose"
            } else {
                "these poses"
            },
            if k == 1 { "waits" } else { "wait" },
            if k == 1 { "it" } else { "they" },
            lands.waiting.join("; "),
            a.game,
            a.theme,
            a.game,
            a.theme
        ),
    };
    // The other poses' records brought with it (GitHub issue 129).
    let drifted = match records.len() {
        0 => String::new(),
        k => format!(
            " With it {} the record{} of {}, approved with the same picture in the home and in the repo and differing between them (a recipe filled or a decision written in the home alone): the home's record is taken, and a decision the repo's record keeps stays as the repo has it.",
            if k == 1 { "comes" } else { "come" },
            if k == 1 { "" } else { "s" },
            records.join(", ")
        ),
    };
    // The run's whole files and the pictures the same approvals name.
    let mut whole = String::new();
    if !carried.files.is_empty() {
        whole.push_str(&format!(
            " The run's whole files that differ from the repo's come with it: {}.",
            carried.files.join(", ")
        ));
    }
    match carried.pictures.len() {
        0 => {}
        1 => whole.push_str(
            " 1 picture that the records of poses approved in both places name and the repo lacks comes with it.",
        ),
        p => whole.push_str(&format!(
            " {p} pictures that the records of poses approved in both places name and the repo lacks come with it."
        )),
    }
    let left = if carried.left.is_empty() {
        String::new()
    } else {
        format!(" Left for a person: {}.", carried.left.join("; "))
    };
    let expect = match (none_drawn, lands.waiting.is_empty()) {
        (false, true) => format!(
            "{} in play draws the approved picture for each pose, as the page's copy does",
            a.theme
        ),
        (false, false) => format!(
            "{} in play draws the approved picture where art.txt draws a pose's fitted pictures ({} picture file{} it draws changed), and the earlier one where it draws a picture one of the records above builds",
            a.theme,
            lands.drawn.len(),
            if lands.drawn.len() == 1 { "" } else { "s" }
        ),
        (true, true) => format!(
            "{} in play draws what it drew before: no picture file art.txt draws changed",
            a.theme
        ),
        (true, false) => format!(
            "{} in play draws what it drew before, the pose's earlier picture, until the records above are built again from the new one",
            a.theme
        ),
    };
    let message = format!(
        "{lead}. The pose editor fitted candidate {} into the page's copy ({} file{} of theme/ written or taken away there: the pictures whole, art.txt and made-from.txt by the lines the fit changed), and the pose's record (its words, candidates, refs, frame and the picked picture, with the theme's prompt layers as they stand, the pictures of the run's refs folder the pose sends and each picture its recipe names by hash that isn't the original's own art) goes into themes/{}-src/pose-run.{drifted}{whole}{left}{parts}{wait} Expect: {expect}. Checked: made by the pose editor's APPROVE on the games tip, with the approval cards before it applied first",
        gp_mcp::pose::sha12(a.sha),
        n,
        if n == 1 { "" } else { "s" },
        a.theme,
    );
    let ids: Vec<&str> = lands
        .waiting
        .iter()
        .map(|w| w.split_once(' ').map_or(w.as_str(), |x| x.0))
        .collect();
    let waits = match ids.len() {
        0 => String::new(),
        1 => format!(
            " One picture the game draws is built from the pose by a record, {}, and stays as it was until that record is built again.",
            ids[0]
        ),
        k => format!(
            " {k} pictures the game draws are built from the pose by records ({}), and stay as they were until those are built again.",
            ids.join(", ")
        ),
    };
    let see = if none_drawn {
        format!(
            "The {} theme in the game's own repository gets the record of the {} you approved in the pose editor for {} {}. No picture the game draws changes with it.{waits} Nothing changes in play, so it lands on the loop's own yes.",
            a.theme,
            if poses.len() == 1 {
                "picture"
            } else {
                "pictures"
            },
            if poses.len() == 1 { "pose" } else { "poses" },
            poses.join(", ")
        )
    } else {
        format!(
            "The {} theme in the game's own repository gets the {} you approved in the pose editor for {} {}.{waits} Nothing changes in play, so it lands on the loop's own yes.",
            a.theme,
            if poses.len() == 1 {
                "picture"
            } else {
                "pictures"
            },
            if poses.len() == 1 { "pose" } else { "poses" },
            poses.join(", ")
        )
    };
    let p = patch.to_string_lossy().into_owned();
    let mut argv = vec![
        "--patch".to_owned(),
        p.clone(),
        "--message".to_owned(),
        message.clone(),
    ];
    for id in after {
        argv.extend(["--after".to_owned(), id.clone()]);
    }
    argv.extend(["--see".to_owned(), see.clone(), a.game.to_owned()]);
    let values = vec![
        ("game".to_owned(), a.game.to_owned()),
        ("patch".to_owned(), p),
        ("message".to_owned(), message),
        ("see".to_owned(), see),
    ];
    let made = gp_mcp::asks::make(
        a.home,
        &gp_mcp::asks::New {
            command: "model gate",
            argv: &argv,
            values: &values,
            about: "",
            needs: gp_mcp::policy::Ask::Publish,
            cost: None,
            plan: None,
            held: None,
            step: None,
        },
    )
    .map_err(anyhow::Error::msg)?;
    let id = made["id"].as_str().unwrap_or_default().to_owned();
    // Not the person's to answer: they approved the picture in the editor.
    let now = gp_mcp::asks::now_ms();
    gp_mcp::asks::update(a.home, &id, |v| {
        v["state"] = json!("yes");
        v["answered_ms"] = json!(now);
        v["answered_by"] = json!("the loop");
        v["answered_why"] = json!(
            "you approved the picture in the pose editor and it changes no play, so it lands on the loop's own yes"
        );
        v["waits_for_person"] = json!(false);
        v["settles_ms"] = json!(now + SETTLE_MS);
        v["approval"] = json!({"theme": a.theme, "poses": poses});
        Ok(())
    })
    .map_err(anyhow::Error::msg)?;
    Ok(id)
}

/// Whether the runner still holds approval card `a` for approvals made
/// close together ([`SETTLE_MS`]).
pub(crate) fn settling(a: &Value, now: u64) -> bool {
    a["settles_ms"].as_u64().is_some_and(|t| now < t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn sh(dir: &Path, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    /// The repo's pic line for a picture fit drew becomes the copy's, a
    /// line fit took out goes, one it added comes at the end, and the
    /// repo's own lines stay.
    #[test]
    fn the_lines_fit_changed_go_into_the_repos_file() {
        let repo =
            "gp-art 1\npic hat art/hat.png 8 8 0 0\nroom sign\npic cook art/cook.png 8 8 0 0\n";
        let before = "gp-art 1\npic hat art/hat.png 8 8 0 0\npic cook art/cook.png 8 8 0 0\n#+ recolor cook 1=-\n";
        let after = "gp-art 1\npic hat art/hat.png 8 8 0 0\npic cook art/cook.png 16 16 0 0\npic cook@1 art/cook-bank1.png 16 16 0 0\n";
        assert_eq!(
            merge_lines("art.txt", repo, before, after),
            "gp-art 1\npic hat art/hat.png 8 8 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\npic cook@1 art/cook-bank1.png 16 16 0 0\n"
        );
    }

    /// GitHub issue 266: a theme staged as shipped is the checkout's own,
    /// so the fit wrote there and no patch can bring it. The approval's
    /// record is written beside it in the checkout's working tree (its
    /// record, its candidates and the picked picture, never the
    /// original's), no card is raised, and a pose approved again with
    /// another picture gets the new pick there too.
    #[test]
    fn an_approval_fitted_into_the_checkout_writes_its_record_there() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let theme = gdir.join("themes/neon");
        fs::create_dir_all(theme.join("theme/art")).unwrap();
        fs::write(gdir.join("model.toml"), "").unwrap();
        fs::write(theme.join("theme/art.txt"), "gp-art 1\n").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);
        let before = Before::of(&theme);

        let run = gp_mcp::pose::run_dir(&home, "rooftop", "neon");
        fs::create_dir_all(gp_mcp::pose::original_path(&run, "R01").parent().unwrap()).unwrap();
        fs::write(gp_mcp::pose::original_path(&run, "R01"), b"the original").unwrap();
        let src = gp_mcp::pose::source_run(&gdir.join("themes/neon-src"));
        let mut picks = Vec::new();
        for words in ["the cook, redrawn", "the cook, his hand changed"] {
            let pick = d.path().join("pick.png");
            fs::write(&pick, words).unwrap();
            let made = gp_mcp::pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "draw the cook",
                refs: vec!["orig".into()],
            };
            let c = gp_mcp::pose::add_candidate(&run, "R01", &pick, &made).unwrap();
            gp_mcp::pose::approve(&run, "R01", Some(&c.sha256)).unwrap();
            let a = Approval {
                home: &home,
                game: "rooftop",
                game_dir: &gdir,
                theme: "neon",
                copy: &theme,
                before: &before,
                run: &run,
                cell: "R01",
                sha: &c.sha256,
            };
            let v = raise(&a).unwrap();
            assert_eq!(v["in_checkout"], true, "{v}");
            assert!(v["ask"].is_null() && v["patch"].is_null(), "{v}");
            assert_eq!(gp_mcp::pose::read(&src, "R01").unwrap().picked, c.sha256);
            assert_eq!(
                fs::read(src.join(format!("kept/{}.png", c.sha256))).unwrap(),
                words.as_bytes()
            );
            assert!(src.join("poses/R01.candidates.jsonl").is_file());
            picks.push(c.sha256);
        }
        assert_ne!(picks[0], picks[1]);
        assert!(!src.join("poses/R01/original.png").exists());
        // No card waits, and nothing was written to the home's approvals.
        assert!(waiting(&home, "rooftop").is_empty());
    }

    /// The measure of row approve-writes-into-the-repo-theme: on a made-up
    /// home and games checkout, an approval in the page's copy raises a
    /// model gate card whose patch, applied to the games tip, gives
    /// GAME/themes/NAME the approved sprite (same sha256), its pic and
    /// made-from lines with the repo's own kept, and the pose record under
    /// NAME-src/pose-run with no picture of the original's; a second
    /// approval's card stands on the first.
    #[test]
    fn an_approval_raises_a_gate_card_that_brings_it_into_the_repo_theme() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(repo_theme.join("art")).unwrap();
        fs::write(gdir.join("model.toml"), "").unwrap();
        fs::write(
            repo_theme.join("art.txt"),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(repo_theme.join("made-from.txt"), "made-with seedream5.5\n").unwrap();
        fs::write(repo_theme.join("art/old.png"), b"old").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy, older than the repo in places (no room line).
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(copy.join("theme/made-from.txt"), "made-with seedream5.5\n").unwrap();
        let before = Before::of(&copy);

        // The pose run, with its record and the picked candidate.
        let run = gp_mcp::pose::run_dir(&home, "rooftop", "neon");
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the cook, redrawn").unwrap();
        let made = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw the cook",
            refs: vec!["orig".into()],
        };
        let c = gp_mcp::pose::add_candidate(&run, "R01", &pick, &made).unwrap();
        fs::write(gp_mcp::pose::original_path(&run, "R01"), b"the original").unwrap();
        fs::write(gp_mcp::pose::frame_path(&run, "R01"), "{}").unwrap();
        gp_mcp::pose::approve(&run, "R01", Some(&c.sha256)).unwrap();

        // What fit --large wrote into the copy.
        let sprite = b"\x89PNG\r\n\x1a\n\0\0\0fitted cook pixels\0\xff".to_vec();
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), &sprite).unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(
            copy.join("theme/made-from.txt"),
            "made-with seedream5.5\ncell sheet-01 R01 sprite-cook-0f\n",
        )
        .unwrap();

        let a = Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        };
        let v = raise(&a).unwrap();
        let ask = v["ask"].as_str().unwrap();
        let card = gp_mcp::asks::read(&home, ask).unwrap();
        assert_eq!(card["command"], "model gate");
        assert_eq!(card["game"], "rooftop");
        // On the loop's own yes, not the person's
        // (approval-cards-one-a-pose-on-the-loops-yes).
        assert_eq!(card["state"], "yes");
        let patch = crate::serve::runner::card_patch(&home, "rooftop", &card).unwrap();
        let text = String::from_utf8_lossy(&patch);
        assert!(!text.contains("original.png"), "{text}");
        assert!(text.contains("rooftop/themes/neon-src/pose-run/poses/R01.toml"));
        // A picture art.txt draws changed, and no record waits: the
        // message says the picture comes in.
        let said = message_of(&card);
        assert!(
            said.starts_with(
                "rooftop: pose R01 approved in the pose editor comes into themes/neon. "
            ),
            "{said}"
        );
        assert!(
            said.contains(
                " Expect: neon in play draws the approved picture for each pose, as the page's copy does. "
            ),
            "{said}"
        );
        assert_eq!(v["drawn"], json!(["art/sprite-cook-0f.png"]));
        assert_eq!((&v["undrawn"], &v["waiting"]), (&json!([]), &json!([])));

        // Applied to the tip in a worktree of its own.
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let theme = wt.join("rooftop/themes/neon/theme");
        assert_eq!(
            sha_hex(&fs::read(theme.join("art/sprite-cook-0f.png")).unwrap()),
            sha_hex(&sprite)
        );
        assert_eq!(
            fs::read_to_string(theme.join("art.txt")).unwrap(),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n"
        );
        assert_eq!(
            fs::read_to_string(theme.join("made-from.txt")).unwrap(),
            "made-with seedream5.5\ncell sheet-01 R01 sprite-cook-0f\n"
        );
        let src = wt.join("rooftop/themes/neon-src/pose-run");
        let rec: toml::Table =
            toml::from_str(&fs::read_to_string(src.join("poses/R01.toml")).unwrap()).unwrap();
        assert_eq!(rec["approved"].as_bool(), Some(true));
        // Row last-call-pose-cards-keep-picked-picture: the picked picture
        // is kept where the repo keeps every approved pose's, kept/SHA.png,
        // and not a second time among the pose's candidates.
        assert_eq!(
            fs::read(src.join(format!("kept/{}.png", c.sha256))).unwrap(),
            b"the cook, redrawn"
        );
        assert!(!src.join(format!("poses/R01/{}.png", c.sha256)).exists());
        assert!(src.join("poses/R01.candidates.jsonl").is_file());
        assert!(!src.join("poses/R01/original.png").exists());

        // A second approval while the first card waits for the runner
        // holds it (approval-cards-one-a-pose-on-the-loops-yes): its patch,
        // on the tip alone, brings both.
        let before = Before::of(&copy);
        fs::write(copy.join("theme/art/sprite-cook-10.png"), b"another").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\npic sprite-cook-10 art/sprite-cook-10.png 16 16 0 0\n",
        )
        .unwrap();
        let v2 = raise(&Approval {
            before: &before,
            ..a
        })
        .unwrap();
        assert_eq!(v2["after"], json!([]));
        assert_eq!(v2["holds"], json!([ask]));
        let second = gp_mcp::asks::read(&home, v2["ask"].as_str().unwrap()).unwrap();
        let p2 = crate::serve::runner::card_patch(&home, "rooftop", &second).unwrap();
        let p2f = d.path().join("second.patch");
        fs::write(&p2f, &p2).unwrap();
        let wt2 = d.path().join("check2");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt2.to_string_lossy(),
                "HEAD",
            ],
        );
        sh(&wt2, &["apply", "--binary", &p2f.to_string_lossy()]);
        let theme2 = wt2.join("rooftop/themes/neon/theme");
        assert_eq!(
            fs::read_to_string(theme2.join("art.txt")).unwrap(),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\npic sprite-cook-10 art/sprite-cook-10.png 16 16 0 0\n"
        );
        assert_eq!(
            sha_hex(&fs::read(theme2.join("art/sprite-cook-0f.png")).unwrap()),
            sha_hex(&sprite)
        );
    }

    /// A card's `--message`.
    fn message_of(card: &Value) -> String {
        let argv = card["argv"].as_array().unwrap();
        let i = argv.iter().position(|v| v == "--message").unwrap();
        argv[i + 1].as_str().unwrap().to_owned()
    }

    /// GitHub issue 124, the second case: the theme draws a pose through
    /// one picture a script record composes from the pose's picked
    /// picture and its fitted part, and no line of art.txt draws the
    /// part's own file. Approving the pose again writes that file and
    /// the pose's record, and no picture the game draws. The card's
    /// message says so and never that the picture comes into the theme:
    /// no picture file art.txt draws changes, the part's file is one no
    /// line draws, and the record waits to be built again, named with
    /// both reasons (the earlier pick it names, the theme file it reads).
    /// A record that names the new pick and reads no file written is not
    /// named.
    #[test]
    fn an_approval_that_changes_no_drawn_picture_says_so_and_names_the_records_that_wait() {
        use gp_mcp::element::{self, Record, ScriptInput, ScriptOutput, Source, Step};
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(repo_theme.join("art/close")).unwrap();
        fs::write(gdir.join("model.toml"), "").unwrap();
        let art = "gp-art 1\npic sprite-cook-0f art/close/cook.png 32 32 0 0\n";
        fs::write(repo_theme.join("art.txt"), art).unwrap();
        fs::write(repo_theme.join("made-from.txt"), "made-with seedream5.5\n").unwrap();
        fs::write(repo_theme.join("art/close/cook.png"), b"composed").unwrap();
        fs::write(repo_theme.join("art/sprite-cook-0f.png"), b"old part").unwrap();

        // The pose run, with the candidate picked now.
        let run = gp_mcp::pose::run_dir(&home, "rooftop", "neon");
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the cook, redrawn").unwrap();
        let made = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw the cook",
            refs: vec!["orig".into()],
        };
        let c = gp_mcp::pose::add_candidate(&run, "R01", &pick, &made).unwrap();
        gp_mcp::pose::approve(&run, "R01", Some(&c.sha256)).unwrap();

        // The records of the theme's source folder: one built from the
        // pose's earlier pick and its fitted part, one from the new pick
        // and a file the approval does not write.
        let earlier = "a".repeat(64);
        let composed = |id: &str, pick: &str, part: &str, file: &str| Record {
            id: id.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Derived(element::Derived { inputs: Vec::new() }),
            steps: vec![Step::Script {
                run: vec!["/bin/sh".into(), "scripts/compose.sh".into()],
                script_sha256: element::UNKNOWN.into(),
                timeout_s: None,
                env: BTreeMap::new(),
                inputs: vec![
                    ScriptInput {
                        name: "picked.png".into(),
                        from: format!("pose:R01@{pick}"),
                        sha256: pick.to_owned(),
                    },
                    ScriptInput {
                        name: "part.png".into(),
                        from: format!("theme:{part}"),
                        sha256: element::UNKNOWN.into(),
                    },
                ],
                outputs: vec![ScriptOutput {
                    name: "close".into(),
                    file: "made.png".into(),
                }],
            }],
            outputs: vec![element::Output {
                file: file.to_owned(),
                from: "close".into(),
                size: [32, 32],
                sha256: "0".repeat(64),
                feeds: vec!["pic sprite-cook-0f".into()],
            }],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
        };
        let src = gdir.join("themes/neon-src");
        element::write(
            &src,
            &composed(
                "close-up",
                &earlier,
                "art/sprite-cook-0f.png",
                "art/close/cook.png",
            ),
        )
        .unwrap();
        element::write(
            &src,
            &composed("poster", &c.sha256, "art/close/cook.png", "art/poster.png"),
        )
        .unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy as the repo has it, then what the fit wrote: the
        // part's own file, which no line draws.
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art/close")).unwrap();
        fs::write(copy.join("theme/art.txt"), art).unwrap();
        fs::write(copy.join("theme/made-from.txt"), "made-with seedream5.5\n").unwrap();
        fs::write(copy.join("theme/art/close/cook.png"), b"composed").unwrap();
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"old part").unwrap();
        let before = Before::of(&copy);
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"new part").unwrap();

        let v = raise(&Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        })
        .unwrap();
        assert_eq!(v["drawn"], json!([]));
        assert_eq!(v["undrawn"], json!(["art/sprite-cook-0f.png"]));
        let waits = format!(
            "close-up (its script input picked.png names pose R01's earlier picture aaaaaaaaaaaa, not {}; its script input part.png reads theme/art/sprite-cook-0f.png, which this writes)",
            &c.sha256[..12]
        );
        assert_eq!(v["waiting"], json!([waits]));
        let card = gp_mcp::asks::read(&home, v["ask"].as_str().unwrap()).unwrap();
        let said = message_of(&card);
        assert!(
            said.starts_with(
                "rooftop: pose R01 approved in the pose editor: its record comes into themes/neon-src/pose-run, and no picture file that art.txt draws changes in themes/neon. "
            ),
            "{said}"
        );
        assert!(!said.contains("comes into themes/neon."), "{said}");
        assert!(
            said.contains(
                " 1 of the pictures written is one no line of art.txt draws, the pose's fitted part the theme draws through another picture: art/sprite-cook-0f.png. "
            ),
            "{said}"
        );
        assert!(
            said.contains(&format!(
                " 1 element record built from the pose waits to be built again, and until then the game draws the picture it made before: {waits}. `gp theme element check rooftop neon` names each as changed. Next for a record that names an earlier picture of a pose: `gp theme element repoint rooftop neon` lists them, and with `--write` names the pose's pick in each before the build. "
            )),
            "{said}"
        );
        assert!(
            said.contains(
                " Expect: neon in play draws what it drew before, the pose's earlier picture, until the records above are built again from the new one. "
            ),
            "{said}"
        );
        assert!(!said.contains("poster"), "{said}");
        // What the person reads on the page.
        let i = card["argv"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == "--see")
            .unwrap();
        assert_eq!(
            card["argv"][i + 1],
            "The neon theme in the game's own repository gets the record of the picture you approved in the pose editor for pose R01. No picture the game draws changes with it. One picture the game draws is built from the pose by a record, close-up, and stays as it was until that record is built again. Nothing changes in play, so it lands on the loop's own yes."
        );
    }

    /// GitHub issue 112: on a made-up theme whose repo has no source folder
    /// yet, the patch of a layered pose's approval brings the run's prompt
    /// layers and the pictures of `refs/` the pose sends, so composing in
    /// the repo's copy gives the prompt that made the approved picture. The
    /// drafts and a picture the pose doesn't send stay home.
    #[test]
    fn an_approvals_patch_brings_the_layers_its_prompt_composes_from() {
        use gp_mcp::{layers, pose};
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(&repo_theme).unwrap();
        fs::write(repo_theme.join("art.txt"), "gp-art 1\n").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(copy.join("theme/art.txt"), "gp-art 1\n").unwrap();
        let before = Before::of(&copy);

        // The run: its layers, saved once since, a draft being tried, and a
        // layered pose that sends a face and one extra picture.
        let run = pose::run_dir(&home, "rooftop", "neon");
        let mut l = layers::Layers::default();
        l.theme.global = "Redraw @orig in neon.".into();
        l.theme
            .refs
            .insert("face".into(), "Give him the face in @face.".into());
        l.theme
            .refs
            .insert("look".into(), "Match @look's shading.".into());
        l.characters.insert(
            "cook".into(),
            layers::Words {
                name: "cook".into(),
                description: "He is a cook: a tall hat.".into(),
                look_features: String::new(),
                bank: None,
                ground: String::new(),
                look: String::new(),
                look_form: String::new(),
            },
        );
        l.scenes.insert(
            "roof".into(),
            layers::Scene {
                name: "roof".into(),
                proportions: "Keep @orig's proportions.".into(),
                only: "Only him in the picture.".into(),
            },
        );
        layers::write(&run, &l).unwrap();
        layers::save(
            &run,
            "global",
            "Redraw @orig in neon. Keep the dark sky.",
            "person",
        )
        .unwrap();
        layers::set_draft(&run, "character:cook", Some("A draft."), Some("R01")).unwrap();
        layers::set_own(
            &run,
            "R01",
            &layers::Own {
                pose: Some("Pose and expression, as in @orig: he stirs.".into()),
                scene: Some("roof".into()),
                character: Some("cook".into()),
                ..layers::Own::default()
            },
        )
        .unwrap();
        fs::create_dir_all(run.join("refs")).unwrap();
        for n in ["face", "hand", "unused"] {
            fs::write(
                run.join("refs").join(format!("{n}.png")),
                format!("the {n}"),
            )
            .unwrap();
        }
        fs::write(
            pose::refs_path(&run, "R01"),
            r#"{"face":"face.png","extra":["hand=hand.png"],"poses":[]}"#,
        )
        .unwrap();
        let sent: Vec<String> = ["orig", "face", "hand"].map(str::to_owned).into();
        let words = layers::prompt(&run, "R01", &sent).unwrap().text;
        assert!(words.contains("the dark sky") && words.contains("@face"));
        assert!(!words.contains("@look"), "a reference not sent has no text");
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the cook, redrawn").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: &words,
            refs: sent.clone(),
        };
        let c = pose::add_candidate(&run, "R01", &pick, &made).unwrap();
        pose::approve(&run, "R01", Some(&c.sha256)).unwrap();
        // What the fit wrote into the copy.
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"fitted").unwrap();

        let v = raise(&Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        })
        .unwrap();
        let card = gp_mcp::asks::read(&home, v["ask"].as_str().unwrap()).unwrap();
        let patch = crate::serve::runner::card_patch(&home, "rooftop", &card).unwrap();
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let src = wt.join("rooftop/themes/neon-src/pose-run");
        assert!(!src.exists(), "the tip has no source folder");
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);

        // Composing there gives the approved prompt.
        let rec = pose::read(&src, "R01").unwrap();
        assert!(rec.approved && rec.layers.is_some());
        assert_eq!(rec.approved_prompt, words);
        assert_eq!(
            layers::prompt(&src, "R01", &rec.approved_refs)
                .expect("the repo's copy has the layers")
                .text,
            rec.approved_prompt
        );
        assert_eq!(pose::show(&src, "R01")["approved_differs"], false);
        // gp theme prompts show reads the repo's copy with --run.
        let shown = crate::theme_prompts::run(
            &crate::theme_prompts::PromptsCmd::Show {
                game: "rooftop".into(),
                theme: "neon".into(),
                cell: Some("R01".into()),
                run: Some(src.clone()),
            },
            &gp_evidence::Paths {
                store: home.join("store"),
                roms: home.join("roms"),
                home: home.clone(),
            },
        )
        .unwrap();
        assert_eq!(shown.json["prompt"], words);
        assert_eq!(shown.json["sent"], json!(["orig", "face", "hand"]));
        assert_eq!(layers::read(&src), layers::read(&run));
        assert_eq!(
            fs::read(src.join("prompts/history.jsonl")).unwrap(),
            fs::read(run.join("prompts/history.jsonl")).unwrap()
        );
        assert!(!src.join("prompts/drafts.json").exists());
        assert!(run.join("prompts/drafts.json").is_file());
        // The pictures the pose sends, and no other of the run's.
        assert_eq!(fs::read(src.join("refs/face.png")).unwrap(), b"the face");
        assert_eq!(fs::read(src.join("refs/hand.png")).unwrap(), b"the hand");
        assert!(!src.join("refs/unused.png").exists());
    }

    /// The measure of row pose-approve-reverts-landed-theme-lines: on a
    /// made-up theme whose repo art.txt places a picture of the approved
    /// cell by hand and whose made-from.txt has a note at its top and
    /// another pose's `kept` line, an approval whose fit (as `gp theme fit
    /// --large --only` does) redraws that picture and rewrites made-from.txt
    /// without them raises a card whose patch keeps all three, and brings
    /// the picture it did fit. A pic line landed in the repo after the copy
    /// was staged stays too.
    #[test]
    fn an_approval_keeps_the_repos_landed_theme_lines() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(repo_theme.join("art/obj")).unwrap();
        let art = "gp-art 1\n# 4e is the sign's top, drawn over the figure: placed by hand.\npic sprite-sign-4e art/obj/sign-top.png 32 32 0 0\npic sprite-sign-6a art/sprite-sign-6a.png 32 32 0 0\n";
        let made = "gp-made-from 1\n# Where each picture of Neon came from, by hand.\nmade-with seedream5.5\nsheets ~/sheets\ncell sheet-01 A01 sprite-sign-6a sprite-sign-4e\nfit model sprite-sign-4e sprite-sign-6a\nkept sprite-sign-4e (A01's; A03 shares it)\ncell sheet-01 A03 sprite-sign-6c\n";
        fs::write(repo_theme.join("art.txt"), art).unwrap();
        fs::write(repo_theme.join("made-from.txt"), made).unwrap();
        fs::write(repo_theme.join("art/obj/sign-top.png"), b"the sign's top").unwrap();
        fs::write(repo_theme.join("art/sprite-sign-6a.png"), b"old 6a").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy, in step with the repo before the fit.
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art/obj")).unwrap();
        fs::write(copy.join("theme/art.txt"), art).unwrap();
        fs::write(copy.join("theme/made-from.txt"), made).unwrap();
        fs::write(copy.join("theme/art/obj/sign-top.png"), b"the sign's top").unwrap();
        fs::write(copy.join("theme/art/sprite-sign-6a.png"), b"old 6a").unwrap();
        let before = Before::of(&copy);

        let run = gp_mcp::pose::run_dir(&home, "rooftop", "neon");
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the sign, redrawn").unwrap();
        let m = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw the sign",
            refs: vec![],
        };
        let c = gp_mcp::pose::add_candidate(&run, "A01", &pick, &m).unwrap();
        gp_mcp::pose::approve(&run, "A01", Some(&c.sha256)).unwrap();

        // What the fit wrote: 4e redrawn from the cell over the hand-placed
        // one, 6a new, and made-from.txt as fit writes it.
        fs::write(copy.join("theme/art/sprite-sign-4e.png"), b"empty").unwrap();
        fs::write(copy.join("theme/art/sprite-sign-6a.png"), b"new 6a").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\n# 4e is the sign's top, drawn over the figure: placed by hand.\npic sprite-sign-4e art/sprite-sign-4e.png 32 32 0 0\npic sprite-sign-6a art/sprite-sign-6a.png 32 32 0 0\n",
        )
        .unwrap();
        fs::write(
            copy.join("theme/made-from.txt"),
            "gp-made-from 1\n# Where each picture of this theme came from (fit's own note).\nsheets ~/sheets\nmade-with seedream5.5\ncell sheet-01 A03 sprite-sign-6c\ncell sheet-01 A01 sprite-sign-6a sprite-sign-4e\nfit model sprite-sign-4e sprite-sign-6a\n",
        )
        .unwrap();

        let v = raise(&Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "A01",
            sha: &c.sha256,
        })
        .unwrap();
        let card = gp_mcp::asks::read(&home, v["ask"].as_str().unwrap()).unwrap();
        let patch = crate::serve::runner::card_patch(&home, "rooftop", &card).unwrap();
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let theme = wt.join("rooftop/themes/neon/theme");
        assert_eq!(fs::read_to_string(theme.join("art.txt")).unwrap(), art);
        assert_eq!(
            fs::read_to_string(theme.join("made-from.txt")).unwrap(),
            made
        );
        assert_eq!(
            fs::read(theme.join("art/sprite-sign-6a.png")).unwrap(),
            b"new 6a"
        );

        // A line landed in the repo after the copy was staged (the repo
        // moved 6a, the copy never saw it) stays over the fit's.
        let repo = "gp-art 1\npic sprite-sign-6a art/sprite-sign-6a.png 32 32 2 0\n";
        let was = "gp-art 1\npic sprite-sign-6a art/sprite-sign-6a.png 32 32 0 0\n";
        let now = "gp-art 1\npic sprite-sign-6a art/sprite-sign-6a.png 30 30 0 0\npic sprite-sign-6b art/sprite-sign-6b.png 32 32 0 0\n";
        assert_eq!(
            merge_lines("art.txt", repo, was, now),
            "gp-art 1\npic sprite-sign-6a art/sprite-sign-6a.png 32 32 2 0\npic sprite-sign-6b art/sprite-sign-6b.png 32 32 0 0\n"
        );
    }

    /// A card as the runner sees it, claimed: running.
    fn claim(home: &Path, id: &str) {
        assert!(
            gp_mcp::asks::update(home, id, |v| {
                v["settles_ms"] = json!(0);
                Ok(())
            })
            .is_ok()
        );
        assert!(gp_mcp::asks::claim_for_runner(home, id).is_some());
    }

    /// The measure of row approval-cards-one-a-pose-on-the-loops-yes: an
    /// approval's card is raised holding the loop's own yes, not waiting
    /// for the person, and held a while for the approvals after it; a pose
    /// approved again while its card waits replaces that card, whose patch
    /// then holds only the latest picked picture; the cards standing on the
    /// one replaced stand on the one that replaced it; an approval made
    /// while the card runs stands on it, as before.
    #[test]
    fn approval_cards_one_a_pose_on_the_loops_yes() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("hilltop");
        let repo_theme = gdir.join("themes/moss/theme");
        fs::create_dir_all(repo_theme.join("art")).unwrap();
        fs::write(repo_theme.join("art.txt"), "gp-art 1\n").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);
        let copy = home.join("work/themes/moss");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(copy.join("theme/art.txt"), "gp-art 1\n").unwrap();
        let run = gp_mcp::pose::run_dir(&home, "hilltop", "moss");

        // Approves `cell`'s candidate drawn as `pixels`, fitted as
        // `sprite`: the approval's raise.
        let approve = |cell: &str, sprite: &str, pixels: &[u8]| -> Value {
            let before = Before::of(&copy);
            let pick = d.path().join("pick.png");
            fs::write(&pick, pixels).unwrap();
            let made = gp_mcp::pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "draw the goat",
                refs: vec![],
            };
            let c = gp_mcp::pose::add_candidate(&run, cell, &pick, &made).unwrap();
            fs::write(gp_mcp::pose::frame_path(&run, cell), "{}").unwrap();
            gp_mcp::pose::approve(&run, cell, Some(&c.sha256)).unwrap();
            fs::write(copy.join(format!("theme/art/{sprite}.png")), pixels).unwrap();
            let art = fs::read_to_string(copy.join("theme/art.txt")).unwrap();
            let line = format!("pic {sprite} art/{sprite}.png 16 16 0 0");
            if !art.contains(&line) {
                fs::write(copy.join("theme/art.txt"), format!("{art}{line}\n")).unwrap();
            }
            raise(&Approval {
                home: &home,
                game: "hilltop",
                game_dir: &gdir,
                theme: "moss",
                copy: &copy,
                before: &before,
                run: &run,
                cell,
                sha: &c.sha256,
            })
            .unwrap()
        };

        // One approval: a card holding the loop's yes, held a while.
        let v1 = approve("A04", "goat-0", b"goat, first try");
        let first = v1["ask"].as_str().unwrap().to_owned();
        let c1 = gp_mcp::asks::read(&home, &first).unwrap();
        let now = gp_mcp::asks::now_ms();
        assert_eq!(c1["state"], "yes");
        assert_eq!(c1["answered_by"], "the loop");
        assert_eq!(c1["waits_for_person"], json!(false));
        assert!(!gp_mcp::asks::is_open(&c1, now));
        assert!(gp_mcp::asks::is_yes(&c1, now));
        assert!(settling(&c1, now));
        assert!(!settling(&c1, now + SETTLE_MS));
        assert_eq!(c1["approval"]["poses"], json!(["A04"]));

        // The same pose again, and another, while it waits: one card.
        let v2 = approve("A04", "goat-0", b"goat, second try");
        let v3 = approve("A06", "goat-1", b"goat, jumping");
        let second = v2["ask"].as_str().unwrap().to_owned();
        let third = v3["ask"].as_str().unwrap().to_owned();
        assert_eq!(v2["holds"], json!([first]));
        assert_eq!(v3["holds"], json!([second]));
        assert_eq!(v3["after"], json!([]));
        let c1 = gp_mcp::asks::read(&home, &first).unwrap();
        assert_eq!(c1["state"], "replaced");
        assert_eq!(c1["replaced_by"], json!(second));
        let waiting: Vec<Value> =
            crate::serve::runner::pending_cards(&home, "hilltop", gp_mcp::asks::now_ms());
        assert_eq!(waiting.len(), 1, "{waiting:?}");
        assert_eq!(waiting[0]["id"], json!(third));
        assert_eq!(waiting[0]["approval"]["poses"], json!(["A04", "A06"]));
        // A card that stood on the first stands on the one holding it.
        assert!(matches!(
            crate::gate::stands_on(&home, &[first], gp_mcp::asks::now_ms()),
            crate::gate::StandsOn::Waiting(w) if w.contains(&third)
        ));

        // Its patch on the tip: each pose's latest picture, the first
        // try's picked picture not in the pose record.
        let patch = crate::serve::runner::card_patch(&home, "hilltop", &waiting[0]).unwrap();
        let pf = d.path().join("one.patch");
        fs::write(&pf, &patch).unwrap();
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let theme = wt.join("hilltop/themes/moss/theme");
        assert_eq!(
            sha_hex(&fs::read(theme.join("art/goat-0.png")).unwrap()),
            sha_hex(b"goat, second try")
        );
        assert_eq!(
            sha_hex(&fs::read(theme.join("art/goat-1.png")).unwrap()),
            sha_hex(b"goat, jumping")
        );
        assert_eq!(
            fs::read_to_string(theme.join("art.txt")).unwrap(),
            "gp-art 1\npic goat-0 art/goat-0.png 16 16 0 0\npic goat-1 art/goat-1.png 16 16 0 0\n"
        );
        // The picks are kept in kept/, each pose's latest only; the other
        // pose's stays.
        let kept = wt.join("hilltop/themes/moss-src/pose-run/kept");
        let has = |b: &[u8]| kept.join(format!("{}.png", sha_hex(b))).is_file();
        assert!(has(b"goat, second try"));
        assert!(has(b"goat, jumping"));
        assert!(!has(b"goat, first try"));

        // An approval while the card runs stands on it.
        claim(&home, &third);
        let v4 = approve("A07", "goat-2", b"goat, sleeping");
        assert_eq!(v4["after"], json!([third]));
        assert_eq!(v4["holds"], json!([]));
        assert_eq!(
            gp_mcp::asks::read(&home, &third).unwrap()["state"],
            "running"
        );
    }

    /// GitHub issue 114: the patch of an approval brings each picture its
    /// recipe names by hash that the repo doesn't have (the look the
    /// picture was made with, a file of the run's refs as it was when
    /// sent), as kept/SHA.png, and names the original's own frame, its
    /// outline and another pose's original by hash only.
    #[test]
    fn an_approvals_patch_brings_the_pictures_its_recipe_names_and_no_original_art() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(&repo_theme).unwrap();
        fs::write(repo_theme.join("art.txt"), "gp-art 1\n").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(copy.join("theme/art.txt"), "gp-art 1\n").unwrap();
        let before = Before::of(&copy);

        let run = pose::run_dir(&home, "rooftop", "neon");
        let made = |words: &'static str| pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: words,
            refs: vec![
                "orig".into(),
                "outline".into(),
                "look".into(),
                "face".into(),
            ],
        };
        let put = |name: &str, bytes: &str| -> (std::path::PathBuf, String) {
            let f = d.path().join(name);
            fs::write(&f, bytes).unwrap();
            (f, pose::sha_of(bytes))
        };
        // R02's candidate: the look R01's picture is made with.
        let (f, look) = put("look.png", "the cook, standing");
        pose::add_candidate(&run, "R02", &f, &made("Draw him.")).unwrap();
        // What R01's call sends: the original's frame and outline, R02's
        // candidate, a face of the run's refs, and another pose's original
        // as the editor wrote it beside the pose.
        fs::create_dir_all(run.join("refs")).unwrap();
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        fs::write(run.join("refs/face.png"), "the face, first").unwrap();
        fs::write(run.join("poses/R01/ref-R03.png"), "R03's original").unwrap();
        let (orig, orig_sha) = put("orig.png", "the original's frame");
        let (outline, outline_sha) = put("outline.png", "its outline");
        let face_sha = pose::sha_of("the face, first");
        let other_sha = pose::sha_of("R03's original");
        let r = |tag: &str, f: &Path, sha: &str| pose::sent_ref(&run, "R01", tag, f, sha, None);
        let sent = pose::Sent {
            references: vec![
                r("orig", &orig, &orig_sha),
                r("outline", &outline, &outline_sha),
                r("look", &pose::picture(&run, "R02", &look), &look),
                r("face", &run.join("refs/face.png"), &face_sha),
                r("other", &run.join("poses/R01/ref-R03.png"), &other_sha),
            ],
            ..pose::Sent::default()
        };
        let (pick, _) = put("pick.png", "the cook, stirring");
        let c =
            pose::add_candidate_sent(&run, "R01", &pick, &made("Draw him."), Some(&sent)).unwrap();
        // The call kept the bytes it sent; the face in refs/ was drawn
        // again since.
        fs::create_dir_all(run.join("kept")).unwrap();
        fs::write(
            run.join("kept").join(format!("{face_sha}.png")),
            "the face, first",
        )
        .unwrap();
        fs::write(run.join("refs/face.png"), "the face, second").unwrap();
        fs::write(pose::refs_path(&run, "R01"), r#"{"face":"face.png"}"#).unwrap();
        pose::approve(&run, "R01", Some(&c.sha256)).unwrap();
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"fitted").unwrap();

        let v = raise(&Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        })
        .unwrap();
        let card = gp_mcp::asks::read(&home, v["ask"].as_str().unwrap()).unwrap();
        let patch = crate::serve::runner::card_patch(&home, "rooftop", &card).unwrap();
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let src = wt.join("rooftop/themes/neon-src/pose-run");
        let kept = |sha: &str| src.join("kept").join(format!("{sha}.png"));

        // The repo's record names every reference by its hash.
        let rec = pose::read(&src, "R01").unwrap();
        let recipe = rec
            .approved_recipe
            .expect("the recipe goes with the record");
        let refs = recipe.references.get().unwrap();
        let by: Vec<(&str, &str)> = refs
            .iter()
            .map(|x| (x.tag.as_str(), x.sha256.as_str()))
            .collect();
        assert_eq!(
            by,
            vec![
                ("orig", orig_sha.as_str()),
                ("outline", outline_sha.as_str()),
                ("look", look.as_str()),
                ("face", face_sha.as_str()),
                ("other", other_sha.as_str()),
            ]
        );
        // The look and the face as sent are there, by those hashes.
        assert_eq!(fs::read(kept(&look)).unwrap(), b"the cook, standing");
        assert_eq!(fs::read(kept(&face_sha)).unwrap(), b"the face, first");
        assert_eq!(fs::read(kept(&c.sha256)).unwrap(), b"the cook, stirring");
        // Nothing of the original's own art: by hash only.
        for sha in [&orig_sha, &outline_sha, &other_sha] {
            assert!(!kept(sha).exists(), "{sha}");
        }
        assert!(!src.join("poses/R01/ref-R03.png").exists());
        assert!(!src.join("poses/R01/original.png").exists());
        // In the repo's copy the check finds every picture the recipe
        // names that a repo may keep.
        let checked = pose::recipe_check(&src);
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].missing, Vec::<String>::new());
    }

    /// GitHub issue 129: an approval's patch carries, with the approved
    /// pose, the record of each other pose approved with the same picture
    /// in the home and in the repo whose record differs between them (a
    /// decision or a recipe written in the home alone), so the two don't
    /// come apart by an approval. A decision the repo's record keeps
    /// stays. A pose approved in the home only, and one the home has
    /// unlocked, stay home. And no picture a record names as the
    /// original's own art comes in: an extra picture sent as `orig`, and a
    /// file whose bytes another pose's recipe tags `orig`.
    #[test]
    fn an_approval_brings_a_drifted_record_of_another_pose_and_no_picture_tagged_orig() {
        use gp_mcp::pose::{self, ApprovedRecipe, Decision, Kept, Record, SentRef};
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("agame");
        let repo_theme = gdir.join("themes/alook/theme");
        fs::create_dir_all(repo_theme.join("art")).unwrap();
        fs::write(gdir.join("model.toml"), "").unwrap();
        let art = "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n";
        fs::write(repo_theme.join("art.txt"), art).unwrap();
        fs::write(repo_theme.join("made-from.txt"), "made-with seedream5.5\n").unwrap();

        // Four other poses, approved, the same in the repo and the home;
        // the repo's R05 keeps a decision.
        let repo_run = gdir.join("themes/alook-src/pose-run");
        let run = pose::run_dir(&home, "agame", "alook");
        let rec = |cell: &str, shade: &str| Record {
            cell: cell.into(),
            approved: true,
            picked: shade.repeat(64),
            ..Record::default()
        };
        let decided = |why: &str, shade: &str| Decision {
            by: "owner".into(),
            at: "2026-12-02".into(),
            why: why.into(),
            picture: shade.repeat(64),
            ..Decision::default()
        };
        for (cell, shade) in [("R02", "2"), ("R04", "4"), ("R05", "5")] {
            pose::write(&repo_run, &rec(cell, shade)).unwrap();
            pose::write(&run, &rec(cell, shade)).unwrap();
        }
        let mut r5 = rec("R05", "5");
        r5.kept = Some(decided("The repo's.", "5"));
        pose::write(&repo_run, &r5).unwrap();
        // The run's whole files as the repo has them: a ledger the home's
        // has grown from.
        fs::write(repo_run.join("ledger.jsonl"), "{\"call\":1}\n").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);

        // The home since. R02: a decision written in the home alone, and
        // a recipe that names a picture as the original's frame.
        let frame = b"the original's frame";
        let mut r2 = rec("R02", "2");
        r2.kept = Some(decided("The home's.", "2"));
        r2.approved_recipe = Some(ApprovedRecipe {
            candidate: "2".repeat(64),
            references: Kept::Is(vec![SentRef {
                tag: "orig".into(),
                sha256: sha_hex(frame),
                from: "file".into(),
                file: "refs/frame-copy.png".into(),
                ..SentRef::default()
            }]),
            ..ApprovedRecipe::default()
        });
        pose::write(&run, &r2).unwrap();
        // R03: approved in the home only. R04: unlocked in the home, with
        // words being tried. R05: other words, and no decision.
        pose::write(&run, &rec("R03", "3")).unwrap();
        let mut r4 = rec("R04", "4");
        r4.approved = false;
        r4.prompt = "Words being tried.".into();
        pose::write(&run, &r4).unwrap();
        let mut r5 = rec("R05", "5");
        r5.prompt = "The words the home has.".into();
        pose::write(&run, &r5).unwrap();

        fs::write(run.join("ledger.jsonl"), "{\"call\":1}\n{\"call\":2}\n").unwrap();
        fs::write(run.join("plan.json"), "{\"n\": 2}\n").unwrap();

        // R01 is approved now. Its calls send three pictures of refs/:
        // one as `orig`, one whose bytes R02's recipe tags `orig`, and one
        // of the theme's own.
        let copy = home.join("work/themes/alook");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(copy.join("theme/art.txt"), art).unwrap();
        fs::write(copy.join("theme/made-from.txt"), "made-with seedream5.5\n").unwrap();
        let before = Before::of(&copy);
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the cook, redrawn").unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw the cook",
            refs: vec!["orig".into()],
        };
        let c = pose::add_candidate(&run, "R01", &pick, &made).unwrap();
        fs::create_dir_all(run.join("refs")).unwrap();
        fs::write(run.join("refs/frame.png"), b"another frame of the original").unwrap();
        fs::write(run.join("refs/frame-copy.png"), frame).unwrap();
        fs::write(run.join("refs/hand.png"), b"a hand, drawn new").unwrap();
        fs::write(
            pose::refs_path(&run, "R01"),
            r#"{"extra": ["orig=frame.png", "near=frame-copy.png", "grip=hand.png"]}"#,
        )
        .unwrap();
        pose::approve(&run, "R01", Some(&c.sha256)).unwrap();
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"fitted").unwrap();

        let v = raise(&Approval {
            home: &home,
            game: "agame",
            game_dir: &gdir,
            theme: "alook",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        })
        .unwrap();
        // The file list: the drifted records by their poses.
        assert_eq!(v["records"], json!(["R02", "R05"]));
        let card = gp_mcp::asks::read(&home, v["ask"].as_str().unwrap()).unwrap();
        let said = message_of(&card);
        assert!(
            said.contains(
                " With it come the records of R02, R05, approved with the same picture in the home and in the repo and differing between them (a recipe filled or a decision written in the home alone): the home's record is taken, and a decision the repo's record keeps stays as the repo has it."
            ),
            "{said}"
        );
        let patch = crate::serve::runner::card_patch(&home, "agame", &card).unwrap();
        let text = String::from_utf8_lossy(&patch).into_owned();
        let under = "agame/themes/alook-src/pose-run";
        let writes = |f: &str| text.contains(&format!("diff --git a/{under}/{f} b/{under}/{f}\n"));
        for f in [
            "poses/R01.toml",
            "poses/R02.toml",
            "poses/R05.toml",
            "refs/hand.png",
        ] {
            assert!(writes(f), "{f}: {text}");
        }
        for f in [
            "poses/R03.toml",
            "poses/R04.toml",
            "refs/frame.png",
            "refs/frame-copy.png",
        ] {
            assert!(!writes(f), "{f}: {text}");
        }

        // Applied to the tip.
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let src = wt.join(under);
        // R02 is the home's record less its decision: a decision the
        // repo's record lacks reaches the repo only through the patch gp
        // theme pose keep makes, so one taken back there never returns.
        let mut want = pose::read(&run, "R02").unwrap();
        assert_eq!(want.kept.as_ref().unwrap().why, "The home's.");
        want.kept = None;
        assert_eq!(pose::read(&src, "R02"), Some(want));
        // The run's whole files that differ come with it (GitHub issue
        // 129): the ledger the home's grew from, and a plan the repo
        // lacked.
        assert_eq!(v["carried"]["files"], json!(["ledger.jsonl", "plan.json"]));
        for f in ["ledger.jsonl", "plan.json"] {
            assert_eq!(
                fs::read(src.join(f)).unwrap(),
                fs::read(run.join(f)).unwrap()
            );
        }
        assert_eq!(v["carried"]["left"], json!([]));
        // R05 has the home's words and the repo's decision.
        let r5 = pose::read(&src, "R05").unwrap();
        assert_eq!(r5.prompt, "The words the home has.");
        assert_eq!(r5.kept.unwrap().why, "The repo's.");
        // What is not approved work of both places stays home.
        assert_eq!(pose::read(&src, "R03"), None);
        assert_eq!(pose::read(&src, "R04"), Some(rec("R04", "4")));
        // No file there has the bytes of a picture tagged `orig`.
        for f in files(&src) {
            let bytes = fs::read(src.join(&f)).unwrap();
            assert!(
                bytes != frame && bytes != b"another frame of the original",
                "{f}"
            );
        }
        assert!(src.join("refs/hand.png").is_file());
        assert!(src.join(format!("kept/{}.png", c.sha256)).is_file());

        // Nothing differs after it lands: a second approval of the same
        // pose brings no other pose's record.
        sh(&games, &["apply", "--binary", &pf.to_string_lossy()]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "landed"]);
        gp_mcp::asks::update(&home, v["ask"].as_str().unwrap(), |a| {
            a["state"] = json!("done");
            a["ran"] = json!({"exit": 0});
            Ok(())
        })
        .unwrap();
        // The home takes the repo's decision by hand here, as `gp theme
        // pose keep` would have written both.
        let mut r5 = pose::read(&run, "R05").unwrap();
        r5.kept = Some(decided("The repo's.", "5"));
        pose::write(&run, &r5).unwrap();
        let before = Before::of(&copy);
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), b"fitted again").unwrap();
        let v = raise(&Approval {
            home: &home,
            game: "agame",
            game_dir: &gdir,
            theme: "alook",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        })
        .unwrap();
        assert_eq!(v["records"], json!([]));
    }
}
