//! `template_fork` (docs/mcp.md): a template copied for the person, which
//! every other tool then names. A template is a game's folder holding
//! `template.toml` and a model and nothing from a ROM: each folder under
//! the repo's `templates/` (Moss Hop and the games made here) and each game
//! folder of the games checkout (each ported game) is one.
//!
//! The whole folder is copied, subfolders too (`level-kit/`, `baselines/`,
//! `themes/`, `ext/`), leaving out what never belongs in a copy: build
//! output, git's files and any file that is a ROM image. Then the copy's
//! lifted assets (its art, sound and levels) are made when that is cheap
//! and offline: built from `authored.toml` for a game made here, lifted
//! from the person's own ROM when one is found. Otherwise the reply says
//! the next step, so a copy is never left unable to run without a word.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gp_model::MODEL_FILE;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Config, Reply};

/// The manifest every template holds.
pub const MANIFEST: &str = "template.toml";

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForkArgs {
    /// The template: its folder's name under the repo's templates/ or in
    /// the games checkout (`mosshop`, `rooftop`), or its template id
    /// (`rooftop-oe`).
    pub template: String,
    /// The new copy's name: letters, digits and `_`.
    pub copy: String,
}

/// Every template folder the tools see, by its folder's name: the repo's
/// `templates/` first, then the games checkout's game folders. A name the
/// repo already has is taken from the repo.
pub fn template_dirs(config: &Config) -> Vec<(String, PathBuf)> {
    let roots = [Some(config.repo.join("templates")), config.games.clone()];
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for root in roots.into_iter().flatten() {
        let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(&root)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.join(MANIFEST).is_file())
            .filter_map(|p| Some((p.file_name()?.to_str()?.to_owned(), p)))
            .collect();
        dirs.sort();
        for (name, dir) in dirs {
            if seen.insert(name.clone()) {
                out.push((name, dir));
            }
        }
    }
    out
}

/// A template's manifest as plain TOML, when it has one that parses.
pub fn manifest(dir: &Path) -> Option<toml::Table> {
    fs::read_to_string(dir.join(MANIFEST)).ok()?.parse().ok()
}

fn get<'a>(m: Option<&'a toml::Table>, table: &str, key: &str) -> Option<&'a str> {
    m?.get(table)?.get(key)?.as_str()
}

/// A template by its folder's name or its template id.
pub fn find(config: &Config, name: &str) -> Result<PathBuf, String> {
    if !crate::is_source_name(name) {
        return Err(format!("`{name}` isn't a template name"));
    }
    // A folder under templates/ with a model and no manifest is still
    // copied, as template_fork always did.
    let plain = config.repo.join("templates").join(name);
    let dirs = template_dirs(config);
    let found = dirs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, d)| d.clone())
        .or_else(|| gp_model::parts::exists(&plain).then_some(plain))
        .or_else(|| {
            dirs.iter()
                .find(|(_, d)| get(manifest(d).as_ref(), "template", "id") == Some(name))
                .map(|(_, d)| d.clone())
        });
    let Some(dir) = found else {
        let games = match &config.games {
            Some(g) => format!(" or in the games checkout at {}", g.display()),
            None => " (the server found no games checkout: set GP_GAMES_DIR and start it again to see the ported games)".into(),
        };
        return Err(format!(
            "there's no template `{name}` under the repo's templates/{games}; registry_search lists the templates"
        ));
    };
    if !gp_model::parts::exists(&dir) {
        return Err(format!("{} has no {MODEL_FILE}", dir.display()));
    }
    Ok(dir)
}

