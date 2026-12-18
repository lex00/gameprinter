//! What the theme commands need of gp-cli itself: the clip runs, the
//! picture runs, the page's records and builds, the registry recheck.
//! gp-cli implements [`Cli`] and installs it ([`install`]) before any
//! command runs, so this crate reaches them without depending on gp-cli.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;
use gp_evidence::Paths;
use gp_evidence::input_log::InputFrame;

use crate::Outcome;
use crate::theme_look::starts::StartsArgs;
use crate::theme_recheck::RecheckArgs;

/// What gp-cli does for the theme commands. Each method names the gp-cli
/// function it stands for.
pub trait Cli: Send + Sync {
    /// gp-cli's `CARGO_PKG_VERSION`. The theme commands no longer ask for
    /// it: they write gp_mcp::pose::GP_VERSION, the same version read at
    /// build time (GitHub issue 276).
    fn gp_version(&self) -> &'static str;

    /// mechanic::live::own_themes: the themes the screen offers for
    /// `game`, each by its id with the folder its look.txt is in.
    fn own_themes(&self, paths: &Paths, game: &str) -> Vec<(String, PathBuf)>;

    /// mechanic::live::themes_of: [`Cli::own_themes`] with the game's
    /// folder given.
    fn themes_of(&self, paths: &Paths, game: &str, folder: Option<&Path>)
    -> Vec<(String, PathBuf)>;

    /// template_font::lifted_dir: a template's lifted files, in a fresh
    /// folder.
    fn lifted_dir(
        &self,
        t: &gp_cli_kit::templates::Template,
        given: Option<&Path>,
        paths: &Paths,
    ) -> Result<Result<tempfile::TempDir, String>>;

    /// clip_score::rom_of_set: the ROM of one of the game's sets.
    fn rom_of_set(
        &self,
        paths: &Paths,
        game: &Path,
        rom: Option<&Path>,
        set: Option<&str>,
    ) -> Result<Vec<u8>>;

    /// lockstep::record_draws: the original's random draws over inputs.
    fn record_draws(
        &self,
        rom: &[u8],
        mapping: &gp_interp::mapping::Mapping,
        inputs: &[InputFrame],
        from: u64,
    ) -> Result<gp_sim::DrawScript>;

    /// theme_look_starts::run: `gp theme look starts`.
    fn look_starts(&self, a: &StartsArgs, paths: &Paths) -> Result<Outcome>;

    /// served::served: a theme's files as the page is served them.
    fn served(
        &self,
        dir: &Path,
        folders: &[PathBuf],
        given: &[PathBuf],
        paths: &Paths,
    ) -> Result<Outcome>;

    /// repo::find_repo: the gameprinter checkout `has` says is one.
    fn find_repo(&self, has: &dyn Fn(&Path) -> bool) -> Option<PathBuf>;

    /// bundle::page: the public page a released gp carries.
    fn bundle_page(&self) -> Option<PathBuf>;

    /// bundle::root: the files a released gp carries.
    fn bundle_root(&self) -> Option<PathBuf>;

    /// serve::repo_root: the checkout gp serve reads the page from.
    fn repo_root(&self) -> PathBuf;

    /// picture::run with `--clip CLIP --sprites FILE`: one clip's
    /// sprites, played as `gp picture` plays it.
    fn picture_sprites(
        &self,
        game: PathBuf,
        run: String,
        rom: Option<PathBuf>,
        clip: &str,
        sprites: PathBuf,
        paths: &Paths,
    ) -> Result<Outcome>;

    /// registry_recheck::run: `gp theme recheck`.
    fn registry_recheck(&self, a: &RecheckArgs) -> Result<Outcome>;
}

static CLI: OnceLock<&'static dyn Cli> = OnceLock::new();

/// Installs gp-cli's [`Cli`]; the first one installed stays.
pub fn install(cli: &'static dyn Cli) {
    let _ = CLI.set(cli);
}

/// The installed [`Cli`]. gp-cli installs it as it starts (and its tests
/// as they make a home); this crate's own tests have the stand-in
/// (crate::test_host), installed here so a test that makes its paths by
/// hand has it too.
pub(crate) fn cli() -> &'static dyn Cli {
    #[cfg(test)]
    crate::test_host::install();
    *CLI.get().expect(
        "gp-cli installs the theme commands' host before any runs (gp_theme_cli::cli::install)",
    )
}
