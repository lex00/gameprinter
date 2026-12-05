//! What a landing carries from a theme's run folder in the home into the
//! pose run its source keeps in the games repo (GitHub issue 129).
//!
//! The source is the truth for approved poses and the home is working
//! space, so a landing carries only what is the same approval in both
//! places and differs, and what both places keep as whole files:
//!
//! - the record of each pose that both places have approved with the same
//!   picked picture, when the two records differ. The home's record is
//!   taken whole but for the decision table (`[kept]`), which stays as
//!   the source has it, there or not: a decision reaches the source only
//!   through the patch `gp theme pose keep --write` makes;
//! - the whole files of the run: `ledger.jsonl`, `plan.json`,
//!   `sheets/sheets.json` and the prompt layers (`prompts/`), when the
//!   home's differs from the source's. A file of lines that only grows
//!   (`.jsonl`) is carried when the source's is the start of the home's or
//!   is absent. When neither is the start of the other nothing is written
//!   over and the reply says so, for a person to join them;
//! - each picture those poses' records name that the source lacks: the
//!   picked picture and what the approved recipe names by hash (a look, the
//!   pose's own earlier picture, a file of `refs/`), as `kept/SHA.png`.
//!   Never a picture of the original's shape (`orig`, `outline`).
//!
//! - for `gp theme pose land` and what `gp theme pose drift` counts as
//!   carryable (`new`), the record of each pose approved in the home that
//!   the source has no record of: a new approval, landed by a commit as its
//!   card would bring it, with its own files (candidates, refs, frame) and
//!   its picked picture. An approval's card leaves those to their own cards.
//!
//! A pose the source has unapproved, approved with another picture, or
//! unlocked is work the source decided otherwise on, and is left.
//!
//! One rule, three callers: an approval's card (`mechanic::approve_card`,
//! beside the approved pose's own files), `gp theme pose keep` and
//! `recipe-fill` (the whole files, beside the records they write), and
//! `gp theme pose land` (all of it). `gp theme pose drift` says what it
//! would carry.

use std::fs;
use std::path::Path;

use anyhow::Result;
use gp_mcp::pose;
use serde::Serialize;

use crate::mechanic::approve_card as card;

/// The whole files of a run that a landing carries, beside the prompt
/// layers ([`whole_files`]).
pub(crate) const WHOLE: [&str; 3] = ["ledger.jsonl", "plan.json", "sheets/sheets.json"];

/// Whether `file`, a path below a run folder, is a file of the run's
/// ledger: `ledger.jsonl`, or a part turned out of it
/// (`ledger-2026-11.jsonl`).
pub(crate) fn of_ledger(file: &str) -> bool {
    file == "ledger.jsonl"
        || (file.starts_with("ledger-") && file.ends_with(".jsonl") && !file.contains('/'))
}

/// Every whole file compared and carried between the two places, by its
/// path below the run folder: the ledger's parts either place has, in
/// the order they were written, then [`WHOLE`], then the prompt layers
/// either place has.
pub(crate) fn whole_files(home: &Path, src: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in pose::ledger_names(home)
        .into_iter()
        .chain(pose::ledger_names(src))
    {
        if f != "ledger.jsonl" && !out.contains(&f) {
            out.push(f);
        }
    }
    // By the name less its `.jsonl`, the order the parts were written
    // in: `ledger-2026-11` is before `ledger-2026-11-b`.
    out.sort_by(|a, b| {
        a.trim_end_matches(".jsonl")
            .cmp(b.trim_end_matches(".jsonl"))
    });
    out.extend(WHOLE.iter().map(|f| (*f).to_owned()));
    for f in card::layer_files(home)
        .into_iter()
        .chain(card::layer_files(src))
    {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// What a landing carried, or would.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Carried {
    /// The poses whose records come, by cell.
    pub(crate) records: Vec<String>,
    /// Those of them the source has no record of yet: new approvals.
    pub(crate) new: Vec<String>,
    /// The whole files that come, by their paths below the run folder.
    pub(crate) files: Vec<String>,
    /// The pictures that come into `kept/`, by sha256.
    pub(crate) pictures: Vec<String>,
    /// What differs and is not carried, each in a sentence.
    pub(crate) left: Vec<String>,
}

impl Carried {
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty() && self.files.is_empty() && self.pictures.is_empty()
    }

    /// What comes, in a clause: "the records of A and B, ledger.jsonl and
    /// 2 kept pictures".
    pub(crate) fn words(&self) -> String {
        let mut parts = Vec::new();
        match self.records.len() {
            0 => {}
            1 => parts.push(format!("the record of {}", self.records[0])),
            _ => parts.push(format!("the records of {}", self.records.join(", "))),
        }
        parts.extend(self.files.iter().cloned());
        match self.pictures.len() {
            0 => {}
            1 => parts.push("1 kept picture".to_owned()),
            n => parts.push(format!("{n} kept pictures")),
        }
        match parts.len() {
            0 => "nothing".to_owned(),
            1 => parts.remove(0),
            n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
        }
    }
}