/// Every file of a template folder, by its path inside it, sorted: no
/// `.git`, no build output (`target/`), and refusing symlinks. `gp template
/// extract` and `pack` copy the same files.
pub fn template_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("reading {}: {e}", dir.display()))?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        for e in entries {
            let path = e.path();
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let ft = e
                .file_type()
                .map_err(|err| format!("reading {rel}: {err}"))?;
            if ft.is_symlink() {
                return Err(format!(
                    "{rel} is a symlink; a template holds only plain files"
                ));
            } else if ft.is_dir() {
                if e.file_name() == ".git" || e.file_name() == "target" {
                    continue;
                }
                walk(base, &path, out)?;
            } else if ft.is_file() {
                out.push((rel, path));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// True for a file that starts as an NES image or a zip (an arcade
/// romset) does. A template never holds one; one left in a game's folder
/// by hand isn't copied.
fn is_rom_image(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && (gp_evidence::source::looks_like_nes(&head) || head == *b"PK\x03\x04")
}

pub fn fork(config: &Config, a: ForkArgs) -> Result<Reply, String> {
    let to = config.copy_dir(&a.copy)?;
    let from = find(config, &a.template)?;
    if to.exists() {
        return Err(format!("the copy `{}` already exists", a.copy));
    }
    let files = template_files(&from).map_err(|e| {
        format!(
            "{e}, so {} isn't copied; put the file itself there first",
            from.display()
        )
    })?;
    // Copied under another name and renamed into place, so a fork that
    // stopped halfway is never taken for a copy.
    let tmp = config
        .work
        .join(format!(".{}.tmp-{}", a.copy, std::process::id()));
    fs::create_dir_all(&tmp).map_err(|e| format!("creating {}: {e}", tmp.display()))?;
    let mut copied = Vec::new();
    let mut left_out = Vec::new();
    for (rel, path) in files {
        if is_rom_image(&path) {
            left_out.push(json!({ "path": rel, "why": "a ROM image; a template never holds one" }));
            continue;
        }
        let dst = tmp.join(&rel);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|e| format!("creating {}: {e}", p.display()))?;
        }
        fs::copy(&path, &dst).map_err(|e| format!("copying {rel}: {e}"))?;
        copied.push(rel);
    }
    // Any session opened in the copy's folder has gp's server (GitHub
    // issue 389).
    crate::server::write_project(&tmp)?;
    fs::rename(&tmp, &to).map_err(|e| format!("renaming {} into place: {e}", tmp.display()))?;

    let m = manifest(&to);
    let m = m.as_ref();
    let (_, model) = crate::tools::load_model(&to)?;
    let source = model.model.source.clone();
    let title = get(m, "template", "title")
        .map(str::to_owned)
        .unwrap_or_else(|| model.model.title.clone());
    let tier = get(m, "template", "tier");
    let mut out = json!({
        "copy": a.copy,
        "template": a.template,
        "id": get(m, "template", "id"),
        "title": title,
        "tier": tier,
        "from": from,
        "dir": to,
        "files": copied,
    });
    if !left_out.is_empty() {
        out["left_out"] = json!(left_out);
    }
    let (ready, made, next) = make_assets(config, &from, &to, m, source.as_deref(), &title);
    out["ready"] = json!(ready);
    out["assets"] = made;
    if let Some(n) = next {
        out["next"] = json!(n);
    }
    let mut notes = notes(m, tier);
    // gp's record of the copy, which `gp game keep` and `drop` count from.
    let record: [&std::ffi::OsStr; 4] = [
        "game".as_ref(),
        "changed".as_ref(),
        "--made".as_ref(),
        to.as_os_str(),
    ];
    if let Err(e) = crate::run_gp(config, &record) {
        notes.push(format!(
            "gp couldn't start its record of the copy, which gp game keep and gp game drop count from ({e}); gp game changed {} starts it",
            to.display()
        ));
    }
    if !notes.is_empty() {
        out["notes"] = json!(notes);
    }
    Ok(Reply::ok(out))
}

/// True when a directory holds a lift: its asset map, `assets.toml`.
fn lifted(dir: &Path) -> bool {
    dir.join(gp_assets::MAP_FILE).is_file()
}

/// How the assets of the game in `dir` are made, for a message: a game made
/// here holds them as text, and a port's come from its ROM.
pub fn how_made(dir: &Path) -> String {
    if dir.join(gp_assets::authored::AUTHORED_FILE).is_file() {
        format!(
            "gp template build {} makes them again from its authored.toml",
            dir.display()
        )
    } else {
        "lift them from its ROM with gp assets lift".to_owned()
    }
}

