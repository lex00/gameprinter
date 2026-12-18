//! A clip's `.presses` file read and turned into an input log, and the
//! romsets a game's package names (moved from gp-cli's clipset.rs, which
//! re-exports them).

use std::fs;
use std::path::Path;

use anyhow::{Context as _, bail};
use gp_evidence::input_log::ArcadeLayout;

/// The first line of a `.presses` file.
pub const PRESSES_HEAD: &str = "gp-presses 0";

/// A `.presses` file: its frames, its spans, and for an arcade game the
/// set and button columns its spans name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presses {
    pub frames: u64,
    pub spans: Vec<String>,
    pub arcade: Option<ArcadeLayout>,
}

/// The line after `frames N` in an arcade game's `.presses` file:
/// `arcade SYSTEM COLUMNS`, the MAME set and the input log's columns. Its
/// spans then name arcade buttons (coin, start1, right, left, down, up,
/// tap; gp_evidence::input_log::arcade_button). An NES file has no such
/// line, so its bytes are as they always were.
pub const ARCADE_LINE: &str = "arcade ";

pub fn parse_presses(text: &str) -> anyhow::Result<Presses> {
    let mut lines = text.lines().peekable();
    if lines.next() != Some(PRESSES_HEAD) {
        bail!("a presses file starts with {PRESSES_HEAD:?}");
    }
    let frames = lines
        .next()
        .and_then(|l| l.strip_prefix("frames "))
        .and_then(|n| n.trim().parse::<u64>().ok())
        .context("a presses file's second line is `frames N`")?;
    let arcade = match lines.peek().and_then(|l| l.strip_prefix(ARCADE_LINE)) {
        Some(rest) => {
            let mut w = rest.split_whitespace();
            let (Some(system), Some(columns), None) = (w.next(), w.next(), w.next()) else {
                bail!("a presses file's arcade line is `arcade SYSTEM COLUMNS`");
            };
            lines.next();
            Some(ArcadeLayout {
                system: system.to_owned(),
                columns: columns.to_owned(),
            })
        }
        None => None,
    };
    let spans: Vec<String> = lines
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(Presses {
        frames,
        spans,
        arcade,
    })
}

/// Spans as an input log's text, `frames` long: an NES log, or an arcade
/// log of `arcade`'s set and columns.
pub fn log_of(
    frames: u64,
    spans: &[String],
    arcade: Option<&ArcadeLayout>,
) -> anyhow::Result<String> {
    let refs: Vec<&str> = spans.iter().map(String::as_str).collect();
    let n = usize::try_from(frames).unwrap_or(usize::MAX);
    Ok(match arcade {
        Some(a) => gp_evidence::input_log::generate_arcade(n, a, &refs)?,
        None => gp_evidence::input_log::generate(n, &refs)?,
    }
    .to_text())
}

/// A `.presses` file's input log's text.
pub fn log_of_presses(p: &Presses) -> anyhow::Result<String> {
    log_of(p.frames, &p.spans, p.arcade.as_ref())
}

/// One of a game's romsets as its `package.toml` names it (`[[rom.entry]]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSet {
    pub id: String,
    /// The MAME set name, which an arcade clip's `arcade` line names.
    pub system: String,
    pub sha256: String,
    pub scored: bool,
}

/// The romsets a game's `package.toml` names, the first scored one marked
/// (else the first): none when the folder has no package.
pub fn package_sets(game: &Path) -> Vec<PackageSet> {
    let Ok(text) = fs::read_to_string(game.join("package.toml")) else {
        return Vec::new();
    };
    let Ok(pkg) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let field =
        |e: &toml::Value, k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_owned();
    let entries = pkg
        .get("rom")
        .and_then(|r| r.get("entry"))
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default();
    let scored = entries
        .iter()
        .position(|e| e.get("role").and_then(|v| v.as_str()) == Some("scored"))
        .unwrap_or(0);
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| PackageSet {
            id: field(e, "id"),
            system: field(e, "system"),
            sha256: field(e, "sha256"),
            scored: i == scored,
        })
        .collect()
}
