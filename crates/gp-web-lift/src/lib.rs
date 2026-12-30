//! What the interpreter preview loads, written from a model and its lifted
//! assets ([`prep`], gp-web-prep's code), and a visitor's own ROM lifted
//! into it ([`lift_rom`]), for the public page (docs/web.md, "The public
//! page"). Everything goes through `std::fs`, so the same code runs
//! natively and on wasm32-wasip1 over the page's in-memory file system.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod arcade;
pub mod found;

use gp_interp::lifted::Bundle;
use gp_look::shown::look_dir;
use gp_model::Model;

/// What [`prep`] made, for a caller that goes on with it (gp-web-prep runs
/// its baselines on the bundle).
pub struct Prepped {
    pub model: Model,
    pub bundle: Bundle,
    /// The looks that couldn't be drawn, so the settings don't offer them.
    pub skipped: Vec<Skipped>,
    /// The looks offered with some of their lines passed over (a restyle of
    /// a slot this model hasn't got), with why.
    pub partial: Vec<Skipped>,
}

/// A theme the settings don't offer, with why: `reason` in words a player
/// reads, written to follow "because" (the public page shows "ROM theme not
/// offered: TITLE, because REASON."), and `detail` the tool's own message,
/// for the theme's maker.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Skipped {
    pub id: String,
    pub title: String,
    pub reason: String,
    pub detail: String,
}

/// The reason for a theme whose files don't load (a missing file, a
/// file's hash that differs from theme.toml's, a value out of range).
pub const NOT_READ: &str = "its files have a mistake in them";

/// The reason for a theme that loads but can't be drawn over the game's
/// art (a picture of the wrong size, a slot the game doesn't have).
fn not_drawn(lifted: bool) -> String {
    format!(
        "it doesn't fit {}",
        if lifted {
            "the art read from your ROM"
        } else {
            "this game's art"
        }
    )
}

/// The reason for a look offered with some of its lines passed over: it
/// names a slot or a picture this game's build hasn't got. The public page
/// shows "Drawn in part: TITLE, because REASON."
pub const IN_PART: &str =
    "some of its pictures are for parts of the game this version hasn't got, so they aren't drawn";

/// The reason for a look whose folder name can't name a theme in the
/// settings (`gp_present::looks::valid_id`), or is `original`.
fn not_named(id: &str) -> String {
    if id == gp_present::looks::ORIGINAL {
        "its name is the one the settings give the game's own art".into()
    } else {
        "its name isn't one the settings can list".into()
    }
}

/// What the settings make of a finished (large-art) look in `src`, named
/// `id`, for a build whose presentation text is `build_present` (its
/// `assets/present.txt`): `Err((reason, detail))` when they leave it out,
/// else the lines the runtime passes over, in words (none when it draws
/// every one). It reads the look as the runtime does when the look is
/// chosen (gp-web's `load_present` and `load_art`): look.txt, the look's
/// own present.txt over the build's, its rules, each art file they name,
/// and `gp_present::art::Art::new`. `gp theme look check` asks the same.
/// For a build an arcade model's board draws, `board` is the board's named
/// pictures ([`board_present`]), which the rules name instead.
pub fn ready_look_offer(
    id: &str,
    src: &Path,
    build_present: &str,
    board: Option<&gp_present::Present>,
    lifted: bool,
) -> Result<Vec<String>, (String, String)> {
    if !gp_present::looks::valid_id(id) || id == gp_present::looks::ORIGINAL {
        return Err((
            not_named(id),
            format!(
                "a theme's name starts with a lowercase letter and holds only lowercase letters, digits, - and _, and isn't `original`; `{id}` doesn't"
            ),
        ));
    }
    let not_read = |e: String| (NOT_READ.to_owned(), e);
    let look_file = src.join(gp_present::looks::LOOK_FILE);
    let look = std::fs::read_to_string(&look_file)
        .map_err(|e| format!("{}: {e}", gp_present::looks::LOOK_FILE))
        .and_then(|t| gp_present::looks::Look::read(&t))
        .map_err(not_read)?;
    // An arcade game drawn by its board: the rules name the board's
    // pictures (gp_look::board, docs/formats/board-art.md, "Themes").
    let present = match board {
        Some(b) => b.clone(),
        None => {
            let own_present = src.join("present.txt");
            let present_text = match std::fs::read_to_string(&own_present) {
                Ok(t) => t,
                Err(_) => build_present.to_owned(),
            };
            gp_present::text::read(&present_text)
                .map_err(|e| not_read(format!("present.txt: {e}")))?
        }
    };
    let Some(art_name) = look.art else {
        return Ok(Vec::new());
    };
    let art_text = std::fs::read_to_string(src.join(&art_name))
        .map_err(|e| not_read(format!("{art_name}, the rules look.txt names: {e}")))?;
    let rules = gp_present::art::ArtRules::read(&art_text)
        .map_err(|e| not_read(format!("{art_name}: {e}")))?;
    if let Some(f) = rules.files().iter().find(|f| !src.join(f).is_file()) {
        return Err(not_read(format!(
            "{art_name} names the picture {f}, which isn't in the theme, so the look can't be drawn"
        )));
    }
    let pictures: Vec<&str> = present.pictures.iter().map(|p| p.file.as_str()).collect();
    let passed: Vec<String> = rules
        .passed_over(&pictures)
        .into_iter()
        .map(str::to_owned)
        .collect();
    gp_present::art::Art::new(rules, &present).map_err(|e| (not_drawn(lifted), e))?;
    Ok(if passed.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "{art_name} names {} this build hasn't got ({}), and the lines naming {} are passed over",
            if passed.len() == 1 {
                "a picture"
            } else {
                "pictures"
            },
            passed.join(", "),
            if passed.len() == 1 { "it" } else { "them" },
        )]
    })
}

/// The lines of a theme stack's restyles that name a slot `model` hasn't
/// got, in words (`gp_theme::slots::check`): the runtime passes over each.
pub fn restyles_passed_over(theme: &gp_theme::Resolved, model: &Model) -> Vec<String> {
    let slots = [gp_theme::slots::ModelSlots::of(model)];
    theme
        .layers
        .iter()
        .flat_map(|l| gp_theme::slots::check(&l.theme, &slots))
        .filter(|f| f.refused)
        .map(|f| format!("{}, so the runtime passes over it", f.message))
        .collect()
}

/// The themes in `themes_dir` (each folder with a theme.toml, or with a
/// same_as.toml pointing at another template's theme), loaded as looks
/// for the model `model`, and those that don't load with why. A theme
/// whose id is `original` is left out, as `gp_look::looks::offered`
/// leaves it.
pub fn template_looks(
    themes_dir: &Path,
    model: &str,
) -> (Vec<gp_look::looks::LookSpec>, Vec<Skipped>) {
    let mut looks = Vec::new();
    let mut skipped = Vec::new();
    let Ok(rd) = std::fs::read_dir(themes_dir) else {
        return (looks, skipped);
    };
    // A finished look (`look_dir`) goes in as it is, by `add_ready_looks`.
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| gp_theme::same_as::is_theme_dir(p) && look_dir(p).is_none())
        .collect();
    dirs.sort();
    for d in dirs {
        match gp_look::looks::LookSpec::theme_for(&d, model) {
            Ok(l) if l.id == gp_present::looks::ORIGINAL => {}
            Ok(l) => looks.push(l),
            Err(e) => {
                // The id and title as theme.toml gives them (the pointed-at
                // one's for a pointer), when it parses.
                let file = gp_theme::same_as::target(&d)
                    .unwrap_or_else(|_| d.clone())
                    .join(gp_theme::format::THEME_FILE);
                let table: Option<toml::Table> = std::fs::read_to_string(file)
                    .ok()
                    .and_then(|t| t.parse().ok());
                let field = |k: &str| {
                    table
                        .as_ref()
                        .and_then(|t| t.get(k)?.as_str().map(str::to_owned))
                };
                let folder = d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let id = field("id").unwrap_or(folder);
                skipped.push(Skipped {
                    title: field("title").unwrap_or_else(|| id.clone()),
                    id,
                    reason: NOT_READ.into(),
                    detail: e,
                });
            }
        }
    }
    (looks, skipped)
}

/// The board's named pictures of the build in `out` when an arcade
/// model's board draws it (preview.json's `board` lists its lifted files,
/// under board/): what a look's rules name there. None for any other.
pub fn board_present(out: &Path) -> Result<Option<gp_present::Present>, String> {
    let cfg: serde_json::Value = serde_json::from_str(&read(&out.join("preview.json"))?)
        .map_err(|e| format!("preview.json: {e}"))?;
    if cfg["board"].as_array().is_none_or(Vec::is_empty) {
        return Ok(None);
    }
    let bundle = std::fs::read(out.join("bundle.json")).map_err(|e| format!("bundle.json: {e}"))?;
    gp_look::board::present_of(&bundle, &|n: &str| {
        std::fs::read(out.join("board").join(n)).map_err(|e| format!("board/{n}: {e}"))
    })
}

