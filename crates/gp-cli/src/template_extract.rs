//! `gp template extract` (docs/templates.md): a template turned into a
//! working local copy from the person's own ROM.
//!
//! Ported from game-printer's template.rs with the same flags, steps and
//! files (extract.toml, recipe/asset-map.toml).
//! What gameprinter's layout changed: a template is a game's package folder
//! or a folder of templates/; gameprinter has no full manifest check (the
//! old `gp template check`), so extract holds the ROM to the template's
//! pins as gameprinter's `gp template check` does. It works on an arcade
//! game: the romset is found by its identity in $GP_ROM_DIR and lifted
//! through the arcade map.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use gp_evidence::Paths;

use crate::Outcome;
use crate::template::{lifted_digest, sha256_hex};
use crate::template_build::write_plain;

pub(crate) use gp_cli_kit::templates::{MANIFEST_FILE, Template};

/// Where a packed template keeps its asset map.
const PACKED_MAP: &str = "recipe/asset-map.toml";

fn problem(file: &str, message: impl Into<String>) -> Value {
    json!({ "file": file, "message": message.into() })
}

fn finish(t: &Template, problems: Vec<Value>, mut json: Value, text: String) -> Outcome {
    let ok = problems.is_empty();
    let mut out = String::new();
    for p in &problems {
        let _ = writeln!(
            out,
            "{}: {}",
            p["file"].as_str().unwrap_or(""),
            p["message"].as_str().unwrap_or("")
        );
    }
    out.push_str(&text);
    json["ok"] = json!(ok);
    json["id"] = json!(t.id());
    json["dir"] = json!(t.dir);
    json["problems"] = json!(problems);
    Outcome {
        json,
        text: out.trim_end().to_owned(),
        exit: u8::from(!ok),
    }
}

/// One step of extract's report.
fn step(steps: &mut Vec<Value>, text: &mut String, name: &str, ok: bool, line: String) {
    let _ = write!(
        text,
        "\n  {name:<10} {}{line}",
        if ok { "" } else { "FAILED: " }
    );
    steps.push(json!({ "step": name, "ok": ok, "detail": line }));
}

/// Refuses a path inside a git work tree.
fn outside_repo(path: &Path, what: &str) -> Result<PathBuf> {
    let path =
        std::path::absolute(path).with_context(|| format!("resolving {}", path.display()))?;
    if let Some(repo) = gp_evidence::paths::enclosing_git_work_tree(&path) {
        bail!(
            "{} is inside the git work tree at {}; {what} stay outside any repo (by default in $GP_HOME/work/templates)",
            path.display(),
            repo.display()
        );
    }
    Ok(path)
}

fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

/// The ROM: the one given, or the first file in $GP_ROM_DIR (an NES image
/// or a romset zip) whose hash the template accepts.
pub(crate) fn find_rom(
    t: &Template,
    given: Option<&Path>,
    paths: &Paths,
) -> Result<Option<(PathBuf, String)>> {
    if let Some(p) = given {
        let r = crate::roms::Rom::read(p)?;
        return Ok(Some((p.to_path_buf(), r.sha256)));
    }
    // An original's image is built from its own authored.toml, and
    // written where gp template build writes it.
    if t.str("source", "how") == Some("authored") {
        let built = gp_assets::authored::Authored::load(&t.dir)
            .and_then(|a| a.build())
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let source = t.str("source", "id").map_or_else(|| t.id(), str::to_owned);
        let path = crate::template_build::image_path(paths, &source);
        write_plain(&path, &built.image)?;
        let sha = gp_evidence::source::identify_nes(&built.image)?.sha256;
        return Ok(Some((path, sha)));
    }
    if !paths.roms.is_dir() {
        return Ok(None);
    }
    let accepts = t.accepts();
    let mut folder = crate::open::RomFolder::new(paths);
    for a in &accepts {
        if let Some(p) = folder.find(a)? {
            return Ok(Some((p.to_path_buf(), a.clone())));
        }
    }
    // A romset's identity isn't an NES hash: read the zips.
    let arcade = paths.roms.join("arcade");
    let mut zips: Vec<PathBuf> = fs::read_dir(&arcade)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
                .collect()
        })
        .unwrap_or_default();
    zips.sort();
    for z in zips {
        if let Ok(r) = crate::roms::Rom::read(&z)
            && accepts.contains(&r.sha256)
        {
            return Ok(Some((z, r.sha256)));
        }
    }
    Ok(None)
}

