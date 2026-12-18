//! `gp theme migrate` and `gp theme formats` (GitHub issue 205): the format
//! line of a game's and a theme's record files (gp_theme::record_format).
//!
//! `migrate GAME THEME` takes every record file of the theme
//! (GAME/themes/THEME and GAME/themes/THEME-src in the games checkout) one
//! version on: today, from version 1 with no format line to version 1 with
//! it, no other byte changed. Without `--write` it lists what it would
//! change and writes nothing. A file with a record this gp does not read
//! is named and left as it is, and the exit is 1.
//!
//! `formats GAME [THEME]` is the check: every record file of the game (or
//! of that theme) has a format line this gp reads on every record in it.
//! It lists the files that do not, and exits 1 when there is one.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::Args;
use gp_theme::record_format::{self, Kind};
use serde_json::{Value, json};

use crate::Outcome;

#[derive(Args)]
pub struct MigrateArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: its folder GAME/themes/THEME and its records'
    /// GAME/themes/THEME-src.
    pub theme: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// List what it would change and write nothing (the default).
    #[arg(long, conflicts_with = "write")]
    pub dry_run: bool,
    /// Rewrite the record files.
    #[arg(long)]
    pub write: bool,
}

#[derive(Args)]
pub struct FormatsArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// Only this theme's folders (GAME/themes/THEME and THEME-src); without
    /// it, the game's whole folder.
    pub theme: Option<String>,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
}

/// The games checkout given or found.
fn games(given: Option<&Path>) -> Result<PathBuf> {
    match crate::roms_cmd::games_dir(given) {
        Some(g) => Ok(g),
        None => bail!(
            "no games checkout found: give it with --games ({})",
            crate::roms_cmd::games_looked(given)
        ),
    }
}

/// The folders a theme's records are in, those that are there.
fn theme_dirs(game_dir: &Path, theme: &str) -> Result<Vec<PathBuf>> {
    let themes = game_dir.join("themes");
    let dirs: Vec<PathBuf> = [themes.join(theme), themes.join(format!("{theme}-src"))]
        .into_iter()
        .filter(|d| d.is_dir())
        .collect();
    if dirs.is_empty() {
        bail!(
            "{} has no theme {theme} (neither {theme} nor {theme}-src is there)",
            themes.display()
        );
    }
    Ok(dirs)
}

/// Every record file under `dirs`, with its kind, in path order. Hidden
/// folders, build output and Python's caches are left out.
pub(crate) fn record_files(dirs: &[PathBuf]) -> Vec<(PathBuf, Kind)> {
    let mut out = Vec::new();
    let mut todo: Vec<PathBuf> = dirs.to_vec();
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if !matches!(name.as_str(), "target" | "__pycache__" | "node_modules") {
                    todo.push(p);
                }
            } else if let Some(k) = record_format::kind_of(&p) {
                out.push((p, k));
            }
        }
    }
    out.sort();
    out
}

/// A path below `base` for a person to read.
fn shown(p: &Path, base: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).display().to_string()
}

