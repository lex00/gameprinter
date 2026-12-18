//! The tests' command line: `gp theme ...` read as gp reads it, against a
//! `gp` whose one command is `theme` ([`crate::theme::ThemeCmd`], as
//! gp-cli's `Cli` holds it), built once on a thread with a deep stack as
//! gp-cli's steps::root builds the whole tree.

use std::sync::OnceLock;

use clap::Subcommand as _;

/// `gp` with its `theme` command, built once.
pub(crate) fn root() -> &'static clap::Command {
    static ROOT: OnceLock<clap::Command> = OnceLock::new();
    ROOT.get_or_init(|| {
        std::thread::Builder::new()
            .stack_size(32 << 20)
            .spawn(|| {
                clap::Command::new("gp").subcommand(
                    crate::theme::ThemeCmd::augment_subcommands(clap::Command::new("theme"))
                        .subcommand_required(true)
                        .arg_required_else_help(true),
                )
            })
            .expect("starting a thread")
            .join()
            .expect("building gp's theme command")
    })
}

/// `args` read as gp's command line against [`root`].
pub(crate) fn parse<I, T>(args: I) -> Result<clap::ArgMatches, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    root().clone().try_get_matches_from(args)
}
