//! The agent tools as an MCP server (Milestone 3, docs/mcp.md). An agent
//! copies a template ([`fork`]), reads the copy's surface, edits the model and contract by model path, previews a run in
//! the interpreter and validates against the original's recordings.
//!
//! - [`tools`]: each tool's arguments, its JSON Schema and what it does.
//!   They're plain functions from JSON to JSON, so they test without MCP.
//! - [`edit`]: path-addressed edits to a model tree and contract
//!   operations.
//! - [`server`]: the MCP server over stdio, with the `rmcp` SDK.
//!
//! Edits run in-process on `gp-model` and `gp-contract`; previews on
//! `gp-interp`. Checking and validation run `gp --json model check` and
//! `gp --json validate` as child processes, so the server gives the same
//! answers and exit codes as the CLI and records the same runs.

pub mod activity;
pub mod asks;
pub mod asset_edit;
pub mod base;
pub mod board_trip;
pub mod build_guard;
pub mod catalog;
pub mod clients;
pub mod contexts;
pub mod critic;
pub mod edit;
pub mod edit_log;
pub mod editor_trip;
pub use gp_theme_records::element;
pub mod elicit;
pub mod exchange;
pub mod follow;
pub mod fork;
pub mod game_compare;
pub mod generate;
pub mod host;
pub mod iterating;
pub mod ladders;
pub mod layers;
pub mod moments;
pub mod next;
pub mod next_step;
pub mod orient;
pub mod page_headers;
pub mod picture_tools;
pub mod place;
pub mod policy;
pub mod pose;
pub mod pose_hand;
pub mod preview;
pub mod proc;
pub mod progress;
pub mod progressive;
pub mod prompts;
pub mod publish;
pub mod ready;
pub mod refine;
pub mod registry;
pub mod resize;
pub mod run;
pub mod scenario;
pub mod scene;
pub mod scene_tools;
pub mod screen;
pub mod search;
pub mod server;
pub mod sound;
pub mod sound_proposal;
pub mod sprite_ops;
pub mod sprite_proposal;
pub mod sprite_set;
pub mod steps;

pub mod testgame;
pub mod tile_edit;
pub mod tools;
pub mod watch;
pub mod whole;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

use serde_json::{Value, json};

/// Where the server finds things and keeps its working copies.
#[derive(Debug, Clone)]
pub struct Config {
    /// The `gp` binary checks and validation run.
    pub gp: PathBuf,
    /// The repo: `templates/`, `baselines/`, and the root evidence refs are
    /// read against.
    pub repo: PathBuf,
    /// Working copies, one directory each, and the validation store.
    pub work: PathBuf,
    /// `$GP_HOME`, for the default lifted assets.
    pub home: PathBuf,
    /// The original's ROM for validation, when it isn't in `$GP_ROM_DIR`.
    pub rom: Option<PathBuf>,
    /// Lifted assets, instead of `$GP_HOME/work/assets/<model.source>`.
    pub assets: Option<PathBuf>,
    /// The games checkout, whose game folders are templates too (`gp`
    /// finds it as its other commands do, gp_cli's roms_cmd::games_dir:
    /// $GP_GAMES_DIR, the running gp serve's (serve.json), the current
    /// folder or one above it, else a `games` folder beside the current
    /// checkout). None without one.
    pub games: Option<PathBuf>,
    /// A loop worker's own worktree of the games checkout (`gp mcp
    /// --worker-games`): gp_run runs its commands there, so what they write
    /// stays in the worktree and reaches `games` only as commits the runner
    /// lands.
    pub worker_games: Option<PathBuf>,
}

impl Config {
    /// The directory of a working copy. Its name must be a model path name,
    /// so it can't reach outside `work`.
    pub fn copy_dir(&self, name: &str) -> Result<PathBuf, String> {
        if !gp_model::path::is_name(name) {
            return Err(format!(
                "`{name}` isn't a copy name: letters, digits and `_`, not starting with a digit"
            ));
        }
        Ok(self.work.join(name))
    }

    /// An existing working copy.
    pub fn existing_copy(&self, name: &str) -> Result<PathBuf, String> {
        let dir = self.copy_dir(name)?;
        if !gp_model::parts::exists(&dir) {
            return Err(format!(
                "there's no copy `{name}`; make one with template_fork"
            ));
        }
        Ok(dir)
    }

    /// The store validation keeps its results in.
    pub fn store(&self) -> PathBuf {
        self.work.join(".store")
    }

    /// The assets a working copy runs on: its own (`<copy>/assets/`, made
    /// by the first `assets_place`), or else the lifted assets for its
    /// source.
    pub fn assets_of(&self, dir: &Path, source: Option<&str>) -> Option<PathBuf> {
        let own = dir.join(place::COPY_ASSETS);
        if own.join("assets.toml").is_file() {
            return Some(own);
        }
        self.assets_for(source)
    }

    /// The lifted assets for a model's source.
    pub fn assets_for(&self, source: Option<&str>) -> Option<PathBuf> {
        let source = source.filter(|s| is_source_name(s));
        match (&self.assets, source) {
            (Some(a), _) => Some(a.clone()),
            (None, Some(s)) => Some(self.home.join("work").join("assets").join(s)),
            (None, None) => None,
        }
    }
}

/// The working copies a call is using now. The server runs each request as
/// its own task, so two calls on one copy would otherwise interleave their
/// reads and writes, and one's rollback could undo the other's write.
static BUSY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static FREED: Condvar = Condvar::new();

/// Holds a working copy for one call; the next call on it waits until this
/// is dropped. Calls on other copies don't wait.
pub struct CopyLock(String);

