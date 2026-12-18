//! The CLI's own work that the command crates beside gp-cli call: gp-cli
//! implements [`Cli`] and installs it ([`install`]) before it runs a
//! command, so a crate under it reaches the CLI without a cycle.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Result;

/// What gp-cli does for the crates under it.
pub trait Cli: Send + Sync {
    /// A game package's module built from this gp's kit, or reused, and
    /// what was done in words (gp-cli's module::built_for).
    fn module_built_for(&self, home: &Path, dir: &Path) -> Result<Option<(PathBuf, String)>>;

    /// A recording's input log, from the store (gp-cli's open::Opened).
    fn recording_input(
        &self,
        paths: &gp_evidence::Paths,
        id: &str,
    ) -> Result<gp_evidence::InputLog>;
}

static CLI: OnceLock<&'static dyn Cli> = OnceLock::new();

/// Installs gp-cli's [`Cli`]; the first one installed stays.
pub fn install(cli: &'static dyn Cli) {
    let _ = CLI.set(cli);
}

/// The installed [`Cli`]. gp-cli installs it as it starts (and its tests
/// as they make a home); nothing runs a command before.
pub fn cli() -> &'static dyn Cli {
    *CLI.get()
        .expect("gp-cli installs its host before any command runs (gp_cli_kit::host::install)")
}
