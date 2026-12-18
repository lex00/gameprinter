//! `gp theme look starts`: whether each `#+ scene_when` rule of a theme's
//! art.txt can start its scene, by playing the game's model as the tools
//! play it and testing each rule on every frame with the page's own
//! [`Starter`] (gp_present::scene), as gp-web's `step_starter` does: a
//! rule is an edge from the frame before, and a run's first frame, or the
//! first after a load, has no frame before.
//!
//! The runs: the model from power-on with no input for `--frames` frames
//! (the attract, which a credits rule on the attract's screens needs), and
//! each corpus clip on the model from its start straight through
//! ([`crate::clip_score::on_model`], the way `gp clip score` plays it, the
//! original from the clip's tape or the emulator on your own ROM, on this
//! machine). Each rule is tested on its own, so a rule another fires
//! before on the same frame is still seen, and `once` makes no
//! difference to whether it can fire.
//!
//! A rule is said to have fired (the run and the model's frame of its
//! first firing), never fired (its `after` tests held together on a frame
//! the model went on from, and its `then` tests never followed: each
//! `then` test is counted on those following frames), or not checked (its
//! `after` tests never held together on any frame, so no run reached its
//! moment and nothing is known of it). A rule with no `after` fires when
//! its `then` tests come to hold: it is not checked when they never held
//! together, and never fired when they held only from a run's first frame.
//! A rule testing a counter the model hasn't got is a problem and isn't
//! run. Reads the theme and the game and writes nothing to either.
//!
//! The runs are gp-cli's (its theme_look_starts.rs, through
//! crate::cli): this file holds the command's options.

use std::path::PathBuf;

use anyhow::Result;
use gp_evidence::Paths;

use crate::Outcome;

/// Frames of the attract from power-on, by default: 6,000 frames is 100
/// seconds at 60 a second. On one arcade game's model the attract's logo comes at
/// frame 53 and its high scores turn back to the logo first at frame 1,659,
/// a round of about 1,600 frames, so 6,000 plays the boot and three whole
/// rounds of the attract, room for a game whose attract is twice as long;
/// the model alone runs them in well under a second.
pub const ATTRACT: u64 = 6000;

#[derive(clap::Args, Debug)]
pub struct StartsArgs {
    /// The theme folder (holding theme/art.txt), or a theme's name under
    /// the game's themes folder.
    pub theme: PathBuf,
    /// The game the theme is for: a name or a folder.
    #[arg(long, value_name = "GAME")]
    pub game: PathBuf,
    /// Your ROM of the game, for the clips (default: one under
    /// $GP_ROM_DIR the game accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Frames of the attract to play from power-on with no input.
    #[arg(long, value_name = "N", default_value_t = ATTRACT)]
    pub frames: u64,
    /// Only this corpus clip, by its ID (repeatable; default every clip
    /// of the game's corpus).
    #[arg(long = "clip", value_name = "ID")]
    pub clips: Vec<String>,
}

/// `gp theme look starts`, run by gp-cli.
pub(crate) fn run(a: &StartsArgs, paths: &Paths) -> Result<Outcome> {
    crate::cli::cli().look_starts(a, paths)
}
