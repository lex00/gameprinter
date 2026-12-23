//! `gp game hooks DIR`: gives a game its own code. A game's rules that the
//! model's components can't say are a hook crate beside its `model.toml`
//! (docs/interpreter.md, "Hooks in gp"), built with the interpreter into the
//! game's module (docs/modules.md). Until GitHub issue 327 nothing wrote
//! one: the crate, the `package.toml` that names it and the path to gp's
//! crates were typed by hand from another game's.
//!
//! | Written | What |
//! |---|---|
//! | `ext/Cargo.toml` | The hook crate: it depends on gp-sim alone, by a path to this gp's source (the checkout it was built from, else its module kit) |
//! | `ext/src/lib.rs` | One hook, named `--hook` (default `MODEL_rule`), that counts frames in its body's first `ext` word, and `exts()`, which lists every hook by name |
//! | `package.toml` | `[package] name` (`local/MODEL`) and `version` when there is none, and `[hooks] crate = "ext"`, `models = [MODEL]` |
//!
//! Nothing is written over: a game with an `ext/` keeps it, and only a
//! missing `[hooks]` is added. The module's build gives the crate gp-sim from
//! its kit whatever the path says (crate::module), so the path serves an
//! editor and `cargo check` in `ext/`; running this again on a game that
//! has its crate puts the path right for this gp.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;
use serde_json::json;

use crate::Outcome;

/// What `gp game hooks` was asked.
pub struct Given<'a> {
    pub dir: &'a Path,
    pub hook: Option<&'a str>,
}

/// The hook crate's folder in a game's.
pub(crate) const CRATE: &str = "ext";

/// Where this gp's gp-sim is, for the hook crate's path: the checkout gp
/// was built from, else the module kit it carries.
fn gp_crates(paths: &Paths) -> Result<PathBuf> {
    let src = match crate::module::tool_src() {
        Some(s) => s,
        None => crate::module::own_kit(&paths.home)?,
    };
    let crates = src.join("crates");
    crates
        .canonicalize()
        .with_context(|| format!("this gp's crates, {}", crates.display()))
}

/// `to` as a path from the folder `from`: both are absolute and exist.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let (f, t): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let same = f.iter().zip(&t).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in same..f.len() {
        out.push("..");
    }
    for c in &t[same..] {
        out.push(c);
    }
    out
}

/// The path the crate's manifest gives a gp crate. A game in the person's
/// home (a copy) names it whole; one elsewhere, such as a games checkout
/// beside gp's, names it from `ext/`, so the same line holds on another
/// machine with the two checkouts side by side.
fn dep_path(paths: &Paths, ext: &Path, crates: &Path, dep: &str) -> String {
    let at = crates.join(dep);
    let home = paths.home.canonicalize().unwrap_or(paths.home.clone());
    let p = if ext.starts_with(&home) {
        at
    } else {
        relative(ext, &at)
    };
    p.to_string_lossy().replace('\\', "/")
}

fn cargo_toml(model: &str, title: &str, sim: &str) -> String {
    format!(
        r#"[package]
name = "gp-ext-{dashed}"
version = "0.1.0"
edition = "2024"
publish = false

# {title}'s own code: the rules its model's components can't say. A hook
# crate may depend on gp-sim and gp-cycles and nothing else, and has no
# build script (docs/modules.md). `gp game build` gives it gp-sim from its
# kit; this path is for an editor, and `gp game hooks` puts it right.
[dependencies]
gp-sim = {{ path = {sim} }}

[lints.rust]
unsafe_code = "forbid"

[workspace]
"#,
        dashed = model.replace('_', "-"),
        sim = toml::Value::String(sim.to_owned()),
    )
}

fn lib_rs(title: &str, hook: &str) -> String {
    format!(
        r#"//! {title}'s own code. A body of the model whose kind says
//! `ext = "{hook}"` is stepped by the hook of that name here, every frame,
//! after its components. A hook reads and writes through `ExtCx`: its own
//! body (`cx.me`: `x`, `y`, `vx`, `vy`, `facing_left` and four words of its
//! own, `ext`), the model's counters, parameters and tables, the actions
//! held or pressed, the tiles, events, the game's random draws, and
//! spawning and removing bodies. Numbers are fixed point (`Fx`), so the
//! same inputs give the same frames everywhere.

use gp_sim::{{Ext, ExtCx, Exts}};

/// `{hook}`: counts its body's frames in its first word. Put the game's
/// rule here.
struct Rule;

impl Ext for Rule {{
    fn step(&self, cx: &mut ExtCx<'_>) {{
        cx.me.ext[0] += 1;
    }}
}}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {{
    let mut out = Exts::new();
    out.insert("{hook}".into(), Box::new(Rule) as Box<dyn Ext>);
    out
}}
"#
    )
}

