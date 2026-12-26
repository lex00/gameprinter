//! A game's data layer from its model (GitHub issue 390): `gp theme data`,
//! and the pictures a pose of the layer names by `of`.
//!
//! A game made here has no names of its own for its pictures: gp numbers
//! them `frame-N` by the model, the bodies in the spec's order, each one's
//! states and their clips in order, a picture drawn twice counted once. A
//! clip or a state added to the model moves every number after it. A pose
//! that gives numbers (`builds`) has to be moved by hand then; one that
//! says which picture of its body it is (`of`) is filled in here, from the
//! model as it stands, whenever the layer is read to build a theme.
//!
//! On 2026-12-24 a game's layer had two poses of one body the wrong way
//! round after a clip was added ahead of them, every check passed, and the
//! owner found it by playing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use clap::Args;
use gp_theme_records::data::{self, Data};
use serde_json::json;

use crate::Outcome;

/// Each entity's pictures by name, in the order the model gives them:
/// `base` and `clipC.F` for an entity with no machine, `state.NAME` and
/// `state.NAME.clipC.F` for one with a machine. Each with its picture
/// files, one a sprite palette set.
pub type Names = BTreeMap<String, Vec<(String, Vec<String>)>>;

/// The names of a compiled game's pictures.
pub fn names(spec: &gp_sim::spec::Spec, present: &gp_present::Present) -> Names {
    let files = |id: u32| -> Vec<String> {
        present
            .frames
            .get(id as usize)
            .into_iter()
            .flatten()
            .filter_map(|p| present.pictures.get(*p as usize))
            .map(|p| p.file.clone())
            .collect()
    };
    let mut out = Names::new();
    for (k, looks) in spec.kinds.iter().zip(&present.kinds) {
        let mut list = Vec::new();
        for (si, look) in looks.iter().enumerate() {
            let Some(look) = look else { continue };
            let pre = k
                .machine
                .as_ref()
                .and_then(|m| m.states.get(si))
                .map(|s| format!("state.{}", s.name));
            list.push((
                pre.clone().unwrap_or_else(|| "base".to_owned()),
                files(look.base.id),
            ));
            for (ci, c) in look.clips.iter().enumerate() {
                for (fi, f) in c.frames.iter().enumerate() {
                    let n = match &pre {
                        Some(p) => format!("{p}.clip{ci}.{fi}"),
                        None => format!("clip{ci}.{fi}"),
                    };
                    list.push((n, files(f.id)));
                }
            }
        }
        out.insert(k.name.clone(), list);
    }
    out
}

/// The names of the pictures of the game in `game`, built as its page
/// builds it.
pub fn names_of_game(game: &Path) -> Result<Names> {
    Ok(pictures_of_game(game)?.0)
}

/// [`names_of_game`], with each picture file's size in game pixels.
pub fn pictures_of_game(game: &Path) -> Result<(Names, BTreeMap<String, [u32; 2]>)> {
    let paths = gp_evidence::Paths::from_env().map_err(|e| anyhow!("{e}"))?;
    let (model, _) = crate::theme::read_model(game)?;
    let t = gp_cli_kit::templates::Template::load(game)?;
    let lifted = crate::cli::cli()
        .lifted_dir(&t, None, &paths)?
        .map_err(|why| anyhow!("{}: its pictures can't be built: {why}", game.display()))?;
    let bundle = gp_look::bundle(&model, lifted.path()).map_err(|e| anyhow!("{e}"))?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets).map_err(|e| anyhow!("{e}"))?;
    let art = gp_look::present::art(&model, &spec, lifted.path()).map_err(|e| anyhow!("{e}"))?;
    let sizes = art
        .present
        .pictures
        .iter()
        .map(|p| (p.file.clone(), p.size))
        .collect();
    Ok((names(&spec, &art.present), sizes))
}

/// The entity a body of the layer is: its `entity`, else its name.
fn entity_of(b: &data::Body) -> &str {
    match b.entity.is_empty() {
        true => &b.name,
        false => &b.entity,
    }
}

/// Fills each pose's `builds` from its `of`. A pose that gives both must
/// agree with the model, which is the check that its number is still the
/// picture it names.
pub fn fill(d: &mut Data, names: &Names) -> Result<(), String> {
    for b in &mut d.bodies {
        let entity = entity_of(b).to_owned();
        for p in &mut b.poses {
            if p.of.is_empty() {
                continue;
            }
            let at = format!("body {}, pose {}", b.name, p.name);
            let list = names
                .get(&entity)
                .ok_or(format!("{at}: the model has no entity `{entity}`"))?;
            let Some((_, files)) = list.iter().find(|(n, _)| n == &p.of) else {
                let have: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
                return Err(format!(
                    "{at}: `{entity}` has no picture `{}`; it has {}",
                    p.of,
                    have.join(", ")
                ));
            };
            if !p.builds.is_empty() && &p.builds != files {
                return Err(format!(
                    "{at}: its builds are {} and `{}` is {} by the model as it stands: take `builds` away, or run gp theme data",
                    p.builds.join(" "),
                    p.of,
                    files.join(" ")
                ));
            }
            p.builds.clone_from(files);
        }
    }
    Ok(())
}

