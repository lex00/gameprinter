//! The review of a clip on the model, for the screen page's strip under a
//! session's clip: the clip's presses played through the original and the
//! game's module in the lockstep `gp clip score` runs straight through,
//! with the original's random draws. For each compared frame it keeps the
//! original's frame, whether the mapped state agrees there, and the mapped
//! measures the two games disagree on with both values; and the original's
//! random draws the model was given, with the first desync.
//!
//! Kept in the session beside the clip, `clips/NNN.review/meta.json`, in
//! $GP_HOME with the clip. The review is made again when the model, the
//! mapping or the module changes (`meta.json`'s `key`). The page reads it
//! as `/api/clips/N.rebuild.json` ([`as_rebuild`]).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gp_evidence::Paths;
use serde_json::{Value, json};

/// What the review of a game's clips needs beside the session.
pub(crate) struct Rebuild {
    /// The game's package folder (games/GAME).
    pub game: PathBuf,
    /// The game's built module, for a model with hooks.
    pub module: Option<PathBuf>,
    /// Whether that module is the package's own hook crate as built when
    /// this was made, to be followed as the hook code changes
    /// ([`Rebuild::module_now`]); unset for a module the caller named.
    pub follows: bool,
    /// The ROM set the page plays and its identity, when it isn't the
    /// package's scored one: the review and the rebuild play it.
    pub rom: Option<(std::sync::Arc<Vec<u8>>, String)>,
    /// The model's pictures lifted from that set.
    pub assets: Option<PathBuf>,
}

impl Rebuild {
    /// The module given, else the package's hook crate built from this
    /// gp's kit (crate::module::built_for), so a module built for another
    /// gp or older hook code is never used.
    pub fn new(paths: &Paths, game_dir: &Path, game: &str, module: Option<&Path>) -> Self {
        let _ = game;
        let follows = module.is_none();
        let module = module.map(Path::to_path_buf).or_else(|| {
            match crate::module::built_for(&paths.home, game_dir) {
                Ok(m) => m.map(|m| m.0),
                Err(e) => {
                    eprintln!("{}: the module didn't build: {e:#}", game_dir.display());
                    None
                }
            }
        });
        Self {
            game: game_dir.to_owned(),
            module,
            follows,
            rom: None,
            assets: None,
        }
    }

    /// The module to play now: the one named, else the package's hook
    /// crate as its code now is, once it is built
    /// ([`Rebuild::follow`]), and until then the one this started with. A
    /// page's server runs for days while the game's hook code lands under
    /// it: it kept the module of its start, so a setting the new code
    /// reads did nothing on the page (the owner, 2026-11-24: a start on
    /// level 14 opened level 10).
    pub fn module_now(&self) -> Option<PathBuf> {
        if self.follows
            && let Some(m) = crate::module::built_already(&self.game)
        {
            return Some(m);
        }
        self.module.clone()
    }

    /// Builds the package's module again when its hook code has changed,
    /// which takes minutes the first time: for the server's background
    /// tick, before it looks whether the preview is older than the model.
    pub fn follow(&self, paths: &Paths) {
        if self.follows
            && let Err(e) = crate::module::built_for(&paths.home, &self.game)
        {
            eprintln!("{}: the module didn't build: {e:#}", self.game.display());
        }
    }

    /// The model's pictures: the set's own when lifted, else the scored
    /// set's.
    pub fn assets_for(&self, paths: &Paths, rom: &[u8]) -> Result<PathBuf> {
        match &self.assets {
            // Lifted again when the game's asset map changed since (an
            // asset added to the model), so a rebuild never lacks one.
            Some(a) => {
                crate::corpus_score::lift_into(&self.game, rom, a)?;
                Ok(a.clone())
            }
            None => crate::corpus_score::assets_of(paths, &self.game, &self.game, None, rom),
        }
    }
}

fn dir_of(session: &Path, n: u64) -> PathBuf {
    session.join("clips").join(format!("{n:03}.review"))
}

/// What the review depends on: the model, its mapping and the module, and
/// what `meta.json` holds (its `version`).
fn key(r: &Rebuild) -> Result<String> {
    let mut h = blake3::Hasher::new();
    h.update(b"review 3");
    h.update(gp_model::parts::read_text(&r.game)?.as_bytes());
    let p = r.game.join(gp_interp::mapping::MAPPING_FILE);
    h.update(&fs::read(&p).with_context(|| format!("reading {}", p.display()))?);
    if let Some(m) = &r.module {
        h.update(&fs::read(m).with_context(|| format!("reading {}", m.display()))?);
    }
    if let Some((_, sha)) = &r.rom {
        h.update(sha.as_bytes());
    }
    Ok(h.finalize().to_hex().to_string())
}

