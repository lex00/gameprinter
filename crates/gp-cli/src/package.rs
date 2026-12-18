//! `gp package`: what is asked of a package folder.

use std::path::Path;

use anyhow::{Result, anyhow};
use serde_json::json;

use crate::Outcome;

pub mod changed;
pub mod scan;
pub mod sources;

pub use gp_cli_kit::packages::{OpenPart, Package, RomEntry};

pub use gp_cli_kit::packages::hook_code;
/// The hash of a package folder's hook code, as a player's build names it.
pub fn hooks(dir: &Path) -> Result<Outcome> {
    let h = hook_code(dir)?.ok_or_else(|| anyhow!("{} has no hook code", dir.display()))?;
    Ok(Outcome {
        json: json!({ "hooks": h }),
        text: h,
        exit: 0,
    })
}