/// The theme a game says its page opens in: `theme` in the `[package]` of
/// the game folder's package.toml, a folder's name under its `themes/`
/// (GitHub issue 468). None for a game that says none.
#[must_use]
pub fn default_theme(game_dir: &Path) -> Option<String> {
    let t: toml::Table = std::fs::read_to_string(game_dir.join("package.toml"))
        .ok()?
        .parse()
        .ok()?;
    let name = t.get("package")?.get("theme")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Marks the build in `out` to open in the look `id`: `opens` in its
/// preview.json, which the page takes when its address names no theme and
/// the player has chosen none. Refused, with the looks the build has, for
/// one it does not offer.
pub fn open_in(out: &Path, id: &str) -> Result<(), String> {
    let cfg_file = out.join("preview.json");
    let mut cfg: serde_json::Value =
        serde_json::from_str(&read(&cfg_file)?).map_err(|e| format!("preview.json: {e}"))?;
    let index = out
        .join(gp_present::looks::THEMES_DIR)
        .join(gp_present::looks::INDEX_FILE);
    let mut has: Vec<String> = (cfg["look"][0].as_str().map(str::to_owned))
        .into_iter()
        .collect();
    has.extend(
        std::fs::read_to_string(&index)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v["themes"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|t| t["id"].as_str().map(str::to_owned)),
    );
    if !has.iter().any(|h| h == id) {
        return Err(format!(
            "the page can't open in the theme {id}: the build has no such theme (it has {})",
            has.join(", ")
        ));
    }
    cfg["opens"] = serde_json::Value::String(id.to_owned());
    write(&cfg_file, cfg.to_string().as_bytes())
}

/// The build opens in the theme its game names ([`default_theme`]; the
/// game's folder is the one holding `themes_dir`). A theme the build left
/// out and named in `skipped` is not said twice.
fn open_in_default(themes_dir: &Path, out: &Path, skipped: &[Skipped]) -> Result<(), String> {
    let Some(id) = themes_dir.parent().and_then(default_theme) else {
        return Ok(());
    };
    match open_in(out, &id) {
        Err(_) if skipped.iter().any(|s| s.id == id) => Ok(()),
        Err(e) => Err(format!("package.toml's theme: {e}")),
        Ok(()) => Ok(()),
    }
}

/// Copies each finished look in `themes_dir` ([`look_dir`]: a large-art
/// look, `gp_present::art`, whose art isn't drawn by gp) into
/// `out/themes/<id>/` as it is, lists it in `themes/index.json` beside the
/// looks drawn there, and marks `preview.json` as offering looks. A look
/// the settings leave out ([`ready_look_offer`]: a name that can't name a
/// theme, files that don't read, rules the build refuses) is named in
/// `skipped`, and one drawn with lines passed over in `partial` when the
/// build is the whole model (`full`): a ROM loaded only to play lacks parts
/// of the game, and a look's lines for them aren't the look's mistake.
pub fn add_ready_looks(
    themes_dir: &Path,
    out: &Path,
    (lifted, full): (bool, bool),
    skipped: &mut Vec<Skipped>,
    partial: &mut Vec<Skipped>,
) -> Result<(), String> {
    let Ok(rd) = std::fs::read_dir(themes_dir) else {
        return open_in_default(themes_dir, out, skipped);
    };
    let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    dirs.sort();
    let mut build_present: Option<String> = None;
    let mut board: Option<gp_present::Present> = None;
    let mut added = Vec::new();
    for d in dirs {
        let Some(src) = look_dir(&d) else { continue };
        let id = d
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // The title as look.txt gives it, when it reads.
        let look = std::fs::read_to_string(src.join(gp_present::looks::LOOK_FILE))
            .map_err(|e| e.to_string())
            .and_then(|t| gp_present::looks::Look::read(&t));
        let title = look
            .as_ref()
            .map_or_else(|_| id.clone(), |l| l.title.clone());
        if build_present.is_none() {
            build_present = Some(
                std::fs::read_to_string(out.join("assets").join("present.txt"))
                    .map_err(|e| format!("assets/present.txt: {e}"))?,
            );
            board = board_present(out)?;
        }
        match ready_look_offer(
            &id,
            &src,
            build_present.as_deref().unwrap_or(""),
            board.as_ref(),
            lifted,
        ) {
            Err((reason, detail)) => {
                skipped.push(Skipped {
                    title,
                    id,
                    reason,
                    detail,
                });
                continue;
            }
            Ok(lines) if full && !lines.is_empty() => partial.push(Skipped {
                id: id.clone(),
                title: title.clone(),
                reason: IN_PART.into(),
                detail: lines.join("; "),
            }),
            Ok(_) => {}
        }
        let look = look.map_err(|e| format!("{id}: {e}"))?;
        let mut files = Vec::new();
        list(&src, &src, &mut files)?;
        let to = out.join(gp_present::looks::THEMES_DIR).join(&id);
        for f in files {
            let b = std::fs::read(src.join(&f)).map_err(|e| format!("{f}: {e}"))?;
            write(&to.join(&f), &b)?;
        }
        added.push((id, look.title));
    }
    if added.is_empty() {
        return open_in_default(themes_dir, out, skipped);
    }
    let index_file = out
        .join(gp_present::looks::THEMES_DIR)
        .join(gp_present::looks::INDEX_FILE);
    let mut index: Vec<(String, String)> = std::fs::read_to_string(&index_file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["themes"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|t| {
            Some((
                t["id"].as_str()?.to_owned(),
                t["title"].as_str()?.to_owned(),
            ))
        })
        .collect();
    for (id, title) in added {
        if !index.iter().any(|(i, _)| *i == id) {
            index.push((id, title));
        }
    }
    write(
        &index_file,
        gp_present::looks::write_index(&index).as_bytes(),
    )?;
    let cfg_file = out.join("preview.json");
    let mut cfg: serde_json::Value =
        serde_json::from_str(&read(&cfg_file)?).map_err(|e| format!("preview.json: {e}"))?;
    cfg["looks"] = serde_json::Value::Bool(true);
    write(&cfg_file, cfg.to_string().as_bytes())?;
    open_in_default(themes_dir, out, skipped)
}

/// The game's level kit, beside its model (docs/level-kit.md).
pub const LEVEL_KIT: &str = "level-kit/kit.toml";

/// The regions of the stage the game's level kit names (its kit.toml's
/// `[[levels.regions]]`, which `gp level kit` copies from the rules file's
/// `[[region]]`), each with its level by the build's picture of it
/// (`level-NAME.png`) and its box in the level's pixels. None when the
/// game has no kit, or its kit names none.
pub fn regions(model_dir: &Path) -> Result<Vec<gp_present::art::Region>, String> {
    let file = model_dir.join(LEVEL_KIT);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(Vec::new());
    };
    let kit: toml::Table = toml::from_str(&text).map_err(|e| format!("{LEVEL_KIT}: {e}"))?;
    let mut out = Vec::new();
    for l in kit
        .get("levels")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let Some(level) = l.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        for r in l
            .get("regions")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let name = r
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{LEVEL_KIT}: a region of {level} has no name"))?;
            let b: Vec<i64> = r
                .get("box")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(toml::Value::as_integer).collect())
                .unwrap_or_default();
            let [x, y, w, h] = b[..] else {
                return Err(format!(
                    "{LEVEL_KIT}: the region {name}'s box isn't [x, y, w, h]"
                ));
            };
            out.push(gp_present::art::Region {
                name: name.to_owned(),
                level: format!("level-{level}.png"),
                rect: [x, y, w, h],
            });
        }
    }
    Ok(out)
}

/// Writes `bundle.json`, `profiles.toml`, `profiles/<preset>.json`,
/// `assets/` (the pictures, `present.txt` and `sound.json`) and
/// `preview.json` for the model in `model_file` with the lifted assets in
/// `assets`, drawn with `theme`. `home` is `$GP_HOME`, where a model that
/// binds sound finds its slots' captures and sound banks; without it a
/// bound slot plays nothing.
///
/// `looks` are the other looks the preview offers in its settings, each
/// drawn into `themes/<id>/` beside the bundle with `themes/index.json`
/// listing them (`gp_look::looks`); `lifted` says the assets came
/// from a ROM, so the settings offer the look `original`.
pub fn prep(
    model_file: &Path,
    assets: &Path,
    out: &Path,
    theme: &gp_theme::Resolved,
    home: Option<&Path>,
    looks: &[gp_look::looks::LookSpec],
    lifted: bool,
) -> Result<Prepped, String> {
    let model = gp_model::parts::read_at(model_file).map_err(|e| e.to_string())?;
    let model_dir = model_file.parent().unwrap_or(Path::new("."));
    prep_model(
        model, model_dir, assets, out, theme, home, looks, lifted, None,
    )
}

