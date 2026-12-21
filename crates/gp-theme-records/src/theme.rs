//! A theme's own settings (GitHub issue 206, for 181):
//! `GAME/themes/THEME-src/theme.toml`, `format = "gp-theme 1"`.
//!
//! - `palette`: the colours every picture of the theme is held to, each
//!   `RRGGBB`. Empty, no palette.
//! - `pixel_scale`: how many of a picture's pixels make one of the art's
//!   pixels (the grid a picture is snapped to). Left out, none.
//!
//! - `[build]`: how `gp theme build` puts the records' lines of art.txt
//!   and of the side facts in order, the theme's own lines as records
//!   (crate::theme_lines; GitHub issue 309), and those no record makes
//!   yet (crate::build; GitHub issue 208).
//!
//! The step after every image call snaps a picture to them (gp-cli's
//! `theme_snap`, GitHub issue 181). An actor may set a narrower palette.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

/// The settings file's name in the theme's source folder.
pub const FILE: &str = "theme.toml";

/// A theme's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_scale: Option<u32>,
    /// How `gp theme build` puts the records' lines in order, and the
    /// lines no record makes yet (crate::build).
    #[serde(default, skip_serializing_if = "crate::build::Plan::is_empty")]
    pub build: crate::build::Plan,
}

impl Settings {
    /// What is wrong with them, one line each.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.palette {
            if c.len() != 6 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.push(format!("palette colour {c:?} is not RRGGBB"));
            }
        }
        if self.pixel_scale == Some(0) {
            out.push("pixel_scale is 0; it is 1 or more".to_owned());
        }
        out
    }
}

/// The settings file of the theme whose source folder is `src`.
pub fn path(src: &Path) -> PathBuf {
    src.join(FILE)
}

/// The theme's settings: none set when it has no file.
pub fn read(src: &Path) -> Result<Settings, String> {
    let f = path(src);
    match fs::read_to_string(&f) {
        Ok(t) => {
            record_format::read_toml(Kind::Theme, &t).map_err(|e| format!("{}: {e}", f.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("{}: {e}", f.display())),
    }
}

/// Writes the theme's settings, refused with what is wrong.
pub fn write(src: &Path, s: &Settings) -> Result<(), String> {
    if let Some(p) = s.problems().first() {
        return Err(p.clone());
    }
    let f = path(src);
    fs::write(&f, record_format::toml_text(Kind::Theme, s)?)
        .map_err(|e| format!("writing {}: {e}", f.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_a_theme_without_them_has_none() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()).unwrap(), Settings::default());
        let s = Settings {
            palette: vec!["112233".into(), "ffeedd".into()],
            pixel_scale: Some(4),
            ..Settings::default()
        };
        write(d.path(), &s).unwrap();
        let t = fs::read_to_string(path(d.path())).unwrap();
        assert!(t.starts_with("format = \"gp-theme 1\"\n"), "{t}");
        assert_eq!(read(d.path()).unwrap(), s);
        let bad = Settings {
            palette: vec!["red".into()],
            pixel_scale: Some(0),
            ..Settings::default()
        };
        assert_eq!(bad.problems().len(), 2);
        assert!(write(d.path(), &bad).is_err());
    }
}