/// Every file of a template folder, by its path inside it, sorted: no
/// `.git`, no build output (`target/`), and refusing symlinks. The MCP
/// tool template_fork copies the same files.
fn template_files(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    gp_mcp::fork::template_files(dir).map_err(anyhow::Error::msg)
}

/// The manifest text with `recipe.asset_map` pointing at the packed copy.
fn packed_manifest(text: &str) -> Result<String> {
    let mut out = String::new();
    let mut done = false;
    for line in text.lines() {
        let l = line.trim_start();
        if !done && (l.starts_with("asset_map ") || l.starts_with("asset_map=")) {
            out.push_str(&format!("asset_map = {}", toml_str(PACKED_MAP)));
            done = true;
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !done {
        bail!("{MANIFEST_FILE} has no asset_map line to point at the packed map");
    }
    Ok(out)
}

/// What a packed template holds: every template file, and the asset map
/// at PACKED_MAP with the manifest pointing there, so the copy stands alone.
fn packed_entries(t: &Template) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut entries = BTreeMap::new();
    for (rel, path) in template_files(&t.dir)? {
        entries.insert(rel, fs::read(&path)?);
    }
    if let Some(map) = t.str("recipe", "asset_map") {
        entries.insert(
            MANIFEST_FILE.to_owned(),
            packed_manifest(&t.text)?.into_bytes(),
        );
        entries.insert(PACKED_MAP.to_owned(), fs::read(t.dir.join(map))?);
    }
    Ok(entries)
}

/// `gp template extract DIR`.
pub(crate) fn extract(
    dir: &Path,
    rom_arg: Option<&Path>,
    out: Option<&Path>,
    root: Option<&Path>,
    paths: &Paths,
) -> Result<Outcome> {
    let t = Template::load(dir)?;
    let id = t.id();
    let mut problems = Vec::new();
    let mut steps = Vec::new();
    let mut text = format!(
        "template {id} ({}): {}",
        t.str("template", "tier").unwrap_or("?"),
        t.str("template", "title").unwrap_or("")
    );

    // 1. The manifest: the recipe's map and its pin.
    let format = t.str("template", "format").unwrap_or("?").to_owned();
    let map_rel = t.str("recipe", "asset_map").map(str::to_owned);
    let map_pin = t.str("recipe", "asset_map_sha256").map(str::to_owned);
    let map_text = match &map_rel {
        Some(rel) => {
            let p = t.dir.join(rel);
            Some(fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?)
        }
        None => None,
    };
    match (&map_text, &map_pin) {
        (None, _) => problems.push(problem(MANIFEST_FILE, "no recipe.asset_map to lift with")),
        (Some(m), Some(pin)) if sha256_hex(m.as_bytes()) != *pin => problems.push(problem(
            MANIFEST_FILE,
            format!(
                "recipe.asset_map_sha256 is {pin}, and {} has {}",
                map_rel.as_deref().unwrap_or(""),
                sha256_hex(m.as_bytes())
            ),
        )),
        (Some(_), None) => problems.push(problem(MANIFEST_FILE, "no recipe.asset_map_sha256")),
        _ => {}
    }
    let slots = t.slots();
    step(
        &mut steps,
        &mut text,
        "manifest",
        problems.is_empty(),
        format!("format {format}, {} slots", slots.len()),
    );
    let Some(map_text) = map_text.filter(|_| problems.is_empty()) else {
        return Ok(finish(&t, problems, json!({ "steps": steps }), text));
    };

    // 2. The ROM, by hash.
    let Some((rom_path, rom_sha)) = find_rom(&t, rom_arg, paths)? else {
        bail!(
            "no ROM the template accepts (sha256 {}); put your own dump of {} in {} (gp roms add, docs/sources.md) or give it with --rom",
            t.accepts().join(" or "),
            t.str("source", "id").unwrap_or(&id),
            paths.roms.display()
        );
    };
    let registry = crate::open::load_registry().ok();
    let which = registry
        .as_ref()
        .and_then(|r| r.by_sha256(&rom_sha))
        .map(|k| (k.id.clone(), format!("{:?}", k.status).to_lowercase()));
    if !t.accepts().contains(&rom_sha) {
        let line = format!(
            "{} has sha256 {rom_sha}{}, which the template doesn't accept ({}){}",
            rom_path.display(),
            which
                .as_ref()
                .map(|(i, _)| format!(" ({i})"))
                .unwrap_or_default(),
            t.accepts().join(", "),
            t.loads_note(&rom_sha)
        );
        problems.push(problem(MANIFEST_FILE, line.clone()));
        step(&mut steps, &mut text, "rom", false, line);
        return Ok(finish(&t, problems, json!({ "steps": steps }), text));
    }
    let note = match t.str("source", "how") {
        Some("authored") => ", built from the template's authored.toml".to_owned(),
        Some("build") => ", a build from source".to_owned(),
        _ => which
            .map(|(i, s)| format!(", {i} in the registry ({s})"))
            .unwrap_or_default(),
    };
    step(
        &mut steps,
        &mut text,
        "rom",
        true,
        format!("{} sha256 {rom_sha} accepted{note}", rom_path.display()),
    );

    // 3. Lift with the template's own asset map, into the work directory.
    // Extracting again replaces an earlier extraction's lift: the work
    // directory is the template's, rebuilt from the ROM each time, and
    // edits belong in a fork of it.
    let work = match out {
        Some(o) => o.to_path_buf(),
        None => paths.home.join("work").join("templates").join(&id),
    };
    let work = outside_repo(&work, "extracted templates")?;
    let assets_dir = work.join("assets");
    let rom = fs::read(&rom_path).with_context(|| format!("reading {}", rom_path.display()))?;
    let (lifted, about) = crate::assets::lift_files(&rom, &map_text)
        .with_context(|| map_rel.clone().unwrap_or_default())?;
    let mut files = BTreeMap::new();
    for f in lifted {
        write_plain(&assets_dir.join(&f.name), &f.bytes)?;
        files.insert(f.name, f.bytes);
    }
    let digest = lifted_digest(&files);
    let lifted_pin = t.str("recipe", "lifted_sha256").map(str::to_owned);
    let pin_ok = lifted_pin.as_ref().is_none_or(|p| *p == digest);
    let covered = gp_assets::AssetMap::parse(&map_text)
        .map(|m| format!(", {} ROM bytes", m.bytes_covered()))
        .unwrap_or_default();
    let line = format!(
        "{} assets, {} files{covered} into {}; digest {digest}{}",
        about.len(),
        files.len(),
        assets_dir.display(),
        match &lifted_pin {
            None => " (no pin in the manifest yet)".to_owned(),
            Some(p) if *p == digest => ", matches the pin".to_owned(),
            Some(p) => format!(", but the manifest pins {p}"),
        },
    );
    if !pin_ok {
        problems.push(problem(
            MANIFEST_FILE,
            format!("recipe.lifted_sha256: {line}"),
        ));
    }
    step(&mut steps, &mut text, "lift", pin_ok, line);

    // 4. The round trip: the lifted files encode back to the ROM's bytes.
    let rt = crate::assets::check_dir(&assets_dir, &rom_path, None)?;
    let rt_ok = rt.exit == 0;
    if !rt_ok {
        problems.push(problem("assets", rt.text.clone()));
    }
    let diffs = rt.json["difference_count"]
        .as_u64()
        .or(rt.json["differences"].as_u64())
        .unwrap_or(0);
    step(
        &mut steps,
        &mut text,
        "roundtrip",
        rt_ok,
        match rt.json.get("bytes_covered") {
            Some(b) => format!("{b} bytes, {diffs} differences"),
            None => format!("{diffs} differences"),
        },
    );

    // 5. The local copy: the template's files beside the lifted assets.
    let entries = packed_entries(&t)?;
    for (rel, bytes) in &entries {
        write_plain(&work.join(rel), bytes)?;
    }
    step(
        &mut steps,
        &mut text,
        "copy",
        true,
        format!("{} template files into {}", entries.len(), work.display()),
    );

    // 6. The model, with its slots checked against the lifted assets.
    let root = match root {
        Some(r) => r.to_path_buf(),
        None if t.dir.join("package.toml").is_file() => std::path::absolute(&t.dir)?,
        None => gp_evidence::paths::enclosing_git_work_tree(&std::path::absolute(&t.dir)?)
            .unwrap_or_else(|| t.dir.clone()),
    };
    let mc = crate::model::check_in(&work, Some(&assets_dir), Some(&root), &paths.home)?;
    let checked: Vec<String> = mc.json["assets_checked"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let mc_ok = mc.exit == 0;
    for p in mc.json["problems"].as_array().into_iter().flatten() {
        problems.push(problem(
            p["file"].as_str().unwrap_or(""),
            format!(
                "{} {}",
                p["path"].as_str().unwrap_or(""),
                p["message"].as_str().unwrap_or("")
            ),
        ));
    }
    let unfilled: Vec<&String> = slots.iter().filter(|s| !checked.contains(s)).collect();
    step(
        &mut steps,
        &mut text,
        "model",
        mc_ok && unfilled.is_empty(),
        format!(
            "{} facts, {} of {} slots filled and checked{}{}",
            mc.json["facts"],
            checked.len(),
            slots.len(),
            if unfilled.is_empty() {
                String::new()
            } else {
                format!(
                    "; not filled: {}",
                    unfilled
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            match mc.json["refs_skipped"].as_u64() {
                Some(n) if n > 0 => format!(
                    "; {n} evidence refs into pinned downloads not checked (not in $GP_HOME/work)"
                ),
                _ => String::new(),
            }
        ),
    );
    if !unfilled.is_empty() {
        problems.push(problem(
            MANIFEST_FILE,
            format!(
                "slots not filled by the recipe: {}",
                unfilled
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }

    // 7. What's ready, written beside the copy with every hash.
    let (hooks, has_crate) = t.hooks();
    let ok = problems.is_empty();
    let mut record = String::new();
    let _ = writeln!(
        record,
        "# Written by gp template extract (docs/templates.md). Lifted from the person's own copy: never commit this directory."
    );
    let _ = writeln!(record, "template = {}", toml_str(&id));
    let _ = writeln!(record, "format = {}", toml_str(&format));
    let _ = writeln!(record, "ok = {ok}");
    let _ = writeln!(record, "rom_sha256 = {}", toml_str(&rom_sha));
    let _ = writeln!(
        record,
        "asset_map_sha256 = {}",
        toml_str(map_pin.as_deref().unwrap_or(""))
    );
    let _ = writeln!(record, "lifted_sha256 = {}", toml_str(&digest));
    let _ = writeln!(
        record,
        "slots_ready = [{}]",
        checked
            .iter()
            .map(|s| toml_str(s))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        record,
        "ext_hooks_unimplemented = {}",
        if has_crate { 0 } else { hooks }
    );
    write_plain(&work.join("extract.toml"), record.as_bytes())?;
    let _ = write!(
        text,
        "\n  {:<10} {}: model{}, {} of {} slots{}",
        if ok { "ready" } else { "not ready" },
        work.display(),
        if t.str("template", "contract").is_some() {
            ", contract"
        } else {
            ""
        },
        checked.len(),
        slots.len(),
        if hooks > 0 && !has_crate {
            format!("; {hooks} ext hooks have no implementation yet, so those entities don't run")
        } else {
            String::new()
        }
    );
    Ok(finish(
        &t,
        problems,
        json!({
            "steps": steps,
            "out": work,
            "rom": rom_path,
            "rom_sha256": rom_sha,
            "lifted_sha256": digest,
            "slots_ready": checked,
            "ext_hooks_unimplemented": if has_crate { 0 } else { hooks },
        }),
        text,
    ))
}

/// The lifted files of a template, written into a fresh folder: an
/// original's built from its authored.toml, a ROM template's lifted from
/// the ROM it accepts (or `given`). None when there is no ROM.
pub(crate) fn lifted_dir(
    t: &Template,
    given: Option<&Path>,
    paths: &Paths,
) -> Result<Result<tempfile::TempDir, String>> {
    let Some((rom_path, _)) = crate::template_extract::find_rom(t, given, paths)? else {
        return Ok(Err(
            "no lifted files (no ROM the template accepts in $GP_ROM_DIR)".into(),
        ));
    };
    let rom = fs::read(&rom_path).with_context(|| format!("reading {}", rom_path.display()))?;
    let map_path = t.dir.join(t.str("recipe", "asset_map").unwrap_or_default());
    let map_text =
        fs::read_to_string(&map_path).with_context(|| format!("reading {}", map_path.display()))?;
    // An arcade romset lifts through its arcade map, its files all its own.
    if gp_assets::arcade::is_arcade(&map_text) {
        let (files, _) =
            gp_web_lift::arcade::lift_files(&rom, &map_text).map_err(|e| anyhow::anyhow!("{e}"))?;
        let work = paths.home.join("work");
        fs::create_dir_all(&work).with_context(|| format!("creating {}", work.display()))?;
        let tmp = tempfile::Builder::new()
            .prefix("gp-lifted-")
            .tempdir_in(&work)
            .context("making a folder for the lifted files")?;
        for f in &files {
            let to = tmp.path().join(&f.name);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
            }
            fs::write(&to, &f.bytes).with_context(|| format!("writing {}", to.display()))?;
        }
        fs::write(tmp.path().join("assets.toml"), &map_text)?;
        return Ok(Ok(tmp));
    }
    let map = gp_assets::AssetMap::parse(&map_text).map_err(anyhow::Error::msg)?;
    let (files, _) = gp_assets::lift(&rom, &map, &map_text).map_err(|e| anyhow::anyhow!("{e}"))?;
    let work = paths.home.join("work");
    fs::create_dir_all(&work).with_context(|| format!("creating {}", work.display()))?;
    let tmp = tempfile::Builder::new()
        .prefix("gp-lifted-")
        .tempdir_in(&work)
        .context("making a folder for the lifted files")?;
    for f in &files {
        let to = tmp.path().join(&f.name);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
        }
        fs::write(&to, &f.bytes).with_context(|| format!("writing {}", to.display()))?;
    }
    fs::write(tmp.path().join("assets.toml"), &map_text)?;
    // A file the lift doesn't make (a sprite set `gp sprites capture`
    // writes into the lifted folder) is taken from the template's usual
    // lifted folder, where `gp theme kit` reads it too.
    let usual = paths.home.join("work").join("assets").join(&map.source);
    for a in &map.assets {
        let to = tmp.path().join(a.file());
        if !to.exists()
            && let Ok(b) = fs::read(usual.join(a.file()))
        {
            fs::write(&to, b).with_context(|| format!("writing {}", to.display()))?;
        }
    }
    let uncaptured: Vec<&str> = map
        .assets
        .iter()
        .filter(|a| matches!(a, gp_assets::Asset::SpriteSet(_)))
        .filter(|a| !tmp.path().join(a.file()).exists())
        .map(gp_assets::Asset::name)
        .collect();
    if !uncaptured.is_empty() {
        return Ok(Err(format!(
            "the sprite set {} isn't captured in {} (gp sprites capture)",
            uncaptured.join(", "),
            usual.display()
        )));
    }
    Ok(Ok(tmp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packed_manifest_points_at_the_packed_map() {
        let text = "[template]\nid = \"t\"\n\n[recipe]\nasset_map = \"assets/t.toml\"\nasset_map_sha256 = \"x\"\n";
        let packed = packed_manifest(text).unwrap();
        assert!(packed.contains("asset_map = \"recipe/asset-map.toml\""));
        assert!(packed.contains("asset_map_sha256 = \"x\""));
        assert!(packed_manifest("[template]\nid = \"t\"\n").is_err());
    }
}