/// [`fill`] for the layer of the game in `game`. A layer with no `of` is
/// left as it is and the game isn't built.
pub fn fill_for_game(d: &mut Data, game: &Path) -> Result<()> {
    if !d
        .bodies
        .iter()
        .flat_map(|b| &b.poses)
        .any(|p| !p.of.is_empty())
    {
        return Ok(());
    }
    fill(d, &names_of_game(game)?)
        .map_err(|e| anyhow!("{}: {e}", data::path(game, &d.set).display()))
}

/// A new game's layer: a body an entity, a pose a picture, named by `of`.
pub fn new_text(set: &str, names: &Names) -> String {
    let mut t = format!(
        "# The data layer (docs/formats/format-v1.md): which of the game's pictures\n# each pose of each body is, by the picture's name in the model (`of`). gp\n# finds its number. Written by gp theme data; rename a pose as you like.\nformat = \"gp-data 1\"\nset = \"{set}\"\n"
    );
    for (entity, list) in names {
        let mut seen: Vec<&Vec<String>> = Vec::new();
        let mut poses = String::new();
        for (name, files) in list {
            if files.is_empty() || seen.contains(&files) {
                continue;
            }
            seen.push(files);
            let _ = write!(
                poses,
                "\n[[body.pose]]\nname = \"{}\"\nof = \"{name}\"\n",
                name.replace('.', "-")
            );
        }
        if !poses.is_empty() {
            let _ = write!(t, "\n[[body]]\nname = \"{entity}\"\n{poses}");
        }
    }
    t
}

/// A layer's text with each pose's `builds` line turned into the `of` that
/// names those pictures, every other line as it was. The count turned, and
/// the poses whose pictures no name of their body's entity is.
pub fn name_poses(text: &str, d: &Data, names: &Names) -> (String, usize, Vec<String>) {
    let entity: BTreeMap<&str, &str> = d
        .bodies
        .iter()
        .map(|b| (b.name.as_str(), entity_of(b)))
        .collect();
    let value = |l: &str, key: &str| -> Option<toml::Value> {
        let rest = l.trim_start().strip_prefix(key)?.trim_start();
        let rest = rest.strip_prefix('=')?;
        toml::from_str::<toml::Table>(&format!("v ={rest}"))
            .ok()?
            .remove("v")
    };
    let (mut out, mut turned, mut left) = (String::new(), 0, Vec::new());
    let (mut body, mut pose, mut in_body, mut in_pose) =
        (String::new(), String::new(), false, false);
    for l in text.lines() {
        let head = l.trim();
        if head.starts_with('[') {
            in_body = head == "[[body]]";
            in_pose = head == "[[body.pose]]";
        } else if let Some(toml::Value::String(n)) = value(l, "name") {
            if in_body {
                body = n;
            } else if in_pose {
                pose = n;
            }
        } else if in_pose && let Some(toml::Value::Array(a)) = value(l, "builds") {
            let files: Vec<String> = a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let found = entity
                .get(body.as_str())
                .and_then(|e| names.get(*e))
                .and_then(|list| list.iter().find(|(_, f)| f == &files));
            match found {
                Some((name, _)) => {
                    let indent = &l[..l.len() - l.trim_start().len()];
                    let _ = writeln!(out, "{indent}of = \"{name}\"");
                    turned += 1;
                    continue;
                }
                None => left.push(format!("{body}/{pose}")),
            }
        }
        out.push_str(l);
        out.push('\n');
    }
    (out, turned, left)
}

#[derive(Args)]
pub struct DataArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// The layer's set, GAME/data/SET.toml (default: the game's name).
    #[arg(long, value_name = "NAME")]
    pub set: Option<String>,
    /// Write the file. Without it the command says what it would write.
    #[arg(long)]
    pub write: bool,
}

