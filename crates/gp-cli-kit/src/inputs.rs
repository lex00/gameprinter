//! The input a run plays, as a command names it: an input log, a
//! baseline or a recording (moved from gp-cli's interp.rs, which
//! re-exports it).

use std::fs;
use std::path::PathBuf;

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::{InputLog, Paths};

#[derive(clap::Args)]
#[group(required = true, multiple = false)]
pub struct InputArgs {
    /// The input log to play.
    #[arg(long)]
    pub input: Option<PathBuf>,
    /// A baseline whose holds give the input: one recorded on a ROM, or a
    /// game's own (GAME/baselines/NAME.toml), which starts in its level.
    #[arg(long)]
    pub baseline: Option<PathBuf>,
    /// A recording in the store (an ID prefix) whose input log to play.
    #[arg(long, value_name = "ID")]
    pub recording: Option<String>,
}

impl InputArgs {
    /// The input, and the level the run starts in when a game's own baseline
    /// names one.
    pub fn read_run(&self, paths: &Paths) -> Result<(InputLog, Option<String>)> {
        match (&self.input, &self.baseline) {
            (None, Some(b)) => gp_interp::baseline::read_input(b).map_err(|e| anyhow!(e)),
            _ => Ok((self.read(paths)?, None)),
        }
    }

    pub fn read(&self, paths: &Paths) -> Result<InputLog> {
        match (&self.input, &self.baseline, &self.recording) {
            (Some(p), _, _) => InputLog::parse(
                &fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?,
            )
            .map_err(|e| anyhow!("{}: {e}", p.display())),
            (None, Some(b), _) => gp_evidence::baseline::Baseline::load(b)
                .with_context(|| format!("reading {}", b.display()))?
                .input()
                .map_err(|e| anyhow!("{}: {e}", b.display())),
            (None, None, Some(id)) => crate::host::cli().recording_input(paths, id),
            (None, None, None) => bail!("give --input, --baseline or --recording"),
        }
    }
}
