//! The page's copy of a theme staged again after a landing changed the
//! game's theme in the games repo (row restage-copy-after-a-theme-landing).
//! The page draws a game's theme from the person's copy
//! (`$GP_HOME/work/themes/ID`) before the game's own `GAME/themes/ID`, so a
//! model gate card that lands a change to the repo's theme left the page
//! showing the old one. After such a landing gp serve's runner
//! ([`crate::serve::runner`]) puts the repo's theme on the page again, as
//! `gp theme look stage GAME/themes/ID --as-shipped` does, and keeps the
//! approvals made in the copy whose cards haven't landed yet:
//!
//! - the copy as it was is kept whole in `$GP_HOME/work/themes/.restaged/ID`
//!   (the last one only), and a copy of the person's that no stage made is
//!   set aside as `gp theme look stage` sets it aside, for `--off`;
//! - the repo's theme is staged under the shipped theme's package name,
//!   with no check of its own: the gate checked it as it landed. The new
//!   copy is made beside the page's folders with everything below carried
//!   into it, then put in the place of the old copy file by file, each
//!   changed file renamed over its place and art.txt last
//!   (stage::put_in_place), so a page reading the copy never finds a file
//!   missing or half written (GitHub issue 232);
//! - the copy's own work since it was staged (a stage keeps the repo's
//!   commit in `.staged.json`) stays: a file the repo didn't change since
//!   is the copy's, and art.txt's and made-from.txt's lines the copy added
//!   or took out are put into the repo's ([`carry_own`]). Before this a
//!   landing threw away whatever no waiting card named (owner 2026-12-04);
//! - each approval card still waiting (a model gate card whose patch the
//!   pose editor's APPROVE wrote, under `$GP_HOME/work/theme-approvals/`)
//!   names the files under `theme/` it brings: each picture is carried over
//!   from the old copy whole, and of `art.txt` and `made-from.txt` the old
//!   copy's `pic` lines for each picture the card changed take the place
//!   of the repo's, the other lines it adds come in and those it takes out
//!   go.
//!
//! `.staged.json` names the cards carried (`carried`) and the folder kept
//! (`kept`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::stage::{MARK, copy_tree, stage_then};
use crate::Outcome;
use crate::journeys;

/// Where an approval card's patch is kept (the pose editor's APPROVE
/// writes it there): `$GP_HOME/work/theme-approvals/GAME/ID/`.
pub(crate) fn approvals_dir(home: &Path) -> PathBuf {
    home.join("work").join("theme-approvals")
}

/// Where the copy as it was before a restage is kept.
const KEPT: &str = ".restaged";

/// The text files whose lines are carried one by one, not whole.
const BY_LINE: [&str; 2] = ["art.txt", "made-from.txt"];

/// What a patch does to one file below a theme's `theme/` folder.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Touch {
    pub plus: Vec<String>,
    pub minus: Vec<String>,
    pub deleted: bool,
}

/// The part of `path` below `themes/ID/theme/`, with ID.
fn below_theme(path: &str) -> Option<(&str, &str)> {
    let at = if path.starts_with("themes/") {
        0
    } else {
        path.find("/themes/")? + 1
    };
    let rest = &path[at + "themes/".len()..];
    let (id, rest) = rest.split_once('/')?;
    let file = rest.strip_prefix("theme/")?;
    (!id.is_empty() && !file.is_empty()).then_some((id, file))
}

/// Each file of a theme `patch` changes, by theme id and its path below
/// `theme/`, with the lines it adds and takes out.
pub(crate) fn touched(patch: &str) -> BTreeMap<String, BTreeMap<String, Touch>> {
    let mut out: BTreeMap<String, BTreeMap<String, Touch>> = BTreeMap::new();
    let mut at: Option<(String, String)> = None;
    let mut in_hunk = false;
    for l in patch.lines() {
        if let Some(rest) = l.strip_prefix("diff --git ") {
            in_hunk = false;
            // `a/P b/P`: the b side, else the a side.
            let b = rest.rsplit_once(" b/").map(|(_, b)| b);
            let a = rest
                .split_once(" b/")
                .map(|(a, _)| a.trim_start_matches("a/"));
            at = b
                .and_then(below_theme)
                .or_else(|| a.and_then(below_theme))
                .map(|(i, f)| (i.to_owned(), f.to_owned()));
            if let Some((i, f)) = &at {
                out.entry(i.clone())
                    .or_default()
                    .entry(f.clone())
                    .or_default();
            }
            continue;
        }
        let Some((i, f)) = &at else { continue };
        let t = out
            .entry(i.clone())
            .or_default()
            .entry(f.clone())
            .or_default();
        if !in_hunk {
            if l == "+++ /dev/null" || l.starts_with("deleted file mode") {
                t.deleted = true;
            }
            if l.starts_with("@@") {
                in_hunk = true;
            }
            continue;
        }
        if let Some(x) = l.strip_prefix('+') {
            t.plus.push(x.to_owned());
        } else if let Some(x) = l.strip_prefix('-') {
            t.minus.push(x.to_owned());
        }
    }
    out
}

/// `pic NAME` of a line, when it is a `pic` line.
fn pic_key(l: &str) -> Option<&str> {
    let mut w = l.split_whitespace();
    (w.next() == Some("pic")).then(|| w.next()).flatten()
}

