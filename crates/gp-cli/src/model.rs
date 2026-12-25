//! `gp model`: check a model and its fidelity contract, and hold them to
//! their canonical form. Ported from game-printer's model.rs: the evidence
//! refs are checked against the repo or the package folder and the pinned
//! downloads (`crate::pinned`), and `fmt` rewrites as well as checks. The
//! facts by source, once metrics, are in the report.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_assets::MAP_FILE;
use gp_assets::map::{Asset, AssetMap};
use gp_contract::Contract;
use gp_model::model::AssetKind;
use gp_model::{Model, validate};
use serde_json::{Value, json};

use crate::Outcome;

const MODEL_FILE: &str = "model.toml";
const CONTRACT_FILE: &str = "fidelity.toml";

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

fn problem(file: &str, path: &str, message: &str) -> Value {
    json!({ "file": file, "path": path, "message": message })
}

#[cfg(test)]
pub fn check(dir: &Path, assets: Option<&Path>) -> Result<Outcome> {
    let home = gp_evidence::Paths::from_env()?.home;
    check_in(dir, assets, None, &home)
}

/// The directory a model's evidence refs are relative to by default: a
/// checkout (or a released gp's files) for a copy of a template it holds,
/// a package folder (with its `package.toml`) for any other game's model,
/// else the git work tree the model is in, else the model's own directory.
fn ref_root(dir: &Path) -> PathBuf {
    let template = crate::repo::find_repo(|d| gp_mcp::copies_template(dir, d));
    if let Some(repo) = template {
        return repo;
    }
    if dir.join("package.toml").is_file() {
        return dir.to_path_buf();
    }
    gp_evidence::paths::enclosing_git_work_tree(dir).unwrap_or_else(|| dir.to_path_buf())
}