/// How one whole file stands between the two places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Whole {
    /// The same in both, or the home has none: nothing to carry.
    Same,
    /// The home's comes.
    Carry,
    /// It differs and is not carried, with why.
    Left(String),
}

/// How the whole file `file` of the home's run stands against the
/// source's. Reads only.
pub(crate) fn whole(home: &Path, src: &Path, file: &str) -> Whole {
    let Ok(h) = fs::read(home.join(file)) else {
        return Whole::Same;
    };
    let r = fs::read(src.join(file)).ok();
    if r.as_deref() == Some(&h[..]) {
        return Whole::Same;
    }
    if !file.ends_with(".jsonl") {
        return Whole::Carry;
    }
    // A file that only grows: by its lines, so a last line with no line
    // end is the line it is.
    let lines = |b: &[u8]| -> Vec<Vec<u8>> {
        b.split(|c| *c == b'\n')
            .map(<[u8]>::to_vec)
            .filter(|l| !l.is_empty())
            .collect()
    };
    // The ledger grows as one thing over its parts: a run turns
    // `ledger.jsonl` out into a part and starts it again, so one file of
    // it is carried when the home's whole ledger starts with the
    // source's, whatever that file alone looks like.
    let (hl, rl) = if of_ledger(file) {
        (
            lines(pose::ledger_text(home).as_bytes()),
            lines(pose::ledger_text(src).as_bytes()),
        )
    } else {
        let Some(r) = r else {
            return Whole::Carry;
        };
        (lines(&h), lines(&r))
    };
    if hl.starts_with(&rl) {
        Whole::Carry
    } else if rl.starts_with(&hl) {
        Whole::Left(format!(
            "{file}: the theme's source has every line of the home's and {} more, so the home's is behind and is not carried",
            rl.len() - hl.len()
        ))
    } else {
        Whole::Left(format!(
            "{file}: the home's and the theme's source's each have lines the other lacks, and neither is the start of the other. It is not written over: a person joins the two"
        ))
    }
}

/// The records a landing carries: each pose but `skip` that both places
/// have approved with the same picked picture and whose records differ,
/// as the record the source gets.
fn records(home: &Path, src: &Path, skip: Option<&str>, new: bool) -> Vec<pose::Record> {
    let mut out = Vec::new();
    for mut mine in card::records(home) {
        if Some(mine.cell.as_str()) == skip || !mine.approved || mine.picked.is_empty() {
            continue;
        }
        // A pose the source has no record of is a new approval: it comes
        // whole, as its approval's card would bring it.
        let Some(there) = pose::read(src, &mine.cell) else {
            if new {
                out.push(mine);
            }
            continue;
        };
        if !there.approved || there.picked != mine.picked {
            continue;
        }
        // The source is the truth for decisions: its `[kept]` table, or
        // its having none, stays. A decision reaches the source only
        // through the patch `gp theme pose keep --write` makes, so one
        // the home alone keeps (taken out of the checkout before it
        // landed, or removed by a landing from another machine) never
        // comes back with a landing.
        mine.kept.clone_from(&there.kept);
        if mine != there {
            out.push(mine);
        }
    }
    out
}

