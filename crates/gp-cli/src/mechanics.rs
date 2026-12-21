//! `gp model mechanics`: a model's mechanic catalog (docs/mechanics.md),
//! generated from the records the simulation's components and the model's
//! hooks declare (`gp_interp::mechanics`).
//!
//! Ported from game-printer's mechanics.rs. gp links no game's hook crate,
//! so a model whose hooks are in its game's module gives their records
//! through the module: `--module`, or the module built from the game
//! package's own hook crate (as `gp picture` builds it) when the model's
//! folder is a package with hooks. A model with neither lists its hooks as
//! having no record.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use gp_evidence::Paths;
use serde_json::json;

use gp_model::Model;

use crate::Outcome;

#[derive(Args)]
pub struct MechanicsArgs {
    /// A game of the games checkout by its name, or a model folder
    /// (holding model.toml) or a model.toml file.
    pub game: PathBuf,
    /// Also list every component record, used or not.
    #[arg(long)]
    pub all: bool,
    /// Also list every model path with its class and mechanic.
    #[arg(long)]
    pub paths: bool,
    /// The game's built module, whose hooks describe themselves. Default,
    /// for a game package with hook code of its own: the module built from
    /// it with this gp's kit (built once, then reused).
    #[arg(long)]
    pub module: Option<PathBuf>,
    /// The model's lifted assets, for its module (default:
    /// $GP_HOME/work/assets/SOURCE).
    #[arg(long)]
    pub assets: Option<PathBuf>,
}

pub(crate) fn model_file(arg: &Path) -> PathBuf {
    if arg.is_dir() {
        gp_model::parts::main_file(arg)
    } else {
        arg.to_path_buf()
    }
}

pub(crate) fn load_model(dir: &Path) -> Result<Model> {
    let file = model_file(dir);
    gp_model::parts::read_at(&file).with_context(|| file.display().to_string())
}

/// The model folder or file `arg` names: a path as it is, else a game of
/// the games checkout by its name.
fn model_arg(arg: &Path) -> Result<PathBuf> {
    model_arg_in(arg, crate::roms_cmd::games_dir(None).as_deref())
}

fn model_arg_in(arg: &Path, games: Option<&Path>) -> Result<PathBuf> {
    if arg.exists() {
        return Ok(arg.to_path_buf());
    }
    games
        .and_then(|g| crate::labels::game_folder(g, &arg.to_string_lossy()))
        .with_context(|| {
            format!(
                "{}: no model folder or file, and no game of that name in the games checkout{}",
                arg.display(),
                games.map_or(" (none found: set GP_GAMES_DIR)".to_owned(), |g| format!(
                    " ({})",
                    g.display()
                ))
            )
        })
}