/// `gp model check`: the model against the schema, each evidence ref's file
/// and line (in the repo or a pinned download under `$GP_HOME/work`), the
/// profiles and the contract, the screen-copy counters, and with `assets`
/// the asset slots. Reports the facts by source.
pub fn check_in(
    dir: &Path,
    assets: Option<&Path>,
    root: Option<&Path>,
    gp_home: &Path,
) -> Result<Outcome> {
    if !dir.is_dir() {
        bail!("{} isn't a directory", dir.display());
    }
    let files = gp_model::parts::Files::read(dir).with_context(|| dir.display().to_string())?;
    let parts = files.in_parts() || gp_model::parts::has_parts(dir);
    // The file of the model that holds a path's fact (gp_model::parts).
    let file_of = |path: &str| gp_model::parts::file_for(path, parts);
    let mut problems = Vec::new();
    let model = match files.parse() {
        Ok(m) => m,
        Err(e) => {
            // The reader's error names the file and the line in it.
            let message = e.to_string();
            let (file, rest) = files
                .files
                .iter()
                .map(|(n, _)| n.as_str())
                .find_map(|n| {
                    let rest = message.strip_prefix(n)?;
                    (rest.starts_with(" line") || rest.starts_with(':'))
                        .then(|| (n, rest.trim_start_matches(':').trim_start()))
                })
                .unwrap_or((MODEL_FILE, message.as_str()));
            problems.push(problem(file, "", rest));
            return Ok(report(dir, None, problems, json!(null), BTreeMap::new()));
        }
    };
    for p in validate::validate(&model) {
        problems.push(problem(&file_of(&p.path), &p.path, &p.message));
    }
    let root = root.map_or_else(|| ref_root(dir), Path::to_path_buf);
    let mut resolver = crate::pinned::Resolver::new(gp_home);
    let (ref_problems, skipped) =
        validate::check_refs_in(&model, |within, file| resolver.root(within, file, &root));
    for p in ref_problems {
        problems.push(problem(&file_of(&p.path), &p.path, &p.message));
    }

    // Profiles: each path the model has, a mechanic's parameter or option,
    // and the model each makes valid.
    let profile_file = gp_model::profile::PROFILES_FILE;
    let mut profile_names = Vec::new();
    let mut switch_names: Vec<String> = Vec::new();
    let mut value_names: Vec<String> = Vec::new();
    match gp_model::profile::Profiles::read_dir(dir) {
        Err(e) => problems.push(problem(profile_file, "", &e)),
        Ok(p) => {
            for x in p.check(&model) {
                problems.push(problem(profile_file, &x.path, &x.message));
            }
            if !p.is_empty() {
                profile_names = p.names();
                switch_names = p.switches().map(|(_, s)| s.name.clone()).collect();
                value_names = p.values().map(|v| v.name.clone()).collect();
            }
        }
    }

    let mut contract_json = json!(null);
    let contract_path = dir.join(CONTRACT_FILE);
    if contract_path.exists() {
        match Contract::parse(&read(&contract_path)?) {
            Err(e) => problems.push(problem(CONTRACT_FILE, "", &e.to_string())),
            Ok(c) => {
                for p in c.check(&model) {
                    problems.push(problem(CONTRACT_FILE, &p.at, &p.message));
                }
                let summary: BTreeMap<String, usize> = c
                    .bind(&model)
                    .summary(&model)
                    .into_iter()
                    .map(|(l, n)| (l.name().to_owned(), n))
                    .collect();
                contract_json = json!(summary);
            }
        }
    }
    let mapping_path = dir.join(gp_interp::mapping::MAPPING_FILE);
    if let Ok(mt) = fs::read_to_string(&mapping_path) {
        // The mapping beside the model is checked too: a mapping that
        // doesn't parse is a problem in its own file, in its own words.
        match gp_interp::mapping::Mapping::parse(&mt) {
            Ok(mapping) => {
                for (path, message) in screen_copies(&model, &mapping) {
                    problems.push(problem(&file_of(&path), &path, &message));
                }
                for (path, message) in presentation_groups(&model, &mapping) {
                    problems.push(problem(gp_interp::mapping::MAPPING_FILE, &path, &message));
                }
            }
            Err(e) => problems.push(problem(gp_interp::mapping::MAPPING_FILE, "", &e)),
        }
    }
    let mut checked_slots = Vec::new();
    if let Some(adir) = assets {
        let map_text = read(&adir.join(MAP_FILE))?;
        let found = if gp_assets::arcade::is_arcade(&map_text) {
            // An arcade lift: its slots name assets by the board's regions,
            // each held to the asset being there in a format its kind
            // takes (`rows` takes `byte-rows`, a board slot its `mcr-`
            // format).
            let map = gp_assets::arcade::ArcadeMap::parse(&map_text)
                .with_context(|| adir.join(MAP_FILE).display().to_string())?;
            check_arcade_slots(&model, &map, &mut checked_slots)
        } else {
            let map = AssetMap::parse(&map_text)
                .with_context(|| adir.join(MAP_FILE).display().to_string())?;
            check_slots(&model, &map, &mut checked_slots)
        };
        for (path, message) in found {
            problems.push(problem(&file_of(&path), &path, &message));
        }
    }

    // Facts by source.
    let mut by_source: BTreeMap<String, usize> = BTreeMap::new();
    for (_, key) in &validate::evidence_for(&model) {
        let source = key
            .as_ref()
            .and_then(|k| model.evidence.get(k))
            .map_or("none", |e| e.source.name());
        *by_source.entry(source.to_owned()).or_insert(0) += 1;
    }
    let mut out = report(dir, Some(&model), problems, contract_json, by_source);
    out.json["refs_skipped"] = json!(skipped);
    out.json["profiles"] = json!(profile_names);
    out.json["switches"] = json!(switch_names);
    out.json["values"] = json!(value_names);
    if !profile_names.is_empty() {
        let _ = write!(out.text, "; profiles: {}", profile_names.join(", "));
    }
    if skipped > 0 {
        let fetch: Vec<String> = resolver
            .missing
            .iter()
            .map(|(name, cmd)| format!("{name} ({cmd})"))
            .collect();
        let _ = write!(
            out.text,
            "\nnotice: {skipped} evidence refs into pinned downloads weren't checked, because these aren't in {}: {}",
            gp_home.join("work").display(),
            fetch.join(", ")
        );
    }
    if let Some(adir) = assets {
        let _ = write!(
            out.text,
            "; asset slots checked against {}: {}",
            adir.display(),
            if checked_slots.is_empty() {
                "none".to_owned()
            } else {
                checked_slots.join(", ")
            }
        );
        out.json["assets_checked"] = json!(checked_slots);
    }
    Ok(out)
}

