//! `gp theme migrate` and `gp theme formats` (GitHub issue 205): the format
//! line of a game's and a theme's record files (gp_theme::record_format).
//!
//! `migrate GAME THEME` takes every record file of the theme
//! (GAME/themes/THEME and GAME/themes/THEME-src in the games checkout) to
//! the version this gp writes: a record with no format line gets version
//! 1's, no other byte changed; a pose's and an element's version 1 record
//! becomes the one picture record (version 2, gp-theme-records' `picture`;
//! GitHub issue 206), a pose's with its cell of the sheets as `[draws]`;
//! a cell with no record becomes a picture of its draws alone; and the
//! sheets' plan (`sheets/sheets.json`) keeps only the sheets. Without `--write` it lists what it would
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
    match gp_cli_kit::games::games_dir(given) {
        Some(g) => Ok(g),
        None => bail!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(given)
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

pub fn migrate(a: &MigrateArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
    let games = games(a.games.as_deref())?;
    let dirs = theme_dirs(&games.join(&a.game), &a.theme)?;
    let files = record_files(&dirs);
    let (mut changed, mut refused, mut same) = (Vec::new(), Vec::new(), 0usize);
    let mut unreadable: Vec<String> = Vec::new();
    let mut plans = sheet_plans(&dirs, &mut refused, &games);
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
        let lined = match record_format::migrate_text(*kind, &was) {
            Ok(n) => n,
            Err(why) => {
                refused.push(json!({"file": shown(f, &games), "why": why}));
                continue;
            }
        };
        let text = lined.clone().unwrap_or_else(|| was.clone());
        // Version 1 of a pose's or an element's record becomes the picture
        // record (GitHub issue 206), a pose's with its cell's draws.
        let picture = match kind {
            Kind::Pose => {
                let cell = f.file_stem().map(|s| s.to_string_lossy().into_owned());
                let plan = plans
                    .iter_mut()
                    .find(|p| f.parent() == Some(p.poses.as_path()));
                let at = plan.as_ref().and_then(|p| {
                    let c = cell.as_deref()?;
                    p.cells.iter().position(|(x, _)| gp_mcp::pose::safe(x) == c)
                });
                let draws = at.and_then(|i| Some(plan.as_ref()?.cells[i].1.clone()));
                let out = gp_theme_records::picture::migrate_pose_text(&text, draws.clone())
                    .and_then(|m| match m {
                        Some(m) => Ok(Some(m)),
                        // A record at version 2 already (a write that
                        // stopped part way, or one the new gp wrote) holds
                        // its cell too, given the plan's draws when it has
                        // none (GitHub issue 281).
                        None => given_draws(&text, draws),
                    });
                if let (Some(p), Some(i), Ok(_)) = (plan, at, &out) {
                    p.held.insert(p.cells[i].0.clone());
                }
                out
            }
            Kind::Element => gp_theme_records::picture::migrate_element_text(&text),
            _ => Ok(None),
        };
        let picture = match picture {
            Ok(p) => p,
            Err(why) => {
                refused.push(json!({"file": shown(f, &games), "why": why}));
                None
            }
        };
        if lined.is_none() && picture.is_none() {
            same += 1;
            continue;
        }
        let now = picture.clone().unwrap_or(text);
        if a.write {
            let tmp = f.with_extension("migrating");
            fs::write(&tmp, &now)?;
            fs::rename(&tmp, f)?;
        }
        changed.push(json!({
            "file": shown(f, &games),
            "kind": kind.name(),
            "records": found.missing.len() + found.first.len(),
            "to": if picture.is_some() { kind.line() } else { kind.line_of(1) },
            "picture": picture.is_some(),
        }));
    }
    // The source's kept enhance options name the home as `$GP_HOME` and
    // the rest from the source (GitHub issue 276).
    for d in &dirs {
        match enhance_options(d, &paths.home) {
            None => {}
            Some(Err(why)) => refused.push(json!({"file": shown(d, &games), "why": why})),
            Some(Ok((f, now))) => {
                if a.write {
                    gp_mcp::whole::write(&f, now)?;
                }
                changed.push(json!({
                    "file": shown(&f, &games),
                    "kind": "enhance options",
                    "options": true,
                    "picture": false,
                }));
            }
        }
    }
    // A cell of the sheets with no record of its own becomes a picture
    // with only its draws, and the sheets' plan keeps only the sheets.
    let mut added: Vec<String> = Vec::new();
    let mut plans_done: Vec<String> = Vec::new();
    for p in &plans {
        if !p.whole {
            continue;
        }
        // A cell whose record stayed version 1 keeps the plan whole.
        let stays: Vec<&String> = p
            .cells
            .iter()
            .map(|(c, _)| c)
            .filter(|c| {
                !p.held.contains(*c)
                    && p.poses
                        .join(format!("{}.toml", gp_mcp::pose::safe(c)))
                        .exists()
            })
            .collect();
        if let Some(c) = stays.first() {
            refused.push(json!({"file": shown(&p.file, &games), "why": format!("{} cells' records (the first {c}) were not made picture records, so the plan keeps its cells", stays.len())}));
            continue;
        }
        for (cell, draws) in &p.cells {
            if p.held.contains(cell) {
                continue;
            }
            let f = p.poses.join(format!("{}.toml", gp_mcp::pose::safe(cell)));
            let pic = gp_theme_records::picture::draws_only(cell, draws.clone());
            if a.write {
                fs::write(
                    &f,
                    gp_theme_records::picture::text(Kind::Pose, &pic)
                        .map_err(anyhow::Error::msg)?,
                )?;
            }
            added.push(shown(&f, &games));
        }
        if a.write {
            fs::write(&p.file, serde_json::to_string_pretty(&p.bare)? + "\n")?;
        }
        plans_done.push(shown(&p.file, &games));
    }
    // A plan some of whose cells stayed (their record refused) keeps them.
    let verb = if a.write { "gave" } else { "would give" };
    let _ = writeln!(
        text,
        "{} record files of {}/{}: {verb} {} their format line or the picture record, {same} had them, {} refused",
        files.len(),
        a.game,
        a.theme,
        changed.len(),
        refused.len()
    );
    for c in &changed {
        let what = if c["options"] == true {
            "names the home as $GP_HOME and the rest from the source".to_owned()
        } else if c["picture"] == true {
            format!(
                "becomes the picture record, `format = \"{}\"`",
                c["to"].as_str().unwrap_or_default()
            )
        } else {
            format!(
                "{} record(s) get `format = \"{}\"`",
                c["records"],
                c["to"].as_str().unwrap_or_default()
            )
        };
        let _ = writeln!(
            text,
            "  {} {}: {what}",
            if a.write { "changed" } else { "would change" },
            c["file"].as_str().unwrap_or_default(),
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
    let pictures = changed.iter().filter(|c| c["picture"] == true).count();
    if pictures > 0 || !plans_done.is_empty() {
        let _ = writeln!(
            text,
            "{} pose and element records {} the picture record (version 2); {} cells with no record {} a picture of their draws; {} sheets plans {} their cells to the pictures' [draws]",
            pictures,
            if a.write { "became" } else { "would become" },
            added.len(),
            if a.write { "became" } else { "would become" },
            plans_done.len(),
            if a.write { "gave" } else { "would give" },
        );
    }
    if !a.write && (!changed.is_empty() || !added.is_empty()) {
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
            "pictures_added": added,
            "sheets_plans": plans_done,
        }),
        text: text.trim_end().to_owned(),
        exit: u8::from(!refused.is_empty()),
    })
}