impl CopyLock {
    pub fn take(copy: &str) -> Self {
        let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        while busy.contains(copy) {
            busy = FREED.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        busy.insert(copy.to_owned());
        CopyLock(copy.to_owned())
    }
}

impl Drop for CopyLock {
    fn drop(&mut self) {
        let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        busy.remove(&self.0);
        FREED.notify_all();
    }
}

/// True for a source ID that's safe to join into a path: a path name, with
/// `-` allowed (`rooftop-ntsc-prg0`).
/// Where an original template keeps its model baselines: its own
/// `baselines/` directory (gp_interp::baseline), for a source with no ROM
/// baselines under the repo's `baselines/`.
pub fn model_baselines_dir(config: &Config, source: &str) -> PathBuf {
    config
        .repo
        .join("templates")
        .join(source)
        .join(gp_interp::baseline::DIR)
}

pub fn is_source_name(s: &str) -> bool {
    gp_model::path::is_name(&s.replace('-', "_"))
}

/// What a tool returns: structured content, and whether it's an error the
/// agent should see and correct (an edit refused, a run that couldn't
/// start). A check that ran and failed isn't an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub json: Value,
    pub is_error: bool,
    /// Pictures the reply shows besides its JSON, each sent as MCP image
    /// content after a line naming it (GitHub issue 182): what the person
    /// sees on the page, so the agent judges the same picture.
    pub images: Vec<Image>,
}

/// A picture a tool returns: a PNG and the words that name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub label: String,
    pub png: Vec<u8>,
}

impl Reply {
    pub fn ok(json: Value) -> Self {
        Self {
            json,
            is_error: false,
            images: Vec::new(),
        }
    }

    /// The tool refused or couldn't finish; `json` says why.
    pub fn refused(json: Value) -> Self {
        Self {
            json,
            is_error: true,
            images: Vec::new(),
        }
    }

    /// The reply with one more picture, named by `label`.
    #[must_use]
    pub fn with_image(mut self, label: impl Into<String>, png: Vec<u8>) -> Self {
        self.images.push(Image {
            label: label.into(),
            png,
        });
        self
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self::refused(json!({ "error": message.into() }))
    }
}

/// Runs `gp --json ARGS` with the server's store, and returns its exit code
/// and JSON. Exit 2, or output that isn't JSON, is an error carrying gp's
/// message. Its stdin is closed: the server's stdin is the MCP channel.
/// Set on every gp this server runs (to `mcp`), so a command that would
/// ask on a terminal knows no person is there to answer.
pub const CALLER_ENV: &str = "GP_CALLER";

pub fn run_gp(config: &Config, args: &[&std::ffi::OsStr]) -> Result<(i32, Value), String> {
    let out = std::process::Command::new(&config.gp)
        .arg("--json")
        .args(args)
        .env(CALLER_ENV, "mcp")
        // The tool's own answer says the step; gp's hint would only crowd
        // its stderr, which an exit 2 returns as the error.
        .env("GP_NO_HINTS", "1")
        .env("GP_STORE", config.store())
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("running {}: {e}", config.gp.display()))?;
    let code = out.status.code().unwrap_or(2);
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if code == 2 {
        return Err(if stderr.is_empty() {
            "gp exited 2 (couldn't run)".to_owned()
        } else {
            stderr
        });
    }
    let json = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("gp printed no JSON ({e}): {stderr}"))?;
    Ok((code, json))
}

/// Whether the game in `dir` is, or is a copy of, a template under `repo`'s
/// templates/: its template.toml has that template's id. Its evidence refs
/// are then `repo`'s files, which no copy holds, whatever else the copy has
/// gained (`gp game hooks` writes it a package.toml, GitHub issue 368).
pub fn copies_template(dir: &Path, repo: &Path) -> bool {
    std::fs::read_to_string(dir.join(fork::MANIFEST))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| Some(t.get("template")?.get("id")?.as_str()?.to_owned()))
        .is_some_and(|id| {
            is_source_name(&id)
                && repo
                    .join("templates")
                    .join(id)
                    .join(fork::MANIFEST)
                    .is_file()
        })
}

/// Runs `gp model check` on a model directory, with evidence refs read
/// against the repo and slots against the lifted assets when they're there.
/// Returns whether it passed and its report.
pub fn model_check(
    config: &Config,
    dir: &Path,
    source: Option<&str>,
) -> Result<(bool, Value), String> {
    // A copy's evidence refs are the template's: relative to the repo for
    // a template under its templates/ (`--root REPO`, as game-printer
    // passed), which it still is once it has hook code of its own, and to
    // the game's own folder, which the copy holds whole, for a game folder
    // (one with package.toml), as gp template extract reads them.
    let root = if dir.join("package.toml").is_file() && !copies_template(dir, &config.repo) {
        dir
    } else {
        config.repo.as_path()
    };
    let mut args: Vec<&std::ffi::OsStr> = vec![
        "model".as_ref(),
        "check".as_ref(),
        dir.as_os_str(),
        "--root".as_ref(),
        root.as_os_str(),
    ];
    let assets = config.assets_of(dir, source);
    if let Some(a) = assets.as_ref().filter(|a| a.join("assets.toml").is_file()) {
        args.push("--assets".as_ref());
        args.push(a.as_os_str());
    }
    let (code, json) = run_gp(config, &args)?;
    Ok((code == 0, json))
}

#[cfg(test)]
mod asset_edit_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod record_format_tests;
#[cfg(test)]
mod sound_tests;
#[cfg(test)]
mod tests;