fn report(
    dir: &Path,
    model: Option<&Model>,
    problems: Vec<Value>,
    contract: Value,
    by_source: BTreeMap<String, usize>,
) -> Outcome {
    let ok = problems.is_empty();
    let facts: usize = by_source.values().sum();
    let mut text = String::new();
    for p in &problems {
        let at = p["path"].as_str().unwrap_or("");
        let _ = writeln!(
            text,
            "{}{}{}: {}",
            p["file"].as_str().unwrap_or(""),
            if at.is_empty() { "" } else { " " },
            at,
            p["message"].as_str().unwrap_or("")
        );
    }
    if let Some(m) = model {
        let sources: Vec<String> = by_source.iter().map(|(s, n)| format!("{n} {s}")).collect();
        let _ = write!(
            text,
            "{}: {} ({}), {} facts: {}",
            dir.display(),
            if ok { "valid" } else { "invalid" },
            m.model.name,
            facts,
            sources.join(", ")
        );
        if let Some(c) = contract.as_object() {
            let levels: Vec<String> = c.iter().map(|(l, n)| format!("{n} {l}")).collect();
            let _ = write!(text, "; contract: {}", levels.join(", "));
        }
        let _ = write!(text, "; {} features", m.features_used().len());
    } else {
        let _ = write!(text, "{}: invalid", dir.display());
    }
    Outcome {
        json: json!({
            "ok": ok,
            "dir": dir,
            "model": model.map(|m| m.model.name.clone()),
            "facts": facts,
            "facts_by_source": by_source,
            "features": model.map(|m| m.features_used().into_iter().collect::<Vec<_>>()),
            "contract": contract,
            "problems": problems,
        }),
        text,
        exit: u8::from(!ok),
    }
}

/// `gp model fmt`: rewrites the model and fidelity.toml in their canonical
/// form; with `check`, writes nothing and exits 1 if either isn't in it.
/// The model keeps its layout (gp_model::parts): one file stays one file,
/// and a model in parts is held to the files the rule gives, a part file
/// the rule doesn't give being out of form too.
pub fn fmt(dir: &Path, check: bool) -> Result<Outcome> {
    let mut files = Vec::new();
    let now = gp_model::parts::Files::read(dir).with_context(|| dir.display().to_string())?;
    let model = now.parse().with_context(|| dir.display().to_string())?;
    let canon =
        gp_model::parts::Files::of(&model, now.in_parts() || gp_model::parts::has_parts(dir));
    let mut model_changed = false;
    for (name, text) in &canon.files {
        let had = now.files.iter().find(|(n, _)| n == name).map(|(_, t)| t);
        if had != Some(text) {
            files.push((
                dir.join(name),
                had.cloned().unwrap_or_default(),
                text.clone(),
            ));
            model_changed = true;
        }
    }
    for (name, text) in &now.files {
        if !canon.files.iter().any(|(n, _)| n == name) {
            // A part the rule doesn't give: its facts move to the rule's.
            files.push((dir.join(name), text.clone(), String::new()));
            model_changed = true;
        }
    }
    if model_changed && !check {
        canon
            .write(dir)
            .with_context(|| dir.display().to_string())?;
    }
    let model_files = files.len();
    let contract_path = dir.join(CONTRACT_FILE);
    if contract_path.exists() {
        let text = read(&contract_path)?;
        let canon = Contract::parse(&text)
            .with_context(|| contract_path.display().to_string())?
            .to_toml();
        files.push((contract_path, text, canon));
    }
    let mut changed = Vec::new();
    for (i, (path, text, canon)) in files.iter().enumerate() {
        if text != canon {
            changed.push(path.clone());
            // The model's files are written together, above.
            if !check && i >= model_files {
                fs::write(path, canon).with_context(|| format!("writing {}", path.display()))?;
            }
        }
    }
    let names: Vec<String> = changed.iter().map(|p| p.display().to_string()).collect();
    let text = match (check, changed.is_empty()) {
        (_, true) => format!("{}: canonical", dir.display()),
        (true, false) => format!(
            "not in canonical form (run gp model fmt): {}",
            names.join(", ")
        ),
        (false, false) => format!("rewrote {}", names.join(", ")),
    };
    Ok(Outcome {
        json: json!({ "dir": dir, "check": check, "changed": changed }),
        text,
        exit: if check && !changed.is_empty() { 1 } else { 0 },
    })
}

/// `gp model split GAME`: makes a one-file model a model in parts, by the
/// rule (gp_model::parts): the board looks, the scenes and the evidence in
/// their own files under `model/`, the rest in model.toml. The parsed
/// model stays equal. `gp model join` goes back.
pub fn split(dir: &Path) -> Result<Outcome> {
    split_or_join(dir, true)
}

