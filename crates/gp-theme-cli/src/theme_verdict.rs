//! `gp theme verdict` (GitHub issue 209): a theme's verdicts, the one type
//! every approval-like fact is (gp_theme_records::verdict), kept in the
//! games repo as `GAME/themes/THEME-src/verdicts.jsonl`.
//!
//! - `give GAME THEME KIND ASSET`: one verdict, the person's (`--by
//!   owner`, the default) or an agent's. KIND is approve, keep, refuse,
//!   send-back (request_changes), lock or unlock; ASSET is `pose/CELL`,
//!   `element/ID`, `behaviour/ACTOR/NAME` (approved after its clip),
//!   `theme` (the theme as played, by its art.txt) or `file/PATH`. Its
//!   version is `--sha`, else what the asset is now.
//! - `list GAME THEME [ASSET]`: the verdicts, with whether each stands.
//! - `migrate GAME THEME`: the verdict stores before this type as
//!   verdicts: the home run's `verdicts.jsonl` (the pending page's and
//!   `gp theme pending say`'s lines) and the records' `[approved]`,
//!   `[kept]`, `[[turned_down]]` and `[unapproved]`. Without `--write` it
//!   lists what it would add. The old file is left where it is.
//! - `check GAME THEME`: every approval-like fact of the records is a
//!   verdict; exits 1 naming each that is not.
//!
//! The pending page, the editors and `gp theme pending say` write their
//! verdicts here too (crate::theme_verdicts::append), as they write their
//! run's lines.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use gp_theme_records::verdict::{self, Kind, Verdict};
use serde_json::{Value, json};

use crate::Outcome;

#[derive(Args, Clone)]
pub struct Theme {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: its records are GAME/themes/THEME-src.
    pub theme: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum VerdictCmd {
    /// Give one verdict: KIND (approve, keep, refuse, send-back, lock,
    /// unlock) on ASSET (pose/CELL, element/ID, behaviour/ACTOR/NAME,
    /// theme, file/PATH) at its version now, or --sha. A refusal and a
    /// send-back keep the judge's words (--reason), required.
    Give {
        #[command(flatten)]
        at: Theme,
        kind: String,
        asset: String,
        /// The version judged, by its sha256 (default: what the asset is
        /// now: a pose's or an element's approved picture, the theme's
        /// art.txt).
        #[arg(long)]
        sha: Option<String>,
        /// Why, in the judge's words.
        #[arg(long, default_value = "")]
        reason: String,
        /// The judge: owner (the person; a decision recorded as theirs),
        /// agent, or check:NAME.
        #[arg(long, default_value = verdict::OWNER)]
        by: String,
        /// Where it was said: chat, page, editor.
        #[arg(long, default_value = "chat")]
        given: String,
        /// The candidate's round, for a candidate.
        #[arg(long)]
        round: Option<u32>,
    },
    /// List a theme's verdicts (or one asset's), newest last, each with
    /// whether it stands on the asset as it is now.
    List {
        #[command(flatten)]
        at: Theme,
        asset: Option<String>,
    },
    /// The verdict stores before the one type as verdicts: the home run's
    /// verdicts.jsonl and the records' approvals, keeps, turned-down
    /// rounds and approvals taken off. Lists what it would add; --write
    /// adds it to THEME-src/verdicts.jsonl.
    Migrate {
        #[command(flatten)]
        at: Theme,
        /// The run folder whose verdicts.jsonl is read (default: the
        /// home's run of the theme).
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// Add the verdicts.
        #[arg(long)]
        write: bool,
    },
    /// Check that every approval-like fact of the theme's records is a
    /// verdict. Exits 1 naming each that is not. Writes nothing.
    Check {
        #[command(flatten)]
        at: Theme,
    },
}

/// The theme's source folder, which must be there.
fn src_of(at: &Theme) -> Result<PathBuf> {
    let Some(games) = gp_cli_kit::games::games_dir(at.games.as_deref()) else {
        bail!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(at.games.as_deref())
        );
    };
    let src = games
        .join(&at.game)
        .join("themes")
        .join(format!("{}-src", at.theme));
    if !src.is_dir() {
        bail!(
            "{} is not there: no theme {} of {}",
            src.display(),
            at.theme,
            at.game
        );
    }
    Ok(src)
}

/// The art.txt of the theme whose source is `src`, beside it.
fn art_of(src: &Path) -> Option<PathBuf> {
    let name = src.file_name()?.to_str()?.strip_suffix("-src")?;
    Some(src.with_file_name(name).join("theme").join("art.txt"))
}

/// What `asset` of the theme whose source is `src` is now, by its hash:
/// a pose's or an element's approved picture, the theme's art.txt, or a
/// file of the theme. None when it has none.
pub(crate) fn version_now(src: &Path, asset: &str) -> Option<String> {
    Versions::new(src).of(asset)
}

