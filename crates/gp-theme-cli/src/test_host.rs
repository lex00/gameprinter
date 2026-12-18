//! The tests' stand-in for gp-cli's hosts ([`crate::cli::Cli`] and
//! gp_cli_kit::host::Cli): this crate's tests run without gp-cli, so
//! [`crate::test_paths`] installs this one. It answers what the tests
//! need (the version, the checkout, the themes under the test's home and
//! the game's folder) and refuses, in plain words, what only gp can do.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use gp_cli_kit::journeys::{self, Kind};
use gp_evidence::{InputLog, Paths};

use crate::Outcome;

struct Host;

/// The refusal for what only gp itself does.
fn needs_gp(what: &str) -> anyhow::Error {
    anyhow::anyhow!("{what} needs gp itself; the theme commands' tests run without it")
}

/// The checkout this crate is in.
fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

impl gp_cli_kit::host::Cli for Host {
    fn module_built_for(&self, _home: &Path, _dir: &Path) -> Result<Option<(PathBuf, String)>> {
        Err(needs_gp("building a game's module"))
    }

    fn recording_input(&self, _paths: &Paths, id: &str) -> Result<InputLog> {
        bail!("recording {id}: reading a recording needs gp itself")
    }
}

impl crate::cli::Cli for Host {
    fn gp_version(&self) -> &'static str {
        // gp-cli's version: the workspace's, as this crate's is.
        env!("CARGO_PKG_VERSION")
    }

    fn own_themes(&self, paths: &Paths, game: &str) -> Vec<(String, PathBuf)> {
        self.themes_of(paths, game, None)
    }

    /// gp-cli's themes_of without the quest log's rows: the home's theme
    /// copies made from `game`, then the game folder's own themes, the
    /// first of an id kept.
    fn themes_of(
        &self,
        paths: &Paths,
        game: &str,
        folder: Option<&Path>,
    ) -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        let mut add = |id: &str, dir: Option<PathBuf>| {
            if let Some(d) = dir
                && journeys::name_ok(id)
                && id != "game"
                && !out.iter().any(|(i, _)| i == id)
            {
                out.push((id.to_owned(), d));
            }
        };
        let dirs = |root: PathBuf| -> Vec<PathBuf> {
            let mut v: Vec<PathBuf> = std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            v.sort();
            v
        };
        for d in dirs(journeys::themes_root(&paths.home)) {
            let name = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if journeys::is_name(name)
                && journeys::read(&paths.home, Kind::Theme, name, "journey.json")["from"] == game
            {
                add(name, journeys::look_dir(&d));
            }
        }
        if let Some(g) = folder {
            for d in dirs(g.join("themes")) {
                if d.ends_with("kit") {
                    continue;
                }
                let id = d.file_name().and_then(|n| n.to_str()).unwrap_or("");
                add(id, journeys::look_dir(&d));
            }
        }
        out
    }

    fn lifted_dir(
        &self,
        t: &gp_cli_kit::templates::Template,
        _given: Option<&Path>,
        _paths: &Paths,
    ) -> Result<Result<tempfile::TempDir, String>> {
        Ok(Err(format!(
            "{}'s lifted files come from its ROM, which needs gp itself",
            t.dir.display()
        )))
    }

    fn rom_of_set(
        &self,
        _paths: &Paths,
        _game: &Path,
        _rom: Option<&Path>,
        _set: Option<&str>,
    ) -> Result<Vec<u8>> {
        Err(needs_gp("reading a game's ROM"))
    }

    fn record_draws(
        &self,
        _rom: &[u8],
        _mapping: &gp_interp::mapping::Mapping,
        _inputs: &[gp_evidence::input_log::InputFrame],
        _from: u64,
    ) -> Result<gp_sim::DrawScript> {
        Err(needs_gp("recording the original's draws"))
    }

    fn look_starts(
        &self,
        _a: &crate::theme_look::starts::StartsArgs,
        _paths: &Paths,
    ) -> Result<Outcome> {
        Err(needs_gp("gp theme look starts"))
    }

    fn served(
        &self,
        _dir: &Path,
        _folders: &[PathBuf],
        _given: &[PathBuf],
        _paths: &Paths,
    ) -> Result<Outcome> {
        Err(needs_gp("serving a theme's files"))
    }

    fn find_repo(&self, has: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
        std::env::current_dir()
            .ok()
            .and_then(|h| h.ancestors().find(|d| has(d)).map(Path::to_path_buf))
            .or_else(|| Some(checkout()).filter(|d| has(d)))
    }

    fn bundle_page(&self) -> Option<PathBuf> {
        None
    }

    fn bundle_root(&self) -> Option<PathBuf> {
        None
    }

    fn repo_root(&self) -> PathBuf {
        self.find_repo(&|d| d.join("scripts/web/page/preview.js").is_file())
            .unwrap_or_else(checkout)
    }

    fn picture_sprites(
        &self,
        _game: PathBuf,
        _run: String,
        _rom: Option<PathBuf>,
        _clip: &str,
        _sprites: PathBuf,
        _paths: &Paths,
    ) -> Result<Outcome> {
        Err(needs_gp("playing a clip's sprites"))
    }

    fn registry_recheck(&self, _a: &crate::theme_recheck::RecheckArgs) -> Result<Outcome> {
        Err(needs_gp("gp theme recheck"))
    }
}

/// Installs the stand-in for both hosts; again is a no-op.
pub(crate) fn install() {
    gp_cli_kit::host::install(&Host);
    crate::cli::install(&Host);
}