/// `new` (the repo's text) with an approval's lines carried over from the
/// copy's `old`: for each picture whose `pic` lines it changed, the old
/// copy's lines for it in place of the repo's; the other lines it added
/// put in, and those it took out (and didn't add again) gone.
pub(crate) fn carry_lines(new: &str, old: &str, t: &Touch) -> String {
    let keys: BTreeSet<&str> = t
        .plus
        .iter()
        .chain(&t.minus)
        .filter_map(|l| pic_key(l))
        .collect();
    let plus: BTreeSet<&str> = t.plus.iter().map(String::as_str).collect();
    let gone: BTreeSet<&str> = t
        .minus
        .iter()
        .map(String::as_str)
        .filter(|l| !plus.contains(l))
        .collect();
    let old_lines =
        |k: &str| -> Vec<&str> { old.lines().filter(|l| pic_key(l) == Some(k)).collect() };
    let mut out: Vec<&str> = Vec::new();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    for l in new.lines() {
        if let Some(k) = pic_key(l).filter(|k| keys.contains(k)) {
            if placed.insert(k) {
                out.extend(old_lines(k));
            }
            continue;
        }
        if gone.contains(l) {
            continue;
        }
        out.push(l);
    }
    for l in &t.plus {
        match pic_key(l) {
            Some(k) => {
                if placed.insert(k) {
                    out.extend(old_lines(k));
                }
            }
            None if !out.contains(&l.as_str()) => out.push(l),
            None => {}
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// What [`carry_own`] kept of the copy's own work, and what it couldn't.
#[derive(Debug, Default)]
pub(crate) struct Own {
    /// Files below `theme/` with the copy's own change kept.
    pub kept: Vec<String>,
    /// Pictures the copy and the repo both changed: the repo's stay.
    pub lost: Vec<String>,
}

/// A file's sha256 in hex.
fn sha(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

/// `git -C dir ARGS`'s output, when it succeeds.
fn git_out(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    o.status.success().then_some(o.stdout)
}

/// The sha256 of a blob as the repo holds it: an LFS pointer's oid, or
/// the bytes'.
fn blob_sha(blob: &[u8]) -> String {
    let t = String::from_utf8_lossy(blob);
    if t.starts_with("version https://git-lfs")
        && let Some(oid) = t
            .lines()
            .find_map(|l| l.strip_prefix("oid sha256:"))
            .map(str::trim)
    {
        return oid.to_owned();
    }
    sha(blob)
}

/// `new` (the repo's text) with the copy's own line changes since `base`
/// (what the repo had when the copy was staged) put in: each line the copy
/// added comes after the line before it in the copy, and each line it took
/// out goes.
pub(crate) fn merge_own_lines(base: &str, old: &str, new: &str) -> String {
    let b: BTreeSet<&str> = base.lines().collect();
    let o: BTreeSet<&str> = old.lines().collect();
    let mut out: Vec<&str> = new
        .lines()
        .filter(|l| !(b.contains(l) && !o.contains(l)))
        .collect();
    let mut prev: Option<&str> = None;
    for l in old.lines() {
        if !b.contains(l) && !out.contains(&l) {
            let at = prev
                .and_then(|p| out.iter().rposition(|x| *x == p))
                .map_or(0, |i| i + 1);
            out.insert(at, l);
        }
        prev = Some(l);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Keeps in the copy just staged (`new`, `theme/` of the repo's `src`) the
/// changes the copy as it was (`old`) made since it was staged from commit
/// `base`: a file the repo didn't change since is the old copy's (or gone,
/// when the copy took it away); of art.txt and made-from.txt, changed on
/// both sides, the copy's added and taken-out lines come into the repo's;
/// a picture changed on both sides stays the repo's and is named in
/// `lost`. With no base (a stage made before stages kept their commit) or
/// a base the repo doesn't have, only the files the repo has none of are
/// kept.
pub(crate) fn carry_own(src: &Path, base: Option<&str>, old: &Path, new: &Path) -> Result<Own> {
    let mut own = Own::default();
    let base =
        base.filter(|c| git_out(src, &["cat-file", "-e", &format!("{c}^{{commit}}")]).is_some());
    let in_base: BTreeSet<String> = base
        .and_then(|c| git_out(src, &["ls-tree", "-r", "--name-only", c, "--", "theme"]))
        .map(|o| {
            String::from_utf8_lossy(&o)
                .lines()
                .filter_map(|l| l.strip_prefix("theme/").map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let base_blob = |f: &str| -> Option<Vec<u8>> {
        in_base
            .contains(f)
            .then(|| git_out(src, &["show", &format!("{}:./theme/{f}", base?)]))
            .flatten()
    };
    let old_files: BTreeSet<String> = super::files_under(old).into_iter().collect();
    let all: BTreeSet<&String> = old_files.iter().chain(&in_base).collect();
    for f in all {
        if f == gp_present::looks::LOOK_FILE {
            continue;
        }
        let (from, to) = (old.join(f), new.join(f));
        let o = fs::read(&from).ok();
        let n = fs::read(&to).ok();
        if base.is_none() {
            if let (Some(o), None) = (&o, &n) {
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d)?;
                }
                fs::write(&to, o)?;
                own.kept.push(f.clone());
            }
            continue;
        }
        let b = base_blob(f);
        let b_sha = b.as_deref().map(blob_sha);
        if o.as_deref().map(sha) == b_sha {
            continue; // the copy didn't change it
        }
        let n_sha = n.as_deref().map(sha);
        if n_sha == b_sha || n_sha == o.as_deref().map(sha) {
            match &o {
                Some(o) => {
                    if let Some(d) = to.parent() {
                        fs::create_dir_all(d)?;
                    }
                    fs::write(&to, o)?;
                }
                None if to.is_file() => fs::remove_file(&to)?,
                None => {}
            }
            own.kept.push(f.clone());
        } else if BY_LINE.contains(&f.as_str()) {
            let text = |x: &Option<Vec<u8>>| {
                String::from_utf8_lossy(x.as_deref().unwrap_or_default()).into_owned()
            };
            fs::write(&to, merge_own_lines(&text(&b), &text(&o), &text(&n)))
                .with_context(|| format!("writing {}", to.display()))?;
            own.kept.push(f.clone());
        } else {
            own.lost.push(f.clone());
        }
    }
    Ok(own)
}

/// Carries into the new copy's `new` theme folder, from the old copy's
/// `old`, what each waiting approval card of `carry` (its id and patch
/// text) brings to theme `id`, as the module says; each card carried and
/// each file go in `carried` and `files`.
fn carry_cards(
    id: &str,
    carry: &[(String, String)],
    old: &Path,
    new: &Path,
    carried: &mut Vec<String>,
    files: &mut BTreeSet<String>,
) -> Result<()> {
    for (card, patch) in carry {
        let Some(touch) = touched(patch).remove(id) else {
            continue;
        };
        for (f, t) in &touch {
            if f == gp_present::looks::LOOK_FILE || f.split('/').any(|p| p == ".." || p.is_empty())
            {
                continue;
            }
            let (from, to) = (old.join(f), new.join(f));
            if BY_LINE.contains(&f.as_str()) {
                let o = fs::read_to_string(&from).unwrap_or_default();
                let n = fs::read_to_string(&to).unwrap_or_default();
                fs::write(&to, carry_lines(&n, &o, t))
                    .with_context(|| format!("writing {}", to.display()))?;
            } else if from.is_file() {
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d)?;
                }
                fs::copy(&from, &to).with_context(|| format!("copying {}", from.display()))?;
            } else if t.deleted && to.is_file() {
                fs::remove_file(&to)?;
            }
            files.insert(f.clone());
        }
        carried.push(card.clone());
    }
    Ok(())
}

/// Stages the games repo's theme `id` of the game in `game_dir` on the page
/// again, carrying over from the copy there what each approval card in
/// `carry` (its id and patch text) brings, as the module says. `check` is
/// what the stage runs on the new copy.
pub(crate) fn restage_copy(
    paths: &Paths,
    game_dir: &Path,
    id: &str,
    carry: &[(String, String)],
    check: &dyn Fn(&Path) -> Result<Outcome>,
) -> Result<Outcome> {
    let game = super::game_of(game_dir)?;
    let src = game.dir.join("themes").join(id);
    if !src.join("theme").is_dir() {
        bail!("{} has no theme folder to stage", src.display());
    }
    let root = journeys::themes_root(&paths.home);
    let copy = root.join(id);
    if !copy.join("theme").is_dir() {
        bail!(
            "{} isn't on the page, so there is nothing to stage again",
            copy.display()
        );
    }
    // The repo's commit the copy was staged from (copy_tree leaves the
    // marker out of the kept folder).
    let base: Option<String> = fs::read(copy.join(MARK))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|m| m["commit"].as_str().map(str::to_owned));
    // The copy as it was, kept whole.
    let kept = root.join(KEPT).join(id);
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    copy_tree(&copy, &kept)?;

    // The new copy is made beside the page's folders, and the copy's own
    // work and its waiting approvals are carried into it there, before it
    // is put in the place of the old one file by file
    // (stage::put_in_place): the page never reads the repo's theme
    // without them, nor finds a file missing (GitHub issue 232).
    let old = kept.join("theme");
    let mut own = Own::default();
    let mut carried = Vec::new();
    let mut files = BTreeSet::new();
    let staged = stage_then(paths, &src, &game, true, true, check, &mut |tmp| {
        let new = tmp.join("theme");
        // The copy's own work since it was staged (owner 2026-12-04: an
        // approval's landing took the pour, the cheerleader and six
        // guests' arms out of the page's copy, none of them in a card).
        own = carry_own(&src, base.as_deref(), &old, &new)?;
        // The approvals whose cards wait, from the copy as it was.
        carry_cards(id, carry, &old, &new, &mut carried, &mut files)
    })?;
    if staged.exit != 0 {
        return Ok(staged);
    }
    let mark_file = copy.join(MARK);
    let mut mark: Value = fs::read(&mark_file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    mark["restaged"] = json!(true);
    mark["carried"] = json!(carried);
    mark["kept"] = json!(kept);
    fs::write(&mark_file, serde_json::to_vec_pretty(&mark)?)?;

    let mut json = staged.json;
    json["carried"] = json!(carried);
    json["carried_files"] = json!(files);
    json["own"] = json!(own.kept);
    json["own_lost"] = json!(own.lost);
    json["kept"] = json!(kept);
    let lost = if own.lost.is_empty() {
        String::new()
    } else {
        format!(
            " The repo changed these as well, so they are the repo's now and the copy's are only in the kept folder: {}.",
            own.lost.join(", ")
        )
    };
    let text = format!(
        "{}Kept the copy's own work since it was staged: {} file{}.{lost} Carried over from the copy as it was, for the {} approval card{} still waiting: {} file{}. The copy as it was is kept in {}.\n",
        staged.text,
        own.kept.len(),
        if own.kept.len() == 1 { "" } else { "s" },
        carried.len(),
        if carried.len() == 1 { "" } else { "s" },
        files.len(),
        if files.len() == 1 { "" } else { "s" },
        kept.display()
    );
    Ok(Outcome::ok(json, text))
}

/// A copy on the page staged as shipped from a games checkout's theme that
/// has commits since (GitHub issue 264): the page draws the copy before
/// the game's own `GAME/themes/ID`, and only the runner's restage after a
/// gate card's landing ever staged it again, so with changes landing by
/// plain commits it stayed as it was staged.
#[derive(Debug)]
pub(crate) struct Behind {
    /// The theme's id on the page.
    pub id: String,
    /// The game it is of.
    pub game: String,
    /// `GAME/themes/ID` in the games checkout, the folder it was staged from.
    pub src: PathBuf,
    /// The checkout's commit it was staged at (`.staged.json`'s `commit`).
    pub staged: String,
    /// The commits since then that change the theme's folder.
    pub since: usize,
    /// The copy's files below `theme/` that differ from the staged commit's:
    /// the person's own work (or a waiting approval's) the checkout lacks.
    pub own: Vec<String>,
}

impl Behind {
    /// The command that stages it again by hand.
    pub(crate) fn command(&self) -> String {
        format!(
            "gp theme look stage {} --game {} --as-shipped",
            self.src.display(),
            self.game
        )
    }

    pub(crate) fn json(&self) -> Value {
        json!({"id": self.id, "game": self.game, "src": self.src, "staged": self.staged,
            "since": self.since, "own": self.own, "command": self.command()})
    }

    /// In words, for `gp loop health` and the page.
    pub(crate) fn words(&self) -> String {
        let short = &self.staged[..self.staged.len().min(10)];
        let what = if self.own.is_empty() {
            "It holds no work of its own: gp serve stages it again by itself while its screen page is open, or".to_owned()
        } else {
            format!(
                "It holds work of its own the checkout lacks ({}{}), so nothing stages it again by itself: commit that work to the checkout, or, to take the checkout's theme in its place and lose that work,",
                self.own
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                if self.own.len() > 5 {
                    format!(" and {} more", self.own.len() - 5)
                } else {
                    String::new()
                },
            )
        };
        format!(
            "The page's staged copy of {}'s theme {} (staged at {short}) is behind {}: {} commit{} since change it, and the page plays the copy. {what} run `{}`",
            self.game,
            self.id,
            self.src.display(),
            self.since,
            if self.since == 1 { "" } else { "s" },
            self.command()
        )
    }
}

/// The page's copies staged as shipped (of `game`, or of every game) whose
/// games checkout theme has commits since they were staged. A copy whose
/// stage kept no commit, or whose commit its checkout doesn't have, can't
/// be told and is left out.
pub(crate) fn behind(paths: &Paths, game: Option<&str>) -> Vec<Behind> {
    let root = journeys::themes_root(&paths.home);
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&root) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for copy in dirs {
        let Some(id) = copy.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        if id.starts_with('.') || !copy.join("theme").is_dir() {
            continue;
        }
        let Some(mark) = fs::read(copy.join(MARK))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let of = mark["game"].as_str().unwrap_or("");
        if mark["as_shipped"] != json!(true) || game.is_some_and(|g| g != of) {
            continue;
        }
        let (Some(staged), Some(src)) = (mark["commit"].as_str(), mark["from"].as_str()) else {
            continue;
        };
        let src = from_folder(src, crate::theme_template::games_root().as_deref());
        if !src.join("theme").is_dir() {
            continue;
        }
        let Some(since) = git_out(
            &src,
            &["rev-list", "--count", &format!("{staged}..HEAD"), "--", "."],
        )
        .and_then(|o| String::from_utf8_lossy(&o).trim().parse::<usize>().ok()) else {
            continue;
        };
        if since == 0 {
            continue;
        }
        let own = own_since(&src, staged, &copy.join("theme")).unwrap_or_else(|| vec!["?".into()]);
        out.push(Behind {
            id,
            game: of.to_owned(),
            src,
            staged: staged.to_owned(),
            since,
            own,
        });
    }
    out
}

/// The folder a mark's `from` names. A stage made before 2026-12-15 kept
/// the folder as its command named it, often `GAME/themes/NAME` said from
/// the games checkout: such a one is read below `games`.
fn from_folder(from: &str, games: Option<&Path>) -> PathBuf {
    let p = PathBuf::from(from);
    match games {
        Some(g) if p.is_relative() && !p.join("theme").is_dir() => g.join(p),
        _ => p,
    }
}

/// The files below `copy` (a staged copy's `theme/`) that differ from
/// `theme/` of `src` at commit `base`, look.txt aside (a stage sets its
/// id): new, gone or changed, and not as the checkout's HEAD has them
/// either. A file the checkout has committed since, such as an approval's
/// picture written into the copy before its commit (GitHub issue 269), is
/// the checkout's, so staging again loses nothing of it. None when git
/// can't say.
fn own_since(src: &Path, base: &str, copy: &Path) -> Option<Vec<String>> {
    let at_base = theme_blobs(src, base)?;
    let at_head = theme_blobs(src, "HEAD")?;
    let in_copy: BTreeSet<String> = super::files_under(copy).into_iter().collect();
    let mut own = Vec::new();
    for f in in_copy
        .iter()
        .chain(at_base.keys())
        .collect::<BTreeSet<_>>()
    {
        if f == gp_present::looks::LOOK_FILE {
            continue;
        }
        let mine = in_copy
            .contains(f)
            .then(|| fs::read(copy.join(f)).ok().map(|b| sha(&b)))
            .flatten();
        let mine = mine.as_deref();
        if mine != at_base.get(f.as_str()).map(String::as_str)
            && mine != at_head.get(f.as_str()).map(String::as_str)
        {
            own.push(f.clone());
        }
    }
    Some(own)
}

/// Each file below `theme/` of `src` at `rev`, with the hash of its bytes
/// (an LFS pointer by its oid). None when git can't say.
fn theme_blobs(src: &Path, rev: &str) -> Option<BTreeMap<String, String>> {
    use std::io::{Read as _, Write as _};
    let listed = git_out(src, &["ls-tree", "-r", rev, "--", "theme"])?;
    // `MODE blob OID\ttheme/FILE`, the file below theme/ with its blob.
    let blobs: BTreeMap<String, String> = String::from_utf8_lossy(&listed)
        .lines()
        .filter_map(|l| {
            let (head, path) = l.split_once('\t')?;
            let mut w = head.split_whitespace();
            let (_, kind, oid) = (w.next()?, w.next()?, w.next()?);
            let f = path.strip_prefix("theme/")?;
            (kind == "blob").then(|| (f.to_owned(), oid.to_owned()))
        })
        .collect();
    // The blobs' bytes in one `git cat-file --batch`, written from a
    // thread of its own so a long answer never stops the asking.
    let mut child = std::process::Command::new("git")
        .arg("-C")
        .arg(src)
        .args(["cat-file", "--batch"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let ask: String = blobs.values().map(|o| format!("{o}\n")).collect();
    let mut stdin = child.stdin.take()?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(ask.as_bytes());
    });
    let mut all = Vec::new();
    child.stdout.take()?.read_to_end(&mut all).ok()?;
    let _ = writer.join();
    if !child.wait().ok()?.success() {
        return None;
    }
    let mut out = BTreeMap::new();
    let mut at = 0;
    for f in blobs.keys() {
        let nl = all[at..].iter().position(|b| *b == b'\n')? + at;
        let head = String::from_utf8_lossy(&all[at..nl]).into_owned();
        let size: usize = head.split_whitespace().nth(2)?.parse().ok()?;
        let body = all.get(nl + 1..nl + 1 + size)?;
        out.insert(f.clone(), blob_sha(body));
        at = nl + 1 + size + 1;
    }
    Some(out)
}

/// The page's copies of `game` behind its games checkout, each copy that
/// holds no work of its own staged again from the checkout (as the
/// runner's restage after a landing does, the copy as it was kept in
/// `.restaged/ID`); those that hold some are left as they are. Each
/// copy's state after, with `restaged` true or the error.
pub(crate) fn follow_checkout(paths: &Paths, game: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for b in behind(paths, Some(game)) {
        let mut v = b.json();
        if b.own.is_empty() {
            let Some(game_dir) = b.src.parent().and_then(Path::parent) else {
                continue;
            };
            // The commits came through the checkout as the person or an
            // agent made them; the page showed the checkout's own theme to
            // anyone without the copy, unchecked, so the stage checks
            // nothing more.
            let checked = |_: &Path| {
                Ok(Outcome::ok(
                    json!({"findings": []}),
                    "Staged again from the games checkout's commits.".into(),
                ))
            };
            match restage_copy(paths, game_dir, &b.id, &[], &checked) {
                Ok(o) if o.exit == 0 => v["restaged"] = json!(true),
                Ok(o) => v["error"] = json!(o.text),
                Err(e) => v["error"] = json!(format!("{e:#}")),
            }
        }
        out.push(v);
    }
    out
}

/// How often gp serve looks again whether a game's copies are behind.
const FOLLOW_EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// [`follow_checkout`] for gp serve's screen page, which asks every
/// second: run on a thread of its own at most every [`FOLLOW_EVERY`] for a
/// game, and the last answer given meanwhile (empty before the first).
pub(crate) fn follow_checkout_now_and_then(paths: &Paths, game: &str) -> Vec<Value> {
    use std::sync::Mutex;
    use std::time::Instant;
    type Seen = BTreeMap<String, (Instant, bool, Vec<Value>)>;
    static SEEN: Mutex<Seen> = Mutex::new(BTreeMap::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let due = seen
        .get(game)
        .is_none_or(|(t, busy, _)| !busy && t.elapsed() >= FOLLOW_EVERY);
    let last = seen.get(game).map(|s| s.2.clone()).unwrap_or_default();
    if due {
        seen.insert(game.to_owned(), (Instant::now(), true, last.clone()));
        let (paths, game) = (paths.clone(), game.to_owned());
        std::thread::spawn(move || {
            let now = follow_checkout(&paths, &game);
            SEEN.lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(game, (Instant::now(), false, now));
        });
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_look::stage::stage;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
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
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    /// A card on file, as gp_mcp::asks keeps it.
    fn card(home: &Path, id: &str, v: Value) {
        let dir = gp_mcp::asks::dir(home);
        fs::create_dir_all(&dir).unwrap();
        let mut v = v;
        v["id"] = json!(id);
        v["command"] = json!("model gate");
        v["game"] = json!("rooftop");
        fs::write(dir.join(format!("{id}.json")), v.to_string()).unwrap();
    }

    /// Lands the games checkout's changes as one commit, with a landed
    /// card whose patch is that commit's.
    fn land(home: &Path, games: &Path, id: &str, now: u64) {
        git(games, &["add", "-A"]);
        git(games, &["commit", "-q", "-m", id]);
        let patch = home.join(format!("{id}.patch"));
        fs::write(&patch, git(games, &["diff", "--binary", "HEAD~1", "HEAD"])).unwrap();
        card(
            home,
            id,
            json!({"state": "used", "made_ms": now - 60_000, "argv": ["--patch", patch, "--message", "m"],
                "ran": {"state": "landed", "done_ms": now, "lines": ["PASS: landed on main"]}}),
        );
    }

    /// Every file of a theme folder, look.txt aside (a stage sets its id).
    fn theme_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        super::super::files_under(dir)
            .into_iter()
            .filter(|f| f != "look.txt")
            .map(|f| {
                let b = fs::read(dir.join(&f)).unwrap();
                (f, b)
            })
            .collect()
    }

    /// The row restage-copy-after-a-theme-landing's measure: on a made-up
    /// home and games checkout, a landed model gate card that changes
    /// GAME/themes/NAME leaves the page's copy equal to the repo's theme,
    /// and a picture approved in the copy after that card was raised, its
    /// approval card still waiting, stays in the copy with its pic line.
    #[test]
    fn a_theme_landing_restages_the_page_copy_keeping_open_approvals() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let paths = crate::test_paths(&home);
        let gdir = games.join("rooftop");
        let repo = gdir.join("themes/neon");
        fs::create_dir_all(repo.join("theme/art")).unwrap();
        fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
        fs::write(
            repo.join("package.toml"),
            "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/look.txt"),
            "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(repo.join("theme/art/hero.png"), b"hero one").unwrap();
        git(&games, &["init", "-q", "-b", "main"]);
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy, staged from the repo.
        let game = super::super::game_of(&gdir).unwrap();
        let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
        let o = stage(&paths, &repo, &game, true, false, &ok).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let copy = journeys::themes_root(&home).join("neon");
        let now = gp_mcp::asks::now_ms();

        // A landing that changes the theme: the copy is the repo's again.
        fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\n",
        )
        .unwrap();
        land(&home, &games, "ask-1", now);
        let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
        assert_eq!(done.len(), 1, "{done:?}");
        assert_eq!(done[0]["restaged"][0]["ok"], true, "{done:?}");
        assert_eq!(
            theme_files(&copy.join("theme")),
            theme_files(&repo.join("theme"))
        );
        // Each card once.
        assert!(crate::serve::runner::restage_after_landings(&paths, &games, now).is_empty());

        // A picture approved in the copy, its card waiting.
        fs::write(copy.join("theme/art/cook.png"), b"the approved cook").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n",
        )
        .unwrap();
        let approval = approvals_dir(&home).join("rooftop/neon/R01-1.patch");
        fs::create_dir_all(approval.parent().unwrap()).unwrap();
        fs::write(
            &approval,
            "diff --git a/rooftop/themes/neon/theme/art.txt b/rooftop/themes/neon/theme/art.txt\n--- a/rooftop/themes/neon/theme/art.txt\n+++ b/rooftop/themes/neon/theme/art.txt\n@@ -1,3 +1,4 @@\n gp-art 1\n pic hero art/hero.png 16 16 0 0\n room sign\n+pic cook art/cook.png 16 16 0 0\ndiff --git a/rooftop/themes/neon/theme/art/cook.png b/rooftop/themes/neon/theme/art/cook.png\nnew file mode 100644\n--- /dev/null\n+++ b/rooftop/themes/neon/theme/art/cook.png\n@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:00\n+size 17\n",
        )
        .unwrap();
        card(
            &home,
            "ask-2",
            json!({"state": "open", "made_ms": now, "argv": ["--patch", approval, "--message", "m"]}),
        );

        // Another landing (a worker's): the repo's change comes, and the
        // approval stays.
        fs::write(repo.join("theme/art/hero.png"), b"hero three").unwrap();
        land(&home, &games, "ask-3", now);
        let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
        assert_eq!(
            done[0]["restaged"][0]["carried"],
            json!(["ask-2"]),
            "{done:?}"
        );
        assert_eq!(
            fs::read(copy.join("theme/art/hero.png")).unwrap(),
            b"hero three"
        );
        assert_eq!(
            fs::read(copy.join("theme/art/cook.png")).unwrap(),
            b"the approved cook"
        );
        assert_eq!(
            fs::read_to_string(copy.join("theme/art.txt")).unwrap(),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n"
        );
        // The copy as it was is kept.
        assert!(
            journeys::themes_root(&home)
                .join(".restaged/neon/theme/art/cook.png")
                .is_file()
        );
    }

    /// A landing keeps the copy's own work that no card names (owner
    /// 2026-12-04: ET04's landing took the pour, the cheerleader and the
    /// guests' arms out of last-call's copy): a new picture, a picture the
    /// repo didn't change, the lines it added and took out, all beside the
    /// landing's own change; a picture both changed is the repo's, named.
    #[test]
    fn a_landing_keeps_the_copys_own_work() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let paths = crate::test_paths(&home);
        let gdir = games.join("rooftop");
        let repo = gdir.join("themes/neon");
        fs::create_dir_all(repo.join("theme/art")).unwrap();
        fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
        fs::write(
            repo.join("package.toml"),
            "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/look.txt"),
            "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/stream.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\n",
        )
        .unwrap();
        for (f, b) in [
            ("hero", "hero one"),
            ("stream", "stream"),
            ("cook", "cook one"),
            ("sign", "sign one"),
        ] {
            fs::write(repo.join(format!("theme/art/{f}.png")), b).unwrap();
        }
        git(&games, &["init", "-q", "-b", "main"]);
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "tip"]);
        let game = super::super::game_of(&gdir).unwrap();
        let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
        assert_eq!(
            stage(&paths, &repo, &game, true, false, &ok).unwrap().exit,
            0
        );
        let copy = journeys::themes_root(&home).join("neon");
        let now = gp_mcp::asks::now_ms();

        // The copy's own work: a new picture with its line, the tap's line
        // swapped for another, the sign repainted, the cook repainted.
        fs::write(copy.join("theme/art/pour.png"), b"the pour").unwrap();
        fs::write(copy.join("theme/art/sign.png"), b"sign two").unwrap();
        fs::write(copy.join("theme/art/cook.png"), b"cook mine").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/pour.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\n",
        )
        .unwrap();

        // A landing: the hero and the cook repainted, a room line added.
        fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
        fs::write(repo.join("theme/art/cook.png"), b"cook theirs").unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/stream.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\nroom sign\n",
        )
        .unwrap();
        land(&home, &games, "ask-1", now);
        let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
        assert_eq!(done[0]["restaged"][0]["ok"], true, "{done:?}");

        let read = |f: &str| fs::read(copy.join("theme").join(f)).unwrap();
        assert_eq!(read("art/hero.png"), b"hero two");
        assert_eq!(read("art/pour.png"), b"the pour");
        assert_eq!(read("art/sign.png"), b"sign two");
        assert_eq!(read("art/cook.png"), b"cook theirs");
        assert_eq!(
            String::from_utf8(read("art.txt")).unwrap(),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/pour.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\nroom sign\n"
        );
        let said = done[0]["restaged"][0].to_string();
        assert!(said.contains("art/cook.png"), "{said}");
        // The next restage starts from the new tip, so the copy's work
        // isn't taken for the repo's.
        let mark: Value = serde_json::from_slice(&fs::read(copy.join(MARK)).unwrap()).unwrap();
        assert_eq!(
            mark["commit"].as_str().unwrap(),
            git(&games, &["rev-parse", "HEAD"]).trim()
        );
    }

    /// GitHub issue 264: a plain commit to the games checkout's theme (no
    /// gate card, no runner) left the page playing the copy staged before
    /// it, and nothing said so. Now the copy is named behind; with no work
    /// of its own it is staged again from the checkout, and with some it
    /// stays as it is and is named with the command that stages it.
    #[test]
    fn a_marks_folder_named_from_the_games_checkout_is_read_below_it() {
        let games = Path::new("/somewhere/games");
        assert_eq!(
            from_folder("rooftop/themes/alook", Some(games)),
            games.join("rooftop/themes/alook")
        );
        assert_eq!(
            from_folder("/abs/rooftop/themes/alook", Some(games)),
            Path::new("/abs/rooftop/themes/alook")
        );
        assert_eq!(
            from_folder("rooftop/themes/alook", None),
            Path::new("rooftop/themes/alook")
        );
    }

    #[test]
    fn a_copy_behind_the_checkouts_commits_is_staged_again_unless_it_holds_own_work() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let paths = crate::test_paths(&home);
        let gdir = games.join("rooftop");
        let repo = gdir.join("themes/neon");
        fs::create_dir_all(repo.join("theme/art")).unwrap();
        fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
        fs::write(
            repo.join("package.toml"),
            "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/look.txt"),
            "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(repo.join("theme/art/hero.png"), b"hero one").unwrap();
        git(&games, &["init", "-q", "-b", "main"]);
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "tip"]);
        let game = super::super::game_of(&gdir).unwrap();
        let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
        assert_eq!(
            stage(&paths, &repo, &game, true, false, &ok).unwrap().exit,
            0
        );
        let copy = journeys::themes_root(&home).join("neon");
        assert!(behind(&paths, Some("rooftop")).is_empty(), "just staged");

        // A commit elsewhere in the checkout doesn't put it behind.
        fs::write(gdir.join("notes.txt"), "a note").unwrap();
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "a note"]);
        assert!(behind(&paths, Some("rooftop")).is_empty());

        // A plain commit to the theme: behind, and nothing of the copy's own.
        fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "hero two"]);
        let b = behind(&paths, Some("rooftop"));
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!((b[0].id.as_str(), b[0].since), ("neon", 1));
        assert!(b[0].own.is_empty(), "{b:?}");
        assert!(behind(&paths, Some("another")).is_empty());
        let done = follow_checkout(&paths, "rooftop");
        assert_eq!(done[0]["restaged"], true, "{done:?}");
        assert_eq!(
            theme_files(&copy.join("theme")),
            theme_files(&repo.join("theme"))
        );
        assert!(behind(&paths, None).is_empty(), "staged at the new tip");

        // The copy's own work, then another commit: named, not staged.
        fs::write(copy.join("theme/art/cook.png"), b"my cook").unwrap();
        fs::write(repo.join("theme/art/hero.png"), b"hero three").unwrap();
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "hero three"]);
        let b = behind(&paths, None);
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!(b[0].own, ["art/cook.png"]);
        let words = b[0].words();
        assert!(
            words.contains(&format!(
                "gp theme look stage {} --game rooftop --as-shipped",
                b[0].src.display()
            )) && b[0].src.ends_with("rooftop/themes/neon"),
            "{words}"
        );
        let done = follow_checkout(&paths, "rooftop");
        assert!(done[0]["restaged"].is_null(), "{done:?}");
        assert_eq!(
            fs::read(copy.join("theme/art/hero.png")).unwrap(),
            b"hero two"
        );
        assert_eq!(
            fs::read(copy.join("theme/art/cook.png")).unwrap(),
            b"my cook"
        );

        // GitHub issue 269: the copy's work committed to the checkout as
        // it is (an approval writes its picture into the copy, then the
        // checkout commits it), then another commit to the theme. The
        // copy holds nothing the checkout lacks: it is staged again.
        fs::write(repo.join("theme/art/cook.png"), b"my cook").unwrap();
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "the approval"]);
        fs::write(repo.join("theme/art/hero.png"), b"hero four").unwrap();
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "hero four"]);
        let b = behind(&paths, None);
        assert_eq!(b.len(), 1, "{b:?}");
        assert!(b[0].own.is_empty(), "{b:?}");
        let done = follow_checkout(&paths, "rooftop");
        assert_eq!(done[0]["restaged"], true, "{done:?}");
        assert_eq!(
            theme_files(&copy.join("theme")),
            theme_files(&repo.join("theme"))
        );
    }

    /// The copy's added lines come after the line before them in the copy,
    /// its taken-out lines go, and the repo's own changes stay.
    #[test]
    fn own_lines_go_into_the_repos_text() {
        let base = "a\nb\nc\n";
        let old = "a\nx\nb\n";
        let new = "a\nb\nc\nd\n";
        assert_eq!(merge_own_lines(base, old, new), "a\nx\nb\nd\n");
    }

    /// A patch's files below a theme's `theme/` folder, by theme, with the
    /// lines it adds and takes out; other paths are left out.
    #[test]
    fn a_patch_names_the_theme_files_it_changes() {
        let patch = "diff --git a/rooftop/themes/neon/theme/art.txt b/rooftop/themes/neon/theme/art.txt\n--- a/rooftop/themes/neon/theme/art.txt\n+++ b/rooftop/themes/neon/theme/art.txt\n@@ -1,2 +1,2 @@\n gp-art 1\n-pic cook art/old.png 16 16 0 0\n+pic cook art/cook.png 16 16 0 0\ndiff --git a/rooftop/themes/neon/theme/art/old.png b/rooftop/themes/neon/theme/art/old.png\ndeleted file mode 100644\n--- a/rooftop/themes/neon/theme/art/old.png\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\ndiff --git a/rooftop/themes/neon-src/pose-run/poses/R01.toml b/rooftop/themes/neon-src/pose-run/poses/R01.toml\n--- a/x\n+++ b/x\n@@ -0,0 +1 @@\n+approved = true\n";
        let t = touched(patch);
        assert_eq!(t.keys().collect::<Vec<_>>(), ["neon"]);
        let neon = &t["neon"];
        assert_eq!(neon.keys().collect::<Vec<_>>(), ["art.txt", "art/old.png"]);
        assert_eq!(neon["art.txt"].plus, ["pic cook art/cook.png 16 16 0 0"]);
        assert_eq!(neon["art.txt"].minus, ["pic cook art/old.png 16 16 0 0"]);
        assert!(neon["art/old.png"].deleted && !neon["art.txt"].deleted);
    }
}