/// [`prep`] with the model already read; `model_dir` is the folder its
/// `profiles.toml` is in. `names` is the model whose picture names the
/// pictures take, when `model` is it with levels and parts taken out (a
/// ROM loaded only to play, [`Load::apply`]): a large-art look made on
/// that model's pictures names them so (`gp_look::present::art_named`).
#[allow(clippy::too_many_arguments)]
pub fn prep_model(
    model: Model,
    model_dir: &Path,
    assets: &Path,
    out: &Path,
    theme: &gp_theme::Resolved,
    home: Option<&Path>,
    looks: &[gp_look::looks::LookSpec],
    lifted: bool,
    names: Option<&Model>,
) -> Result<Prepped, String> {
    let bundle: Bundle = gp_look::bundle(&model, assets)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets)?;
    // `names`' kinds in its spec's order: a spec of it with only the
    // levels `model` has (a level left blank doesn't build), which orders
    // the kinds as its own does.
    let names_spec = match names {
        Some(m) => {
            let mut kinds = m.clone();
            kinds.levels.retain(|n, _| model.levels.contains_key(n));
            kinds.stages.clone_from(&model.stages);
            let assets = gp_look::bundle(&kinds, assets)?.assets;
            Some(
                gp_interp::compile::compile(&kinds, &assets)
                    .map_err(|e| format!("the model whose picture names the pictures take: {e}"))?,
            )
        }
        None => None,
    };
    let art =
        gp_look::present::art_named(&model, &spec, assets, theme, names.zip(names_spec.as_ref()))?;
    if !theme.is_empty() {
        let r = gp_theme::readability::check(&art.theme.samples, theme);
        eprint!("{}", r.text());
        if r.verdict == gp_theme::readability::Verdict::Refuse {
            return Err("the theme stack makes the game hard to read".into());
        }
    }

    write(&out.join("bundle.json"), &bundle.to_bytes())?;
    // The model in each of its other profiles, with the same assets.
    let profiles = gp_model::profile::Profiles::read_dir(model_dir)?;
    let mut profile_digests = serde_json::Map::new();
    profile_digests.insert(
        gp_model::profile::BASE.into(),
        gp_look::spec_digest(&spec).into(),
    );
    // The page applies any set of switches itself from the file's text
    // (gp_web::profile_bundle); each preset's bundle is written as well.
    if !profiles.is_empty() {
        write(
            &out.join(gp_model::profile::PROFILES_FILE),
            &std::fs::read(model_dir.join(gp_model::profile::PROFILES_FILE))
                .map_err(|e| e.to_string())?,
        )?;
    }
    for name in profiles.names().iter().skip(1) {
        let m = profiles.apply(&model, name)?;
        let b = Bundle::new(&m, bundle.assets.clone());
        let s = gp_interp::compile::compile(&m, &b.assets)?;
        profile_digests.insert(name.clone(), gp_look::spec_digest(&s).into());
        write(
            &out.join("profiles").join(format!("{name}.json")),
            &b.to_bytes(),
        )?;
    }
    write(
        &out.join("assets").join("present.txt"),
        art.present_text().as_bytes(),
    )?;
    for p in art.pictures.iter().chain(art.theme.overlay.iter()) {
        write(&out.join("assets").join(&p.file), &p.png)?;
    }
    // The model's sound, from its slots' captures under $GP_HOME (none
    // without them): the cues and song sets the preview plays live.
    // A model with hooks may keep a game's sound driver as state and give
    // its APU writes (gp_sim::Ext::apu): it gets an empty bundle to play
    // them with when it binds no sound of its own.
    let bound = model.present.as_ref().is_some_and(|p| p.sound.is_some());
    let mut cues = gp_present::sound::Cues::default();
    // An arcade model's hooks give no NES APU writes (the board's sound is
    // its own CPU and AY chips, which the model doesn't drive yet): a model
    // of a cabinet has sound only when it binds some.
    let arcade = model
        .input
        .as_ref()
        .is_some_and(|i| i.device == gp_model::model::Device::Arcade);
    let hooked = !arcade && spec.kinds.iter().any(|k| k.ext.is_some());
    let has_sound = bound || hooked;
    if !bound && hooked {
        write(
            &out.join("assets").join("sound.json"),
            gp_look::sound::web_bundle(&gp_look::sound::SoundArt::default()).as_bytes(),
        )?;
    }
    if bound {
        // Without $GP_HOME (in the browser) there are no captures or banks:
        // a model whose sound is its roles and a driver's APU writes (as one
        // ported game's is) needs neither, and a slot with no capture plays nothing.
        let sets = home
            .map(|h| gp_look::sound::slot_sets(&model, h))
            .unwrap_or_default();
        let banks = home.map(gp_sound::banks::folders).unwrap_or_default();
        let sound = gp_look::sound::art(&model, &spec, &sets, theme, &banks)?;
        for n in &sound.notes {
            eprintln!("gp-web-prep: sound: {n}");
        }
        for (rel, bytes) in &sound.files {
            if rel.starts_with("assets/sound/roles/") {
                write(&out.join(rel), bytes)?;
            }
        }
        cues = sound.cues.clone();
        write(
            &out.join("assets").join("sound.json"),
            gp_look::sound::web_bundle(&sound).as_bytes(),
        )?;
    }
    // The other looks, beside the bundle, for the settings' theme line.
    let own_look = gp_look::looks::own_look((!theme.is_empty()).then_some(theme));
    let mut index = Vec::new();
    let mut skipped = Vec::new();
    let mut partial = Vec::new();
    if !looks.is_empty() {
        let own_names: Vec<String> = art
            .present
            .pictures
            .iter()
            .map(|p| p.file.clone())
            .collect();
        let mut own = std::collections::BTreeMap::new();
        own.insert("present.txt".to_owned(), art.present_text().into_bytes());
        for p in art.pictures.iter().chain(art.theme.overlay.iter()) {
            own.insert(p.file.clone(), p.png.clone());
        }
        let mut notes = Vec::new();
        for l in looks {
            let drawn = gp_look::looks::draw(&model, &spec, assets, &cues, l, &mut notes).and_then(
                |(names, drawn)| gp_look::looks::folder(&own_names, &own, l, &names, &drawn),
            );
            match drawn {
                Ok(files) => {
                    for (rel, bytes) in files {
                        write(&out.join(rel), &bytes)?;
                    }
                    index.push((l.id.clone(), l.title.clone()));
                    // A ROM loaded only to play (`names`) has less than the
                    // model the themes were made for: what it lacks isn't
                    // the theme's to draw, so only a full build says so.
                    let passed = if names.is_none() {
                        restyles_passed_over(&l.theme, &model)
                    } else {
                        Vec::new()
                    };
                    if !passed.is_empty() {
                        notes.push(format!(
                            "look `{}` drawn in part: {}",
                            l.id,
                            passed.join("; ")
                        ));
                        partial.push(Skipped {
                            id: l.id.clone(),
                            title: l.title.clone(),
                            reason: IN_PART.into(),
                            detail: passed.join("; "),
                        });
                    }
                }
                Err(e) => {
                    notes.push(format!("look `{}` not offered: {e}", l.id));
                    skipped.push(Skipped {
                        id: l.id.clone(),
                        title: l.title.clone(),
                        reason: not_drawn(lifted),
                        detail: e,
                    });
                }
            }
        }
        for n in notes {
            eprintln!("gp-web-prep: look: {n}");
        }
        write(
            &out.join(gp_present::looks::THEMES_DIR)
                .join(gp_present::looks::INDEX_FILE),
            gp_present::looks::write_index(&index).as_bytes(),
        )?;
    }
    // An arcade model's board art (gp_look::board, docs/formats/
    // board-art.md): the lifted files it reads, copied into board/ beside
    // the bundle, which the player hands to the module (gp_board_load).
    // preview.json's `board` lists them; none for a model naming none.
    let board = gp_look::board::BoardArt::files(&model, &spec, assets)?;
    // An arcade model in the board's own units (its state mapping's
    // `board_units`): the screen pixels to a unit, which the page scales
    // its scene by and tells the board's drawing. None for any other.
    // The page plays a model whatever its mapping holds, so a mapping it
    // can't read draws as an unmarked one rather than refusing the game.
    let board_unit = (gp_interp::mapping::board_units_in(model_dir).unwrap_or(false)
        && gp_assets::arcade::is_arcade(&read(&assets.join(gp_interp::lifted::MAP_FILE))?))
    .then_some(gp_arcade::video::UNIT);
    for f in &board {
        let bytes = std::fs::read(assets.join(f)).map_err(|e| format!("{f}: {e}"))?;
        write(&out.join("board").join(f), &bytes)?;
    }
    let screen = &art.present.screen;
    let pictures: Vec<&str> = art
        .present
        .pictures
        .iter()
        .map(|p| p.file.as_str())
        .collect();
    let view = model
        .cameras
        .values()
        .next()
        .map(|c| c.size)
        .unwrap_or([256, 240]);
    // Each entity type's role and size.
    let kinds: serde_json::Map<String, serde_json::Value> = model
        .entities
        .iter()
        .map(|(n, e)| {
            (
                n.clone(),
                serde_json::json!({
                    "role": e.core.role,
                    "size": e.core.size.map(|v| v.raw() >> 16),
                }),
            )
        })
        .collect();
    let preview = serde_json::json!({
        "title": model.model.title,
        // The model's name, which the page keeps its settings by
        // (`gp-settings:NAME` in localStorage, docs/settings.md).
        "model": model.model.name,
        "spec_digest": gp_look::spec_digest(&spec),
        // Whether assets/sound.json is written, so the page doesn't ask
        // for one a model without sound hasn't (a 404 is a console error).
        "sound": has_sound,
        "profiles": profiles.names(),
        // The levels by name, in the model's order, for `?level=NAME`.
        "levels": spec.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
        // The switches, by group, for an options list.
        "switches": profiles.groups.iter().map(|g| serde_json::json!({
            "group": g.name,
            "title": g.heading(),
            "switches": g.switches.iter().map(|s| serde_json::json!({
                "name": s.name,
                "description": s.description,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "profile_digests": profile_digests,
        "frame_rate": [model.model.frame_rate.num, model.model.frame_rate.den],
        // The controls the model reads (`nes-pad`, `arcade` or `lanes-4`), so the
        // player keys and reads a gamepad by them.
        "device": model.input.as_ref().map_or(gp_model::model::Device::NesPad, |i| i.device),
        // The analog axes and the pointer the model reads (features
        // `input.axes`, `input.pointer`) with their words for the key
        // hint, null for a game of buttons.
        "input": analog_hints(&model),
        // What the model says each of its buttons does (feature
        // `input.hints`), by the device's name of the button, for the
        // legend and How to play; null when it says nothing.
        "hints": button_hints(&model),
        // The buttons the page draws on a touch screen (feature
        // `input.touch`): the layout and, for each, the device's name of
        // its button and its words; null when the model lays none out.
        "touch": touch_buttons(&model),
        // The lifted files of the model's board art, under board/.
        "board": board,
        // Screen pixels to one of an arcade model's units when its
        // positions are the board's own (null otherwise).
        "board_unit": board_unit,
        "view": view,
        "visible": screen.visible(),
        "window": screen.window(2),
        "pictures": pictures,
        "kinds": kinds,
        // The look drawn into assets/ (its id and title), whether the
        // assets were lifted from a ROM (the settings then offer
        // `original`), and whether themes/index.json lists other looks.
        "look": [own_look.0, own_look.1],
        "lifted": lifted,
        "looks": !index.is_empty(),
        "theme": {
            "layers": theme.layers.iter().map(|l| &l.theme.id).collect::<Vec<_>>(),
            "overlay": art.theme.overlay.as_ref().map(|p| &p.file),
        },
    });
    let mut preview = preview;
    // The regions of the stage the game's level kit names, which a
    // large-art look's `#+ in REGION` lines are drawn by (preview.js gives
    // them to the module); left out for a game whose kit names none.
    let regions = regions(model_dir)?;
    if !regions.is_empty() {
        preview["regions"] = serde_json::json!(
            regions
                .iter()
                .map(|r| serde_json::json!([
                    r.name, r.level, r.rect[0], r.rect[1], r.rect[2], r.rect[3]
                ]))
                .collect::<Vec<_>>()
        );
    }
    write(&out.join("preview.json"), preview.to_string().as_bytes())?;
    Ok(Prepped {
        model,
        bundle,
        skipped,
        partial,
    })
}

/// A ROM the template doesn't accept, with what it does accept, in words a
/// visitor reads.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Refused {
    pub error: String,
    pub expected: Vec<Named>,
    pub got: Named,
}

/// A ROM by its headerless SHA-256, with its registry entry when it has one.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Named {
    pub sha256: String,
    pub id: Option<String>,
    pub title: Option<String>,
    /// The title with its revision, such as `Rooftop Run (JU)`.
    pub name: Option<String>,
}

/// What [`lift_rom`] did.
pub enum Outcome {
    /// Lifted and prepared: the ROM's hash and the files written under OUT,
    /// for a game folder ([`lift_game`]) what was found and loaded, and the
    /// template's themes the settings don't offer, with why.
    Lifted {
        sha256: String,
        files: Vec<String>,
        found: Option<serde_json::Value>,
        looks_skipped: Vec<Skipped>,
        /// The looks offered with some of their lines passed over, with why.
        looks_partial: Vec<Skipped>,
    },
    Refused(Refused),
}

#[derive(serde::Deserialize)]
struct Registry {
    #[serde(default)]
    source: Vec<Entry>,
}

#[derive(serde::Deserialize)]
struct Entry {
    id: String,
    title: Option<String>,
    revision: Option<String>,
    sha256: Option<String>,
}

fn named(registry: &[Entry], sha256: &str) -> Named {
    let e = registry.iter().find(|e| {
        e.sha256
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(sha256))
    });
    Named {
        sha256: sha256.to_owned(),
        id: e.map(|e| e.id.clone()),
        title: e.and_then(|e| e.title.clone()),
        name: e.and_then(|e| {
            let t = e.title.as_deref()?;
            Some(match &e.revision {
                Some(r) => format!("{t} ({r})"),
                None => t.to_owned(),
            })
        }),
    }
}

/// The template files [`lift_rom`] reads from its directory.
pub const TEMPLATE_FILES: &[&str] = &[
    "model.toml",
    "profiles.toml",
    "template.toml",
    "asset-map.toml",
    "sources-nes.toml",
];

/// Checks `rom` against the template in `template` (its `template.toml`'s
/// `source.accepts`, named through `sources-nes.toml`), lifts it with the
/// template's asset map (`asset-map.toml`, else the manifest's
/// `recipe.asset_map`) into `out/lifted/`, and writes what the preview
/// loads into `out` ([`prep`]).
pub fn lift_rom(rom: &[u8], template: &Path, out: &Path) -> Result<Outcome, String> {
    if template.join(GAME_FILE).is_file() {
        return lift_game(rom, template, out);
    }
    let manifest: toml::Table = toml::from_str(&read(&template.join("template.toml"))?)
        .map_err(|e| format!("template.toml: {e}"))?;
    let accepts: Vec<String> = manifest
        .get("source")
        .and_then(|s| s.get("accepts"))
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let registry: Vec<Entry> = match std::fs::read_to_string(template.join("sources-nes.toml")) {
        Ok(t) => {
            toml::from_str::<Registry>(&t)
                .map_err(|e| format!("sources-nes.toml: {e}"))?
                .source
        }
        Err(_) => Vec::new(),
    };
    let expected: Vec<Named> = accepts.iter().map(|h| named(&registry, h)).collect();
    let want = expected
        .iter()
        .map(|n| match &n.name {
            Some(name) => format!("{name}, sha256 {}", n.sha256),
            None => format!("sha256 {}", n.sha256),
        })
        .collect::<Vec<_>>()
        .join(" or ");
    let label = expected
        .first()
        .and_then(|n| n.name.clone())
        .unwrap_or_else(|| "accepted".into());
    let image = match gp_evidence::source::identify_nes(rom) {
        Ok(i) => i,
        Err(e) => {
            return Ok(Outcome::Refused(Refused {
                error: format!(
                    "This file isn't an NES ROM ({e}). This page accepts the {label} ROM: {want}."
                ),
                expected,
                got: Named::default(),
            }));
        }
    };
    if !accepts
        .iter()
        .any(|h| h.eq_ignore_ascii_case(&image.sha256))
    {
        let got = named(&registry, &image.sha256);
        let what = match &got.name {
            Some(n) => format!("This is {n}, not the {label} ROM this page accepts"),
            None => format!("This is not the {label} ROM this page accepts"),
        };
        return Ok(Outcome::Refused(Refused {
            error: format!("{what}. Expected {want}; this file's is {}.", image.sha256),
            expected,
            got,
        }));
    }

    let map_file = match template.join("asset-map.toml") {
        p if p.is_file() => p,
        _ => {
            let rel = manifest
                .get("recipe")
                .and_then(|r| r.get("asset_map"))
                .and_then(|v| v.as_str())
                .ok_or("template.toml has no recipe.asset_map, and there's no asset-map.toml")?;
            template.join(rel)
        }
    };
    let map_text = read(&map_file)?;
    let map = gp_assets::AssetMap::parse(&map_text)
        .map_err(|e| format!("{}: {e}", map_file.display()))?;
    let (files, _) = gp_assets::lift(rom, &map, &map_text).map_err(|e| e.to_string())?;
    let lifted = out.join("lifted");
    for f in &files {
        write(&lifted.join(&f.name), &f.bytes)?;
    }
    // The template's themes, each drawn on the visitor's lifted art as a
    // look the settings offer beside the original.
    let model_file = gp_model::parts::main_file(template);
    let model_name = gp_model::parts::read(template)
        .map_err(|e| e.to_string())?
        .model
        .name;
    let (looks, mut looks_skipped) =
        template_looks(&template.join(gp_present::looks::THEMES_DIR), &model_name);
    let prepped = prep(
        &model_file,
        &lifted,
        out,
        &gp_theme::Resolved::none(),
        None,
        &looks,
        true,
    )?;
    looks_skipped.extend(prepped.skipped);
    let mut looks_partial = prepped.partial;
    add_ready_looks(
        &template.join(gp_present::looks::THEMES_DIR),
        out,
        (true, true),
        &mut looks_skipped,
        &mut looks_partial,
    )?;
    let mut written = Vec::new();
    list(out, out, &mut written)?;
    written.retain(|f| !f.starts_with("lifted/") && f != "result.json");
    written.sort();
    Ok(Outcome::Lifted {
        sha256: image.sha256,
        files: written,
        found: None,
        looks_skipped,
        looks_partial,
    })
}

/// The file that makes a folder a game's: `{ "game", "title",
/// "templates": [id...] }`, each template's files ([`TEMPLATE_FILES`] less
/// the registry, and its themes) in a folder named by its id, and
/// `sources-nes.toml` beside them.
pub const GAME_FILE: &str = "game.json";

#[derive(serde::Deserialize)]
struct GameFile {
    game: String,
    title: String,
    templates: Vec<String>,
    /// The levels the page plays, when it plays only some: each stage of
    /// the model's stages list whose level isn't one of them is played by
    /// the list's stand-in ([`play_only`]).
    #[serde(default)]
    levels: Option<Vec<String>>,
}

/// What preview.json says of the axes and the pointer a model reads: each
/// axis' words by its name, and the pointer's with what to do with a pad
/// in its place (null: the game needs a mouse or a finger). Null for a
/// game of buttons.
fn analog_hints(model: &Model) -> serde_json::Value {
    let Some(i) = model
        .input
        .as_ref()
        .filter(|i| !i.axes.is_empty() || i.pointer.is_some())
    else {
        return serde_json::Value::Null;
    };
    serde_json::json!({
        "axes": i.axes.iter().map(|(a, u)| (a.name(), u.hint.as_str())).collect::<BTreeMap<_, _>>(),
        "pointer": i.pointer.as_ref().map(|p| serde_json::json!({"hint": p.hint, "pad": p.pad})),
    })
}

/// A device's name of the button an action is on.
fn button_name(i: &gp_model::model::Input, action: &str) -> Option<String> {
    let v = serde_json::to_value(i.actions.get(action)?).ok()?;
    v.as_str().map(str::to_owned)
}

/// The model's on-screen buttons (`input.touch`): its layout, and each
/// button's action, the device's name of its button, what is written on
/// it and what it does in the model's words (`input.hints`; the action's
/// name without).
fn touch_buttons(model: &Model) -> serde_json::Value {
    let Some((i, t)) = model
        .input
        .as_ref()
        .and_then(|i| Some((i, i.touch.as_ref()?)))
    else {
        return serde_json::Value::Null;
    };
    serde_json::json!({
        "layout": t.layout,
        "buttons": t.buttons.iter().enumerate().filter_map(|(k, a)| Some(serde_json::json!({
            "action": a,
            "button": button_name(i, a)?,
            "label": t.labels.get(k).map_or("", String::as_str),
            "say": i.hints.get(a).unwrap_or(a),
        }))).collect::<Vec<_>>(),
    })
}

/// The model's words for its buttons (`input.hints`, by action) by the
/// device's name of each action's button; two actions on one button give
/// both, joined.
fn button_hints(model: &Model) -> serde_json::Value {
    let Some(i) = model.input.as_ref().filter(|i| !i.hints.is_empty()) else {
        return serde_json::Value::Null;
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (action, words) in &i.hints {
        let Some(name) = button_name(i, action) else {
            continue;
        };
        out.entry(name)
            .and_modify(|w| *w = format!("{w}, {words}"))
            .or_insert_with(|| words.clone());
    }
    serde_json::json!(out)
}

/// Each stage of the model's stages list (core `stages`) whose level isn't
/// in `levels` is played by the list's stand-in, as a stage the model has
/// no level for is: the stage counter, the loops and what they set go on
/// as the game's. The levels stay in the model (`?level=NAME` still plays
/// one); only the stages list changes. A model without a stages list, or
/// whose stand-in isn't in `levels`, is left as it is.
pub fn play_only(model: &mut Model, levels: &[String]) {
    let Some(st) = model.stages.as_mut() else {
        return;
    };
    if !levels.contains(&st.stand_in) {
        return;
    }
    for name in &mut st.order {
        if model.levels.contains_key(name.as_str()) && !levels.contains(name) {
            *name = st.stand_in.clone();
        }
    }
}

/// Each stage of the model's stages list whose level the model has but a
/// ROM loaded only to play hasn't (not in `levels`) is one the game passes
/// over (core `stages.skip`): that ROM's own game has no such stage, so
/// the stage counter steps past it. One game's first release has no
/// second stage and steps its stage number $53 from 1 to 3, so with that
/// ROM a later edition's model plays its first, third and fourth stages. The levels stay in the model.
pub fn skip_missing(model: &mut Model, levels: &[String]) {
    let Some(st) = model.stages.as_mut() else {
        return;
    };
    for name in &st.order {
        if model.levels.contains_key(name.as_str())
            && !levels.contains(name)
            && !st.skip.contains(name)
        {
            st.skip.push(name.clone());
        }
    }
}

/// The file of a game folder's template folder that makes it a ROM a
/// template loads only to play (its `[[loads]]`, docs/templates.md "ROMs
/// to play"): `{ "plays", "levels", "assets", "without" }`.
pub const LOAD_FILE: &str = "load.json";

/// Something of the model's that a ROM loaded only to play hasn't in its
/// own game (a `[[loads.without]]`): levels it never plays, or parts (rules
/// and entity kinds) it never runs, and the model's assets only they use,
/// which the ROM lacks and the lift leaves blank ([`found::fill`]).
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Without {
    /// What it is, in words a player reads ("stage 2").
    pub what: String,
    /// Levels of the model's the ROM's game hasn't: none may be in the
    /// load's `levels`. The lift takes them out of the model, and the game
    /// passes over their stages (core `stages.skip`), so their blank
    /// assets build no level.
    #[serde(default)]
    pub levels: Vec<String>,
    /// Rules and entity kinds of the model's the ROM's game never runs:
    /// the lift takes them out of the model ([`leave_out`]).
    #[serde(default)]
    pub parts: Vec<String>,
    /// The assets only these use, left blank.
    #[serde(default)]
    pub blank: Vec<String>,
}

/// Takes each of `parts` out of the model: a rule (its machine), or an
/// entity kind with its spawns in every level. Their evidence goes too.
/// A name that is neither is an error. A model that names a part elsewhere
/// (a rule's action that makes one, say) fails its check afterwards, so the
/// ROM's entry can't leave out a part the rest of the game uses.
pub fn leave_out(model: &mut Model, parts: &[String]) -> Result<(), String> {
    for name in parts {
        let key = if model.rules.remove(name).is_some() {
            "rules"
        } else if model.entities.remove(name).is_some() {
            for level in model.levels.values_mut() {
                level.core.spawn.retain(|s| &s.entity != name);
            }
            "entities"
        } else {
            return Err(format!(
                "the model has no rule or entity kind {name} to leave out"
            ));
        };
        let at = format!("{key}.{name}");
        model
            .evidence
            .retain(|k, _| k != &at && !k.starts_with(&format!("{at}.")));
    }
    Ok(())
}

/// A [`LOAD_FILE`].
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Load {
    /// The template whose model the ROM plays.
    pub plays: String,
    /// The model's levels the ROM has; every other stage is one the game
    /// passes over ([`skip_missing`]).
    #[serde(default)]
    pub levels: Vec<String>,
    /// For an asset of the model's the ROM's map lacks, the map's asset
    /// the model takes instead.
    #[serde(default)]
    pub assets: std::collections::BTreeMap<String, String>,
    /// What the ROM's game hasn't of the model's.
    #[serde(default)]
    pub without: Vec<Without>,
}

impl Load {
    /// The assets the ROM's game does without, each with what uses it.
    pub fn blank(&self) -> std::collections::BTreeMap<String, String> {
        let mut out = std::collections::BTreeMap::new();
        for w in &self.without {
            for a in &w.blank {
                out.insert(a.clone(), w.what.clone());
            }
        }
        out
    }

    /// Checks `without` against the model and the ROM's `levels`, then
    /// passes over the levels the ROM hasn't ([`skip_missing`]), takes the
    /// levels `without` names out of the model and the parts its game never
    /// runs ([`leave_out`]). The model must still check clean.
    pub fn apply(&self, model: &mut Model) -> Result<(), String> {
        if !self.levels.is_empty() {
            skip_missing(model, &self.levels);
        }
        for w in &self.without {
            if w.levels.is_empty() && w.parts.is_empty() {
                return Err(format!("load.json: `{}` names no level or part", w.what));
            }
            for l in &w.levels {
                if self.levels.contains(l) {
                    return Err(format!(
                        "load.json: `{}`: {l} is one of the levels the ROM has",
                        w.what
                    ));
                }
                if model.levels.remove(l).is_none() {
                    return Err(format!(
                        "load.json: `{}`: the model has no level {l}",
                        w.what
                    ));
                }
                if let Some(st) = model.stages.as_mut()
                    && st.order.contains(l)
                    && !st.skip.contains(l)
                {
                    st.skip.push(l.clone());
                }
                let at = format!("levels.{l}");
                model
                    .evidence
                    .retain(|k, _| k != &at && !k.starts_with(&format!("{at}.")));
            }
            leave_out(model, &w.parts)?;
        }
        let problems = gp_model::validate::validate(model);
        if let Some(p) = problems.first() {
            return Err(format!(
                "the model without what this ROM's game hasn't doesn't check: {p}"
            ));
        }
        Ok(())
    }

    /// The model's text with every slot filled from `source` (the loaded
    /// ROM's), and each that takes an asset in [`Load::assets`] taking the
    /// one it names.
    pub fn model_text(&self, text: &str, source: &str) -> Result<String, String> {
        let mut t: toml::Table = toml::from_str(text).map_err(|e| format!("model.toml: {e}"))?;
        if let Some(slots) = t.get_mut("assets").and_then(|a| a.as_table_mut()) {
            for (_, slot) in slots.iter_mut() {
                let Some(from) = slot.get_mut("from").and_then(|f| f.as_table_mut()) else {
                    continue;
                };
                if from.contains_key("source") {
                    from.insert("source".into(), toml::Value::String(source.to_owned()));
                }
                let Some(asset) = from.get_mut("asset") else {
                    continue;
                };
                if let Some(to) = asset.as_str().and_then(|a| self.assets.get(a)) {
                    *asset = toml::Value::String(to.clone());
                }
            }
        }
        toml::to_string(&t).map_err(|e| e.to_string())
    }
}

/// The model's text with its screens' text (`present.screens.text`) in
/// the font `map` gives the HUD's slot: a ROM loaded only to play has its
/// own font, whose charset may not name a character the model's template
/// writes (a later edition's turn screen numerals, `|` and `#`, on a
/// first release's ROM). Such a character is written as a blank, as a
/// HUD field leaves out one its font hasn't. A font the map doesn't hold
/// or with no charset changes nothing.
fn screen_text_in_font(text: &str, map: &gp_assets::AssetMap) -> Result<String, String> {
    let mut t: toml::Table = toml::from_str(text).map_err(|e| format!("model.toml: {e}"))?;
    let font = t
        .get("present")
        .and_then(|p| p.get("hud"))
        .and_then(|h| h.get("font"))
        .and_then(|f| f.as_str())
        .and_then(|slot| {
            t.get("assets")?
                .get(slot)?
                .get("from")?
                .get("asset")?
                .as_str()
        })
        .and_then(|a| map.asset(a))
        .and_then(|a| a.charset());
    let Some(charset) = font else {
        return Ok(text.to_owned());
    };
    let mut changed = false;
    let screens = t
        .get_mut("present")
        .and_then(|p| p.get_mut("screens"))
        .and_then(|s| s.as_array_mut());
    for sc in screens.into_iter().flatten() {
        let lines = sc.get_mut("text").and_then(|x| x.as_array_mut());
        for line in lines.into_iter().flatten() {
            let Some(toml::Value::String(s)) = line.get_mut("text") else {
                continue;
            };
            if s.chars().all(|c| charset.tile(c).is_some()) {
                continue;
            }
            *s = s
                .chars()
                .map(|c| if charset.tile(c).is_some() { c } else { ' ' })
                .collect();
            changed = true;
        }
    }
    if !changed {
        return Ok(text.to_owned());
    }
    toml::to_string(&t).map_err(|e| e.to_string())
}

/// The game folder's registry of the ROMs it names: `sources.toml`, else
/// `sources-nes.toml` (its name before arcade games), else none.
fn read_registry(dir: &Path) -> Result<Vec<Entry>, String> {
    for name in ["sources.toml", "sources-nes.toml"] {
        if let Ok(t) = std::fs::read_to_string(dir.join(name)) {
            return Ok(toml::from_str::<Registry>(&t)
                .map_err(|e| format!("{name}: {e}"))?
                .source);
        }
    }
    Ok(Vec::new())
}

/// The template folder's [`LOAD_FILE`], if it has one.
fn read_load(dir: &Path) -> Result<Option<Load>, String> {
    let p = dir.join(LOAD_FILE);
    if !p.is_file() {
        return Ok(None);
    }
    serde_json::from_str(&read(&p)?)
        .map(Some)
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// Any dump of the game in `dir` ([`GAME_FILE`]): the template its program
/// matches ([`found::pick`]) and the assets found in it, with those its
/// load says its game does without left blank ([`found::fill`]). A ROM no
/// template's program matches is refused; one that lacks any other asset
/// the model takes is an error.
pub fn lift_game(rom: &[u8], dir: &Path, out: &Path) -> Result<Outcome, String> {
    let game: GameFile = serde_json::from_str(&read(&dir.join(GAME_FILE))?)
        .map_err(|e| format!("{GAME_FILE}: {e}"))?;
    let registry = read_registry(dir)?;
    // An arcade game's templates take a romset zip, known by its chips.
    if arcade::is_arcade_game(dir, &game) {
        return arcade::lift_game(rom, dir, out, &game, &registry);
    }
    let mut templates = Vec::new();
    for id in &game.templates {
        let tdir = dir.join(id);
        let map_text = read(&tdir.join("asset-map.toml"))?;
        let map = gp_assets::AssetMap::parse(&map_text)
            .map_err(|e| format!("{id}: asset-map.toml: {e}"))?;
        templates.push(found::Template {
            id: id.clone(),
            dir: tdir,
            map_text,
            map,
        });
    }
    let expected: Vec<Named> = templates
        .iter()
        .map(|t| named(&registry, &t.map.sha256))
        .collect();
    let image = match gp_evidence::source::identify_nes(rom) {
        Ok(i) => i,
        Err(e) => {
            return Ok(Outcome::Refused(Refused {
                error: format!(
                    "This file isn't an NES ROM ({e}). This page takes any {} ROM.",
                    game.title
                ),
                expected,
                got: Named::default(),
            }));
        }
    };
    let picked = found::pick(rom, &templates)?;
    if picked.matched == gp_assets::find::Match::None {
        let got = named(&registry, &image.sha256);
        let what = match &got.name {
            Some(n) => format!("This is {n}, not a {} ROM", game.title),
            None => format!("This doesn't look like a {} ROM", game.title),
        };
        return Ok(Outcome::Refused(Refused {
            error: format!(
                "{what}: at most {:.0}% of the program of a {} version this page knows is in it.",
                picked.share * 100.0,
                game.title
            ),
            expected,
            got,
        }));
    }
    let t = picked.template;
    let lifted = out.join("lifted");
    let model_file = gp_model::parts::main_file(&t.dir);
    // A ROM a template loads only to play ([[loads]]): its model with the
    // assets the ROM's map lacks taken from the ones the load names.
    let load = read_load(&t.dir)?;
    let text = gp_model::parts::read_text(&t.dir).map_err(|e| e.to_string())?;
    let model_text = match &load {
        Some(l) => screen_text_in_font(&l.model_text(&text, &t.map.source)?, &t.map)?,
        None => text,
    };
    // The maps a blank asset's shape is read from (found::fill): the
    // template's own, and the map of the template a loaded ROM plays.
    let plays_map = match &load {
        Some(l) => templates
            .iter()
            .find(|x| x.id == l.plays)
            .map(|x| x.map_text.clone()),
        None => None,
    };
    let shapes: Vec<&str> = std::iter::once(t.map_text.as_str())
        .chain(plays_map.as_deref())
        .collect();
    // The assets the loaded ROM's game does without, by what uses them.
    let blank = load.as_ref().map(Load::blank).unwrap_or_default();
    let mut loads = Vec::new();
    if picked.report.is_source {
        let (files, _) = gp_assets::lift(rom, &t.map, &t.map_text).map_err(|e| e.to_string())?;
        for f in &files {
            write(&lifted.join(&f.name), &f.bytes)?;
        }
        for a in &t.map.assets {
            loads.push(found::AssetLoad {
                name: a.name().to_owned(),
                from: "same",
                without: None,
            });
        }
        // The model's assets the map hasn't (a later edition's second stage on a
        // first release's ROM), left blank.
        let names: Vec<String> = t.map.assets.iter().map(|a| a.name().to_owned()).collect();
        if load.is_some() {
            for n in found::fill(
                &model_text,
                &t.map_text,
                &t.map,
                &names,
                &lifted,
                &shapes,
                &blank.keys().cloned().collect(),
            )? {
                loads.push(found::AssetLoad {
                    without: blank.get(&n).cloned(),
                    name: n,
                    from: "blank",
                });
            }
        }
    } else {
        let names = found::lift_found(rom, &t.map, &t.map_text, &picked.report, &lifted)?;
        let mut left = Vec::new();
        if names.len() < t.map.assets.len() || load.is_some() {
            left = found::fill(
                &model_text,
                &t.map_text,
                &t.map,
                &names,
                &lifted,
                &shapes,
                &blank.keys().cloned().collect(),
            )?;
        }
        let state = |n: &str| {
            picked
                .report
                .assets
                .iter()
                .find(|a| a.name == n)
                .map_or("same", |a| a.state)
        };
        for a in &t.map.assets {
            let n = a.name();
            if names.iter().any(|x| x == n) {
                loads.push(found::AssetLoad {
                    name: n.to_owned(),
                    from: if state(n) == "changed" {
                        "changed"
                    } else {
                        "same"
                    },
                    without: None,
                });
            }
        }
        for n in left {
            loads.push(found::AssetLoad {
                without: blank.get(&n).cloned(),
                name: n,
                from: "blank",
            });
        }
    }
    let mut model =
        Model::parse(&model_text).map_err(|e| format!("{}: {e}", model_file.display()))?;
    let (looks, mut looks_skipped) = template_looks(
        &t.dir.join(gp_present::looks::THEMES_DIR),
        &model.model.name,
    );
    // A ROM loaded only to play draws the played model's pictures under
    // the names they have there, so a large-art look made on them fits it
    // (issue 13: a first release's ROM without the later edition's second
    // stage and stage-clear scene numbered its frames and palette sets apart).
    let names = load.as_ref().map(|_| model.clone());
    // The whole model, so a look's line for a picture it hasn't got is the
    // look's to fix (add_ready_looks).
    let full = load.is_none();
    if let Some(l) = &load {
        l.apply(&mut model)?;
    }
    if let Some(levels) = &game.levels {
        play_only(&mut model, levels);
    }
    let prepped = prep_model(
        model,
        &t.dir,
        &lifted,
        out,
        &gp_theme::Resolved::none(),
        None,
        &looks,
        true,
        names.as_ref(),
    )?;
    looks_skipped.extend(prepped.skipped);
    let mut looks_partial = prepped.partial;
    add_ready_looks(
        &t.dir.join(gp_present::looks::THEMES_DIR),
        out,
        (true, full),
        &mut looks_skipped,
        &mut looks_partial,
    )?;
    let mut written = Vec::new();
    list(out, out, &mut written)?;
    written.retain(|f| !f.starts_with("lifted/") && f != "result.json");
    written.sort();
    let got = named(&registry, &image.sha256);
    let tname = named(&registry, &t.map.sha256);
    let warning = match picked.matched {
        gp_assets::find::Match::Close => Some(format!(
            "This ROM's program is {:.0}% the same as {}'s, changed in places, so the game may not match this ROM's behaviour.",
            picked.share * 100.0,
            tname.name.as_deref().unwrap_or(&t.id)
        )),
        _ => None,
    };
    let info = serde_json::json!({
        "game": game.game,
        "template": t.id,
        // For a ROM loaded only to play: the template whose model it plays.
        "plays": load.as_ref().map(|l| l.plays.clone()),
        "template_name": tname.name,
        "rom_name": got.name,
        "match": picked.matched,
        "program_share": picked.share,
        "warning": warning,
        "assets": loads,
        "compared": picked.reports.iter().map(|(id, r)| serde_json::json!({
            "template": id,
            "program_share": r.code.as_ref().map_or(0.0, |c| c.share()),
            "same": r.count("same"),
            "changed": r.count("changed"),
            "missing": r.count("missing"),
        })).collect::<Vec<_>>(),
    });
    Ok(Outcome::Lifted {
        sha256: image.sha256,
        files: written,
        found: Some(info),
        looks_skipped,
        looks_partial,
    })
}

/// What `gp-web-lift` writes to `OUT/result.json` for `result`, and its
/// exit code: 0 lifted, 3 the ROM isn't one the template accepts, 2
/// couldn't run. A lifted result's `looks_skipped` lists each theme the
/// settings don't offer, `{ id, title, reason, detail }` ([`Skipped`]), and
/// `looks_partial` each one they offer with some of its lines passed over,
/// in the same shape ([`IN_PART`]).
pub fn result_json(result: Result<Outcome, String>) -> (serde_json::Value, i32) {
    match result {
        Ok(Outcome::Lifted {
            sha256,
            files,
            found,
            looks_skipped,
            looks_partial,
        }) => (
            serde_json::json!({
                "ok": true,
                "sha256": sha256,
                "files": files,
                "found": found,
                "looks_skipped": looks_skipped,
                "looks_partial": looks_partial,
            }),
            0,
        ),
        Ok(Outcome::Refused(r)) => {
            let mut v = serde_json::to_value(&r).unwrap_or_default();
            v["ok"] = false.into();
            (v, 3)
        }
        Err(e) => (serde_json::json!({ "ok": false, "error": e }), 2),
    }
}

fn list(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for e in entries {
        let e = e.map_err(|e| e.to_string())?;
        let p: PathBuf = e.path();
        if p.is_dir() {
            list(root, &p, out)?;
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Writes a file, making its folder.
pub fn write(p: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(p, bytes).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up NROM image: 16KB of PRG and 8KB of CHR counting up.
    fn made_up_rom() -> Vec<u8> {
        let mut rom = b"NES\x1a\x01\x01".to_vec();
        rom.resize(16, 0);
        rom.extend((0..16384 + 8192).map(|i| (i * 7) as u8));
        rom
    }

    #[test]
    fn screen_text_a_loaded_roms_font_has_no_tile_for_is_written_blank() {
        let map = gp_assets::AssetMap::parse(
            "schema = 1\nsource = \"rom\"\nsha256 = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n[[asset]]\nname = \"tiles\"\nformat = \"chr-2bpp\"\nregion = \"chr\"\noffset = 0\ntiles = 256\ncharset = [[0x00, \"AB \"]]\n",
        )
        .unwrap();
        let model = "[assets.font.from]\nasset = \"tiles\"\n[present.hud]\nfont = \"font\"\n[[present.screens]]\ntext = [{ at = [0, 0], text = \"AB|B\" }, { at = [0, 1], text = \"BA\" }]\n";
        let out = screen_text_in_font(model, &map).unwrap();
        let t: toml::Table = toml::from_str(&out).unwrap();
        let text = &t["present"]["screens"][0]["text"];
        assert_eq!(text[0]["text"].as_str(), Some("AB B"));
        assert_eq!(text[1]["text"].as_str(), Some("BA"));
        // Every character in the font: the text is unchanged.
        let fine = model.replace('|', "A");
        assert_eq!(screen_text_in_font(&fine, &map).unwrap(), fine);
    }

    #[test]
    fn a_rom_the_template_does_not_accept_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path();
        std::fs::write(t.join("template.toml"), "[source]\naccepts = [\"00ff\"]\n").unwrap();
        std::fs::write(
            t.join("sources-nes.toml"),
            "[[source]]\nid = \"made-up-j\"\ntitle = \"Made Up\"\nrevision = \"J\"\nsha256 = \"00ff\"\n",
        )
        .unwrap();
        let out = t.join("out");
        let Outcome::Refused(r) = lift_rom(&made_up_rom(), t, &out).unwrap() else {
            panic!("a ROM with another hash was lifted");
        };
        assert!(
            r.error
                .contains("not the Made Up (J) ROM this page accepts"),
            "{}",
            r.error
        );
        assert!(r.error.contains("sha256 00ff"), "{}", r.error);
        assert_eq!(r.expected[0].id.as_deref(), Some("made-up-j"));
        assert!(r.got.id.is_none());
        assert!(!out.exists(), "nothing is written for a refused ROM");

        let Outcome::Refused(r) = lift_rom(b"PK\x03\x04", t, &out).unwrap() else {
            panic!("a zip was lifted");
        };
        assert!(r.error.contains("isn't an NES ROM"), "{}", r.error);
    }

    /// A copy of Moss Hop's template (this repo's own game) beside its ROM
    /// as `just mosshop` builds it, so the lift runs on no commercial game.
    /// Its themes are `paper` (its own) and two that can't be offered:
    /// `unread`, whose restyle's hash isn't its file's, and `small`, whose
    /// tiles are 8 by 8 pixels where the game's are 128 by 256.
    fn mosshop_with_broken_themes(t: &Path) -> Vec<u8> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let src = repo.join("templates/mosshop");
        let rom = std::fs::read(repo.join("target/mosshop/mosshop.nes")).unwrap();
        let sha = gp_evidence::source::identify_nes(&rom).unwrap().sha256;
        for f in ["model.toml", "profiles.toml"] {
            std::fs::copy(src.join(f), t.join(f)).unwrap();
        }
        std::fs::write(
            t.join("template.toml"),
            format!("[source]\naccepts = [\"{sha}\"]\n"),
        )
        .unwrap();
        std::fs::copy(repo.join("assets/mosshop.toml"), t.join("asset-map.toml")).unwrap();
        let themes = t.join("themes");
        let paper = src.join("themes/paper");
        std::fs::create_dir_all(themes.join("paper")).unwrap();
        for e in std::fs::read_dir(&paper).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, themes.join("paper").join(p.file_name().unwrap())).unwrap();
        }
        let pix =
            "pix 1\nsize 8 8\n. transparent\n1 #555555\n".to_owned() + &"1.1.1.1.\n".repeat(8);
        let theme = |id: &str, title: &str, sha: &str| {
            format!(
                "format = \"0.1.3\"\nid = \"{id}\"\ntitle = \"{title}\"\nlicense = \"CC0-1.0\"\n\
                 for = [\"mosshop\"]\n\n[[restyle]]\nslot = \"tiles\"\nfile = \"tiles.pix\"\n\
                 origin = \"drawn\"\nlicense = \"CC0-1.0\"\nsha256 = \"{sha}\"\n"
            )
        };
        for (id, title, sha) in [
            (
                "small",
                "Small Tiles",
                gp_theme::format::sha256_hex(pix.as_bytes()),
            ),
            ("unread", "Unread", "00".repeat(32)),
        ] {
            std::fs::create_dir_all(themes.join(id)).unwrap();
            std::fs::write(themes.join(id).join("tiles.pix"), &pix).unwrap();
            std::fs::write(
                themes.join(id).join(gp_theme::format::THEME_FILE),
                theme(id, title, &sha),
            )
            .unwrap();
        }
        rom
    }

    /// A theme that doesn't load and one that doesn't draw are each named
    /// in result.json with a reason a player reads and the tool's message;
    /// the lift still succeeds, and offers the theme that draws.
    #[test]
    #[ignore = "needs Moss Hop's ROM (just mosshop)"]
    fn themes_the_lift_cannot_offer_are_named_with_why() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("template");
        std::fs::create_dir_all(&t).unwrap();
        let rom = mosshop_with_broken_themes(&t);
        let out = dir.path().join("out");
        let (json, code) = result_json(lift_rom(&rom, &t, &out));
        assert_eq!(code, 0, "{json}");
        let skipped = json["looks_skipped"].as_array().unwrap();
        assert_eq!(skipped.len(), 2, "{json}");
        let by = |id: &str| skipped.iter().find(|s| s["id"] == id).unwrap();
        let small = by("small");
        assert_eq!(small["title"], "Small Tiles");
        assert_eq!(small["reason"], "it doesn't fit the art read from your ROM");
        assert!(
            small["detail"]
                .as_str()
                .unwrap()
                .contains("is 8 by 8, not 128 by 256"),
            "{small}"
        );
        let unread = by("unread");
        assert_eq!(unread["title"], "Unread");
        assert_eq!(unread["reason"], NOT_READ);
        assert!(
            unread["detail"].as_str().unwrap().contains("SHA-256"),
            "{unread}"
        );
        // The theme that draws is offered, and the two that don't aren't.
        let index = read(&out.join("themes/index.json")).unwrap();
        assert!(index.contains("\"paper\""), "{index}");
        assert!(
            !index.contains("small") && !index.contains("unread"),
            "{index}"
        );
    }

    /// Every look the settings leave out is named with why, and every look
    /// they offer with lines passed over is named in `looks_partial`: a
    /// large-art look whose folder name can't name a theme (`8bit`), one
    /// whose rules name a picture it doesn't hold, one whose rules name a
    /// picture this build hasn't got as well as one it has (offered, in
    /// part), and a theme.toml theme whose only restyle names a slot the
    /// model hasn't got (offered, in part). Made-up themes on Moss Hop.
    #[test]
    #[ignore = "needs Moss Hop's ROM (just mosshop)"]
    fn looks_left_out_or_drawn_in_part_are_named_with_why() {
        let dir = tempfile::tempdir().unwrap();
        let t = dir.path().join("template");
        std::fs::create_dir_all(&t).unwrap();
        let rom = mosshop_with_broken_themes(&t);
        // The build's own picture names, from a first lift.
        let first = dir.path().join("first");
        let (json, code) = result_json(lift_rom(&rom, &t, &first));
        assert_eq!(code, 0, "{json}");
        assert_eq!(json["looks_partial"], serde_json::json!([]), "{json}");
        let cfg: serde_json::Value =
            serde_json::from_str(&read(&first.join("preview.json")).unwrap()).unwrap();
        let pic = cfg["pictures"][0].as_str().unwrap().to_owned();
        let look = |id: &str, art: &str, files: &[&str]| {
            let d = t.join("themes").join(id);
            write(
                &d.join("look.txt"),
                format!("gp-look 1\nid look\ntitle Look {id}\nart art.txt\n").as_bytes(),
            )
            .unwrap();
            write(
                &d.join("art.txt"),
                format!("gp-art 1\nscale 6\n{art}").as_bytes(),
            )
            .unwrap();
            for f in files {
                write(&d.join(f), b"a picture").unwrap();
            }
        };
        // look.txt's own id is a good one: the page names a look by its
        // folder, the package name's last part.
        look("8bit", "", &[]);
        look("lost", &format!("pic {pic} art/gone.png 8 8 0 0\n"), &[]);
        look(
            "gappy",
            &format!("pic {pic} art/a.png 8 8 0 0\npic frame-999-9.png art/a.png 8 8 0 0\n"),
            &["art/a.png"],
        );
        let ghost = t.join("themes/ghost");
        std::fs::create_dir_all(&ghost).unwrap();
        let pix =
            "pix 1\nsize 8 8\n. transparent\n1 #555555\n".to_owned() + &"1.1.1.1.\n".repeat(8);
        std::fs::write(ghost.join("ghost.pix"), &pix).unwrap();
        std::fs::write(
            ghost.join(gp_theme::format::THEME_FILE),
            format!(
                "format = \"0.1.3\"\nid = \"ghost\"\ntitle = \"Ghost\"\nlicense = \"CC0-1.0\"\n\
                 for = [\"mosshop\"]\n\n[[restyle]]\nslot = \"no_such_slot\"\nfile = \"ghost.pix\"\n\
                 origin = \"drawn\"\nlicense = \"CC0-1.0\"\nsha256 = \"{}\"\n",
                gp_theme::format::sha256_hex(pix.as_bytes())
            ),
        )
        .unwrap();
        let out = dir.path().join("out");
        let (json, code) = result_json(lift_rom(&rom, &t, &out));
        assert_eq!(code, 0, "{json}");
        let by = |k: &str, id: &str| -> serde_json::Value {
            json[k]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["id"] == id)
                .unwrap_or_else(|| panic!("{id} not in {k}: {json}"))
                .clone()
        };
        let eight = by("looks_skipped", "8bit");
        assert_eq!(eight["reason"], "its name isn't one the settings can list");
        assert_eq!(eight["title"], "Look 8bit");
        let lost = by("looks_skipped", "lost");
        assert_eq!(lost["reason"], NOT_READ);
        assert!(
            lost["detail"].as_str().unwrap().contains("art/gone.png"),
            "{lost}"
        );
        let gappy = by("looks_partial", "gappy");
        assert_eq!(gappy["reason"], IN_PART);
        assert!(
            gappy["detail"]
                .as_str()
                .unwrap()
                .contains("frame-999-9.png"),
            "{gappy}"
        );
        let ghost = by("looks_partial", "ghost");
        assert!(
            ghost["detail"].as_str().unwrap().contains("no_such_slot"),
            "{ghost}"
        );
        let index = read(&out.join("themes/index.json")).unwrap();
        assert!(
            index.contains("\"gappy\"") && index.contains("\"ghost\""),
            "{index}"
        );
        assert!(
            !index.contains("8bit") && !index.contains("\"lost\""),
            "{index}"
        );
    }

    /// Two made-up versions of Moss Hop's template side by side, `a`
    /// (model mosshop) and `b` (the same, named mosshop_b), whose
    /// paper theme is kept once, in `a`, with `for` naming both; `b`'s
    /// themes/paper/ holds only same_as.toml. Each is lifted from its data
    /// image and offers the paper theme, drawn the same. (`a` keeps the
    /// two themes it can't offer; they are skipped there.)
    #[test]
    #[ignore = "needs Moss Hop's ROM (just mosshop)"]
    fn a_finished_look_goes_in_as_it_is_on_both_models() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("templates");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        let rom = mosshop_with_broken_themes(&a);
        // A large-art look: look.txt naming its rules, its art, no theme.toml.
        let clay = a.join("themes/clay");
        write(
            &clay.join("look.txt"),
            b"gp-look 1\nid clay\ntitle Clay\nart art.txt\n",
        )
        .unwrap();
        write(&clay.join("art.txt"), b"gp-art 1\nscale 6\n").unwrap();
        write(&clay.join("art/hero.png"), b"not drawn by gp").unwrap();
        // Another template points at it.
        std::fs::create_dir_all(b.join("themes/clay")).unwrap();
        for f in [
            "template.toml",
            "asset-map.toml",
            "profiles.toml",
            "model.toml",
        ] {
            std::fs::copy(a.join(f), b.join(f)).unwrap();
        }
        std::fs::write(
            b.join("themes/clay").join(gp_theme::same_as::SAME_AS_FILE),
            "theme = \"../../../a/themes/clay\"\n",
        )
        .unwrap();
        for t in [&a, &b] {
            let out = dir.path().join("out").join(t.file_name().unwrap());
            let (json, code) = result_json(lift_rom(&rom, t, &out));
            assert_eq!(code, 0, "{json}");
            let skipped = json["looks_skipped"].as_array().unwrap();
            assert!(!skipped.iter().any(|s| s["id"] == "clay"), "{json}");
            let index = read(&out.join("themes/index.json")).unwrap();
            assert!(
                index.contains("{\"id\": \"clay\", \"title\": \"Clay\"}"),
                "{index}"
            );
            assert_eq!(
                std::fs::read(out.join("themes/clay/art/hero.png")).unwrap(),
                b"not drawn by gp"
            );
            assert!(
                read(&out.join("themes/clay/art.txt"))
                    .unwrap()
                    .starts_with("gp-art 1")
            );
            let cfg: serde_json::Value =
                serde_json::from_str(&read(&out.join("preview.json")).unwrap()).unwrap();
            assert_eq!(cfg["looks"], true);
        }
    }

    #[test]
    #[ignore = "needs Moss Hop's ROM (just mosshop)"]
    fn a_shared_theme_is_offered_on_both_models() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("templates");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        // Its two broken themes stay in `a` and are skipped there.
        let rom = mosshop_with_broken_themes(&a);
        let paper = a.join("themes/paper/theme.toml");
        let text = read(&paper).unwrap();
        assert!(text.contains("for = [\"mosshop\"]"), "{text}");
        std::fs::write(
            &paper,
            text.replace("for = [\"mosshop\"]", "for = [\"mosshop\", \"mosshop_b\"]"),
        )
        .unwrap();
        std::fs::create_dir_all(b.join("themes/paper")).unwrap();
        for f in ["template.toml", "asset-map.toml", "profiles.toml"] {
            std::fs::copy(a.join(f), b.join(f)).unwrap();
        }
        let model = read(&a.join("model.toml")).unwrap();
        std::fs::write(
            b.join("model.toml"),
            model.replacen("name = \"mosshop\"", "name = \"mosshop_b\"", 1),
        )
        .unwrap();
        std::fs::write(
            b.join("themes/paper").join(gp_theme::same_as::SAME_AS_FILE),
            "theme = \"../../../a/themes/paper\"\n",
        )
        .unwrap();
        let mut looks = Vec::new();
        for t in [&a, &b] {
            let out = dir.path().join("out").join(t.file_name().unwrap());
            let (json, code) = result_json(lift_rom(&rom, t, &out));
            assert_eq!(code, 0, "{json}");
            let skipped: Vec<&str> = json["looks_skipped"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|s| s["id"].as_str())
                .collect();
            assert!(!skipped.contains(&"paper"), "{json}");
            let index = read(&out.join("themes/index.json")).unwrap();
            assert!(index.contains("\"paper\""), "{index}");
            let mut files = Vec::new();
            list(
                &out.join("themes/paper"),
                &out.join("themes/paper"),
                &mut files,
            )
            .unwrap();
            files.sort();
            let drawn: Vec<(String, Vec<u8>)> = files
                .iter()
                .map(|f| {
                    (
                        f.clone(),
                        std::fs::read(out.join("themes/paper").join(f)).unwrap(),
                    )
                })
                .collect();
            assert!(drawn.iter().any(|(f, _)| f == gp_present::looks::LOOK_FILE));
            looks.push(drawn);
        }
        assert_eq!(
            looks[0], looks[1],
            "the paper look is drawn the same for both"
        );

        // A pointer to a theme whose `for` doesn't name the model isn't
        // offered, and says why.
        std::fs::write(&paper, text).unwrap();
        let out = dir.path().join("out/b-not-for");
        let (json, code) = result_json(lift_rom(&rom, &b, &out));
        assert_eq!(code, 0, "{json}");
        let skipped = &json["looks_skipped"][0];
        assert_eq!(skipped["id"], "paper", "{json}");
        assert_eq!(skipped["reason"], NOT_READ);
        assert!(
            skipped["detail"]
                .as_str()
                .unwrap()
                .contains("is for mosshop, not `mosshop_b`"),
            "{skipped}"
        );
    }

    /// A made-up model: two levels in a stages list, a `scene` rule and a
    /// `carrier` kind spawned in both, each with evidence.
    const TWO: &str = r#"
