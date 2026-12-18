//! `gp theme recheck`'s options; gp-cli's registry_recheck.rs runs it
//! (crate::cli).

use std::path::PathBuf;

/// `gp theme recheck`'s options.
#[derive(clap::Args, Debug)]
pub struct RecheckArgs {
    /// The game, by its package name in the registry (acme/rooftop).
    pub game: String,
    /// The theme, by its package name in the registry (friend/night).
    pub theme: String,
    /// The ROM to read the theme over; the game's template must accept it
    /// (default: the first file in $GP_ROM_DIR it accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Read the theme and say what would be recorded; write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// The registry the theme is in (a folder, git:PATH or s3://BUCKET).
    /// The version the game's list names is fetched by its id and read as
    /// the page's lift reads it, and the result goes into that version's
    /// line of by-game/ as `recheck` (the date, pass or fail, and why),
    /// re-signed with --key. A failed recheck is recorded and exits 1; the
    /// page still offers the theme and says why. A recheck that couldn't
    /// run records nothing. Example: --registry git:$HOME/gp-registry
    #[arg(long, value_name = "TARGET")]
    pub registry: String,
    /// The registry's signing private key file, for a registry whose list
    /// files are signed. Example: --key ~/.ssh/gp-signing
    #[arg(long)]
    pub key: Option<PathBuf>,
    /// On a git:PATH target: commit, and don't push.
    #[arg(long)]
    pub no_push: bool,
}
