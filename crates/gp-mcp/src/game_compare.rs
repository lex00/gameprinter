//! `game_compare`: a remade game against its earlier build (GitHub issue
//! 385; docs/originals.md, "A remake of an earlier build"). It runs `gp
//! game compare` as a `gp --json` child process, as `validate` runs its
//! check.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{Config, Reply, run_gp};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompareArgs {
    /// The original to match: a working copy's name, or the absolute path
    /// of an earlier build's folder (holding model.toml).
    pub a: String,
    /// The remake: a working copy's name, or a folder's absolute path.
    pub b: String,
    /// How many frames to play. Needed unless input or baseline is given.
    #[serde(default)]
    pub frames: Option<u32>,
    /// Buttons, an axis or the pointer held over frames: `right+b@10-60`,
    /// `left_x=52@10-60`, `press=120,88@30-34`.
    #[serde(default)]
    pub hold: Vec<String>,
    /// In place of hold, an input log's or a frames file's path.
    #[serde(default)]
    pub input: Option<String>,
    /// In place of hold, a baseline of either game, by name or path.
    #[serde(default)]
    pub baseline: Option<String>,
    /// Two names for one value, A's path then B's:
    /// `counters.lives=counters.hearts`. `entities.KIND` is how many of a
    /// kind are there.
    #[serde(default)]
    pub map: Vec<String>,
    /// A TOML file whose `[map]` table holds such pairs.
    #[serde(default)]
    pub map_file: Option<String>,
    /// What A plays alone first, such as a title screen B has not: a
    /// number of frames, then spans held in them (`90`, `start@30-34`).
    #[serde(default)]
    pub lead_a: Vec<String>,
    /// What B plays alone first.
    #[serde(default)]
    pub lead_b: Vec<String>,
    /// The seed both games' random draws start from (default 0).
    #[serde(default)]
    pub seed: Option<u64>,
    /// Play this many seeds and say how many part and the spread (default 1).
    #[serde(default)]
    pub seeds: Option<u32>,
}

/// The game a name or a path gives.
fn game(config: &Config, given: &str) -> Result<PathBuf, String> {
    let path = Path::new(given);
    if !path.is_absolute() {
        return config.existing_copy(given);
    }
    if gp_model::parts::exists(path) {
        Ok(path.to_owned())
    } else {
        Err(format!("{given} holds no model.toml"))
    }
}

pub fn compare(config: &Config, a: CompareArgs) -> Result<Reply, String> {
    let mut args: Vec<OsString> = vec![
        "game".into(),
        "compare".into(),
        game(config, &a.a)?.into(),
        game(config, &a.b)?.into(),
    ];
    // `--flag=value`, so a value that starts with a dash is still a value.
    let mut flag = |name: &str, v: String| args.push(format!("--{name}={v}").into());
    let numbers = [
        ("frames", a.frames.map(|n| n.to_string())),
        ("seed", a.seed.map(|n| n.to_string())),
        ("seeds", a.seeds.map(|n| n.to_string())),
        ("input", a.input),
        ("baseline", a.baseline),
        ("map-file", a.map_file),
    ];
    for (name, v) in numbers {
        if let Some(v) = v {
            flag(name, v);
        }
    }
    for (name, list) in [
        ("hold", a.hold),
        ("map", a.map),
        ("lead-a", a.lead_a),
        ("lead-b", a.lead_b),
    ] {
        for v in list {
            flag(name, v);
        }
    }
    let args: Vec<&std::ffi::OsStr> = args.iter().map(OsString::as_os_str).collect();
    // Exit 1 is two games that part: an answer, not a failure.
    let (_, v) = run_gp(config, &args)?;
    Ok(Reply::ok(v))
}