/// `package.toml`'s text with `[hooks]` (and `[package]` when it has
/// none), or None when it names hooks already.
fn package_toml(old: Option<&str>, model: &str) -> Result<Option<String>> {
    let table: toml::Table = match old {
        Some(t) => t.parse().context("package.toml")?,
        None => toml::Table::new(),
    };
    if table.contains_key("hooks") {
        return Ok(None);
    }
    let mut text = old.unwrap_or_default().to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !table.contains_key("package") {
        text.push_str(&format!(
            "[package]\nname = \"local/{model}\"\nversion = \"0.1.0\"\n"
        ));
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!(
        "# The game's own code: the crate in {CRATE}/, built into the game's module\n# for these models (docs/modules.md).\n[hooks]\ncrate = \"{CRATE}\"\nmodels = [\"{model}\"]\n"
    ));
    Ok(Some(text))
}

/// The crate's manifest with each gp crate's path put right for this gp;
/// None when nothing changes.
fn repathed(text: &str, path_of: impl Fn(&str) -> String) -> Result<Option<String>> {
    let mut doc: toml::Table = text.parse().context("ext/Cargo.toml")?;
    let Some(deps) = doc
        .get_mut("dependencies")
        .and_then(toml::Value::as_table_mut)
    else {
        return Ok(None);
    };
    let mut out = text.to_owned();
    let mut changed = false;
    for (dep, v) in deps.iter() {
        let Some(old) = v.get("path").and_then(toml::Value::as_str) else {
            continue;
        };
        let new = path_of(dep);
        if old != new {
            // The path's own text, so the file's comments and order stay.
            let quoted = toml::Value::String(old.to_owned()).to_string();
            if !out.contains(&quoted) {
                bail!("ext/Cargo.toml: couldn't find {dep}'s path {quoted} to change it");
            }
            out = out.replace(&quoted, &toml::Value::String(new).to_string());
            changed = true;
        }
    }
    Ok(changed.then_some(out))
}