/// What each asset of a theme is now, its records read once.
pub(crate) struct Versions<'a> {
    src: &'a Path,
    records: std::collections::BTreeMap<String, Option<String>>,
}

impl<'a> Versions<'a> {
    pub(crate) fn new(src: &'a Path) -> Self {
        let (records, _) = verdict::theme_records(src);
        Versions {
            src,
            records: records
                .iter()
                .map(|(a, p)| (a.clone(), verdict::approved_version(p)))
                .collect(),
        }
    }

    /// What `asset` is now, by its hash.
    pub(crate) fn of(&self, asset: &str) -> Option<String> {
        if asset.starts_with("pose/") || asset.starts_with("element/") {
            return self.records.get(asset).cloned().flatten();
        }
        file_version(self.src, asset)
    }
}

/// What the theme (its art.txt) or one of its files is now, by its hash.
fn file_version(src: &Path, asset: &str) -> Option<String> {
    if asset == verdict::THEME {
        let art = art_of(src)?;
        return std::fs::read(art).ok().map(|b| verdict::sha256_hex(&b));
    }
    if let Some(p) = asset.strip_prefix("file/") {
        let theme = art_of(src)?.parent()?.parent()?.to_path_buf();
        for base in [theme.as_path(), src] {
            if let Ok(b) = std::fs::read(base.join(p)) {
                return Some(verdict::sha256_hex(&b));
            }
        }
        return None;
    }
    None
}

pub fn run(cmd: &VerdictCmd, paths: &gp_evidence::Paths) -> Result<Outcome> {
    match cmd {
        VerdictCmd::Give {
            at,
            kind,
            asset,
            sha,
            reason,
            by,
            given,
            round,
        } => {
            let src = src_of(at)?;
            let v = give(&src, kind, asset, sha.as_deref(), reason, by, given, *round)
                .map_err(anyhow::Error::msg)?;
            Ok(Outcome::ok(
                json!({"verdict": v, "file": verdict::path(&src)}),
                format!(
                    "kept: {}\nin {}\nIt is in the games checkout, to be committed.",
                    v.words(),
                    verdict::path(&src).display()
                ),
            ))
        }
        VerdictCmd::List { at, asset } => {
            let src = src_of(at)?;
            list(&src, asset.as_deref())
        }
        VerdictCmd::Migrate { at, run, write } => {
            let src = src_of(at)?;
            let run = run
                .clone()
                .unwrap_or_else(|| gp_mcp::pose::run_dir(&paths.home, &at.game, &at.theme));
            migrate(&src, &run, *write)
        }
        VerdictCmd::Check { at } => {
            let src = src_of(at)?;
            check(&src)
        }
    }
}

/// One verdict given and added, checked first: a known kind, an asset
/// named as the type names them, a version, and the words a refusal or a
/// send-back keeps.
#[allow(clippy::too_many_arguments)]
pub(crate) fn give(
    src: &Path,
    kind: &str,
    asset: &str,
    sha: Option<&str>,
    reason: &str,
    by: &str,
    given: &str,
    round: Option<u32>,
) -> Result<Verdict, String> {
    let Some(k) = Kind::named(kind) else {
        return Err(format!(
            "{kind} is no verdict kind: {}",
            Kind::ALL.map(Kind::name).join(", ")
        ));
    };
    let known = ["pose/", "element/", "behaviour/", "file/", "look/"];
    if asset != verdict::THEME && !known.iter().any(|p| asset.starts_with(p)) {
        return Err(format!(
            "{asset} is no asset: name it pose/CELL, element/ID, behaviour/ACTOR/NAME, look/ROW, theme or file/PATH"
        ));
    }
    if k.refuses() && reason.trim().is_empty() {
        return Err(format!(
            "a {} keeps the judge's words: say why with --reason",
            k.button()
        ));
    }
    let sha = match sha {
        Some(s) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => s.to_lowercase(),
        Some(s) => return Err(format!("{s} is not a sha256 (64 hex digits)")),
        None => version_now(src, asset).ok_or_else(|| {
            format!("{asset} has no version now to judge (no approved picture or file): give it with --sha")
        })?,
    };
    let mut v = Verdict::new(asset, &sha, k, reason, by, gp_mcp::asks::now_ms()).given(given);
    v.round = round;
    verdict::append(src, std::slice::from_ref(&v))?;
    Ok(v)
}

