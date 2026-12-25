//! The stages a landing changed, held to `gp level verify` (GitHub issue
//! 395; docs/landing.md, "The stages a landing changed"). A stage found
//! unfinishable fails the landing's check. One the command refuses, or
//! says is NOT CHECKED, fails nothing and is named in the landing's note,
//! as is one that can be finished and breaks a rule of its level kit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use gp_assets::authored::AUTHORED_FILE;
use serde_json::Value;

use crate::git::git;

/// The folders of a game that hold its stages' data as text, a file an asset.
const DATA_DIRS: [&str; 2] = [crate::level_edit::LEVEL_DATA, "assets"];

/// What `gp level verify` found of one stage, for a landing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Found {
    /// It can be finished; words when something else is off.
    Finished(Option<String>),
    /// It was played and can't be finished.
    Unfinishable(String),
    /// It was refused, or nothing could play it to its end.
    Unchecked(String),
}

/// True for a file, relative to its game's folder, that a stage is read from.
fn is_stage_file(rel: &str) -> bool {
    gp_model::parts::is_model_file(rel)
        || rel == AUTHORED_FILE
        || (Path::new(rel).extension().is_some_and(|e| e == "toml")
            && DATA_DIRS
                .iter()
                .any(|d| Path::new(rel).parent() == Some(Path::new(d))))
}

/// The game's files a stage is read from, by name, each with its text.
type Files = BTreeMap<String, String>;

/// The stages of the game in `dir` (in a git checkout) that differ from the
/// commit `from`, by name: those whose own table in the model changed (its
/// words and how it is drawn aside), and those whose data did, wherever the
/// game keeps it.
pub(crate) fn changed(dir: &Path, from: &str) -> Result<Vec<String>> {
    let lines = |args: &[&str]| -> Result<Vec<String>> {
        Ok(git(dir, args)?
            .lines()
            .filter(|l| is_stage_file(l))
            .map(str::to_owned)
            .collect())
    };
    if lines(&["diff", "--name-only", "--relative", from, "--", "."])?.is_empty() {
        return Ok(Vec::new());
    }
    let mut was = Files::new();
    for f in lines(&["ls-tree", "-r", "--name-only", from, "--", "."])? {
        let text = git(dir, &["show", &format!("{from}:./{f}")])?;
        was.insert(f, text);
    }
    let mut now = Files::new();
    for f in lines(&["ls-files", "--", "."])? {
        // A file taken away and not yet committed is not there.
        if let Ok(text) = std::fs::read_to_string(dir.join(&f)) {
            now.insert(f, text);
        }
    }
    Ok(differ(&was, &now))
}

/// The stages of `now` that aren't the same in `was`.
fn differ(was: &Files, now: &Files) -> Vec<String> {
    let (was, now) = (Stages::of(was), Stages::of(now));
    now.levels()
        .filter(|l| was.stage(l) != now.stage(l))
        .map(str::to_owned)
        .collect()
}

/// A game's stages as data: its model, and its assets by name.
struct Stages {
    model: toml::Table,
    assets: BTreeMap<String, toml::Value>,
}

impl Stages {
    fn of(files: &Files) -> Self {
        // The model's files are one document (gp_model::parts), model.toml
        // first, which is the map's order. Text that doesn't parse has no
        // stages: `gp validate` has said so.
        let text: Vec<&str> = files
            .iter()
            .filter(|(f, _)| gp_model::parts::is_model_file(f))
            .map(|(_, t)| t.as_str())
            .collect();
        let mut assets = BTreeMap::new();
        for (f, text) in files {
            let Ok(mut t) = text.parse::<toml::Table>() else {
                continue;
            };
            if f == AUTHORED_FILE {
                for a in t
                    .get("asset")
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(n) = a.get("name").and_then(toml::Value::as_str) {
                        assets.insert(n.to_owned(), a.clone());
                    }
                }
            } else if DATA_DIRS.iter().any(|d| f.starts_with(&format!("{d}/")))
                && let Some(n) = t.remove("asset").as_ref().and_then(toml::Value::as_str)
            {
                assets.insert(n.to_owned(), toml::Value::Table(t));
            }
        }
        Stages {
            model: text.join("\n").parse().unwrap_or_default(),
            assets,
        }
    }

    fn levels(&self) -> impl Iterator<Item = &str> {
        self.model
            .get("levels")
            .and_then(toml::Value::as_table)
            .into_iter()
            .flat_map(|t| t.keys().map(String::as_str))
    }

    /// The stage's own table, and each asset it reads: those the slots it
    /// names are filled from, and those they name (a grid's metatiles).
    /// None for a stage that isn't there.
    fn stage(&self, level: &str) -> Option<(toml::Table, BTreeMap<&str, &toml::Value>)> {
        let mut own = self.model.get("levels")?.get(level)?.as_table()?.clone();
        for words in ["description", "present"] {
            own.remove(words);
        }
        let mut names = BTreeSet::new();
        for v in own.values() {
            strings(v, &mut names);
        }
        // A slot is named alone or with its column (`climb.byte`).
        let mut todo: Vec<&str> = names
            .iter()
            .filter_map(|n| {
                let slot = n.split('.').next().unwrap_or(n);
                self.model
                    .get("assets")?
                    .get(slot)?
                    .get("from")?
                    .get("asset")?
                    .as_str()
            })
            .collect();
        let mut read = BTreeMap::new();
        while let Some(n) = todo.pop() {
            let Some((name, a)) = self.assets.get_key_value(n) else {
                continue;
            };
            if read.insert(name.as_str(), a).is_none()
                && let Some(m) = a.get("metatiles").and_then(toml::Value::as_str)
            {
                todo.push(m);
            }
        }
        Some((own, read))
    }
}