/// The source folder `dir`'s kept enhance options
/// (pose-run/poses/enhance.json) as gp writes them now, when they differ
/// from the file: whole paths or `../` chains into the home become
/// `$GP_HOME/REST`. None when `dir` is no source, has no such file or it
/// is in the form already.
fn enhance_options(dir: &Path, home: &Path) -> Option<Result<(PathBuf, String), String>> {
    use crate::theme_generate as g;
    let f = g::enhance_args_path(&dir.join("pose-run"));
    let src = g::args_source(&f)?;
    let was = fs::read_to_string(&f).ok()?;
    let a: g::GenerateArgs = match serde_json::from_str(&was) {
        Ok(a) => a,
        Err(e) => return Some(Err(format!("pose-run/poses/enhance.json: {e}"))),
    };
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let (src, home) = (whole(&src), whole(home));
    let a = g::source_args_read(a, &src, Some(&home));
    let now = match serde_json::to_string_pretty(&g::source_args_written(a, &src, &home)) {
        Ok(t) => t,
        Err(e) => return Some(Err(e.to_string())),
    };
    (now != was).then_some(Ok((f, now)))
}

/// A version 2 pose record's text with the plan's `draws` for its cell
/// when it has none; None when it has its own or the plan has none.
fn given_draws(
    text: &str,
    draws: Option<gp_theme_records::picture::Draws>,
) -> Result<Option<String>, String> {
    let Some(draws) = draws else {
        return Ok(None);
    };
    let mut p = gp_theme_records::picture::read_pose_text(text)?;
    if p.draws.is_some() {
        return Ok(None);
    }
    p.draws = Some(draws);
    gp_theme_records::picture::text(Kind::Pose, &p).map(Some)
}

