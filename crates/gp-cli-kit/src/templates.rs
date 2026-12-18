//! A template folder and its manifest (moved from gp-cli's
//! template_extract.rs, which re-exports it).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The manifest's file name.
pub const MANIFEST_FILE: &str = "template.toml";

/// A template folder and its manifest, read as TOML.
pub struct Template {
    pub dir: PathBuf,
    pub text: String,
    pub toml: toml::Table,
}

impl Template {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(MANIFEST_FILE);
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let toml: toml::Table = text
            .parse()
            .with_context(|| format!("parsing {}", path.display()))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            text,
            toml,
        })
    }

    pub fn str(&self, sect: &str, key: &str) -> Option<&str> {
        self.toml.get(sect)?.get(key)?.as_str()
    }

    pub fn id(&self) -> String {
        self.str("template", "id")
            .map(str::to_owned)
            .unwrap_or_else(|| {
                self.dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
    }

    pub fn accepts(&self) -> Vec<String> {
        self.toml
            .get("source")
            .and_then(|s| s.get("accepts"))
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }

    pub fn slots(&self) -> Vec<String> {
        self.toml
            .get("slots")
            .and_then(toml::Value::as_table)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// The `[ext]` hooks, and whether an `[ext]` crate implements them.
    pub fn hooks(&self) -> (usize, bool) {
        let ext = self.toml.get("ext");
        let hooks = ext
            .and_then(|e| e.get("hooks"))
            .map_or(0, |h| h.as_table().map_or(0, toml::Table::len));
        let krate = ext.and_then(|e| e.get("crate")).is_some();
        (hooks, krate)
    }

    /// A sentence for a refusal: the [[loads]] entry that accepts `sha`.
    pub fn loads_note(&self, sha: &str) -> String {
        self.toml
            .get("loads")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .find(|l| {
                l.get("accepts")
                    .and_then(toml::Value::as_array)
                    .is_some_and(|a| a.iter().any(|h| h.as_str() == Some(sha)))
            })
            .map(|l| {
                format!(
                    ". It is a ROM the template loads only to play ([[loads]] {}): nothing scores, records clips on or derives from it",
                    l.get("source").and_then(|v| v.as_str()).unwrap_or("")
                )
            })
            .unwrap_or_default()
    }
}