/// The review of clip `n` of a session: made if it isn't kept for this
/// model, mapping and module. Its `meta.json`.
pub(crate) fn review(paths: &Paths, r: &Rebuild, session: &Path, n: u64) -> Result<Value> {
    let dir = dir_of(session, n);
    let key = key(r)?;
    if let Ok(t) = fs::read_to_string(dir.join("meta.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&t)
        && v["key"] == json!(key)
    {
        return Ok(v);
    }
    let (text, start) = super::paths::full_log(&paths.home, session, n)?;
    let log = gp_evidence::InputLog::parse(&text).map_err(|e| anyhow::anyhow!("clip {n}: {e}"))?;
    // The set the page plays, by its id in the package, whose draw sites
    // are read; else the scored one.
    let (rom, set) = match &r.rom {
        Some((bytes, sha)) => (
            bytes.to_vec(),
            crate::clipset::package_sets(&r.game)
                .into_iter()
                .find(|s| s.sha256 == *sha)
                .map(|s| s.id),
        ),
        None => (crate::clip_score::rom_of(paths, &r.game, None)?, None),
    };
    let assets = r.assets_for(paths, &rom)?;
    let ctx = crate::clip_score::Ctx::open_rom(
        paths,
        &r.game,
        &crate::clip_score::Open {
            module: r.module_now().as_deref(),
            model: None,
            assets: Some(&assets),
            rom: None,
        },
        set.as_deref(),
        rom,
    )?;

    // Made in a folder beside, then put in place, so a half-made review is
    // never read.
    let tmp = session
        .join("clips")
        .join(format!(".{n:03}.review.partial"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;
    let (ls, report, draws) = crate::clip_score::straight(&ctx, &log, start, None, true)?;
    let together = gp_interp::lockstep::together(&ls);
    // What the two games disagree on at each compared frame, measure by
    // measure, with both values (at most 16 a frame).
    let diffs: Vec<Value> = (0..ls.frames.len())
        .map(|k| {
            let Some((o, m)) = ls.values.get(k) else {
                return json!([]);
            };
            let unmeasured = ls.unmeasured.get(k);
            Value::from(
                ls.paths
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !unmeasured.and_then(|u| u.get(*i)).copied().unwrap_or(false))
                    .filter(|(_, p)| p.distance.get(k).is_some_and(|d| *d > p.tolerance))
                    .filter_map(|(i, p)| Some(json!([p.path, shown(o.get(i)?), shown(m.get(i)?)])))
                    .take(16)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let mut note: Vec<String> = Vec::new();
    if draws.is_none() {
        note.push("the mapping gives the model no random draws: it rolls its own".to_owned());
    }
    if let Some(b) = ls.block_says() {
        note.push(b);
    }
    let desync = &report["draws"]["desync"];
    if let Some(f) = desync["original_frame"].as_u64() {
        note.push(format!(
            "the model's random draws left the original's at frame {f}: {}",
            desync["why"].as_str().unwrap_or("")
        ));
    }
    let draws = draws.map(|d| {
        json!({
            "list": d.draws.iter().map(|x| json!([x.frame, x.site, x.value])).collect::<Vec<_>>(),
            "taken": report["draws"]["taken"],
            "desync": if desync.is_null() { Value::Null } else { json!({"frame": desync["original_frame"], "why": desync["why"]}) },
        })
    });
    let loaded = ls.start.as_ref().map(|s| {
        let missing = s.notes.iter().filter(|x| x.how.name() == "missing").count();
        json!({"frame": s.original_frame, "notes": s.notes.len(), "missing": missing})
    });
    let meta = json!({
        "key": key,
        "clip": n,
        "start": start,
        "frames": ls.frames.len(),
        "together": together,
        "together_count": together.iter().filter(|t| **t).count(),
        "original_frames": ls.frames.iter().map(|f| f.1).collect::<Vec<_>>(),
        "module": r.module.as_ref().map(|m| m.display().to_string()),
        "diffs": diffs,
        "draws": draws,
        "note": note,
        "loaded": loaded,
    });
    fs::write(tmp.join("meta.json"), serde_json::to_string(&meta)?)?;
    if dir.exists() {
        let old = session.join("clips").join(format!(".{n:03}.review.old"));
        if old.exists() {
            fs::remove_dir_all(&old)?;
        }
        fs::rename(&dir, &old)?;
        fs::remove_dir_all(&old)?;
    }
    fs::rename(&tmp, &dir)?;
    Ok(meta)
}

/// A review as the screen page reads it (`/api/clips/N.rebuild.json`): a
/// compared frame each, with the original's frame it stands at, whether
/// the mapped state agrees there and what differs (`[measure, the
/// original's value, the model's]`).
pub(crate) fn as_rebuild(meta: &Value, n: u64, mechanic: &str) -> Value {
    let at = |k: usize, key: &str| meta[key].get(k).cloned().unwrap_or(Value::Null);
    let count = meta["frames"].as_u64().unwrap_or(0) as usize;
    let frames: Vec<Value> = (0..count)
        .map(|k| {
            json!({
                "f": at(k, "original_frames"),
                "together": at(k, "together"),
                "diffs": at(k, "diffs"),
            })
        })
        .collect();
    json!({
        "clip": n,
        "mechanic": mechanic,
        "start": meta["start"],
        "together_count": meta["together_count"],
        "frames": frames,
        "draws": meta["draws"],
        "note": meta["note"],
        "loaded": meta["loaded"],
    })
}

/// A measure's value as a person reads it: a fixed-point number in pixels
/// (text for the page only; nothing computes with it).
fn shown(v: &gp_runtime::Value) -> String {
    match v {
        gp_runtime::Value::Fixed(r) => {
            let x = *r as f64 / 65536.0;
            let t = format!("{x:.2}");
            t.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module the caller named is the one played; a package's own, with
    /// no newer one built in this run, is the one it started with.
    #[test]
    fn the_module_played_is_the_named_one_or_the_packages_newest() {
        let d = tempfile::tempdir().unwrap();
        let named = d.path().join("named.wasm");
        let mut rb = Rebuild {
            game: d.path().to_path_buf(),
            module: Some(named.clone()),
            follows: false,
            rom: None,
            assets: None,
        };
        assert_eq!(rb.module_now(), Some(named.clone()));
        // A folder with no hook code has no newer module to follow.
        rb.follows = true;
        assert_eq!(rb.module_now(), Some(named));
        assert_eq!(crate::module::built_already(d.path()), None);
    }
}