pub fn run(a: &DataArgs) -> Result<Outcome> {
    let games = gp_cli_kit::games::games_of(a.games.as_deref(), &a.game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(a.games.as_deref())
        )
    })?;
    let game = games.join(&a.game);
    if !game.is_dir() {
        bail!("{} is not there", game.display());
    }
    let set = a.set.clone().unwrap_or_else(|| a.game.clone());
    let file = data::path(&game, &set);
    let names = names_of_game(&game)?;
    let said = |write: bool| match write {
        true => "wrote",
        false => "would write (give --write)",
    };
    if !file.is_file() {
        let text = new_text(&set, &names);
        let poses = text.matches("[[body.pose]]").count();
        if a.write {
            if let Some(d) = file.parent() {
                fs::create_dir_all(d)?;
            }
            fs::write(&file, &text)?;
        }
        return Ok(Outcome::ok(
            json!({ "file": file, "new": true, "poses": poses, "written": a.write }),
            format!(
                "{} {}: a new layer, {poses} poses named by their picture in the model",
                said(a.write),
                file.display()
            ),
        ));
    }
    let text = fs::read_to_string(&file)?;
    let d = data::read(&game, &set).map_err(|e| anyhow!("{e}"))?;
    let (new, turned, left) = name_poses(&text, &d, &names);
    // What it turns must read back as the same pictures.
    let mut check = data::from_text(&new).map_err(|e| anyhow!("{}: {e}", file.display()))?;
    fill(&mut check, &names).map_err(|e| anyhow!("{}: {e}", file.display()))?;
    if a.write && turned > 0 {
        fs::write(&file, &new)?;
    }
    let mut text = format!(
        "{} {}: {turned} poses now name their picture in the model in place of its number",
        said(a.write),
        file.display()
    );
    if !left.is_empty() {
        let _ = write!(
            text,
            "\n  {} poses keep their numbers, which are no one picture of their body's entity: {}",
            left.len(),
            left.join(" ")
        );
    }
    Ok(Outcome::ok(
        json!({ "file": file, "new": false, "turned": turned, "left": left, "written": a.write && turned > 0 }),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_with(clips: &[(&str, &str)]) -> Names {
        let mut n = Names::new();
        n.insert(
            "machine".to_owned(),
            clips
                .iter()
                .map(|(name, file)| ((*name).to_owned(), vec![(*file).to_owned()]))
                .collect(),
        );
        n
    }

    const LAYER: &str = "# kept\nformat = \"gp-data 1\"\nset = \"g\"\n\n[[body]]\nname = \"machine\"\n\n[[body.pose]]\nname = \"short\"\nbuilds = [\"frame-1-0.png\"]\n\n[[body.pose]]\nname = \"tall\"\nbuilds = [\"frame-2-0.png\"]\n";

    #[test]
    fn a_clip_added_ahead_moves_no_pose_that_names_its_picture() {
        let before = names_with(&[
            ("state.one.clip0.0", "frame-1-0.png"),
            ("state.four.clip0.0", "frame-2-0.png"),
        ]);
        let d = data::from_text(LAYER).unwrap();
        let (text, turned, left) = name_poses(LAYER, &d, &before);
        assert_eq!((turned, left.len()), (2, 0));
        assert!(text.starts_with("# kept\n"), "{text}");
        assert!(
            text.contains("name = \"short\"\nof = \"state.one.clip0.0\""),
            "{text}"
        );
        // A clip that shows the tall one is added ahead: the numbers swap.
        let after = names_with(&[
            ("state.ready.clip0.0", "frame-1-0.png"),
            ("state.one.clip0.0", "frame-2-0.png"),
            ("state.four.clip0.0", "frame-1-0.png"),
        ]);
        let mut named = data::from_text(&text).unwrap();
        fill(&mut named, &after).unwrap();
        let builds = |d: &Data, pose: &str| {
            d.bodies[0]
                .poses
                .iter()
                .find(|p| p.name == pose)
                .unwrap()
                .builds
                .clone()
        };
        assert_eq!(builds(&named, "short"), ["frame-2-0.png"]);
        assert_eq!(builds(&named, "tall"), ["frame-1-0.png"]);
    }

    #[test]
    fn a_number_that_is_no_longer_the_picture_it_names_is_refused() {
        let text = LAYER.replace(
            "builds = [\"frame-1-0.png\"]",
            "of = \"state.one.clip0.0\"\nbuilds = [\"frame-1-0.png\"]",
        );
        let mut d = data::from_text(&text).unwrap();
        let moved = names_with(&[("state.one.clip0.0", "frame-2-0.png")]);
        let e = fill(&mut d, &moved).unwrap_err();
        assert!(e.contains("body machine, pose short"), "{e}");
        assert!(
            e.contains("frame-1-0.png") && e.contains("frame-2-0.png"),
            "{e}"
        );
        // And a name the entity hasn't got says which it has.
        let mut d = data::from_text(&text).unwrap();
        let e = fill(&mut d, &names_with(&[("base", "frame-0.png")])).unwrap_err();
        assert!(e.contains("it has base"), "{e}");
    }

    #[test]
    fn a_new_layer_names_each_picture_once() {
        let n = names_with(&[
            ("state.ready", "frame-0-0.png"),
            ("state.ready.clip0.0", "frame-1-0.png"),
            ("state.four", "frame-0-0.png"),
            ("state.four.clip0.0", "frame-1-0.png"),
        ]);
        let text = new_text("g", &n);
        assert_eq!(text.matches("[[body.pose]]").count(), 2, "{text}");
        let mut d = data::from_text(&text).unwrap();
        fill(&mut d, &n).unwrap();
        assert_eq!(d.bodies[0].poses[1].name, "state-ready-clip0-0");
        assert_eq!(d.bodies[0].poses[1].builds, ["frame-1-0.png"]);
    }
}
