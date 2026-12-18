//! The CLI's own work that the command crates beside gp-cli call: gp-cli
//! implements [`Cli`] and installs it ([`install`]) before it runs a
//! command, so a crate under it reaches the CLI without a cycle.

use std::sync::OnceLock;

/// What gp-cli does for the crates under it.
pub trait Cli: Send + Sync {}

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
