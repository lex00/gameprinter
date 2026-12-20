//! `gp theme migrate` (GitHub issue 205): the format line of a game's and
//! a theme's record files (gp_theme::record_format).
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
//! `migrate GAME THEME --data SET` goes on to format v1 (GitHub issue
//! 298; decision 7 of the format issue 278): the theme's verdicts go to
//! its one store (`gp theme verdict migrate`), and each version 1 actor
//! becomes a version 2 actor, with the board's names it held (its
//! sprites, its shares, its figures' anchors and the sprites their
//! inputs look for) in its body of the game's data layer,
//! `GAME/data/SET.toml`. Each structured line of the actor's blocks
//! becomes a pose or an entry of one (gp-theme-records' `blocks`; GitHub
//! issue 305): `pic`, `timed`, `also`, `#+ with`, `#+ when`, `#+
//! recolor`, the made-from facts `cell`, `fit` and `placed`, the fit's
//! facts `kept`, `not placed` and `placed ... with` (GitHub issue 307),
//! the frame checks and the notes above them. Each line no record says is listed
//! by its record and why, and written nowhere. The build plan then names
//! the data layer, and each moved actor's first entry becomes its `poses`
//! entry. Every block of a room's copied lines is listed as not moved,
//! with its record and its line count, and the room's record is left as
//! it is.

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
    /// Go on to format v1: move the verdicts to their one store and each
    /// version 1 actor to version 2, the board's names it held going to
    /// its body in GAME/data/SET.toml and its structured lines to poses.
    /// What no record says is listed and not moved. Example: --data first
    #[arg(long, value_name = "SET")]
    pub data: Option<String>,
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
    let v1 = match &a.data {
        Some(set) => {
            let (j, t) = format_v1(a, set, &games, &paths.home)?;
            text.push_str(&t);
            j
        }
        None => Value::Null,
    };
    Ok(Outcome {
        json: json!({
            "format_v1": v1,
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

/// The step to format v1 (`--data SET`): the verdicts to their store, the
/// version 1 actors to version 2 with their board's names in the data
/// layer, and the copied blocks listed.
fn format_v1(a: &MigrateArgs, set: &str, games: &Path, home: &Path) -> Result<(Value, String)> {
    use gp_theme_records::{actor, data, room};
    let game = games.join(&a.game);
    let src = game.join("themes").join(format!("{}-src", a.theme));
    if !src.is_dir() {
        bail!(
            "{} is not there: a theme's actors are in its source folder",
            src.display()
        );
    }
    let mut text = format!("To format v1, the data layer {set}:\n");
    let run = gp_mcp::pose::run_dir(home, &a.game, &a.theme);
    let verdicts = crate::theme_verdict::migrate(&src, &run, a.write)?;
    for l in verdicts.text.lines() {
        let _ = writeln!(text, "  {l}");
    }

    let (actors, bad) = actor::read_all(&src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    let (rooms, bad) = room::read_all(&src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    let file = data::path(&game, set);
    let mut layer = if file.exists() {
        data::read(&game, set).map_err(anyhow::Error::msg)?
    } else {
        data::Data {
            set: set.to_owned(),
            ..data::Data::default()
        }
    };
    let (mut moved, mut left) = (Vec::new(), Vec::new());
    let mut lines_left: Vec<gp_theme_records::blocks::Left> = Vec::new();
    let had = actors.iter().filter(|x| x.version() >= 2).count();
    // Each version 1 actor with its blocks read into poses (GitHub issue
    // 305), its body with its poses in the data layer.
    let all = gp_theme_records::blocks::move_actors(&actors, &mut layer, &src);
    for m in &all {
        if a.write {
            actor::write(&src, &m.actor).map_err(anyhow::Error::msg)?;
        }
        let _ = writeln!(
            text,
            "  actors/{}: {} version 2, the body {}; {} of the board's names {} to the data layer; {} poses, {} lines of its blocks moved, {} not",
            m.actor.name,
            if a.write { "is now" } else { "would become" },
            m.body.name,
            m.names,
            if a.write { "went" } else { "would go" },
            m.actor.poses.len(),
            m.converted,
            m.left.len(),
        );
        moved.push(json!({
            "actor": m.actor.name,
            "body": m.body.name,
            "names": m.names,
            "poses": m.actor.poses.len(),
            "lines_moved": m.converted,
            "lines_left": m.left.len(),
        }));
        lines_left.extend(m.left.iter().cloned());
    }
    for r in &rooms {
        left.extend(data::left_of_room(r));
    }
    if !moved.is_empty() && a.write {
        data::write(&game, &layer).map_err(anyhow::Error::msg)?;
    }
    // The build plan: the data layer named, each moved actor's entries its
    // poses' (GitHub issue 305).
    let mut settings = gp_theme_records::theme::read(&src).map_err(anyhow::Error::msg)?;
    let mut plan_json = Value::Null;
    if !all.is_empty() && settings.build.has(gp_theme_records::build::Stream::Art) {
        let dropped = gp_theme_records::blocks::rewrite_plan(&mut settings.build, set, &all);
        if a.write {
            gp_theme_records::theme::write(&src, &settings).map_err(anyhow::Error::msg)?;
        }
        let _ = writeln!(
            text,
            "  theme.toml: [build] {} the data layer {set} and each moved actor's poses; {} entries of actors with no poses or placed before {} dropped",
            if a.write { "names" } else { "would name" },
            dropped.len(),
            if a.write { "were" } else { "would be" },
        );
        for d in &dropped {
            let _ = writeln!(text, "    dropped {d}");
        }
        plan_json = json!({"data": set, "dropped": dropped});
    }
    let _ = writeln!(
        text,
        "  {} actors {} version 2 ({had} had it); their bodies {} {}",
        moved.len(),
        if a.write { "moved to" } else { "would move to" },
        if a.write { "are in" } else { "would be in" },
        shown(&file, games),
    );
    if !lines_left.is_empty() {
        let _ = writeln!(
            text,
            "Not moved: {} lines of the actors' blocks no record says. Nothing of them is written:",
            lines_left.len()
        );
        for l in &lines_left {
            let _ = writeln!(
                text,
                "  not moved {} [[{}]]: {} ({})",
                l.record, l.block, l.line, l.why
            );
        }
    }
    let lines: usize = left.iter().map(|l| l.lines).sum();
    let _ = writeln!(
        text,
        "Not moved: {} blocks of the rooms' copied lines, {lines} lines. Nothing of them is written; the rooms are written anew as pieces.",
        left.len()
    );
    for l in &left {
        let _ = writeln!(
            text,
            "  not moved {}: [[{}]] block {}, {} lines",
            l.record, l.block, l.index, l.lines
        );
    }
    if !a.write && !moved.is_empty() {
        text.push_str(
            "Nothing written: with --write each actor above is rewritten with its poses and without its blocks, which stay only in git's history.\n",
        );
    }
    Ok((
        json!({
            "data": shown(&file, games),
            "verdicts": verdicts.json,
            "actors": moved,
            "had_it": had,
            "not_moved": left,
            "not_moved_lines": lines,
            "lines_not_moved": lines_left,
            "plan": plan_json,
        }),
        text,
    ))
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
            data: None,
        }
    }

    /// GitHub issues 298 and 305: with `--data`, a version 1 actor becomes
    /// a version 2 actor with the board's names in the game's data layer
    /// and its structured lines as poses; a line no record says and every
    /// block of a room's copied lines is listed and written nowhere; the
    /// build plan names the data layer and the actor's poses; a dry run
    /// writes nothing; and the theme then builds the same art.txt.
    #[test]
    fn the_step_to_format_v1_moves_actors_and_lists_the_copied_blocks() {
        use gp_theme_records::{actor, data};
        let d = checkout();
        let src = d.path().join("hop/themes/moss-src");
        fs::create_dir_all(src.join("actors")).unwrap();
        fs::create_dir_all(src.join("rooms")).unwrap();
        let porter = "format = \"gp-actor 1\"\nname = \"porter\"\nsprites = [\"walk-1@0\"]\n\n\
            [[figure]]\nname = \"porter-body\"\nanchors = [\"walk-1@0\"]\n\n\
            [[art]]\nlines = \"\"\"\n# the porter\npic walk-1@0 art/porter.png 16 24 0 0\n\
            timed walk-1@0 4\"\"\"\n";
        let hall = "format = \"gp-room 1\"\nname = \"hall\"\n\n[[art]]\n\
            lines = \"\"\"\n#+ room hall sets=a\n#+ room_at hall door 0 0\n\
            #+ room_front hall 0 0 8 8\"\"\"\n";
        let settings = "format = \"gp-theme 1\"\n\n[build]\n\
            art_order = \"\"\"\ntheme\nactor porter\nfigure porter-body\nactor porter\n\"\"\"\n\n\
            [[build.art]]\nlines = \"gp-art 1\"\n";
        fs::write(src.join("actors/porter.toml"), porter).unwrap();
        fs::write(src.join("rooms/hall.toml"), hall).unwrap();
        fs::write(src.join("theme.toml"), settings).unwrap();
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let before = actor::art_lines(&actor::read_all(&src).0);

        let mut a = args(d.path(), false);
        a.data = Some("first".into());
        let dry = migrate(&a, &paths).unwrap();
        for want in [
            "actors/porter: would become version 2",
            "1 poses, 2 lines of its blocks moved, 1 not",
            "not moved actors/porter [[art]]: timed walk-1@0 4 (a `timed` line it can't read)",
            "not moved rooms/hall: [[art]] block 1, 3 lines",
            "Not moved: 1 blocks of the rooms' copied lines, 3 lines",
            "theme.toml: [build] would name the data layer first",
            "dropped art_order entry 4: actor porter",
        ] {
            assert!(dry.text.contains(want), "{want}: {}", dry.text);
        }
        assert_eq!(
            fs::read_to_string(src.join("actors/porter.toml")).unwrap(),
            porter
        );
        assert_eq!(
            fs::read_to_string(src.join("theme.toml")).unwrap(),
            settings
        );
        assert!(!d.path().join("hop/data").exists());

        a.write = true;
        a.dry_run = false;
        let done = migrate(&a, &paths).unwrap();
        assert_eq!(done.json["format_v1"]["actors"][0]["names"], 2);
        assert_eq!(done.json["format_v1"]["actors"][0]["poses"], 1);
        assert_eq!(done.json["format_v1"]["not_moved_lines"], 3);
        let now = fs::read_to_string(src.join("actors/porter.toml")).unwrap();
        assert!(now.starts_with("format = \"gp-actor 2\""), "{now}");
        assert!(now.contains("art = \"art/porter.png\""), "{now}");
        assert!(now.contains("note = \"the porter\""), "{now}");
        let layer = fs::read_to_string(d.path().join("hop/data/first.toml")).unwrap();
        // No name of the board's is left on the actor, and no line not
        // moved is written anywhere.
        for gone in ["pic walk", "timed", "walk-1@0"] {
            assert!(!now.contains(gone), "{gone} in {now}");
        }
        for gone in ["pic walk", "timed", "room_front"] {
            assert!(!layer.contains(gone), "{gone} in {layer}");
        }
        assert!(layer.contains("builds = [\"walk-1@0\"]"), "{layer}");
        let plan = gp_theme_records::theme::read(&src).unwrap().build;
        assert_eq!(plan.data, "first");
        assert_eq!(plan.art_order, "theme\nposes porter\nfigure porter-body\n");
        // The room's record is as it was.
        assert_eq!(
            fs::read_to_string(src.join("rooms/hall.toml")).unwrap(),
            hall
        );
        // The lines made from the actor's data are what they were.
        let mut back = actor::read_all(&src).0;
        assert!(data::board_names(&back, &[]).is_empty());
        data::join(
            &mut back,
            &data::read(&d.path().join("hop"), "first").unwrap(),
        );
        assert_eq!(actor::art_lines(&back), before);
        // The theme builds from the records: its art.txt is the moved
        // lines, the figure's, and the room's block, which no entry places.
        let l = crate::theme_build::load(&src).unwrap();
        let art = l
            .built(gp_theme_records::build::Stream::Art)
            .unwrap()
            .unwrap();
        assert_eq!(
            art,
            format!(
                "gp-art 1\n# the porter\npic walk-1@0 art/porter.png 16 24 0 0\n{}\n\
                 #+ room hall sets=a\n#+ room_at hall door 0 0\n#+ room_front hall 0 0 8 8\n",
                before.join("\n")
            )
        );
        // Again: nothing more to move.
        let again = migrate(&a, &paths).unwrap();
        assert!(
            again
                .text
                .contains("0 actors moved to version 2 (1 had it)"),
            "{}",
            again.text
        );
        assert_eq!(
            fs::read_to_string(src.join("actors/porter.toml")).unwrap(),
            now
        );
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
    }

    #[test]
    fn a_write_adds_the_line_and_then_nothing_is_left() {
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