/// The pictures a landing carries: for each pose but `skip` that both
/// places have approved with the same picked picture, the picked picture
/// and each picture its approved recipe names that a repo may keep, where
/// the source lacks it, as (its path below the home's run, its sha256).
fn pictures(home: &Path, src: &Path, skip: Option<&str>, new: bool) -> Vec<(String, String)> {
    let originals = card::originals(home);
    let mut out: Vec<(String, String)> = Vec::new();
    for mine in card::records(home) {
        if Some(mine.cell.as_str()) == skip || !mine.approved || mine.picked.is_empty() {
            continue;
        }
        if !pose::read(src, &mine.cell).map_or(new, |t| t.approved && t.picked == mine.picked) {
            continue;
        }
        let (c, s) = (pose::safe(&mine.cell), pose::safe(&mine.picked));
        let picked = [format!("kept/{s}.png"), format!("poses/{c}/{s}.png")]
            .into_iter()
            .find(|f| home.join(f).is_file())
            .map(|f| (f, format!("kept/{s}.png")));
        for (from, to) in picked
            .into_iter()
            .chain(card::recipe_pictures(home, &mine.cell))
        {
            let Some(sha) = to
                .strip_prefix("kept/")
                .and_then(|n| n.strip_suffix(".png"))
            else {
                continue;
            };
            if src.join(&to).is_file()
                || card::is_original(&home.join(&from), &originals)
                || out.iter().any(|(_, x)| x == sha)
            {
                continue;
            }
            out.push((from, sha.to_owned()));
        }
    }
    out
}

/// What a landing carries from the home's run `home` into the pose run
/// `src`, leaving the pose `skip` to its own approval, and with `new` the
/// poses approved in the home that the source has no record of. With `write` it is
/// written into `src`; without, nothing is written anywhere.
pub(crate) fn carry(
    home: &Path,
    src: &Path,
    skip: Option<&str>,
    new: bool,
    write: bool,
) -> Result<Carried> {
    let mut out = Carried::default();
    // The pictures first: they are found by the home's records, which the
    // records below make the source's.
    for (from, sha) in pictures(home, src, skip, new) {
        if write {
            let to = src.join("kept").join(format!("{sha}.png"));
            if let Some(d) = to.parent() {
                fs::create_dir_all(d)?;
            }
            fs::copy(home.join(&from), &to)?;
        }
        out.pictures.push(sha);
    }
    for r in records(home, src, skip, new) {
        let fresh = pose::read(src, &r.cell).is_none();
        if fresh {
            out.new.push(r.cell.clone());
        }
        if write {
            if fresh {
                // A new approval: the pose's own files beside its record.
                let c = pose::safe(&r.cell);
                for f in [
                    format!("poses/{c}.candidates.jsonl"),
                    format!("poses/{c}.refs.json"),
                    format!("poses/{c}/frame.json"),
                ] {
                    if home.join(&f).is_file() {
                        if let Some(d) = src.join(&f).parent() {
                            fs::create_dir_all(d)?;
                        }
                        fs::copy(home.join(&f), src.join(&f))?;
                    }
                }
            }
            pose::write(src, &r).map_err(anyhow::Error::msg)?;
        }
        out.records.push(r.cell);
    }
    let (files, left) = carry_whole(home, src, write)?;
    out.files = files;
    out.left = left;
    Ok(out)
}

/// The whole files of [`carry`] alone: those carried, and what is left
/// with why.
pub(crate) fn carry_whole(
    home: &Path,
    src: &Path,
    write: bool,
) -> Result<(Vec<String>, Vec<String>)> {
    let (mut files, mut left) = (Vec::new(), Vec::new());
    // Each file's standing is read before any is written: the ledger's
    // parts are compared as one, and a part copied first would change
    // what the next is compared with.
    let stands: Vec<(String, Whole)> = whole_files(home, src)
        .into_iter()
        .map(|f| {
            let w = whole(home, src, &f);
            (f, w)
        })
        .collect();
    for (f, stand) in stands {
        match stand {
            Whole::Same => {}
            Whole::Carry => {
                if write {
                    let to = src.join(&f);
                    if let Some(d) = to.parent() {
                        fs::create_dir_all(d)?;
                    }
                    fs::copy(home.join(&f), &to)?;
                }
                files.push(f);
            }
            Whole::Left(why) => left.push(why),
        }
    }
    Ok((files, left))
}