/// `gp model join GAME`: makes a model in parts one model.toml again and
/// takes the `model/` folder away. The parsed model stays equal.
pub fn join(dir: &Path) -> Result<Outcome> {
    split_or_join(dir, false)
}

fn split_or_join(dir: &Path, split: bool) -> Result<Outcome> {
    let before = gp_model::parts::read(dir).with_context(|| dir.display().to_string())?;
    let files = if split {
        gp_model::parts::split(dir)
    } else {
        gp_model::parts::join(dir)
    }
    .with_context(|| dir.display().to_string())?;
    let after = gp_model::parts::read(dir).with_context(|| dir.display().to_string())?;
    if after != before {
        bail!(
            "{}: the model read back isn't the one read before; put the files back from git",
            dir.display()
        );
    }
    let names: Vec<String> = files.files.iter().map(|(n, _)| n.clone()).collect();
    Ok(Outcome {
        text: format!(
            "{}: the model is in {} ({}), the same model as before",
            dir.display(),
            if names.len() == 1 {
                "one file"
            } else {
                "parts"
            },
            names.join(", ")
        ),
        json: json!({ "dir": dir, "files": names, "same": true }),
        exit: 0,
    })
}

/// Each slot filled from an arcade map's source names an asset the map has,
/// in a format the slot's kind takes.
fn check_arcade_slots(
    model: &Model,
    map: &gp_assets::arcade::ArcadeMap,
    checked: &mut Vec<String>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, slot) in &model.assets {
        let Some(from) = slot.from.as_ref().filter(|f| f.source == map.source) else {
            continue;
        };
        match map.assets.iter().find(|a| a.name == from.asset) {
            Some(a) if !slot.kind.takes(a.format.name()) => out.push((
                format!("assets.{name}.from"),
                format!(
                    "`{}` is {}, but a {} slot holds {}",
                    from.asset,
                    a.format.name(),
                    slot.kind.name(),
                    slot.kind.map_formats().join(" or ")
                ),
            )),
            Some(_) => checked.push(name.clone()),
            None => out.push((
                format!("assets.{name}.from"),
                format!("{} has no asset named `{}`", map.source, from.asset),
            )),
        }
    }
    out
}

/// Sprite clips and blinks keyed on a counter the state mapping reads from
/// the screen (the name table or OAM): the screen shows a frame after the
/// game's RAM, so the model's picture would show a frame late.
/// A slot group that is only drawn (`presentation = true`, feature
/// `slots.group.presentation`) is loaded from the original's state at a
/// clip's start and never compared. In free play nothing loads it, so the
/// model must make its bodies itself: each of its kinds' entities is in
/// the model and has a hook of its own (`ext`), whose rules keep it, or is
/// placed by a level's `spawn`, for a thing that stands still.
fn presentation_groups(
    model: &Model,
    mapping: &gp_interp::mapping::Mapping,
) -> Vec<(String, String)> {
    let Some(slots) = &mapping.slots else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (gi, g) in slots.groups.iter().enumerate() {
        if !g.presentation {
            continue;
        }
        let at = format!(
            "slots.group[{gi}]{}",
            g.name.as_ref().map_or(String::new(), |n| format!(" ({n})"))
        );
        for k in &g.kinds {
            if k.refuse.is_some() || k.leave.is_some() {
                continue;
            }
            let name = &k.entity;
            let Some(e) = model.entities.get(name) else {
                out.push((
                    at.clone(),
                    format!(
                        "the group is drawn from the model's `{name}` bodies, and the model has no entity `{name}`"
                    ),
                ));
                continue;
            };
            let placed = model
                .levels
                .values()
                .any(|l| l.core.spawn.iter().any(|s| &s.entity == name));
            if e.core.ext.is_none() && !placed {
                out.push((
                    at.clone(),
                    format!(
                        "the group is presentation only: a clip's start loads its `{name}` bodies from the original and no run compares them, but in free play there is no original, so nothing would make them. Keep the model the source of truth: give the entity `{name}` a hook (`ext`) whose rules keep it, or place it in a level's `spawn` list if it stands still. A thing the model plays and can't keep that way belongs in a group that is compared"
                    ),
                ));
            }
        }
    }
    out
}