/// Builds a made-here game's pictures and tables from its `authored.toml`
/// with the gp at `gp` (`gp template build DIR`). It writes nothing in the
/// game's folder.
pub fn build_authored(gp: &Path, dir: &Path) -> Result<(), String> {
    let o = std::process::Command::new(gp)
        .args(["--json", "template", "build"])
        .arg(dir)
        .env("GP_NO_HINTS", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("running {}: {e}", gp.display()))?;
    // Exit 1 is a pin of template.toml behind its text (the build says so
    // to `--write`): the assets are made all the same.
    if matches!(o.status.code(), Some(0 | 1)) {
        return Ok(());
    }
    Err(format!(
        "the game's pictures and tables didn't build ({}): {}",
        how_made(dir),
        String::from_utf8_lossy(&o.stderr).trim()
    ))
}

/// The assets the copy in `dir` runs on ([`Config::assets_of`]), there to be
/// read: those of a game made here are built first when they are gone
/// (GitHub issue 388). What it can't make it says how to make.
pub fn ready_assets(config: &Config, dir: &Path, source: Option<&str>) -> Result<PathBuf, String> {
    // One build of them at a time: a second call waits and finds them.
    static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let at = config
        .assets_of(dir, source)
        .ok_or("the model names no source, so start the server with --assets")?;
    let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if lifted(&at) {
        return Ok(at);
    }
    if config.assets.is_some() {
        return Err(format!(
            "the server was started with --assets {}, which holds none; start it with this game's, or without --assets",
            at.display()
        ));
    }
    if dir.join(gp_assets::authored::AUTHORED_FILE).is_file() {
        build_authored(&config.gp, dir)?;
        if lifted(&at) {
            return Ok(at);
        }
    }
    Err(format!(
        "no assets for this copy in {}: {}",
        at.display(),
        how_made(dir)
    ))
}

/// The copy's lifted assets: there already, made now when that is cheap
/// and offline, or the next step that makes them. Returns whether the
/// copy is ready, what was found or done, and the next step if any.
fn make_assets(
    config: &Config,
    from: &Path,
    copy: &Path,
    m: Option<&toml::Table>,
    source: Option<&str>,
    title: &str,
) -> (bool, Value, Option<String>) {
    let Some(dir) = config.assets_of(copy, source) else {
        return (
            false,
            json!({ "present": false }),
            Some("the model names no source, so there are no assets to make for it; the tools that run it will say what they miss".into()),
        );
    };
    if lifted(&dir) {
        return (true, json!({ "dir": dir, "present": true }), None);
    }
    let found = json!({ "dir": dir, "present": false });
    if config.assets.is_some() {
        return (
            false,
            found,
            Some(format!(
                "the server was started with --assets {}, which holds no lift; start it with the assets of this game, or without --assets",
                dir.display()
            )),
        );
    }
    let how = get(m, "source", "how");
    // The map as the template has it: a path relative to the template's
    // folder may reach outside it (Moss Hop's is the repo's assets/).
    let map = get(m, "recipe", "asset_map").map(|r| from.join(r));
    let ran = |args: &[&std::ffi::OsStr], what: &str, step: String| {
        let mut v = found.clone();
        match crate::run_gp(config, args) {
            Ok(_) if lifted(&dir) => {
                v["present"] = json!(true);
                v["made"] = json!(what);
                (true, v, None)
            }
            Ok((code, j)) => {
                v["tried"] = json!(what);
                v["error"] = json!(format!("gp exited {code}: {j}"));
                (false, v, Some(step))
            }
            Err(e) => {
                v["tried"] = json!(what);
                v["error"] = json!(e);
                (false, v, Some(step))
            }
        }
    };
    match how {
        Some("authored") => {
            let step = format!(
                "build its assets from its authored.toml: gp template build {}",
                copy.display()
            );
            ran(
                &["template".as_ref(), "build".as_ref(), copy.as_os_str()],
                "built from authored.toml (gp template build)",
                step,
            )
        }
        Some("rom" | "build") => {
            let accepts: Vec<&str> = m
                .and_then(|m| m.get("source")?.get("accepts")?.as_array())
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
                .collect();
            let (roms, _) = crate::registry::roms_at_hand(config);
            // Not at hand: a client that shows forms asks the person where
            // their ROM is, in the same words every time.
            let mut asked = String::new();
            let rom = match accepts.iter().find_map(|h| roms.get(*h)).cloned() {
                Some(r) => Some(r),
                None if how == Some("rom") => match rom_by_form(config, title, &accepts) {
                    Ok(r) => r,
                    Err(why) => {
                        asked = format!("{why}. ");
                        None
                    }
                },
                None => None,
            };
            let map_arg = map
                .as_ref()
                .map(|p| format!(" --map {}", p.display()))
                .unwrap_or_default();
            match rom {
                Some(rom) => {
                    let step = format!("lift its assets from the ROM: gp assets lift {rom}{map_arg}");
                    let mut args: Vec<&std::ffi::OsStr> =
                        vec!["assets".as_ref(), "lift".as_ref(), rom.as_ref()];
                    if let Some(p) = &map {
                        args.push("--map".as_ref());
                        args.push(p.as_os_str());
                    }
                    ran(&args, "lifted from the person's own ROM (gp assets lift)", step)
                }
                None if how == Some("build") => (
                    false,
                    found,
                    Some(format!(
                        "build its ROM from source ({}), then lift its assets with gp assets lift ROM{map_arg}, or start the server with --rom and --assets",
                        get(m, "source", "build").unwrap_or("see template.toml"),
                    )),
                ),
                None => (
                    false,
                    found,
                    Some(format!(
                        "{asked}this copy needs the person's own ROM of {title}, which isn't in $GP_ROM_DIR: ask them for it, add it with gp roms add FILE, then lift its assets with gp assets lift ROM{map_arg}"
                    )),
                ),
            }
        }
        _ => (
            false,
            found,
            Some("its template.toml doesn't say how its assets are made (source.how), so the tools can't make them; start the server with --assets".into()),
        ),
    }
}

