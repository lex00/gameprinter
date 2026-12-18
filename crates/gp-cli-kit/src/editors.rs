//! Where a pixel editor is installed (moved from gp-cli's assets_open.rs,
//! which re-exports it).

use std::path::PathBuf;

/// Where an editor is installed, looked for without installing anything:
/// `GP_<EDITOR>` (a path), the PATH, then the usual application folders.
pub fn find_editor(editor: &str) -> Option<PathBuf> {
    let var = std::env::var_os(format!("GP_{}", editor.to_uppercase())).map(PathBuf::from);
    find_in(
        editor,
        var,
        std::env::var_os("PATH"),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

/// [`find_editor`] with its environment given.
pub fn find_in(
    editor: &str,
    named: Option<PathBuf>,
    path: Option<std::ffi::OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(p) = named {
        return p.is_file().then_some(p);
    }
    let names: &[&str] = match editor {
        "pixelorama" => &["pixelorama", "Pixelorama"],
        "libresprite" => &["libresprite", "LibreSprite"],
        "aseprite" => &["aseprite", "Aseprite"],
        _ => return None,
    };
    if let Some(path) = path {
        for dir in std::env::split_paths(&path) {
            for n in names {
                let p = dir.join(n);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let home = home.unwrap_or_default();
    let apps: Vec<PathBuf> = match editor {
        "pixelorama" => vec![
            PathBuf::from("/Applications/Pixelorama.app/Contents/MacOS/Pixelorama"),
            home.join("Applications/Pixelorama.app/Contents/MacOS/Pixelorama"),
            PathBuf::from("/usr/bin/pixelorama"),
            PathBuf::from("/usr/local/bin/pixelorama"),
        ],
        "aseprite" => vec![
            PathBuf::from("/Applications/Aseprite.app/Contents/MacOS/aseprite"),
            home.join("Applications/Aseprite.app/Contents/MacOS/aseprite"),
            home.join("Library/Application Support/Steam/steamapps/common/Aseprite/Aseprite.app/Contents/MacOS/aseprite"),
            PathBuf::from("/usr/bin/aseprite"),
        ],
        _ => vec![
            PathBuf::from("/Applications/LibreSprite.app/Contents/MacOS/libresprite"),
            home.join("Applications/LibreSprite.app/Contents/MacOS/libresprite"),
            PathBuf::from("/usr/bin/libresprite"),
        ],
    };
    apps.into_iter().find(|p| p.is_file())
}