fn list(src: &Path, asset: Option<&str>) -> Result<Outcome> {
    let vs = verdict::read(src).map_err(anyhow::Error::msg)?;
    let mut text = String::new();
    let mut out = Vec::new();
    let versions = Versions::new(src);
    for v in vs
        .iter()
        .filter(|v| asset.is_none_or(|a| v.what.asset == a))
    {
        let now = versions.of(&v.what.asset);
        let stands = match &now {
            Some(n) => verdict::standing(&vs, &v.what.asset, n) == Some(v),
            None => false,
        };
        let _ = writeln!(
            text,
            "{}{}",
            v.words(),
            if stands { "  (stands)" } else { "" }
        );
        out.push(json!({"verdict": v, "stands": stands}));
    }
    if out.is_empty() {
        text.push_str("no verdicts\n");
    }
    Ok(Outcome::ok(
        json!({"verdicts": out, "file": verdict::path(src)}),
        text.trim_end().to_owned(),
    ))
}

/// The verdicts the stores before the one type hold, in order: the run's
/// old lines, then the records' own tables.
pub(crate) fn from_old_stores(src: &Path, run: &Path) -> (Vec<Verdict>, Vec<String>) {
    let mut found = Vec::new();
    let mut unread = Vec::new();
    for dir in [run.to_path_buf(), gp_mcp::pose::source_run(src)] {
        let f = dir.join(crate::theme_verdicts::FILE);
        let Ok(t) = std::fs::read_to_string(&f) else {
            continue;
        };
        for (i, l) in t.lines().enumerate() {
            if l.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(l) {
                Ok(v) => found.extend(verdict::of_run_line(&v)),
                Err(e) => unread.push(format!("{} line {}: {e}", f.display(), i + 1)),
            }
        }
    }
    let (records, bad) = verdict::theme_records(src);
    unread.extend(bad);
    for (asset, p) in &records {
        found.extend(verdict::of_record(asset, p));
    }
    (found, unread)
}

fn migrate(src: &Path, run: &Path, write: bool) -> Result<Outcome> {
    let have = verdict::read(src).map_err(anyhow::Error::msg)?;
    let (found, unread) = from_old_stores(src, run);
    let add = verdict::missing(&have, found);
    if write && !add.is_empty() {
        verdict::append(src, &add).map_err(anyhow::Error::msg)?;
    }
    let mut text = format!(
        "{} verdicts {} to {} ({} there already)\n",
        add.len(),
        if write { "added" } else { "would be added" },
        verdict::path(src).display(),
        have.len()
    );
    for v in &add {
        let _ = writeln!(text, "  {}", v.words());
    }
    for u in &unread {
        let _ = writeln!(text, "  left out, not read: {u}");
    }
    if !write && !add.is_empty() {
        text.push_str("Nothing written: run it again with --write to add them.\n");
    }
    Ok(Outcome::ok(
        json!({"added": add, "had": have.len(), "write": write, "unread": unread, "file": verdict::path(src)}),
        text.trim_end().to_owned(),
    ))
}

fn check(src: &Path) -> Result<Outcome> {
    let vs = verdict::read(src).map_err(anyhow::Error::msg)?;
    let (records, unread) = verdict::theme_records(src);
    let missing = verdict::unrecorded(&records, &vs);
    let mut text = format!(
        "{} records, {} verdicts: {} approval-like facts with no verdict\n",
        records.len(),
        vs.len(),
        missing.len()
    );
    for m in &missing {
        let _ = writeln!(text, "  {m}");
    }
    for u in &unread {
        let _ = writeln!(text, "  not read: {u}");
    }
    if !missing.is_empty() {
        text.push_str("gp theme verdict migrate GAME THEME --write gives each one its verdict.\n");
    }
    Ok(Outcome {
        json: json!({"records": records.len(), "verdicts": vs.len(), "missing": missing, "unread": unread}),
        text: text.trim_end().to_owned(),
        exit: u8::from(!missing.is_empty()),
    })
}