/// The person's own ROM of `title`, asked for in a form (crate::elicit)
/// and added to their ROM folder with gp roms add: Ok(Some(path in the ROM
/// folder)) when it is one of `accepts`, Ok(None) when no form can be
/// shown, else why there is none.
fn rom_by_form(config: &Config, title: &str, accepts: &[&str]) -> Result<Option<String>, String> {
    use crate::elicit::{self, Answer};
    if !elicit::can_ask() {
        return Ok(None);
    }
    let (message, schema) = elicit::rom_form(title);
    let path = match elicit::ask(&message, schema) {
        Answer::Sent(f) => elicit::sent_path(&f),
        Answer::Declined | Answer::Closed => None,
        Answer::NoForm(_) => return Ok(None),
    };
    let Some(path) = path else {
        return Err("the person didn't give their ROM's path in the form".into());
    };
    let add: [&std::ffi::OsStr; 3] = ["roms".as_ref(), "add".as_ref(), path.as_ref()];
    if let Err(e) = crate::run_gp(config, &add) {
        return Err(format!(
            "gp roms add {path} (the path the person gave in the form) failed: {e}"
        ));
    }
    let (roms, _) = crate::registry::roms_at_hand(config);
    match accepts.iter().find_map(|h| roms.get(*h)).cloned() {
        Some(r) => Ok(Some(r)),
        None => Err(format!(
            "the file the person gave in the form ({path}) was added with gp roms add, but it isn't a ROM of {title} this copy takes"
        )),
    }
}

/// What else the copy can't do yet, in plain words.
fn notes(m: Option<&toml::Table>, tier: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if tier == Some("commercial") {
        out.push("This is a commercial game's template: its art, sound and levels come from the person's own ROM and stay on this computer. build_publish refuses the copy while any slot still holds the original's art. assets_generate and assets_place replace art, but they need recorded runs in the repo's baselines/<source>, which only Moss Hop has today. validate checks a changed copy as a changed game: its model well formed and every stage reached and finished.".to_owned());
    }
    let hooks: Vec<&str> = m
        .and_then(|m| m.get("ext")?.get("hooks")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect();
    if !hooks.is_empty() {
        out.push(format!(
            "This game has custom code (Rust hooks in ext/: {}). run_preview plays them, through the module gp game build makes. validate, scenarios and sound_preview play the model text alone, where those hooks do nothing.",
            hooks.join(", ")
        ));
    }
    if get(m, "source", "platform") == Some("arcade") {
        out.push("An arcade game's model draws its board's own pictures only through its board slots (a level's present.board and an entity's board_sprite, docs/formats/board-art.md), filled from the player's romset, so the copy has no picture of its own to show or replace.".to_owned());
    }
    out
}
