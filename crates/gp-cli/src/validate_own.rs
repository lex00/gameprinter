//! An original held to its contract against its own model baselines
//! (`MODEL/baselines/`), for `gp validate` (GitHub issue 328;
//! docs/validation.md, "An original's own baselines").
//!
//! An original has no run of an old game to be held to. What it has is the
//! runs it was recorded with, each a digest of every frame's state. Play is
//! exact in every game, so a run whose digest moved fails, with one way
//! out, which is the contract's: when every value that differs from the
//! game's last commit is `free`, the committed values are played, and a run
//! they still give is moved by free values alone and passes.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use gp_contract::{CONTRACT_FILE, Contract, Level};
use gp_evidence::Paths;
use gp_model::path::{self, Concrete};
use gp_model::{Model, parts};
use serde_json::{Value, json};

/// How many model baselines the folder holds.
pub(crate) fn count(dir: &Path) -> usize {
    std::fs::read_dir(dir.join(gp_interp::baseline::DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .count()
}

/// The baselines' result: whether they hold, how many don't, the lines that
/// say so, and the JSON.
pub(crate) struct Own {
    pub ok: bool,
    pub failed: usize,
    pub lines: Vec<String>,
    pub json: Value,
}

/// A value that differs from the last commit's, and what the contract holds
/// it to: `None` for a part of the model's header, which no rule names.
struct Moved {
    path: String,
    was: Option<String>,
    is: Option<String>,
    level: Option<Level>,
}

impl Moved {
    fn said(&self) -> String {
        let v = |v: &Option<String>| v.clone().unwrap_or_else(|| "nothing".into());
        format!(
            "{} {} -> {} ({})",
            self.path,
            v(&self.was),
            v(&self.is),
            self.level.map_or("the model's header", Level::name)
        )
    }
}

pub(crate) fn hold(
    dir: &Path,
    model: &Model,
    assets: Option<&Path>,
    module: Option<&Path>,
    paths: &Paths,
) -> Own {
    held(dir, model, assets, module, paths).unwrap_or_else(|e| Own {
        ok: false,
        failed: count(dir),
        lines: vec![format!("FAIL  its baselines couldn't be replayed: {e:#}")],
        json: json!({"ok": false, "error": format!("{e:#}")}),
    })
}

fn held(
    dir: &Path,
    model: &Model,
    assets: Option<&Path>,
    module: Option<&Path>,
    paths: &Paths,
) -> Result<Own> {
    let built = match module {
        None => crate::module::built_for(&paths.home, dir)?.map(|m| m.0),
        Some(_) => None,
    };
    let module = module.or(built.as_deref());
    let runs = replay(dir, assets, module, paths)?;
    let off = runs.iter().filter(|r| r["ok"] != true).count();
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    let mut why = String::new();
    let mut moved = Vec::new();
    let mut committed = BTreeMap::new();
    if off > 0 {
        let contract = match std::fs::read_to_string(dir.join(CONTRACT_FILE)) {
            Ok(t) => Some(Contract::parse(&t).with_context(|| CONTRACT_FILE.to_owned())?),
            Err(_) => None,
        };
        match (kept(dir), contract) {
            (_, None) => {
                why = format!(
                    "the game has no {CONTRACT_FILE}, so nothing of it is free and every run is held exactly"
                );
            }
            (Err(e), _) => {
                why = format!("its last committed values couldn't be read to compare with: {e:#}");
            }
            (Ok(was), Some(c)) => {
                moved = differ(&c, &was, model);
                let held: Vec<String> = moved
                    .iter()
                    .filter(|m| m.level != Some(Level::Free))
                    .map(Moved::said)
                    .collect();
                if moved.is_empty() {
                    why = "no value of the model differs from its last commit, so what moved it is hook code, the assets, gp, or a baseline that was never right".into();
                } else if held.is_empty() {
                    let t = tempfile::tempdir().context("making a folder for the last commit")?;
                    parts::write(t.path(), &was)?;
                    let to = t.path().join(gp_interp::baseline::DIR);
                    std::fs::create_dir(&to)?;
                    for e in std::fs::read_dir(dir.join(gp_interp::baseline::DIR))? {
                        let e = e?.path();
                        if let Some(n) = e.file_name().filter(|_| e.is_file()) {
                            std::fs::copy(&e, to.join(n))?;
                        }
                    }
                    for r in replay(t.path(), assets, module, paths)? {
                        committed.insert(name(&r), r["ok"] == true);
                    }
                    why = "every value that differs is free, but the committed values don't give this run either".into();
                } else {
                    why = format!(
                        "these values differ from its last commit and aren't free: {}",
                        held.join("; ")
                    );
                }
            }
        }
    }
    let mut failed = 0;
    for r in &runs {
        let n = name(r);
        let same = r["ok"] == true;
        let free = !same && committed.get(&n) == Some(&true);
        let ok = same || free;
        failed += usize::from(!ok);
        let level = r["level"].as_str().unwrap_or("?");
        let said = if same {
            "plays as recorded".to_owned()
        } else if free {
            format!(
                "moved by free values alone: {}",
                moved.iter().map(Moved::said).collect::<Vec<_>>().join("; ")
            )
        } else {
            let problems: Vec<&str> = r["problems"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            format!("{}. {why}", problems.join("; "))
        };
        lines.push(format!(
            "{}baseline {n} (from {level}): {said}",
            if ok { "ok    " } else { "FAIL  " }
        ));
        rows.push(json!({"baseline": n, "level": level, "ok": ok, "same": same, "said": said}));
    }
    if failed > 0 {
        lines.push(format!(
            "  A change to play that is meant is recorded again: gp interp baselines {} --write",
            dir.display()
        ));
    }
    let differs: Vec<Value> = moved
        .iter()
        .map(|m| json!({"path": m.path, "was": m.was, "is": m.is, "level": m.level.map(Level::name)}))
        .collect();
    Ok(Own {
        ok: failed == 0,
        failed,
        lines,
        json: json!({"ok": failed == 0, "runs": rows, "differs": differs}),
    })
}

/// `gp interp baselines`' rows for the model in `dir`.
fn replay(
    dir: &Path,
    assets: Option<&Path>,
    module: Option<&Path>,
    paths: &Paths,
) -> Result<Vec<Value>> {
    let o = crate::search::baselines_cmd(dir, assets, false, module, false, paths)?;
    Ok(o.json["baselines"].as_array().cloned().unwrap_or_default())
}

fn name(run: &Value) -> String {
    Path::new(run["baseline"].as_str().unwrap_or("?"))
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The model as `dir`'s git work tree last committed it.
fn kept(dir: &Path) -> Result<Model> {
    let git = |args: &[&str]| -> Result<String> {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .context("running git")?;
        if !o.status.success() {
            bail!("{}", String::from_utf8_lossy(&o.stderr).trim());
        }
        Ok(String::from_utf8(o.stdout)?)
    };
    let t = tempfile::tempdir()?;
    // Paths as ls-tree gives them from inside the folder: relative to it.
    for f in git(&["ls-tree", "-r", "--name-only", "HEAD", "."])?.lines() {
        if parts::is_model_file(f) {
            let to = t.path().join(f);
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&to, git(&["show", &format!("HEAD:./{f}")])?)?;
        }
    }
    if !parts::exists(t.path()) {
        bail!("its model isn't committed");
    }
    Ok(parts::read(t.path())?)
}

/// Every value that differs from `was` to `is`, with its level.
fn differ(c: &Contract, was: &Model, is: &Model) -> Vec<Moved> {
    let (a, b) = (was.to_tree(), is.to_tree());
    let facts = |t| -> BTreeMap<String, (Concrete, String)> {
        gp_model::facts(t)
            .into_iter()
            .map(|(p, v)| (path::display(&p), (p, v.to_string())))
            .collect()
    };
    let (fa, fb) = (facts(&a), facts(&b));
    let (ba, bb) = (c.bind(was), c.bind(is));
    let mut names: Vec<&String> = fa.keys().chain(fb.keys()).collect();
    names.sort();
    names.dedup();
    let mut out: Vec<Moved> = names
        .into_iter()
        .filter(|n| fa.get(*n).map(|f| &f.1) != fb.get(*n).map(|f| &f.1))
        .map(|n| {
            // A value taken away is only in the model that had it.
            let level = match (fb.get(n), fa.get(n)) {
                (Some((p, _)), _) => level_of(c, &bb, p),
                (None, Some((p, _))) => level_of(c, &ba, p),
                (None, None) => c.contract.default,
            };
            Moved {
                path: n.clone(),
                was: fa.get(n).map(|f| f.1.clone()),
                is: fb.get(n).map(|f| f.1.clone()),
                level: Some(level),
            }
        })
        .collect();
    // The header is no fact and no rule may name it: its words aside, a
    // change there is held.
    let head = |t: &toml::Value| {
        let mut h = t.get("model").cloned();
        if let Some(h) = h.as_mut().and_then(toml::Value::as_table_mut) {
            h.remove("title");
            h.remove("description");
        }
        h
    };
    if let (Some(x), Some(y)) = (head(&a), head(&b)) {
        for d in gp_model::diff::diff(&x, &y) {
            out.push(Moved {
                path: format!("model.{}", d.path()),
                was: None,
                is: Some("changed".into()),
                level: None,
            });
        }
    }
    out
}

/// The level a value is held to: `free` only when it is free as a whole, in
/// every aspect the contract names, and under every condition.
fn level_of(c: &Contract, b: &gp_contract::Bound<'_>, p: &Concrete) -> Level {
    let whole = b.resolve(p, None);
    if whole.level != Level::Free {
        return whole.level;
    }
    let aspects = c.rules.iter().filter_map(|r| r.aspect.as_deref()).map(Some);
    for r in std::iter::once(None)
        .chain(aspects)
        .map(|a| b.resolve(p, a))
    {
        let when = r.conditional.iter().map(|i| c.rules[*i].level);
        if let Some(l) = std::iter::once(r.level)
            .chain(when)
            .find(|l| *l != Level::Free)
        {
            return l;
        }
    }
    Level::Free
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git(dir: &Path, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    fn swap(file: &Path, from: &str, to: &str) {
        let t = fs::read_to_string(file).unwrap();
        assert!(t.contains(from), "{from} is in {}", file.display());
        fs::write(file, t.replacen(from, to, 1)).unwrap();
    }

    /// Badge In in a repo of its own, with its baselines as they ship: a
    /// value that moves a digest fails, a free one that moves it passes,
    /// and a free one beside a held one doesn't excuse
    /// it.
    #[test]
    fn an_original_is_held_to_its_contract_by_its_own_baselines() {
        crate::cli_host::install();
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/badge-in");
        let dir = t.path().join("badge-in");
        fs::create_dir_all(dir.join("baselines")).unwrap();
        for e in fs::read_dir(&from).unwrap().flatten() {
            if e.path().is_file() {
                fs::copy(e.path(), dir.join(e.file_name())).unwrap();
            }
        }
        parts::copy(&from, &dir).unwrap();
        for e in fs::read_dir(from.join("baselines")).unwrap().flatten() {
            fs::copy(e.path(), dir.join("baselines").join(e.file_name())).unwrap();
        }
        crate::template_build::build_cmd(&dir, None, false, &paths).unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "as it ships"]);

        let file = dir.join("model.toml");
        let ships = fs::read_to_string(&file).unwrap();
        let contract = fs::read_to_string(dir.join(CONTRACT_FILE)).unwrap();
        let held = || {
            let m = parts::read(&dir).unwrap();
            hold(&dir, &m, None, None, &paths)
        };
        let o = held();
        assert!(o.ok, "{}", o.lines.join("\n"));
        assert_eq!(o.json["runs"].as_array().unwrap().len(), 3);

        // A number the runs read, held by the contract: every run moves.
        let was = parts::read(&dir).unwrap();
        let mut m = was.to_tree();
        let speed = m["entities"]["associate"]["run"]["walk_speed"].to_string();
        let set = |m: &mut toml::Value, v: &str| {
            m["entities"]["associate"]["run"]["walk_speed"] = toml::Value::String(v.into());
            fs::write(&file, toml::to_string(m).unwrap()).unwrap();
        };
        set(&mut m, "1.25");
        assert_ne!(speed, "\"1.25\"");
        let o = held();
        assert!(!o.ok && o.failed > 0, "{}", o.lines.join("\n"));
        let said = o.lines.join("\n");
        assert!(
            said.contains("entities.associate.run.walk_speed") && said.contains("(metric)"),
            "{said}"
        );

        // The same number free: the runs move and pass, as moved by it alone.
        let free = "\n[[rule]]\npath = \"entities.associate.run\"\nlevel = \"free\"\n";
        fs::write(dir.join(CONTRACT_FILE), format!("{contract}{free}")).unwrap();
        let o = held();
        assert!(o.ok, "{}", o.lines.join("\n"));
        assert!(
            o.lines
                .iter()
                .any(|l| l.contains("moved by free values alone")),
            "{}",
            o.lines.join("\n")
        );

        // A held value changed beside it: the free one excuses nothing.
        let hitbox = m["entities"]["associate"]["hitbox"]["w"].clone();
        m["entities"]["associate"]["hitbox"]["w"] =
            toml::Value::Integer(hitbox.as_integer().unwrap() - 1);
        set(&mut m, "1.25");
        let o = held();
        assert!(!o.ok, "{}", o.lines.join("\n"));
        assert!(o.lines.join("\n").contains("entities.associate.hitbox.w"));

        // An aspect of it held: it isn't free.
        fs::write(&file, &ships).unwrap();
        let mut m = was.to_tree();
        set(&mut m, "1.25");
        let arc = "\n[[rule]]\npath = \"entities.associate.run\"\naspect = \"reach\"\nlevel = \"exact\"\n";
        fs::write(dir.join(CONTRACT_FILE), format!("{contract}{free}{arc}")).unwrap();
        assert!(!held().ok);

        // A baseline that was wrong before the change isn't excused by it.
        fs::write(dir.join(CONTRACT_FILE), format!("{contract}{free}")).unwrap();
        let b = dir.join("baselines/lobby.toml");
        swap(&b, "digest = \"", "digest = \"0");
        let o = held();
        assert_eq!(o.failed, 1, "{}", o.lines.join("\n"));
    }
}