/// The theme source folder a run folder's verdicts also go to: a run
/// linked to its source's pose run, a source's own pose run, or the home's
/// run of a theme whose source is in the games checkout. None when there
/// is none on this machine.
pub(crate) fn src_of_run(run: &Path) -> Option<PathBuf> {
    if let Some(linked) = gp_mcp::pose::linked_source(run) {
        return linked.parent().map(Path::to_path_buf);
    }
    let parent = run.parent()?;
    if run.file_name().is_some_and(|n| n == "pose-run")
        && parent
            .file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with("-src"))
    {
        return Some(parent.to_path_buf());
    }
    let runs = parent.parent()?;
    if runs.file_name().is_none_or(|n| n != "theme-runs") {
        return None;
    }
    let game = parent.file_name()?.to_str()?;
    let theme = run.file_name()?.to_str()?;
    let src = crate::theme_pose::src_of(game, theme, None)?;
    src.is_dir().then_some(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src_with_art(d: &Path) -> PathBuf {
        let themes = d.join("agame").join("themes");
        std::fs::create_dir_all(themes.join("alook").join("theme")).unwrap();
        std::fs::write(themes.join("alook/theme/art.txt"), "pic a a.png\n").unwrap();
        let src = themes.join("alook-src");
        std::fs::create_dir_all(&src).unwrap();
        src
    }

    /// GitHub issue 276: candidate_review's reject gives this: a refusal
    /// of the candidate's version, its words kept, which stands as a
    /// refusal and approves nothing.
    #[test]
    fn a_reject_from_candidate_review_is_a_refuse_verdict_on_the_candidate() {
        let d = tempfile::tempdir().unwrap();
        let src = src_with_art(d.path());
        let sha = "ab".repeat(32);
        let v = give(
            &src,
            "refuse",
            "pose/R01",
            Some(&sha),
            "rejected: not him",
            "owner",
            "chat",
            None,
        )
        .unwrap();
        let vs = verdict::read(&src).unwrap();
        assert_eq!(vs, vec![v]);
        assert_eq!(vs[0].kind, Kind::Refuse);
        assert_eq!(vs[0].what.asset, "pose/R01");
        assert_eq!(vs[0].reason, "rejected: not him");
        assert!(!verdict::approved(&vs, "pose/R01", &sha));
    }

    #[test]
    fn give_checks_the_kind_the_asset_and_the_words_before_it_writes() {
        let d = tempfile::tempdir().unwrap();
        let src = src_with_art(d.path());
        let e = give(&src, "maybe", "theme", None, "", "owner", "chat", None).unwrap_err();
        assert!(e.contains("no verdict kind"), "{e}");
        let e = give(&src, "approve", "hat", None, "", "owner", "chat", None).unwrap_err();
        assert!(e.contains("is no asset"), "{e}");
        let e = give(
            &src,
            "send back",
            "pose/Y01",
            Some(&"a".repeat(64)),
            " ",
            "owner",
            "chat",
            None,
        )
        .unwrap_err();
        assert!(e.contains("--reason"), "{e}");
        let e = give(&src, "approve", "pose/Y01", None, "", "owner", "chat", None).unwrap_err();
        assert!(e.contains("no version now"), "{e}");
        assert!(verdict::read(&src).unwrap().is_empty());

        // The theme as played: its version is its art.txt's hash.
        let v = give(
            &src,
            "approve",
            "theme",
            None,
            "played it",
            "owner",
            "chat",
            None,
        )
        .unwrap();
        assert_eq!(v.what.sha256, verdict::sha256_hex(b"pic a a.png\n"));
        let vs = verdict::read(&src).unwrap();
        assert_eq!(vs, vec![v.clone()]);
        assert!(verdict::approved(
            &vs,
            "theme",
            &version_now(&src, "theme").unwrap()
        ));
        // A change to art.txt ends it.
        std::fs::write(
            src.with_file_name("alook").join("theme/art.txt"),
            "pic a b.png\n",
        )
        .unwrap();
        assert!(!verdict::approved(
            &vs,
            "theme",
            &version_now(&src, "theme").unwrap()
        ));
    }

    #[test]
    fn migrate_reads_the_runs_lines_once_and_check_passes_after() {
        let d = tempfile::tempdir().unwrap();
        let src = src_with_art(d.path());
        let run = d.path().join("run");
        std::fs::create_dir_all(&run).unwrap();
        let sha = "b".repeat(64);
        std::fs::write(
            run.join("verdicts.jsonl"),
            format!(
                "{}\nnot a line\n",
                json!({"at_ms": 5, "kind": "sent_back", "cell": "Y01", "pictures": [{"sha256": sha, "round": 1}], "words": "his hat", "by": "page"})
            ),
        )
        .unwrap();
        let o = migrate(&src, &run, false).unwrap();
        assert_eq!(o.json["added"].as_array().unwrap().len(), 1);
        assert_eq!(o.json["unread"].as_array().unwrap().len(), 1);
        assert!(
            verdict::read(&src).unwrap().is_empty(),
            "a dry run writes nothing"
        );
        migrate(&src, &run, true).unwrap();
        let vs = verdict::read(&src).unwrap();
        assert_eq!(vs.len(), 1);
        assert_eq!(vs[0].kind, Kind::RequestChanges);
        assert_eq!(vs[0].reason, "his hat");
        // Again: nothing more.
        let o = migrate(&src, &run, true).unwrap();
        assert!(o.json["added"].as_array().unwrap().is_empty());
        assert_eq!(check(&src).unwrap().exit, 0);
    }

    #[test]
    fn a_source_pose_run_sends_its_verdicts_to_its_source() {
        let d = tempfile::tempdir().unwrap();
        let src = src_with_art(d.path());
        assert_eq!(src_of_run(&src.join("pose-run")), Some(src.clone()));
        assert_eq!(src_of_run(&d.path().join("elsewhere")), None);
    }
}