pub fn migrate(a: &MigrateArgs, _paths: &gp_evidence::Paths) -> Result<Outcome> {
    let games = games(a.games.as_deref())?;
    let dirs = theme_dirs(&games.join(&a.game), &a.theme)?;
    let files = record_files(&dirs);
    let (mut changed, mut refused, mut same) = (Vec::new(), Vec::new(), 0usize);
    let mut unreadable: Vec<String> = Vec::new();
    let mut text = String::new();
    for (f, kind) in &files {
        let was = match fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) => {
                refused.push(json!({"file": shown(f, &games), "why": e.to_string()}));
                continue;
            }
        };
        let found = record_format::survey(*kind, &was);
        for (n, why) in &found.unreadable {
            unreadable.push(format!("{} line {n}: {why}", shown(f, &games)));
        }
        match record_format::migrate_text(*kind, &was) {
            Ok(None) => same += 1,
            Ok(Some(now)) => {
                let records = found.missing.len();
                if a.write {
                    let tmp = f.with_extension("migrating");
                    fs::write(&tmp, &now)?;
                    fs::rename(&tmp, f)?;
                }
                changed.push(json!({
                    "file": shown(f, &games),
                    "kind": kind.name(),
                    "records": records,
                    "to": kind.line(),
                }));
            }
            Err(why) => refused.push(json!({"file": shown(f, &games), "why": why})),
        }
    }
    let verb = if a.write { "gave" } else { "would give" };
    let _ = writeln!(
        text,
        "{} record files of {}/{}: {verb} {} the format line, {same} had it, {} refused",
        files.len(),
        a.game,
        a.theme,
        changed.len(),
        refused.len()
    );
    for c in &changed {
        let _ = writeln!(
            text,
            "  {} {}: {} record(s) get `format = \"{}\"`",
            if a.write { "changed" } else { "would change" },
            c["file"].as_str().unwrap_or_default(),
            c["records"],
            c["to"].as_str().unwrap_or_default()
        );
    }
    for r in &refused {
        let _ = writeln!(
            text,
            "  refused {}: {}; left as it is",
            r["file"].as_str().unwrap_or_default(),
            r["why"].as_str().unwrap_or_default()
        );
    }
    for u in &unreadable {
        let _ = writeln!(text, "  left as it is, no record: {u}");
    }
    if !a.write && !changed.is_empty() {
        text.push_str("Nothing written: run it again with --write to rewrite these files.\n");
    }
    Ok(Outcome {
        json: json!({
            "game": a.game,
            "theme": a.theme,
            "write": a.write,
            "files": files.len(),
            "changed": changed,
            "had_it": same,
            "refused": refused,
            "unreadable": unreadable,
        }),
        text: text.trim_end().to_owned(),
        exit: u8::from(!refused.is_empty()),
    })
}