fn screen_copies(model: &Model, mapping: &gp_interp::mapping::Mapping) -> Vec<(String, String)> {
    let screen: BTreeMap<&str, &str> = mapping
        .fields
        .iter()
        .filter(|f| f.ram.is_empty() && f.cases.iter().all(|c| c.ram.is_none()))
        .filter_map(|f| {
            let from = if !f.nametable.is_empty() {
                "the name table"
            } else if !f.oam.is_empty() {
                "the sprite table (OAM)"
            } else {
                return None;
            };
            Some((f.path.strip_prefix("counters.")?, from))
        })
        .collect();
    let mut out = Vec::new();
    for (name, e) in &model.entities {
        let Some(s) = &e.core.sprite else { continue };
        let blink = s.blink.iter().map(|b| ("blink.when".to_owned(), &b.when));
        let clips = s
            .clips
            .iter()
            .enumerate()
            .map(|(i, c)| (format!("clips[{i}].when"), &c.when));
        for (at, when) in clips.chain(blink) {
            for t in when.counters.iter() {
                if let Some(from) = screen.get(t.name.as_str()) {
                    out.push((
                        format!("entities.{name}.sprite.{at}"),
                        format!(
                            "reads counter `{}`, which the state mapping reads from {from}: it is what the screen shows, a frame after the game's RAM, so the picture shows a frame late; key it on the counter the game writes",
                            t.name
                        ),
                    ));
                }
            }
        }
    }
    out
}

