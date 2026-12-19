//! gp-cli's side of gp_cli_kit::host: the CLI's own work that the crates
//! under it (gp-cli-kit, gp-theme-cli) call, installed as gp starts.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use gp_evidence::{InputLog, Paths};

use crate::Outcome;

struct Host;

impl gp_cli_kit::host::Cli for Host {
    fn module_built_for(&self, home: &Path, dir: &Path) -> Result<Option<(PathBuf, String)>> {
        crate::module::built_for(home, dir)
    }

    fn recording_input(&self, paths: &Paths, id: &str) -> Result<InputLog> {
        let o = crate::open::Opened::new(paths, id)?;
        let bytes = o.store.get(&o.manifest.input_log)?;
        InputLog::parse(&String::from_utf8_lossy(&bytes))
            .map_err(|e| anyhow!("recording {}: {e}", o.short()))
    }
}

impl gp_theme_cli::cli::Cli for Host {
    fn gp_version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    fn own_themes(&self, paths: &Paths, game: &str) -> Vec<(String, PathBuf)> {
        crate::mechanic::live::own_themes(paths, game)
    }

    fn themes_of(
        &self,
        paths: &Paths,
        game: &str,
        folder: Option<&Path>,
    ) -> Vec<(String, PathBuf)> {
        crate::mechanic::live::themes_of(paths, game, folder)
    }

    fn lifted_dir(
        &self,
        t: &gp_cli_kit::templates::Template,
        given: Option<&Path>,
        paths: &Paths,
    ) -> Result<Result<tempfile::TempDir, String>> {
        crate::template_extract::lifted_dir(t, given, paths)
    }

    fn rom_of_set(
        &self,
        paths: &Paths,
        game: &Path,
        rom: Option<&Path>,
        set: Option<&str>,
    ) -> Result<Vec<u8>> {
        crate::clip_score::rom_of_set(paths, game, rom, set)
    }

    fn record_draws(
        &self,
        rom: &[u8],
        mapping: &gp_interp::mapping::Mapping,
        inputs: &[gp_evidence::input_log::InputFrame],
        from: u64,
    ) -> Result<gp_sim::DrawScript> {
        crate::lockstep::record_draws(rom, mapping, inputs, from)
    }

    fn look_starts(
        &self,
        a: &gp_theme_cli::theme_look::starts::StartsArgs,
        paths: &Paths,
    ) -> Result<Outcome> {
        crate::theme_look_starts::run(a, paths)
    }

    fn served(
        &self,
        dir: &Path,
        folders: &[PathBuf],
        given: &[PathBuf],
        paths: &Paths,
    ) -> Result<Outcome> {
        crate::served::served(dir, folders, given, paths)
    }

    fn find_repo(&self, has: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
        crate::repo::find_repo(has)
    }

    fn bundle_page(&self) -> Option<PathBuf> {
        crate::bundle::page()
    }

    fn bundle_root(&self) -> Option<PathBuf> {
        crate::bundle::root()
    }

    fn repo_root(&self) -> PathBuf {
        crate::serve::repo_root()
    }

    fn picture_sprites(
        &self,
        game: PathBuf,
        run: String,
        rom: Option<PathBuf>,
        clip: &str,
        sprites: PathBuf,
        paths: &Paths,
    ) -> Result<Outcome> {
        let args = crate::picture::PictureArgs {
            game,
            run,
            module: None,
            model: None,
            assets: None,
            rom,
            clip: Some(clip.to_owned()),
            top: 0,
            shots: None,
            shots_dir: None,
            sprites: Some(sprites),
            propose: false,
            line: None,
            apart: false,
        };
        crate::picture::run(&args, paths)
    }

    fn registry_recheck(&self, a: &gp_theme_cli::theme_recheck::RecheckArgs) -> Result<Outcome> {
        crate::registry_recheck::run(a)
    }
}

/// Installs gp-cli's hosts; again is a no-op.
pub(crate) fn install() {
    gp_cli_kit::host::install(&Host);
    gp_theme_cli::cli::install(&Host);
}