/// Prints the catalog. Exits 1 when the model and a record disagree.
pub(crate) fn run(a: &MechanicsArgs, gp: &Paths) -> Result<Outcome> {
    let (all, paths) = (a.all, a.paths);
    let given = model_arg(&a.game)?;
    let model = load_model(&given)?;
    let dir = if given.is_dir() {
        given.clone()
    } else {
        given.parent().unwrap_or(Path::new(".")).to_owned()
    };
    // A game package's own hooks, through the module built from them.
    let own_hooks = a.module.is_none() && matches!(crate::package::hook_code(&dir), Ok(Some(_)));
    let mut note = None;
    let (exts, label) = if a.module.is_some() || own_hooks {
        match crate::hosted::Source::open_dir(&dir, a.assets.as_deref(), gp, a.module.as_deref()) {
            Ok((source, _)) => {
                let label = format!("module {}", &source.hooks[..source.hooks.len().min(12)]);
                (source.exts, label)
            }
            Err(e) if a.module.is_none() => {
                note = Some(format!(
                    "the game's hook crate couldn't be run for its records, so its hooks show none: {e:#}"
                ));
                let (e, l) = gp_exts::registry(&model.model.name);
                (std::sync::Arc::new(e), l)
            }
            Err(e) => return Err(e),
        }
    } else {
        let (e, l) = gp_exts::registry(&model.model.name);
        (std::sync::Arc::new(e), l)
    };
    let catalog = gp_interp::mechanics::catalog(&model, &exts);
    let mut t = String::new();
    let _ = writeln!(
        t,
        "{}: {} mechanics (catalog {}; hooks {})",
        model.model.name,
        catalog.mechanics.len(),
        catalog.catalog,
        if label.is_empty() { "none" } else { &label }
    );
    for m in &catalog.mechanics {
        let params: Vec<String> = m
            .params
            .iter()
            .map(|p| {
                if p.unit.is_empty() {
                    p.name.to_owned()
                } else {
                    format!("{} ({})", p.name, p.unit)
                }
            })
            .collect();
        let _ = writeln!(
            t,
            "  {:<28} {:<10} {:<20} {}{}",
            m.name,
            m.class,
            m.system,
            match m.used_by.len() {
                1 => m.used_by[0].clone(),
                n => format!("{n} uses"),
            },
            if m.like.is_empty() {
                String::new()
            } else {
                format!("  like {}", m.like)
            }
        );
        if !params.is_empty() {
            let _ = writeln!(t, "      params: {}", params.join(", "));
        }
        let _ = writeln!(t, "      built from: {}", m.built_from.join(", "));
    }
    let counts: Vec<String> = catalog
        .counts
        .iter()
        .map(|(c, n)| format!("{n} {c}"))
        .collect();
    let _ = writeln!(t, "paths: {}", counts.join(", "));
    if !catalog.debt.is_empty() {
        let _ = writeln!(
            t,
            "debt: {} hook records are game-specific code, not yet a general mechanic:",
            catalog.debt.len()
        );
        for d in &catalog.debt {
            let _ = writeln!(t, "  {} ({}): {}", d.hook, d.record, d.reason);
        }
    }
    for p in &catalog.problems {
        let _ = writeln!(t, "{}: {}: {}", p.severity, p.path, p.message);
    }
    if let Some(n) = &note {
        let _ = writeln!(t, "note: {n}");
    }
    if paths {
        for c in &catalog.paths {
            let _ = writeln!(
                t,
                "  {:<12} {:<50} {}",
                c.class.name(),
                c.path,
                c.mechanic.as_deref().unwrap_or("")
            );
        }
    }
    let mut json = serde_json::to_value(&catalog)?;
    if !paths {
        json.as_object_mut().map(|o| o.remove("paths"));
    }
    if all {
        json["components"] = json!(gp_interp::mechanics::all_components());
    }
    json["hooks_from"] = json!(if label.is_empty() { "none" } else { &label });
    if let Some(n) = &note {
        json["note"] = json!(n);
    }
    let exit = u8::from(catalog.errors() > 0);
    Ok(Outcome {
        json,
        text: t.trim_end().to_owned(),
        exit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moss Hop's model has no hooks: its catalog lists its mechanics and
    /// finds no problem.
    #[test]
    fn mosshops_catalog_has_no_errors() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/mosshop");
        let gp = Paths {
            home: dir.clone(),
            store: dir.join("store"),
            roms: dir.join("roms"),
        };
        let o = run(
            &MechanicsArgs {
                game: dir.clone(),
                all: true,
                paths: true,
                module: None,
                assets: None,
            },
            &gp,
        )
        .unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(!o.json["mechanics"].as_array().unwrap().is_empty());
        assert!(o.json["components"].is_array());
        assert!(o.json["paths"].is_array());
        assert!(o.text.contains("hooks none"), "{}", o.text);
    }

    /// The command takes a game by its name, as its neighbours do: a
    /// folder of the games checkout holding roms.toml, found by its name
    /// (or its source's id); a path is taken as it is; a name of no game
    /// is refused, naming the checkout looked in.
    #[test]
    fn a_game_is_named_or_a_model_given_by_path() {
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("games");
        let game = games.join("hopper");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("roms.toml"), "").unwrap();
        assert_eq!(
            model_arg_in(Path::new("hopper"), Some(&games)).unwrap(),
            game
        );
        let mosshop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/mosshop");
        assert_eq!(model_arg_in(&mosshop, Some(&games)).unwrap(), mosshop);
        let e = model_arg_in(Path::new("nosuch"), Some(&games)).unwrap_err();
        assert!(
            format!("{e:#}").contains("no game of that name in the games checkout"),
            "{e:#}"
        );
    }
}
