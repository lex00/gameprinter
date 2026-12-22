//! A clip's `.presses` file read and turned into an input log, and the
//! romsets a game's package names (moved from gp-cli's clipset.rs, which
//! re-exports them).

use std::fs;
use std::path::Path;

use anyhow::{Context as _, bail};
use gp_evidence::input_log::ArcadeLayout;

/// The first line of a `.presses` file.
pub const PRESSES_HEAD: &str = "gp-presses 0";
/// The first line of one with a span of an analog axis or the pointer
/// (`left_x=52@10-60`, `press=120,88@30-34`), and otherwise the same.
pub const PRESSES_HEAD_ANALOG: &str = "gp-presses 1";

/// The first line a `.presses` file of these spans is written with.
pub fn presses_head(spans: &[String]) -> &'static str {
    if has_analog(spans) {
        PRESSES_HEAD_ANALOG
    } else {
        PRESSES_HEAD
    }
}

/// Whether any of these spans is of an analog axis or the pointer.
pub fn has_analog(spans: &[String]) -> bool {
    spans.iter().any(|s| gp_evidence::analog::is_span(s))
}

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
    let head = lines.next().unwrap_or("");
    if ![PRESSES_HEAD, PRESSES_HEAD_ANALOG].contains(&head) {
        bail!("a presses file starts with {PRESSES_HEAD:?} or {PRESSES_HEAD_ANALOG:?}");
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
    if head == PRESSES_HEAD && has_analog(&spans) {
        bail!("a presses file with an axis or the pointer starts with {PRESSES_HEAD_ANALOG:?}");
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of buttons reads as it always did; one with an axis or a
    /// press names the version that has them, and its log is version 2.
    #[test]
    fn a_presses_file_with_an_axis_names_its_version() {
        let old = parse_presses("gp-presses 0\nframes 9\nright@0-5\n").unwrap();
        assert_eq!(presses_head(&old.spans), PRESSES_HEAD);
        let log = log_of_presses(&old).unwrap();
        assert!(log.starts_with("gp-input-log 0\n"), "{log}");
        let text = "gp-presses 1\nframes 9\nleft_x=52@0-5\npress=20,30@6-6\n";
        let new = parse_presses(text).unwrap();
        assert_eq!(presses_head(&new.spans), PRESSES_HEAD_ANALOG);
        let log = log_of_presses(&new).unwrap();
        assert!(log.starts_with("gp-input-log 2\n"), "{log}");
        assert!(log.contains("P ........ p:20,30!\n"), "{log}");
        assert!(parse_presses(&text.replace("presses 1", "presses 0")).is_err());
    }
}