/// Every string in `v`.
fn strings(v: &toml::Value, out: &mut BTreeSet<String>) {
    match v {
        toml::Value::String(s) => {
            out.insert(s.clone());
        }
        toml::Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        toml::Value::Table(t) => t.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// What a run of `gp level verify --json` found, from what it printed: its
/// record on `stdout`, or its refusal on `stderr`.
pub(crate) fn found(stdout: &str, stderr: &str) -> Found {
    let j: Value = serde_json::from_str(stdout).unwrap_or(Value::Null);
    let f = &j["finished"];
    match f["finished"].as_bool() {
        None => Found::Unchecked(match f["why"].as_str() {
            Some(why) => format!("NOT CHECKED whether it can be finished: {why}"),
            None => {
                let said = stderr
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("it said nothing");
                format!("refused: {}", said.strip_prefix("gp: ").unwrap_or(said))
            }
        }),
        Some(false) => Found::Unfinishable(
            f["said"]
                .as_str()
                .unwrap_or("it could NOT be finished")
                .to_owned(),
        ),
        Some(true) => {
            let mut off: Vec<String> = j["breaks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| {
                    Some(format!(
                        "BROKEN {}: {}",
                        b["rule"].as_str()?,
                        b["said"].as_str()?
                    ))
                })
                .collect();
            if j["original"]["apart"] == false {
                off.extend(j["original"]["said"].as_str().map(str::to_owned));
            }
            Found::Finished((!off.is_empty()).then(|| {
                format!(
                    "it can be finished, and gp level verify says: {}",
                    off.join("; ")
                )
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use gp_evidence::Paths;
    use std::path::PathBuf;

    use super::*;

    fn template(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../templates")
            .join(name)
    }

    /// The text files of the template `name` that a stage is read from.
    fn files(name: &str) -> Files {
        let dir = template(name);
        let mut out = Files::new();
        for d in ["", crate::level_edit::LEVEL_DATA] {
            for e in std::fs::read_dir(dir.join(d)).into_iter().flatten() {
                let p = e.unwrap().path();
                let rel = p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned();
                if is_stage_file(&rel) {
                    out.insert(rel, std::fs::read_to_string(&p).unwrap());
                }
            }
        }
        out
    }

    /// `files` with the first `a` of `file` as `b`.
    fn with(files: &Files, file: &str, a: &str, b: &str) -> Files {
        let mut out = files.clone();
        let t = out.get_mut(file).unwrap();
        assert!(t.contains(a), "{file} has no {a:?}");
        *t = t.replacen(a, b, 1);
        out
    }

    /// A stage changed when its own table did or data it reads did, and by
    /// no other stage's change, a comment, its words or a rule of the game.
    #[test]
    fn the_stages_changed_are_those_whose_table_or_data_did() {
        let was = files("swing-state");
        assert_eq!(was.len(), 2, "{:?}", was.keys());
        let all = ["debate_stage", "election_night", "town_hall"];
        let none: [&str; 0] = [];
        assert_eq!(differ(&was, &was), none);
        let model = |a: &str, b: &str| differ(&was, &with(&was, "model.toml", a, b));
        assert_eq!(model("x = 964", "x = 960"), ["debate_stage"]);
        assert_eq!(model("The debate: two", "The debate, two"), none);
        assert_eq!(
            model("[levels.debate_stage]", "# hm\n[levels.debate_stage]"),
            none
        );
        let data = |a: &str, b: &str| differ(&was, &with(&was, AUTHORED_FILE, a, b));
        assert_eq!(data("[[384, 448]]", "[[384, 440]]"), ["town_hall"]);
        assert_eq!(
            data("[0x0F, 0x01, 0x11, 0x30]", "[0x0F, 0x01, 0x11, 0x31]"),
            none
        );
        // What a cell of every grid is.
        assert_eq!(
            data("0x0D, 0x0E], solid = 1", "0x0D, 0x0E], solid = 0"),
            all
        );
        // A new stage is changed; a game with no model before is all new.
        assert_eq!(differ(&Files::new(), &was), all);
        // Data in files of its own.
        let was = files("mosshop");
        let now = with(
            &was,
            "level-data/level.toml",
            "MMMMMMMMMMMM..",
            "MMMMMMMMMMM...",
        );
        assert_eq!(differ(&was, &now), ["main"]);
        let now = with(&was, "level-data/level.toml", "# A level", "# The level");
        assert_eq!(differ(&was, &now), none);
    }

    /// A game made up from the Moss Hop template: its stage `main` broken
    /// by a pit no jump clears, and `loft`, which has no goal, so nothing
    /// can play it to its end. The landing that brought both fails for
    /// `main` alone and names `loft`; with the pit mended it passes, and a
    /// change to no stage verifies none.
    #[cfg(unix)]
    #[test]
    fn a_landing_fails_for_a_stage_that_cant_be_finished_alone() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let games = t.path().join("games");
        let dir = games.join("my_hop");
        let put = |files: &Files| {
            for (f, text) in files {
                let p = dir.join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, text).unwrap();
            }
        };
        let was = files("mosshop");
        put(&was);
        std::fs::create_dir_all(dir.join("level-kit")).unwrap();
        for f in ["template.toml", "level-kit/rules.toml"] {
            std::fs::copy(template("mosshop").join(f), dir.join(f)).unwrap();
        }
        let g = |args: &[&str]| git(&games, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "user.email", "t@example.org"]);
        let commit = || {
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", "a change"]);
            g(&["rev-parse", "HEAD"])
        };
        let start = commit();

        let mut now = was.clone();
        let mut model: toml::Table = was["model.toml"].parse().unwrap();
        let levels = model["levels"].as_table_mut().unwrap();
        let mut loft = levels["main"].as_table().unwrap().clone();
        loft.remove("goal");
        levels.insert("loft".into(), loft.into());
        model["model"]
            .as_table_mut()
            .unwrap()
            .insert("start_level".into(), "main".into());
        now.insert("model.toml".into(), toml::to_string(&model).unwrap());
        let level = now.get_mut("level-data/level.toml").unwrap();
        *level = level
            .replace("MMMMMMMMMMMM..MM", "MMMMMMMMM.......")
            .replace("SSSSSSSSSSSS..SS", "SSSSSSSSS.......");
        put(&now);
        let broke = commit();

        // The gp the landing runs: gp level verify's own answers, each kept
        // beside it, and a yes from every other check.
        let home = t.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let verify = |level: &str| {
            let (out, err) =
                match crate::level_edit::verify_cmd(&dir, Some(level), 1, 600, None, &paths) {
                    Ok(o) => (o.json.to_string(), String::new()),
                    Err(e) => (String::new(), format!("gp: {e:#}")),
                };
            std::fs::write(t.path().join(format!("{level}.out")), out).unwrap();
            std::fs::write(t.path().join(format!("{level}.err")), err).unwrap();
        };
        let gp = t.path().join("gp");
        std::fs::write(
            &gp,
            format!(
                "#!/bin/sh\ncd '{}'\n[ \"$1\" = level ] || exit 0\necho \"$5\" >> ran\ncat \"$5.err\" >&2\ncat \"$5.out\"\nexit 1\n",
                t.path().display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&gp, std::fs::Permissions::from_mode(0o755)).unwrap();
        let check = |from: &str| {
            crate::land::play_check(&gp, &t.path().join("home"), &games, "my_hop", from)
        };

        verify("main");
        verify("loft");
        let c = check(&start);
        assert!(c.fell, "{c:?}");
        assert_eq!(c.ran, ["gp validate", "gp level verify --level main"]);
        assert!(
            c.lines
                .last()
                .unwrap()
                .starts_with("stage main: it could NOT be finished"),
            "{c:?}"
        );
        assert_eq!(c.notes.len(), 1, "{c:?}");
        assert!(
            c.notes[0].starts_with(
                "stage loft: NOT CHECKED whether it can be finished: level loft has no goal"
            ),
            "{c:?}"
        );

        // The pit mended: both stages read the grid, so both are checked.
        let mut mended = now.clone();
        mended.insert(
            "level-data/level.toml".into(),
            was["level-data/level.toml"].clone(),
        );
        put(&mended);
        let fixed = commit();
        verify("main");
        let c = check(&broke);
        assert!(!c.fell, "{c:?}");
        assert_eq!(c.ran, ["gp validate", "gp level verify --level main"]);
        assert_eq!(c.notes.len(), 1, "{c:?}");

        // A game with no level kit is refused: named, and no failure.
        std::fs::remove_file(dir.join("level-kit/rules.toml")).unwrap();
        verify("main");
        let c = check(&broke);
        assert!(!c.fell, "{c:?}");
        assert_eq!(c.ran, ["gp validate"]);
        assert!(
            c.notes[1].starts_with("stage main: refused: my_hop has no level kit"),
            "{c:?}"
        );

        // A landing that changed no stage verifies none.
        std::fs::remove_file(t.path().join("ran")).unwrap();
        std::fs::write(dir.join("notes.md"), "x\n").unwrap();
        commit();
        let c = check(&fixed);
        assert_eq!((c.fell, c.notes), (false, Vec::new()));
        assert!(!t.path().join("ran").exists());
    }
}