pub fn run(a: &Given<'_>, paths: &Paths) -> Result<Outcome> {
    let dir = a
        .dir
        .canonicalize()
        .with_context(|| a.dir.display().to_string())?;
    let model = gp_model::parts::read(&dir)
        .with_context(|| format!("{} holds no game (no model.toml)", dir.display()))?;
    let name = model.model.name.clone();
    let title = if model.model.title.is_empty() {
        name.clone()
    } else {
        model.model.title.clone()
    };
    let hook = match a.hook {
        Some(h) => h.to_owned(),
        None => format!("{name}_rule"),
    };
    if !gp_model::path::is_name(&hook) {
        bail!(
            "a hook's name is letters, digits and _, starting with a letter (like {name}_rule): {hook}"
        );
    }
    let ext = dir.join(CRATE);
    let crates = gp_crates(paths)?;
    let mut wrote = Vec::new();
    let mut kept = Vec::new();
    if ext.join("Cargo.toml").is_file() {
        // The game has its crate: only its path to gp's crates is put right.
        let file = ext.join("Cargo.toml");
        let old = fs::read_to_string(&file).with_context(|| file.display().to_string())?;
        match repathed(&old, |dep| dep_path(paths, &ext, &crates, dep))? {
            Some(new) => {
                fs::write(&file, new).with_context(|| file.display().to_string())?;
                wrote.push(format!("{CRATE}/Cargo.toml (the path to gp's crates)"));
            }
            None => kept.push(format!("{CRATE}/Cargo.toml")),
        }
    } else {
        if ext.exists() {
            bail!(
                "{} exists and holds no Cargo.toml: gp game hooks writes over nothing",
                ext.display()
            );
        }
        fs::create_dir_all(ext.join("src")).with_context(|| ext.display().to_string())?;
        // The folder exists now, so its path from a checkout is real.
        let ext_real = ext.canonicalize()?;
        fs::write(
            ext.join("Cargo.toml"),
            cargo_toml(
                &name,
                &title,
                &dep_path(paths, &ext_real, &crates, "gp-sim"),
            ),
        )?;
        fs::write(ext.join("src").join("lib.rs"), lib_rs(&title, &hook))?;
        wrote.push(format!("{CRATE}/Cargo.toml"));
        wrote.push(format!("{CRATE}/src/lib.rs"));
    }
    let pkg = dir.join("package.toml");
    let old = fs::read_to_string(&pkg).ok();
    match package_toml(old.as_deref(), &name)? {
        Some(new) => {
            fs::write(&pkg, new).with_context(|| pkg.display().to_string())?;
            wrote.push("package.toml ([hooks])".to_owned());
        }
        None => kept.push("package.toml".to_owned()),
    }
    let broken = crate::module::hook_rules(&ext)?;
    let mut text = vec![format!(
        "{name}: its own code is the crate in {}",
        ext.display()
    )];
    for w in &wrote {
        text.push(format!("  wrote  {w}"));
    }
    for k in &kept {
        text.push(format!("  kept   {k}"));
    }
    for b in &broken {
        text.push(format!("  PROBLEM  {b}"));
    }
    text.push(String::new());
    let made = wrote.iter().any(|w| w.ends_with("lib.rs"));
    let first = if made {
        format!(
            "give a kind of body the hook in model.toml (`ext = \"{hook}\"` under [entities.KIND], with model_edit or by hand); write its rule in {CRATE}/src/lib.rs"
        )
    } else {
        format!(
            "its hooks are the names {CRATE}/src/lib.rs lists in exts(); a kind of body takes one with `ext = \"NAME\"` in model.toml"
        )
    };
    text.push(format!(
        "Next: {first}; gp model check {d}; gp game build {d} builds the module (the first build takes about a minute); gp interp baselines {d} replays its baselines through it; gp game share {d} puts it on the page.",
        d = dir.display()
    ));
    Ok(Outcome {
        json: json!({
            "game": name, "dir": dir, "crate": ext, "hook": made.then_some(&hook),
            "wrote": wrote, "kept": kept, "problems": broken,
        }),
        text: text.join("\n"),
        exit: u8::from(!broken.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_gains_hooks_once_and_keeps_its_own_lines() {
        let fresh = package_toml(None, "my_hop").unwrap().unwrap();
        let t: toml::Table = fresh.parse().unwrap();
        assert_eq!(t["package"]["name"].as_str(), Some("local/my_hop"));
        assert_eq!(t["hooks"]["crate"].as_str(), Some("ext"));
        assert_eq!(t["hooks"]["models"][0].as_str(), Some("my_hop"));
        // One that names its package keeps it, comment and all.
        let old = "# mine\n[package]\nname = \"acme/hop\"\nversion = \"2.0.0\"";
        let added = package_toml(Some(old), "my_hop").unwrap().unwrap();
        assert!(added.starts_with(old), "{added}");
        let t: toml::Table = added.parse().unwrap();
        assert_eq!(t["package"]["name"].as_str(), Some("acme/hop"));
        assert_eq!(t["hooks"]["models"][0].as_str(), Some("my_hop"));
        // One with hooks is left as it is.
        assert!(package_toml(Some(&added), "my_hop").unwrap().is_none());
    }

    #[test]
    fn the_crate_it_writes_keeps_the_hook_rules_and_names_its_hook() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("src")).unwrap();
        fs::write(
            d.path().join("Cargo.toml"),
            cargo_toml("my_hop", "My hop", "/somewhere/crates/gp-sim"),
        )
        .unwrap();
        assert!(crate::module::hook_rules(d.path()).unwrap().is_empty());
        let t: toml::Table = cargo_toml("my_hop", "My hop", "/x").parse().unwrap();
        assert_eq!(t["package"]["name"].as_str(), Some("gp-ext-my-hop"));
        let lib = lib_rs("My hop", "my_hop_rule");
        assert!(lib.contains("out.insert(\"my_hop_rule\".into()"), "{lib}");
    }

    #[test]
    fn a_path_is_told_from_the_crate_and_put_right_in_place() {
        assert_eq!(
            relative(
                Path::new("/a/games/hop/ext"),
                Path::new("/a/gp/crates/gp-sim")
            ),
            Path::new("../../../gp/crates/gp-sim")
        );
        let old = cargo_toml("my_hop", "My hop", "/old/crates/gp-sim");
        let new = repathed(&old, |dep| format!("/new/crates/{dep}"))
            .unwrap()
            .unwrap();
        assert!(
            new.contains("gp-sim = { path = \"/new/crates/gp-sim\" }"),
            "{new}"
        );
        assert!(new.contains("# My hop's own code"), "its comments stay");
        assert!(
            repathed(&new, |dep| format!("/new/crates/{dep}"))
                .unwrap()
                .is_none()
        );
    }
}