/// A pose run's sheets plan in a theme's folders, split for the rewrite to
/// picture records: the plan with no cells, and each cell's draws.
struct Plan {
    file: PathBuf,
    poses: PathBuf,
    bare: Value,
    cells: Vec<(String, gp_theme_records::picture::Draws)>,
    /// Whether every cell is to be held by a picture: the plan had cells
    /// and none of them failed to split.
    whole: bool,
    /// The cells whose records became picture records with their draws.
    held: std::collections::BTreeSet<String>,
}

/// Each `sheets/sheets.json` beside a `poses` folder under `dirs` whose
/// cells are still in the file. One that can't be split is named in
/// `refused` and left whole.
fn sheet_plans(dirs: &[PathBuf], refused: &mut Vec<Value>, games: &Path) -> Vec<Plan> {
    let mut out = Vec::new();
    let mut todo: Vec<PathBuf> = dirs.to_vec();
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if !p.is_dir() || name.starts_with('.') {
                continue;
            }
            if name == "poses" {
                let file = d.join("sheets").join(gp_theme_records::sheets::FILE);
                let Some(v) = fs::read_to_string(&file)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                else {
                    continue;
                };
                if gp_theme_records::sheets::cells_from_draws(&v) {
                    continue;
                }
                match gp_theme_records::sheets::split(&v) {
                    Ok((bare, cells)) => out.push(Plan {
                        file,
                        poses: p.clone(),
                        bare,
                        whole: !cells.is_empty(),
                        cells,
                        held: std::collections::BTreeSet::new(),
                    }),
                    Err(why) => refused.push(json!({"file": shown(&file, games), "why": why})),
                }
            } else if !matches!(
                name.as_str(),
                "target" | "__pycache__" | "node_modules" | "kept"
            ) {
                todo.push(p);
            }
        }
    }
    out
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
    // Records from before the format line that read as their kind's
    // first format (a ledger's; GitHub issue 289): listed, no failure.
    let mut first: Vec<String> = Vec::new();
    for (f, kind) in &files {
        let found = match fs::read_to_string(f) {
            Ok(t) => record_format::survey(*kind, &t),
            Err(e) => {
                bad.push(json!({"file": shown(f, &games), "kind": kind.name(), "refused": [e.to_string()]}));
                continue;
            }
        };
        if !found.first.is_empty() {
            first.push(format!(
                "{}: {} record(s) with no format line, read as {}",
                shown(f, &games),
                found.first.len(),
                kind.line_of(1)
            ));
        }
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
    if !first.is_empty() {
        let _ = write!(
            text,
            "\nRecords from before the format line, read as their kind's first format:"
        );
        for l in &first {
            let _ = write!(text, "\n  {l}");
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
        json: json!({"game": a.game, "theme": a.theme, "files": files.len(), "without": bad, "unreadable": unreadable, "first": first}),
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
            "format = \"gp-element 2\"\nid = \"keg\"\n",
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

    /// GitHub issue 276: a source's kept enhance options with whole paths
    /// are listed on a dry run and, with --write, written with the home as
    /// `$GP_HOME` and the game from the source; then nothing is left.
    #[test]
    fn a_sources_enhance_options_are_written_in_the_home_form() {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: crate::theme_generate::GenerateArgs,
        }
        let d = checkout();
        let top = fs::canonicalize(d.path()).unwrap();
        let home = top.join("home");
        let sheets = home.join("work/theme-runs/hop/moss/sheets");
        fs::create_dir_all(&sheets).unwrap();
        let game = top.join("hop");
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.to_str().unwrap(),
            "--style",
            "paper",
            "--enhance",
        ])
        .a;
        a.sheets = Some(sheets.clone());
        let f = game.join("themes/moss-src/pose-run/poses/enhance.json");
        let was = serde_json::to_string_pretty(&a).unwrap();
        fs::write(&f, &was).unwrap();
        let paths = crate::test_paths(&home);

        let dry = migrate(&args(d.path(), false), &paths).unwrap();
        assert!(
            dry.text.contains(
                "would change hop/themes/moss-src/pose-run/poses/enhance.json: names the home"
            ),
            "{}",
            dry.text
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), was);

        let out = migrate(&args(d.path(), true), &paths).unwrap();
        assert_eq!(out.exit, 0, "{}", out.text);
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["sheets"], "$GP_HOME/work/theme-runs/hop/moss/sheets");
        assert_eq!(v["game"], "../..");
        let back = crate::theme_pose_editor::enhance_args_in(
            &game.join("themes/moss-src/pose-run"),
            Some(&home),
        )
        .unwrap();
        assert_eq!(back.sheets, Some(sheets));
        assert_eq!(back.game, game);

        let again = migrate(&args(d.path(), false), &paths).unwrap();
        assert!(!again.text.contains("enhance.json"), "{}", again.text);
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
        // The pose became the picture record (GitHub issue 206).
        let pose = fs::read_to_string(src.join("pose-run/poses/A01.toml")).unwrap();
        assert!(
            pose.starts_with("format = \"gp-pose 2\"\nid = \"A01\"\n"),
            "{pose}"
        );
        assert_eq!(
            gp_theme_records::picture::read_pose(&pose)
                .unwrap()
                .unwrap()
                .cell,
            "A01"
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
    fn the_sheets_cells_move_to_the_pictures_draws_and_read_back_the_same() {
        let d = checkout();
        let run = d.path().join("hop/themes/moss-src/pose-run");
        fs::create_dir_all(run.join("sheets")).unwrap();
        let plan = json!({"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
            {"cell": "A01", "slot": "entity.player", "pictures": ["sprite-hop-01"], "frames": []},
            {"cell": "A02", "slot": "entity.player", "parts": [{"at": [0, 0], "picture": "sprite-hop-02"}], "frames": [3]}
        ]}]});
        let file = run.join("sheets/sheets.json");
        fs::write(&file, plan.to_string()).unwrap();
        let dry = migrate(&args(d.path(), false), &crate::test_paths(d.path())).unwrap();
        assert_eq!(
            dry.json["pictures_added"].as_array().unwrap().len(),
            1,
            "{}",
            dry.text
        );
        assert!(!run.join("poses/A02.toml").exists());
        let out = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(out.exit, 0, "{}", out.text);
        let bare: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert!(bare["sheets"][0].get("cells").is_none(), "{bare}");
        assert_eq!(gp_theme_records::sheets::read(&file).unwrap(), plan);
        // A02 has only its draws: no pose yet.
        let a02 = fs::read_to_string(run.join("poses/A02.toml")).unwrap();
        assert_eq!(gp_theme_records::picture::read_pose(&a02).unwrap(), None);
    }

    /// GitHub issue 289: a run ledger's lines with no format line read as
    /// gp-ledger 1 and are listed so, and the check passes; a line of a
    /// newer format still fails it.
    #[test]
    fn a_ledgers_old_lines_read_as_the_first_format_and_a_newer_one_fails() {
        let d = checkout();
        migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        let ledger = d.path().join("hop/themes/moss-src/pose-run/ledger.jsonl");
        fs::write(
            &ledger,
            "{\"event\":\"submitting\"}\n{\"event\":\"downloaded\"}\n{\"format\":\"gp-ledger 1\",\"event\":\"ended\"}\n",
        )
        .unwrap();
        let check = formats_of(d.path());
        assert_eq!(check.exit, 0, "{}", check.text);
        assert_eq!(
            check.json["first"],
            json!([
                "hop/themes/moss-src/pose-run/ledger.jsonl: 2 record(s) with no format line, read as gp-ledger 1"
            ]),
            "{}",
            check.text
        );
        assert!(
            check
                .text
                .contains("\nRecords from before the format line, read as their kind's first format:\n  hop/themes/moss-src/pose-run/ledger.jsonl: 2 record(s)"),
            "{}",
            check.text
        );
        let mut t = fs::read_to_string(&ledger).unwrap();
        t.push_str("{\"format\":\"gp-ledger 2\",\"event\":\"ended\"}\n");
        fs::write(&ledger, t).unwrap();
        let check = formats_of(d.path());
        assert_eq!(check.exit, 1, "{}", check.text);
        assert!(check.text.contains("\"gp-ledger 2\""), "{}", check.text);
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

    /// GitHub issue 281: a run with one record at version 2 already and
    /// one at version 1 migrates the plan whole, the version 2 record
    /// given its cell's draws, and a second --write changes nothing and
    /// exits 0.
    #[test]
    fn a_record_at_version_2_already_holds_its_cell() {
        let d = checkout();
        let run = d.path().join("hop/themes/moss-src/pose-run");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("poses/A02.toml"),
            "format = \"gp-pose 2\"\nid = \"A02\"\n",
        )
        .unwrap();
        let plan = json!({"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
            {"cell": "A01", "slot": "entity.player", "pictures": ["sprite-hop-01"], "frames": []},
            {"cell": "A02", "slot": "entity.player", "pictures": ["sprite-hop-02"], "frames": [3]}
        ]}]});
        let file = run.join("sheets/sheets.json");
        fs::write(&file, plan.to_string()).unwrap();
        let out = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(out.exit, 0, "{}", out.text);
        assert_eq!(out.json["refused"], json!([]), "{}", out.text);
        assert_eq!(out.json["sheets_plans"].as_array().unwrap().len(), 1);
        let bare: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert!(bare["sheets"][0].get("cells").is_none(), "{bare}");
        assert_eq!(gp_theme_records::sheets::read(&file).unwrap(), plan);
        let a02 = fs::read_to_string(run.join("poses/A02.toml")).unwrap();
        let p = gp_theme_records::picture::read_pose_text(&a02).unwrap();
        assert!(p.draws.is_some(), "{a02}");
        let again = migrate(&args(d.path(), true), &crate::test_paths(d.path())).unwrap();
        assert_eq!(again.exit, 0, "{}", again.text);
        assert_eq!(again.json["changed"], json!([]), "{}", again.text);
        assert_eq!(again.json["pictures_added"], json!([]), "{}", again.text);
        assert_eq!(fs::read_to_string(run.join("poses/A02.toml")).unwrap(), a02);
    }
}