[model]
schema = "0.4.0"
name = "two"
title = "Two"
view = "side"
frame_rate = "60"
start_level = "one"
extensions = { platformer = "0.4.0" }
systems = ["rules", "entity_states", "counters", "spawn", "platformer.player", "platformer.enemies", "platformer.contact", "exits", "camera"]

[input]
device = "nes-pad"
actions = { left = "left", right = "right", jump = "a" }

[assets.tiles]
kind = "tiles"
role = "graphics"

[assets.blocks]
kind = "metatiles"
role = "tileset"
item_roles = ["sky", "terrain"]

[assets.map]
kind = "level-grid"
role = "layout"

[entities.hero]
role = "player"
size = [16, 16]
hitbox = { x = 2, y = 0, w = 12, h = 16 }

[entities.carrier]
role = "npc"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }
sprite = { slot = "tiles", tiles = [0x20], width = 1, palette = 0 }

[levels.one]
grid = "map"
tileset = "blocks"
solid_property = "solid"
tile_size = 16
size = [16, 15]

[[levels.one.spawn]]
entity = "hero"
x = 24
y = 176

[[levels.one.spawn]]
entity = "carrier"
x = 100
y = 176

[levels.two]
grid = "map"
tileset = "blocks"
solid_property = "solid"
tile_size = 16
size = [16, 15]

