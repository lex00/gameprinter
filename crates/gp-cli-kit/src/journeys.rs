//! A copy's journey folder (`$GP_HOME/work/journeys/KIND/NAME`) and what
//! the commands leave there: the store half of gp-cli's journeys.rs, which
//! re-exports it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Theme,
    New,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Theme => "theme",
            Kind::New => "new",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "theme" => Some(Kind::Theme),
            "new" => Some(Kind::New),
            _ => None,
        }
    }
}

/// A name a copy or a route may take: no separators, not hidden.
pub fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn themes_root(home: &Path) -> PathBuf {
    home.join("work").join("themes")
}

pub fn copies_root(home: &Path) -> PathBuf {
    home.join("work").join("mcp")
}

pub fn record_dir(home: &Path, kind: Kind, name: &str) -> PathBuf {
    home.join("work")
        .join("journeys")
        .join(kind.word())
        .join(name)
}

fn read_json(p: &Path) -> Value {
    fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// A file of the copy's journey folder (`journey.json`, `check.json` ...),
/// or null.
pub fn read(home: &Path, kind: Kind, name: &str, file: &str) -> Value {
    read_json(&record_dir(home, kind, name).join(file))
}

/// Writes a file of the copy's journey folder, whole.
pub fn write(home: &Path, kind: Kind, name: &str, file: &str, v: &Value) -> Result<()> {
    let d = record_dir(home, kind, name);
    fs::create_dir_all(&d)?;
    let tmp = d.join(format!(".{file}.tmp{}", std::process::id()));
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(&tmp, d.join(file))?;
    Ok(())
}

pub fn now_ms() -> u64 {
    gp_mcp::asks::now_ms()
}

/// A theme folder's theme/ folder (where look.txt is), if it is one.
pub fn look_dir(dir: &Path) -> Option<PathBuf> {
    let look = gp_present::looks::LOOK_FILE;
    if dir.join("theme").join(look).is_file() {
        Some(dir.join("theme"))
    } else if dir.join(look).is_file() {
        Some(dir.to_owned())
    } else {
        None
    }
}

/// The copy of `kind` a folder is, by its name, when it is one in this
/// home's own place for that kind.
pub fn copy_of(home: &Path, kind: Kind, dir: &Path) -> Option<String> {
    let root = match kind {
        Kind::Theme => themes_root(home),
        Kind::New => copies_root(home),
    };
    let root = root.canonicalize().ok()?;
    let dir = dir.canonicalize().ok()?;
    // A theme/ folder named for its theme stands for the theme.
    let dir = if kind == Kind::Theme && dir.file_name().is_some_and(|n| n == "theme") {
        dir.parent()?.to_owned()
    } else {
        dir
    };
    (dir.parent()? == root)
        .then(|| dir.file_name()?.to_str().map(str::to_owned))
        .flatten()
        .filter(|n| is_name(n))
}

/// `gp theme look check` on a theme copy: its result, for the journey.
pub fn note_check(home: &Path, dir: &Path, json: &Value) {
    let Some(name) = copy_of(home, Kind::Theme, dir) else {
        return;
    };
    let findings = json["findings"].as_array().cloned().unwrap_or_default();
    let problems: Vec<&Value> = findings
        .iter()
        .filter(|f| f["level"] == json!("problem"))
        .collect();
    let first = problems.first().map(|f| {
        let at = match (f["file"].as_str(), f["line"].as_u64()) {
            (Some(file), Some(l)) => format!(" ({file} line {l})"),
            (Some(file), None) => format!(" ({file})"),
            _ => String::new(),
        };
        format!("{}{at}", f["message"].as_str().unwrap_or(""))
    });
    let all_to_draw = !problems.is_empty()
        && problems.iter().all(|f| {
            f["group"] == json!("kit")
                && f["message"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("still to draw"))
        });
    let _ = write(
        home,
        Kind::Theme,
        &name,
        "check.json",
        &json!({
            "at_ms": now_ms(),
            "ok": json["ok"],
            "problems": json["problems"],
            "warnings": json["warnings"],
            "first": first,
            "all_to_draw": all_to_draw,
            "findings": findings,
        }),
    );
}

/// `gp theme look play` on a theme copy: served or pictured.
pub fn note_play(home: &Path, dir: &Path, v: Value) {
    if let Some(name) = copy_of(home, Kind::Theme, dir) {
        let mut v = v;
        v["at_ms"] = json!(now_ms());
        let _ = write(home, Kind::Theme, &name, "play.json", &v);
    }
}

/// A name a session's folder may have: lower-case letters, digits, dashes
/// (and underscores, which some old sessions have).
pub fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}