pub fn formats(a: &FormatsArgs, _paths: &gp_evidence::Paths) -> Result<Outcome> {
    let games = games(a.games.as_deref())?;
    let game_dir = games.join(&a.game);
    if !game_dir.is_dir() {
        bail!("{} is not there: no game {}", game_dir.display(), a.game);
    }
    let dirs = match &a.theme {
        Some(t) => theme_dirs(&game_dir, t)?,
        None => vec![game_dir],
    };
    let files = record_files(&dirs);
    let mut bad: Vec<Value> = Vec::new();
    let mut unreadable: Vec<String> = Vec::new();
    for (f, kind) in &files {
        let found = match fs::read_to_string(f) {
            Ok(t) => record_format::survey(*kind, &t),
            Err(e) => {
                bad.push(json!({"file": shown(f, &games), "kind": kind.name(), "refused": [e.to_string()]}));
                continue;
            }
        };
        for (n, why) in &found.unreadable {
            unreadable.push(format!("{} line {n}: {why}", shown(f, &games)));
        }
        if !found.ok() {
            bad.push(json!({
                "file": shown(f, &games),
                "kind": kind.name(),
                "missing": found.missing.len(),
                "refused": found.refused.iter().map(|(n, why)| format!("{n}: {why}")).collect::<Vec<_>>(),
            }));
        }
    }
    let what = match &a.theme {
        Some(t) => format!("{}/{t}", a.game),
        None => a.game.clone(),
    };
    let mut text = if bad.is_empty() {
        format!(
            "{} record files of {what}: every record has a format line this gp reads",
            files.len()
        )
    } else {
        format!(
            "{} record files of {what}: {} without a format line this gp reads on every record (gp theme migrate GAME THEME --write adds a missing one)",
            files.len(),
            bad.len()
        )
    };
    for b in &bad {
        let _ = write!(
            text,
            "\n  {} ({})",
            b["file"].as_str().unwrap_or_default(),
            b["kind"].as_str().unwrap_or_default()
        );
        if b["missing"].as_u64().is_some_and(|n| n > 0) {
            let _ = write!(text, ": {} record(s) with no line", b["missing"]);
        }
        for r in b["refused"].as_array().into_iter().flatten() {
            let _ = write!(text, "\n    refused {}", r.as_str().unwrap_or_default());
        }
    }
    if !unreadable.is_empty() {
        let _ = write!(
            text,
            "\nLines that are no record (they do not parse, so no reader takes them), left as they are:"
        );
        for u in &unreadable {
            let _ = write!(text, "\n  {u}");
        }
    }
    Ok(Outcome {
        json: json!({"game": a.game, "theme": a.theme, "files": files.len(), "without": bad, "unreadable": unreadable}),
        text,
        exit: u8::from(!bad.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up games checkout with one theme's records: a pose with no
    /// line, a ledger with one line of a newer gp, and an element with its
    /// line.
    fn checkout() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("hop/themes/moss-src");
        fs::create_dir_all(src.join("pose-run/poses")).unwrap();
        fs::create_dir_all(src.join("elements")).unwrap();
        fs::write(src.join("pose-run/poses/A01.toml"), "cell = \"A01\"\n").unwrap();
        fs::write(
            src.join("pose-run/poses/A01.candidates.jsonl"),
            "{\"sha256\":\"a\",\"round\":1}\n",
        )
        .unwrap();
        fs::write(
            src.join("elements/keg.toml"),
            "format = \"gp-element 1\"\nid = \"keg\"\n",
        )
        .unwrap();
        fs::write(src.join("pose-run/poses/A01.refs.json"), "{}").unwrap();
        d
    }

    fn args(games: &Path, write: bool) -> MigrateArgs {
        MigrateArgs {
            game: "hop".into(),
            theme: "moss".into(),
            games: Some(games.to_owned()),
            dry_run: !write,
            write,
        }
    }

    fn formats_of(games: &Path) -> Outcome {
        formats(
            &FormatsArgs {
                game: "hop".into(),
                theme: None,
                games: Some(games.to_owned()),
            },
            &crate::test_paths(games),
        )
        .unwrap()
    }

    #[test]
    fn a_dry_run_lists_what_it_would_change_and_writes_nothing() {
        let d = checkout();
        let pose = d.path().join("hop/themes/moss-src/pose-run/poses/A01.toml");
        let out = migrate(&args(d.path(), false), &crate::test_paths(d.path())).unwrap();
        assert_eq!(out.exit, 0, "{}", out.text);
        assert_eq!(
            out.json["changed"].as_array().unwrap().len(),
            2,
            "{}",
            out.text
        );
        assert_eq!(out.json["had_it"], 1);
        assert!(
            out.text
                .contains("would change hop/themes/moss-src/pose-run/poses/A01.toml"),
            "{}",
            out.text
        );
        assert_eq!(fs::read_to_string(&pose).unwrap(), "cell = \"A01\"\n");
        assert_eq!(formats_of(d.path()).exit, 1);
    }

    #[test]
    fn a_write_adds_the_line_and_then_the_check_passes() {
        let d = checkout();
        let src = d.path().join("hop/themes/moss-src");
        let out = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(out.exit, 0, "{}", out.text);
        assert_eq!(
            fs::read_to_string(src.join("pose-run/poses/A01.toml")).unwrap(),
            "format = \"gp-pose 1\"\ncell = \"A01\"\n"
        );
        assert_eq!(
            fs::read_to_string(src.join("pose-run/poses/A01.candidates.jsonl")).unwrap(),
            "{\"format\":\"gp-pose-candidate 1\",\"sha256\":\"a\",\"round\":1}\n"
        );
        assert_eq!(
            fs::read_to_string(src.join("pose-run/poses/A01.refs.json")).unwrap(),
            "{}"
        );
        let check = formats_of(d.path());
        assert_eq!(check.exit, 0, "{}", check.text);
        // Again, nothing is left to change.
        let again = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(again.json["changed"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn a_record_of_an_unknown_version_is_refused_by_name_and_left_as_it_is() {
        let d = checkout();
        let ledger = d.path().join("hop/themes/moss-src/pose-run/ledger.jsonl");
        let text = "{\"event\":\"submitting\"}\n{\"format\":\"gp-ledger 5\",\"event\":\"ended\"}\n";
        fs::write(&ledger, text).unwrap();
        let out = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(out.exit, 1);
        assert!(out.text.contains("\"gp-ledger 5\""), "{}", out.text);
        assert_eq!(fs::read_to_string(&ledger).unwrap(), text);
        let check = formats_of(d.path());
        assert_eq!(check.exit, 1);
        assert!(check.text.contains("\"gp-ledger 5\""), "{}", check.text);
    }
}