[[levels.two.spawn]]
entity = "hero"
x = 24
y = 176

[[levels.two.spawn]]
entity = "carrier"
x = 100
y = 176

[stages]
order = ["one", "two"]
stand_in = "one"
counter = "stage"

[counters.stage]

[rules.game]
initial = "playing"

[[rules.game.states.playing.transition]]
on = "player.died"
to = "playing"
do = ["restart-level"]

[rules.scene]
initial = "waiting"

[[rules.scene.states.waiting.transition]]
after = 60
to = "shown"

[[rules.scene.states.shown.transition]]
after = 60
to = "waiting"

[evidence.input]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence.assets]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence.entities]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence.levels]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence.stages]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence.rules]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence."entities.carrier"]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:1" }]

[evidence."entities.carrier.size"]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:2" }]

[evidence."rules.scene"]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:3" }]

[evidence."levels.two"]
source = "stated"
confidence = 100
refs = [{ at = "notes.txt:4" }]
"#;

    fn load(levels: &[&str], without: Vec<Without>) -> Load {
        Load {
            plays: "game".into(),
            levels: levels.iter().map(|l| (*l).to_owned()).collect(),
            assets: Default::default(),
            without,
        }
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_part_left_out_goes_with_its_spawns_and_evidence() {
        let mut model = Model::parse(TWO).unwrap();
        let problems = gp_model::validate::validate(&model);
        assert!(problems.is_empty(), "{problems:?}");
        leave_out(&mut model, &strings(&["scene", "carrier"])).unwrap();
        assert!(!model.rules.contains_key("scene"));
        assert!(!model.entities.contains_key("carrier"));
        for l in model.levels.values() {
            assert!(l.core.spawn.iter().all(|s| s.entity == "hero"));
        }
        assert!(
            model
                .evidence
                .keys()
                .all(|k| !k.contains("carrier") && !k.contains("scene"))
        );
        assert!(model.evidence.contains_key("levels.two"));
        assert!(gp_model::validate::validate(&model).is_empty());
        let e = leave_out(&mut model, &strings(&["nothing"])).unwrap_err();
        assert!(e.contains("no rule or entity kind nothing"), "{e}");
    }

    #[test]
    fn a_load_takes_out_what_its_game_does_without() {
        let mut model = Model::parse(TWO).unwrap();
        let l = load(
            &["one"],
            vec![
                Without {
                    what: "level two".into(),
                    levels: strings(&["two"]),
                    blank: strings(&["map2"]),
                    ..Default::default()
                },
                Without {
                    what: "the scene".into(),
                    parts: strings(&["scene", "carrier"]),
                    blank: strings(&["tiles2"]),
                    ..Default::default()
                },
            ],
        );
        assert_eq!(
            l.blank().into_iter().collect::<Vec<_>>(),
            [
                ("map2".to_owned(), "level two".to_owned()),
                ("tiles2".to_owned(), "the scene".to_owned())
            ]
        );
        l.apply(&mut model).unwrap();
        // Level two is gone and passed over; the order stays the game's.
        assert!(!model.levels.contains_key("two"));
        let st = model.stages.as_ref().unwrap();
        assert_eq!(st.order, ["one", "two"]);
        assert_eq!(st.skip, ["two"]);
        assert!(!model.evidence.contains_key("levels.two"));
        assert!(!model.rules.contains_key("scene") && !model.entities.contains_key("carrier"));
    }

    #[test]
    fn a_load_that_names_what_its_rom_has_or_nothing_is_refused() {
        let without = |levels: &[&str], parts: &[&str]| Without {
            what: "x".into(),
            levels: strings(levels),
            parts: strings(parts),
            blank: Vec::new(),
        };
        let refused = |l: Load| l.apply(&mut Model::parse(TWO).unwrap()).unwrap_err();
        let e = refused(load(&["one", "two"], vec![without(&["two"], &[])]));
        assert!(e.contains("two is one of the levels the ROM has"), "{e}");
        let e = refused(load(&["one"], vec![without(&["three"], &[])]));
        assert!(e.contains("no level three"), "{e}");
        let e = refused(load(&["one"], vec![without(&[], &[])]));
        assert!(e.contains("names no level or part"), "{e}");
        // The player can't be left out: the model no longer checks.
        let e = refused(load(&["one", "two"], vec![without(&[], &["hero"])]));
        assert!(e.contains("doesn't check"), "{e}");
    }

    /// A made-up model with four stages after Moss Hop's level: s2 and s3
    /// are levels, s4 isn't. Stages s2 and s3 are copies of main.
    fn staged_model() -> Model {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/mosshop/model.toml");
        let text = format!(
            "{}\n[stages]\norder = [\"main\", \"s2\", \"s3\", \"s4\"]\nstand_in = \"main\"\ncounter = \"lives\"\n",
            read(&file).unwrap()
        );
        let mut model = Model::parse(&text).unwrap();
        let main = model.levels["main"].clone();
        model.levels.insert("s2".into(), main.clone());
        model.levels.insert("s3".into(), main);
        model.model.start_level = Some("main".into());
        model
    }

    /// A stages list whose levels the page doesn't all play: with the page
    /// playing main only, main plays the slot of each stage the model has
    /// a level for, a slot with no level is left as the model plays it,
    /// and the levels stay in the model.
    #[test]
    fn a_stage_whose_level_the_page_does_not_play_is_the_stand_ins() {
        let mut model = staged_model();
        play_only(&mut model, &["main".to_owned()]);
        assert_eq!(
            model.stages.as_ref().unwrap().order,
            ["main", "main", "main", "s4"]
        );
        assert!(model.levels.contains_key("s2"));
        // A list that leaves the stand-in out changes nothing.
        let mut other = staged_model();
        play_only(&mut other, &["s2".to_owned()]);
        assert_eq!(
            other.stages.as_ref().unwrap().order,
            ["main", "s2", "s3", "s4"]
        );
    }

    /// A ROM loaded only to play whose own game has no s2 (a template's
    /// [[loads]]): s2 is a stage it passes over, not one main plays, and
    /// the order and the levels stay as they are.
    #[test]
    fn a_stage_a_loaded_rom_has_no_level_for_is_skipped() {
        let mut model = staged_model();
        let levels = ["main", "s3"].map(str::to_owned);
        skip_missing(&mut model, &levels);
        let st = model.stages.as_ref().unwrap();
        assert_eq!(st.order, ["main", "s2", "s3", "s4"]);
        assert_eq!(st.skip, ["s2"]);
        assert!(model.levels.contains_key("s2"));
        // Valid but for the evidence the made-up stages list hasn't got.
        let problems: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(problems.is_empty(), "{problems:?}");
    }

    /// A finished look for an arcade game names the board's pictures: it
    /// is offered against the board's names, and one naming only the
    /// build's NES-style pictures is left out with why.
    /// A game names the theme its page opens in, a build may name another,
    /// and one the build has not got is refused by name (GitHub issue
    /// 468).
    #[test]
    fn a_build_opens_in_the_theme_its_game_names() {
        let d = tempfile::tempdir().unwrap();
        let (game, out) = (d.path().join("game"), d.path().join("out"));
        std::fs::create_dir_all(game.join("themes")).unwrap();
        std::fs::create_dir_all(out.join("themes")).unwrap();
        std::fs::write(
            game.join("package.toml"),
            "[package]\nname = \"local/game\"\ntheme = \"dusk\"\n",
        )
        .unwrap();
        std::fs::write(
            out.join("preview.json"),
            r#"{"look": ["game", "Game"], "looks": true}"#,
        )
        .unwrap();
        std::fs::write(
            out.join("themes/index.json"),
            gp_present::looks::write_index(&[
                ("dawn".to_owned(), "Dawn".to_owned()),
                ("dusk".to_owned(), "Dusk".to_owned()),
            ]),
        )
        .unwrap();
        let opens = || {
            let cfg: serde_json::Value =
                serde_json::from_str(&read(&out.join("preview.json")).unwrap()).unwrap();
            cfg["opens"].clone()
        };
        let (mut skipped, mut partial) = (Vec::new(), Vec::new());
        add_ready_looks(
            &game.join("themes"),
            &out,
            (false, true),
            &mut skipped,
            &mut partial,
        )
        .unwrap();
        assert_eq!(opens(), "dusk");
        open_in(&out, "dawn").unwrap();
        assert_eq!(opens(), "dawn");
        let e = open_in(&out, "noon").unwrap_err();
        assert!(e.contains("noon") && e.contains("game, dawn, dusk"), "{e}");
    }

    #[test]
    fn a_look_over_a_board_is_read_against_the_boards_names() {
        let d = tempfile::tempdir().unwrap();
        let look = d.path().join("flat");
        std::fs::create_dir_all(look.join("art")).unwrap();
        std::fs::write(
            look.join("look.txt"),
            "gp-look 1\nid flat\ntitle Flat\nart art.txt\n",
        )
        .unwrap();
        std::fs::write(look.join("art/a.png"), b"made up").unwrap();
        let board = gp_present::Present {
            pictures: ["stage", "sprite-player-02"]
                .iter()
                .map(|f| gp_present::Picture {
                    file: (*f).to_owned(),
                    size: [32, 32],
                })
                .collect(),
            ..gp_present::Present::default()
        };
        // The build's own presentation isn't read for a board's look.
        let build = "";
        std::fs::write(look.join("art.txt"), "gp-art 1\npic sprite-player-02 art/a.png 32 32 0 0\npic sprite-player-ff art/a.png 32 32 0 0\n").unwrap();
        let said = ready_look_offer("flat", &look, build, Some(&board), true).unwrap();
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("sprite-player-ff"), "{said:?}");
        std::fs::write(
            look.join("art.txt"),
            "gp-art 1\npic frame-1-0.png art/a.png 16 16 0 0\n",
        )
        .unwrap();
        let (reason, detail) =
            ready_look_offer("flat", &look, build, Some(&board), true).unwrap_err();
        assert!(
            detail.contains("none of the pictures"),
            "{reason}: {detail}"
        );
    }
}