/// What [`land`] says of what comes: a line for each kind.
fn land_lines(c: &Carried, would: bool) -> String {
    let verb = if would { "would carry" } else { "carries" };
    let mut t = String::new();
    for cell in &c.records {
        if c.new.contains(cell) {
            t.push_str(&format!(
                "{verb} the record of {cell}: approved in the home, and new to the source\n"
            ));
        } else {
            t.push_str(&format!(
                "{verb} the record of {cell}: approved with the same picture in both places, and the two records differ\n"
            ));
        }
    }
    for f in &c.files {
        t.push_str(&format!(
            "{verb} {f}: the home's differs from the source's\n"
        ));
    }
    for s in &c.pictures {
        t.push_str(&format!(
            "{verb} kept/{s}.png: a record the landing carries names it and the source lacks it\n"
        ));
    }
    for l in &c.left {
        t.push_str(&format!("not carried: {l}\n"));
    }
    t
}

/// `gp theme pose land GAME THEME`: one patch for the games checkout of
/// everything [`carry`] brings from the home's run into the theme's
/// source, and the git commands that land it (apply, commit), as `gp theme
/// pose keep --write` prints it. Without `write` it lists what it would
/// carry and writes nothing. The patch is made in a worktree of the
/// checkout's HEAD, as an approval's is, so a picture comes as git keeps
/// it (Git LFS) and the checkout itself is not changed.
pub(crate) fn land(
    paths: &gp_evidence::Paths,
    game: &str,
    theme: &str,
    src: Option<&std::path::PathBuf>,
    write: bool,
) -> Result<crate::Outcome> {
    use anyhow::{Context, bail};
    use serde_json::json;
    let home = pose::run_dir(&paths.home, game, theme);
    let src = crate::theme_pose::src_of(game, theme, src)
        .context("no games checkout found: run it there, set GP_GAMES_DIR, or give --src")?;
    let repo = pose::source_run(&src);
    if !home.is_dir() {
        bail!("{} is not there: no run of that theme", home.display());
    }
    if !pose::has_source_run(&src) {
        bail!(
            "{} keeps no pose's record: the theme's source has no pose run to carry into. A pose's approval in the pose editor lands the first",
            repo.display()
        );
    }
    let would = carry(&home, &repo, None, true, false)?;
    let reply = |c: &Carried, patch: Option<&Path>, next: &[String], text: String| {
        let mut v = serde_json::to_value(c).unwrap_or_default();
        v["home"] = json!(home);
        v["source"] = json!(repo);
        v["patch"] = json!(patch);
        v["next"] = json!(next);
        v["written"] = json!(patch.is_some());
        crate::Outcome::ok(v, text)
    };
    if would.is_empty() {
        let mut t = land_lines(&would, true);
        t.push_str(&format!(
            "nothing to carry from the home's run folder {} into the theme's source {}\n",
            home.display(),
            repo.display()
        ));
        return Ok(reply(&would, None, &[], t));
    }
    if !write {
        let mut t = land_lines(&would, true);
        t.push_str(&format!(
            "{} would be carried into the theme's source; nothing was written: give --write\n",
            would.words()
        ));
        return Ok(reply(&would, None, &[], t));
    }
    // The patch, against the checkout's HEAD, in a worktree of its own.
    let root = std::path::PathBuf::from(
        crate::gate::git(&repo, &["rev-parse", "--show-toplevel"])
            .context("the theme's source is in no git checkout, so there is nothing to land")?
            .trim(),
    );
    let whole = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let rel = whole(&repo)
        .strip_prefix(whole(&root))
        .context("the theme's source isn't in its git checkout")?
        .to_string_lossy()
        .replace('\\', "/");
    let dir = crate::theme_pose::decisions_dir(paths, game, theme);
    fs::create_dir_all(&dir)?;
    let patch = crate::theme_pose::new_patch(&dir, "land");
    let wt = dir.join(format!(
        ".tree-{}",
        patch
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let w = wt.to_string_lossy().into_owned();
    let made = (|| -> Result<(Carried, Vec<u8>)> {
        crate::gate::git(&root, &["worktree", "add", "--detach", &w, "HEAD"])?;
        let base = crate::gate::git(&wt, &["write-tree"])?;
        let c = carry(&home, &wt.join(&rel), None, true, true)?;
        crate::gate::git(&wt, &["add", "-A", "--", &rel])?;
        let top = crate::gate::git(&wt, &["write-tree"])?;
        let mut args: Vec<&str> = card::DIFF.to_vec();
        args.extend([base.trim(), top.trim(), "--", rel.as_str()]);
        Ok((c, card::git_bytes(&wt, &args)?))
    })();
    let _ = crate::gate::git(&root, &["worktree", "remove", "--force", &w]);
    let _ = fs::remove_dir_all(&wt);
    let _ = crate::gate::git(&root, &["worktree", "prune"]);
    let (c, diff) = made?;
    let mut t = land_lines(&c, false);
    if diff.iter().all(u8::is_ascii_whitespace) {
        t.push_str(
            "the games checkout's HEAD has all of it already, so there is no patch to land: what differs is in the checkout's own uncommitted files\n",
        );
        return Ok(reply(&c, None, &[], t));
    }
    fs::write(&patch, &diff)?;
    let message = format!(
        "{game}: {theme}'s pose run, carried from the home's run folder by gp theme pose land: {} come into themes/{theme}-src/pose-run, and no file the game draws changes. Expect: {theme} in play draws what it drew before. Checked: the patch is git's diff of the pose run on the games tip, made in a worktree of it",
        c.words()
    );
    // A commit lands it: no gate (docs/gate.md, "A commit lands it").
    let q = |p: &Path| crate::theme_pose::quoted(&p.to_string_lossy());
    let next = vec![
        format!("git -C {} apply --index {}", q(&root), q(&patch)),
        format!(
            "git -C {} commit -m {}",
            q(&root),
            crate::theme_pose::quoted(&message)
        ),
    ];
    t.push_str(&format!(
        "the patch of it, against the checkout's HEAD: {}\nnext, to land it in the games repo, in this order:\n  {}\n  {}\nThe checkout itself was not changed: the patch was made in a worktree of its HEAD. Until it lands, the theme's source says what it said before.\n",
        patch.display(),
        next[0],
        next[1]
    ));
    Ok(reply(&c, Some(&patch), &next, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pose approved in the home that the source has no record of is a
    /// new approval: `gp theme pose land` (`new`) brings its record, its
    /// own files and its picked picture, so a commit lands it with no
    /// card; an approval's card (not `new`) leaves it to its own card.
    #[test]
    fn land_brings_a_new_approval_whole() {
        let d = tempfile::tempdir().unwrap();
        let (home, src) = (d.path().join("home"), d.path().join("src"));
        let sha = "9".repeat(64);
        let r = pose::Record {
            cell: "R09".into(),
            approved: true,
            picked: sha.clone(),
            ..pose::Record::default()
        };
        pose::write(&home, &r).unwrap();
        fs::create_dir_all(home.join("poses/R09")).unwrap();
        fs::write(home.join("poses/R09.candidates.jsonl"), "{\"round\":1}\n").unwrap();
        fs::write(home.join("poses/R09/frame.json"), "{}").unwrap();
        fs::write(home.join(format!("poses/R09/{sha}.png")), b"picked").unwrap();
        fs::create_dir_all(&src).unwrap();

        let c = carry(&home, &src, None, false, false).unwrap();
        assert!(c.records.is_empty() && c.pictures.is_empty());

        let c = carry(&home, &src, None, true, true).unwrap();
        assert_eq!(c.records, vec!["R09".to_owned()]);
        assert_eq!(c.new, vec!["R09".to_owned()]);
        assert!(
            land_lines(&c, false).contains(
                "carries the record of R09: approved in the home, and new to the source\n"
            )
        );
        assert_eq!(c.pictures, vec![sha.clone()]);
        assert!(pose::read(&src, "R09").is_some_and(|t| t.approved && t.picked == sha));
        assert_eq!(
            fs::read_to_string(src.join("poses/R09.candidates.jsonl")).unwrap(),
            "{\"round\":1}\n"
        );
        assert!(src.join("poses/R09/frame.json").is_file());
        assert_eq!(
            fs::read(src.join(format!("kept/{sha}.png"))).unwrap(),
            b"picked"
        );
        // Landed, nothing is left to carry.
        let c = carry(&home, &src, None, true, false).unwrap();
        assert!(c.records.is_empty() && c.pictures.is_empty());
    }
}