/// Checks each slot filled from `map`'s source against the asset it names:
/// the format fits the slot's kind, and the model's uses of it fit the
/// asset (level sizes, tileset properties and item counts, table columns,
/// sprite tiles). Returns (model path, message) for each problem and lists
/// the slots checked.
fn check_slots(model: &Model, map: &AssetMap, checked: &mut Vec<String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut found: BTreeMap<&str, &Asset> = BTreeMap::new();
    for (name, slot) in &model.assets {
        let Some(from) = slot.from.as_ref().filter(|f| f.source == map.source) else {
            continue;
        };
        let at = format!("assets.{name}.from");
        match map.asset(&from.asset) {
            None => out.push((
                at,
                format!("{} has no asset named `{}`", map.source, from.asset),
            )),
            Some(a) if !slot.kind.takes(a.format()) => out.push((
                at,
                format!(
                    "`{}` is {}, but a {} slot holds {}",
                    from.asset,
                    a.format(),
                    slot.kind.name(),
                    slot.kind.map_formats().join(" or ")
                ),
            )),
            Some(a) if slot.kind == AssetKind::Font && a.charset().is_none() => out.push((
                at,
                format!("`{}` has no charset, which a font slot needs", from.asset),
            )),
            Some(a) => {
                found.insert(name, a);
                checked.push(name.clone());
            }
        }
        // One role per metatile, or per palette.
        let items = match found.get(name.as_str()) {
            Some(Asset::Metatiles { count, .. }) => Some((*count, "metatiles")),
            Some(Asset::Palette { count, .. }) => Some((*count, "palettes")),
            _ => None,
        };
        if let Some((count, what)) = items
            && !slot.item_roles.is_empty()
            && slot.item_roles.len() != count as usize
        {
            out.push((
                format!("assets.{name}.item_roles"),
                format!("{} roles for {count} {what}", slot.item_roles.len()),
            ));
        }
    }
    for (name, l) in &model.levels {
        let at = format!("levels.{name}");
        if let Some(grid) = &l.core.grid
            && let Some(Asset::Level { width, height, .. }) = found.get(grid.as_str())
            && [*width, *height] != l.core.size
        {
            out.push((
                format!("{at}.size"),
                format!("the grid `{grid}` is {width} by {height}"),
            ));
        }
        if let (Some(tileset), Some(solid)) = (&l.core.tileset, &l.core.solid_property)
            && let Some(Asset::Metatiles { properties, .. }) = found.get(tileset.as_str())
            && !properties.iter().any(|p| &p.name == solid)
        {
            out.push((
                format!("{at}.solid_property"),
                format!("the tileset `{tileset}` has no property `{solid}`"),
            ));
        }
        for (i, s) in l.core.spawn.iter().enumerate() {
            let Some(Asset::Table { columns, .. }) = s.table.as_deref().and_then(|t| found.get(t))
            else {
                continue;
            };
            for (field, column) in &s.columns {
                if !columns.iter().any(|c| &c.name == column) {
                    out.push((
                        format!("{at}.spawn[{i}].columns.{field}"),
                        format!("the table has no column `{column}`"),
                    ));
                }
            }
        }
    }
    for (name, e) in &model.entities {
        let Some(sprite) = &e.core.sprite else {
            continue;
        };
        if let Some(Asset::Chr { tiles, .. }) = found.get(sprite.slot.as_str())
            && let Some(t) = sprite.tiles.iter().find(|t| **t >= *tiles)
        {
            out.push((
                format!("entities.{name}.sprite.tiles"),
                format!("tile {t} is past the {tiles} tiles in `{}`", sprite.slot),
            ));
        }
        if let Some(slot) = model
            .assets
            .values()
            .find(|s| s.kind == AssetKind::Palettes)
            && let Some(from) = slot.from.as_ref().filter(|f| f.source == map.source)
            && let Some(Asset::Palette { count, .. }) = map.asset(&from.asset)
            && sprite.palette >= *count
        {
            out.push((
                format!("entities.{name}.sprite.palette"),
                format!("palette {} is past the {count} palettes", sprite.palette),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of Moss Hop given its own hook code (GitHub issue 368) has a
    /// package.toml, and its evidence is still the checkout's files; a
    /// package of any other game reads its own.
    #[test]
    fn a_template_copy_with_hook_code_reads_the_templates_evidence() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let t = tempfile::tempdir().unwrap();
        for f in [
            "model.toml",
            "template.toml",
            "fidelity.toml",
            "profiles.toml",
        ] {
            fs::copy(repo.join("templates/mosshop").join(f), t.path().join(f)).unwrap();
        }
        fs::write(
            t.path().join("package.toml"),
            "[package]\nname = \"local/mosshop\"\n[hooks]\ncrate = \"ext\"\nmodels = [\"mosshop\"]\n",
        )
        .unwrap();
        let o = check_in(t.path(), None, None, t.path()).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        fs::write(
            t.path().join("template.toml"),
            "[template]\nid = \"my_hop\"\n",
        )
        .unwrap();
        assert_eq!(ref_root(t.path()), t.path());
    }

    /// A made-up model: a player, a still `post` placed by the level, a
    /// `bird` with a hook, and a `cloud` with neither.
    const MODEL: &str = r#"
[model]
schema = "0.4"
name = "cab"
title = "Cab"
description = "A made-up arcade game"
source = "cab"
view = "side"
frame_rate = "30"
systems = ["rules", "spawn", "platformer.player", "platformer.enemies"]
start_level = "main"

[model.extensions]
platformer = "0.4"

[input]
device = "arcade"

[input.actions]
left = "left"

[entities.player]
role = "player"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.post]
role = "npc"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.bird]
role = "npc"
ext = "bird"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.cloud]
role = "npc"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[levels.main]
empty = true
size = [32, 30]
tile_size = 16

[[levels.main.spawn]]
entity = "post"
x = 8
y = 8
"#;

    fn mapping(entity: &str) -> gp_interp::mapping::Mapping {
        gp_interp::mapping::Mapping::parse(&format!(
            "schema = 22\nmodel = \"cab\"\nsource = \"cab\"\nalign = \"polled\"\n\n\
             [[field]]\npath = \"entities.player[0].x\"\nram = [0x40]\n\n\
             [slots]\ncount = 1\nactive = 0x10\n\n[[slots.level]]\nlevel = \"main\"\nwhen = \"ram[0x0021] == 0\"\n\n\
             [[slots.field]]\npath = \"x\"\nram = [0x30]\n\n[[slots.kind]]\nentity = \"player\"\nids = [0]\n\n\
             [[slots.group]]\nname = \"ends\"\ncount = 2\nactive = 0x40\npresentation = true\n\n\
             [[slots.group.field]]\npath = \"x\"\nram = [0x50]\n\n\
             [[slots.group.kind]]\nentity = \"{entity}\"\nids = [0]\n"
        ))
        .unwrap()
    }

    /// A presentation group is allowed where the model makes its bodies
    /// itself (a still thing a level places, or an entity with a hook), and
    /// a person is told in words why one the model can't make is refused.
    #[test]
    fn a_presentation_group_needs_the_model_to_make_its_bodies() {
        let model = Model::parse(MODEL).unwrap();
        assert!(presentation_groups(&model, &mapping("post")).is_empty());
        assert!(presentation_groups(&model, &mapping("bird")).is_empty());
        let got = presentation_groups(&model, &mapping("cloud"));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, "slots.group[0] (ends)");
        assert!(
            got[0].1.contains("in free play there is no original"),
            "{}",
            got[0].1
        );
        let got = presentation_groups(&model, &mapping("ghost"));
        assert!(got[0].1.contains("no entity `ghost`"), "{got:?}");
    }
}
