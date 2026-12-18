//! `gp theme look check --ship`: whether a theme is ready to publish from
//! the games repo, as the theme-generation skill's last step asks (row
//! theme-ship-check). A theme ships from its game's folder in the games
//! checkout (`GAME/themes/NAME`), with a row in `GAME/themes/README.md`,
//! every AI tool that made any of it named in its README (the tools named
//! by `made-with` lines of theme/made-from.txt), and its pictures and sound
//! in Git LFS (the repo's `.gitattributes`, as `git check-attr filter`
//! reads them), each file its own bytes and not an LFS pointer.
//!
//! `gp registry publish` runs the same checks on a theme folder in a game's
//! themes/ folder, and publishes nothing while one fails
//! ([`publish_guard`]).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

/// The first line of a Git LFS pointer.
const LFS_VERSION: &str = "version https://git-lfs.github.com/spec/v1";

/// The files a theme keeps in Git LFS: its pictures and sound.
const LFS_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "wav", "ogg", "mp3", "flac",
];

/// The word of a made-from.txt line naming the tools that made the theme.
pub(crate) const MADE_WITH: &str = "made-with";

/// One finding of the ship check.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub problem: bool,
    /// From the theme's folder, with `/`.
    pub file: Option<String>,
    pub text: String,
}

fn problem(file: Option<&str>, text: impl Into<String>) -> Found {
    Found {
        problem: true,
        file: file.map(str::to_owned),
        text: text.into(),
    }
}

fn ok(text: impl Into<String>) -> Found {
    Found {
        problem: false,
        file: None,
        text: text.into(),
    }
}

/// A path from `base`, with `/`.
fn rel(base: &Path, p: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The tools theme/made-from.txt's `made-with` lines name (`none` when it
/// says no AI tool made any of it), or None when no line says.
pub(crate) fn made_with(text: &str) -> Option<Vec<String>> {
    let mut tools: Option<Vec<String>> = None;
    for l in text.lines() {
        let mut w = l.split_whitespace();
        if w.next() == Some(MADE_WITH) {
            tools
                .get_or_insert_with(Vec::new)
                .extend(w.map(str::to_owned));
        }
    }
    tools
}

/// The ship check of the theme folder `root` (holding package.toml and
/// `theme`) for the game whose folder is `game_dir`, its package named
/// `name`.
pub(crate) fn check(root: &Path, theme: &Path, game_dir: &Path, name: Option<&str>) -> Vec<Found> {
    let mut out = Vec::new();
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let (root_real, game_real) = (real(root), real(game_dir));
    let folder = root_real
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let themes = game_real.join("themes");

    // Where it lives: GAME/themes/NAME.
    let placed = root_real.parent() == Some(themes.as_path());
    if !placed {
        out.push(problem(
            None,
            format!(
                "it is at {}, not in {}/NAME: a theme ships from its game's themes/ folder in the games checkout, pictures and sound in Git LFS. Bring its files there (`gp theme look take COPY --into {}/NAME --only PATH` takes pictures into the repo's LFS store) and check that folder",
                root_real.display(),
                themes.display(),
                themes.display()
            ),
        ));
    }

    // Not a repository of its own: a theme is a folder of the games
    // repo, its pictures in that repo's Git LFS (the owner, 2026-11-15:
    // never a repo per theme).
    if root_real.join(".git").exists() {
        out.push(problem(
            None,
            format!(
                "{} is a git repository of its own: a theme is a folder of the games repo, never a repo per theme. Remove its .git and commit the folder in the games checkout",
                root_real.display()
            ),
        ));
    }

    // Its row in GAME/themes/README.md.
    let readme = themes.join("README.md");
    let list = fs::read_to_string(&readme).unwrap_or_default();
    let names_it = |l: &str| {
        (!folder.is_empty() && placed && l.contains(&format!("{folder}/")))
            || name.is_some_and(|n| l.contains(n))
    };
    let row = list
        .lines()
        .find(|l| l.trim_start().starts_with('|') && names_it(l))
        .map(str::to_owned);
    match (&row, list.is_empty()) {
        (Some(_), _) => out.push(ok(format!(
            "{} has its row",
            rel(&game_real, &readme)
        ))),
        (None, true) => out.push(problem(
            None,
            format!(
                "there is no {}: the game's themes are listed there, a row each (| Theme | What it is | Where it lives |). Write it with a row for this theme",
                readme.display()
            ),
        )),
        (None, false) => out.push(problem(
            None,
            format!(
                "{} has no row for it: add one, | TITLE | what it is | `{folder}/` (package {}) |",
                readme.display(),
                name.unwrap_or("NAMESPACE/NAME")
            ),
        )),
    }

    // The AI tools that made it, named in its README.
    let made_from = theme.join(crate::theme_fit_large::MADE_FROM);
    let made_rel = rel(&root_real, &real(&made_from));
    let own_readme = fs::read_to_string(root.join("README.md")).unwrap_or_default();
    match crate::theme_build::side_text(theme, crate::theme_fit_large::MADE_FROM)
        .ok()
        .as_deref()
        .and_then(made_with)
    {
        None => out.push(problem(
            Some(&made_rel),
            format!(
                "nothing says what made its pictures and sound: add a line `{MADE_WITH} TOOL...` naming each AI tool that made any of it (an image or sound model, by the words its README names it with), or `{MADE_WITH} none` when none did"
            ),
        )),
        Some(tools) if tools.is_empty() => out.push(problem(
            Some(&made_rel),
            format!("its `{MADE_WITH}` line names no tool: name each AI tool that made any of it, or write `{MADE_WITH} none`"),
        )),
        Some(tools) if tools.iter().all(|t| t == "none") => {
            out.push(ok("made with no AI tool, by its made-from.txt"));
        }
        Some(tools) => {
            let said = format!("{own_readme}\n{}", row.as_deref().unwrap_or("")).to_lowercase();
            let unnamed: Vec<&str> = tools
                .iter()
                .filter(|t| *t != "none" && !said.contains(&t.to_lowercase()))
                .map(String::as_str)
                .collect();
            if unnamed.is_empty() {
                out.push(ok(format!(
                    "made with {}, named in its README; their terms must let a player share what they made",
                    tools.join(", ")
                )));
            } else {
                out.push(problem(
                    Some("README.md"),
                    format!(
                        "{made_rel} says {} made some of it, and neither its README.md nor its row in the game's themes/README.md names {}: name each there, and make sure its terms let the person share the result",
                        unnamed.join(", "),
                        if unnamed.len() == 1 { "it" } else { "them" }
                    ),
                ));
            }
        }
    }

    // Its pictures and sound in Git LFS.
    if placed {
        lfs(&root_real, &mut out);
    }
    out
}

/// Each picture and sound under `root` is kept in Git LFS by its repo and
/// is its own bytes on disk, not an LFS pointer (a pointer would be
/// published as the file).
fn lfs(root: &Path, out: &mut Vec<Found>) {
    let media: Vec<String> = super::files_under(root)
        .into_iter()
        .filter(|f| {
            Path::new(f)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| LFS_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        })
        .collect();
    if media.is_empty() {
        return;
    }
    let Ok(top) = crate::git::git(root, &["rev-parse", "--show-toplevel"]) else {
        out.push(problem(
            None,
            "it isn't in a git checkout, so nothing keeps its pictures and sound in Git LFS: ship it from the games checkout",
        ));
        return;
    };
    let top = PathBuf::from(top.trim());
    let top = fs::canonicalize(&top).unwrap_or(top);
    let base = rel(&top, root);
    let in_repo: Vec<String> = media.iter().map(|f| format!("{base}/{f}")).collect();
    let mut args = vec!["check-attr", "-z", "filter", "--"];
    args.extend(in_repo.iter().map(String::as_str));
    let attrs = crate::git::git(&top, &args).unwrap_or_default();
    let parts: Vec<&str> = attrs.split('\0').collect();
    let lfs_of = |path: &str| {
        parts
            .chunks(3)
            .any(|c| c.len() == 3 && c[0] == path && c[2] == "lfs")
    };
    let not_lfs: Vec<&str> = media
        .iter()
        .zip(&in_repo)
        .filter(|(_, r)| !lfs_of(r))
        .map(|(f, _)| f.as_str())
        .collect();
    let pointers: Vec<&str> = media
        .iter()
        .filter(|f| fs::read(root.join(f)).is_ok_and(|b| b.starts_with(LFS_VERSION.as_bytes())))
        .map(String::as_str)
        .collect();
    let shown = |v: &[&str]| {
        let s: Vec<&str> = v.iter().take(6).copied().collect();
        format!(
            "{}{}",
            s.join(", "),
            if v.len() > s.len() { ", ..." } else { "" }
        )
    };
    if !not_lfs.is_empty() {
        out.push(problem(
            Some(not_lfs[0]),
            format!(
                "{} of its pictures and sound the repo doesn't keep in Git LFS ({}): its .gitattributes needs a `filter=lfs diff=lfs merge=lfs -text` line covering each (*/themes/**/*.png and .wav in the games repo)",
                not_lfs.len(),
                shown(&not_lfs)
            ),
        ));
    }
    if !pointers.is_empty() {
        out.push(problem(
            Some(pointers[0]),
            format!(
                "{} {} a Git LFS pointer on disk, not the file ({}), and would be published as the pointer: run `git lfs pull` in the checkout first",
                pointers.len(),
                if pointers.len() == 1 { "is" } else { "are" },
                shown(&pointers)
            ),
        ));
    }
    if not_lfs.is_empty() && pointers.is_empty() {
        out.push(ok(format!(
            "its {} pictures and sounds are in Git LFS",
            media.len()
        )));
    }
}

/// The game folder a theme folder ships from: `dir`'s folder's folder when
/// `dir` holds a theme (theme/look.txt) and sits in a folder named themes.
fn shipped_game(dir: &Path) -> Option<PathBuf> {
    if !dir
        .join("theme")
        .join(gp_present::looks::LOOK_FILE)
        .is_file()
    {
        return None;
    }
    let real = fs::canonicalize(dir).ok()?;
    let themes = real.parent()?;
    (themes.file_name()? == "themes").then(|| themes.parent().map(Path::to_owned))?
}

/// `gp registry publish`'s guard: a theme folder in a game's themes/ folder
/// is published only when the ship check finds no problem. Returns the
/// line publish prints, or None for a folder that isn't such a theme.
pub(crate) fn publish_guard(dir: &Path, name: &str, kind: &str) -> Result<Option<String>> {
    if kind != "content" {
        return Ok(None);
    }
    let Some(game) = shipped_game(dir) else {
        return Ok(None);
    };
    let found = check(dir, &dir.join("theme"), &game, Some(name));
    let problems: Vec<String> = found
        .iter()
        .filter(|f| f.problem)
        .map(|f| match &f.file {
            Some(file) => format!("{file}: {}", f.text),
            None => f.text.clone(),
        })
        .collect();
    if !problems.is_empty() {
        return Err(anyhow!(
            "{} isn't ready to ship, so nothing was published (`gp theme look check {} --game {} --ship` lists the same):\n  {}",
            dir.display(),
            dir.display(),
            game.display(),
            problems.join("\n  ")
        ));
    }
    Ok(Some(format!(
        "Ship check: passed ({})",
        found
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        crate::git::git(dir, args).unwrap();
    }

    fn put(p: &Path, b: &[u8]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }

    /// A made-up games checkout whose hilltop has a theme, neon, ready to
    /// ship: its row, its tool named, its picture and sound in Git LFS.
    fn shipped(d: &Path) -> PathBuf {
        let games = d.join("games");
        fs::create_dir_all(&games).unwrap();
        git(&games, &["init", "-q"]);
        put(
            &games.join(".gitattributes"),
            b"*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n*/themes/**/*.wav filter=lfs diff=lfs merge=lfs -text\n",
        );
        put(&games.join("hilltop/model.toml"), b"");
        put(
            &games.join("hilltop/themes/README.md"),
            b"# Themes\n\n| Theme | What it is | Where it lives |\n|---|---|---|\n| Neon | Bright tubes | `neon/` (package someone/neon) |\n",
        );
        let neon = games.join("hilltop/themes/neon");
        put(
            &neon.join("package.toml"),
            b"[package]\nname = \"someone/neon\"\n",
        );
        put(
            &neon.join("README.md"),
            b"# Neon\n\nThe pictures began as images from Inkwell's ink_two model.\n",
        );
        put(&neon.join("theme/look.txt"), b"gp-look 1\nid neon\n");
        put(
            &neon.join("theme/made-from.txt"),
            b"gp-made-from 1\nmade-with Inkwell ink_two\nplaced sprite-hero-01\n",
        );
        put(
            &neon.join("theme/art/hero.png"),
            b"\x89PNG\r\n\x1a\nmade up",
        );
        put(&neon.join("theme/sound/roles/jump.wav"), b"RIFFmade up");
        neon
    }

    fn problems(neon: &Path) -> Vec<String> {
        let game = neon.parent().unwrap().parent().unwrap();
        check(neon, &neon.join("theme"), game, Some("someone/neon"))
            .into_iter()
            .filter(|f| f.problem)
            .map(|f| f.text)
            .collect()
    }

    #[test]
    fn a_theme_ships_with_its_row_its_tools_named_and_its_files_in_lfs() {
        let d = tempfile::tempdir().unwrap();
        let neon = shipped(d.path());
        assert!(problems(&neon).is_empty(), "{:?}", problems(&neon));

        // No row in the game's themes list.
        let list = neon.parent().unwrap().join("README.md");
        put(
            &list,
            b"# Themes\n\n| Theme | What it is | Where it lives |\n|---|---|---|\n",
        );
        let p = problems(&neon);
        assert!(p.len() == 1 && p[0].contains("has no row for it"), "{p:?}");
        put(&list, b"| Neon | Bright | `neon/` |\n");

        // Nothing says what made it, then a tool its README doesn't name.
        let made = neon.join("theme/made-from.txt");
        put(&made, b"gp-made-from 1\nplaced sprite-hero-01\n");
        let p = problems(&neon);
        assert!(p.len() == 1 && p[0].contains("made-with TOOL"), "{p:?}");
        put(&made, b"gp-made-from 1\nmade-with Inkwell Brushbot\n");
        let p = problems(&neon);
        assert!(p.len() == 1 && p[0].contains("says Brushbot made"), "{p:?}");
        put(&made, b"gp-made-from 1\nmade-with none\n");
        assert!(problems(&neon).is_empty());

        // Sound the repo keeps out of LFS, and a picture left a pointer.
        put(
            &d.path().join("games/.gitattributes"),
            b"*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
        );
        let p = problems(&neon);
        assert!(
            p.len() == 1 && p[0].contains("doesn't keep in Git LFS (theme/sound/roles/jump.wav)"),
            "{p:?}"
        );
        put(
            &d.path().join("games/.gitattributes"),
            b"*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n*/themes/**/*.wav filter=lfs diff=lfs merge=lfs -text\n",
        );
        put(
            &neon.join("theme/art/hero.png"),
            format!("{LFS_VERSION}\noid sha256:00\nsize 9\n").as_bytes(),
        );
        let p = problems(&neon);
        assert!(p.len() == 1 && p[0].contains("Git LFS pointer"), "{p:?}");
    }

    /// GitHub issue 86 (theme-folder-in-the-games-repo-with-lfs): a
    /// shipped theme is a folder of the games repo with its pictures in
    /// that repo's Git LFS. One that is a git repository of its own fails,
    /// and so does one whose pictures the repo keeps out of LFS.
    #[test]
    fn a_shipped_theme_is_in_the_games_repo_with_its_pictures_in_lfs() {
        let d = tempfile::tempdir().unwrap();
        let neon = shipped(d.path());
        assert!(problems(&neon).is_empty(), "{:?}", problems(&neon));
        // A repository of its own inside the games checkout.
        git(&neon, &["init", "-q"]);
        let p = problems(&neon);
        assert!(
            p.iter()
                .any(|t| t.contains("is a git repository of its own")),
            "{p:?}"
        );
        fs::remove_dir_all(neon.join(".git")).unwrap();
        assert!(problems(&neon).is_empty(), "{:?}", problems(&neon));
        // Pictures the repo doesn't keep in LFS.
        put(
            &d.path().join("games/.gitattributes"),
            b"*/themes/**/*.wav filter=lfs diff=lfs merge=lfs -text\n",
        );
        let p = problems(&neon);
        assert!(
            p.len() == 1 && p[0].contains("doesn't keep in Git LFS (theme/art/hero.png)"),
            "{p:?}"
        );
    }

    #[test]
    fn a_theme_outside_its_games_themes_folder_isnt_ready_to_ship() {
        let d = tempfile::tempdir().unwrap();
        let neon = shipped(d.path());
        let copy = d.path().join("work/neon");
        for f in [
            "package.toml",
            "README.md",
            "theme/look.txt",
            "theme/made-from.txt",
        ] {
            put(&copy.join(f), &fs::read(neon.join(f)).unwrap());
        }
        let game = neon.parent().unwrap().parent().unwrap();
        let p: Vec<String> = check(&copy, &copy.join("theme"), game, Some("someone/neon"))
            .into_iter()
            .filter(|f| f.problem)
            .map(|f| f.text)
            .collect();
        assert!(p.len() == 1 && p[0].contains("not in"), "{p:?}");
    }

    #[test]
    fn publish_refuses_a_theme_of_a_games_themes_folder_that_isnt_ready() {
        let d = tempfile::tempdir().unwrap();
        let neon = shipped(d.path());
        let line = publish_guard(&neon, "someone/neon", "content").unwrap();
        assert!(line.is_some_and(|l| l.starts_with("Ship check: passed")));
        put(&neon.join("theme/made-from.txt"), b"gp-made-from 1\n");
        let e = publish_guard(&neon, "someone/neon", "content").unwrap_err();
        assert!(format!("{e}").contains("isn't ready to ship"), "{e}");
        // A theme elsewhere (someone's own, to host) and a game aren't held.
        let own = d.path().join("own-theme");
        put(&own.join("theme/look.txt"), b"gp-look 1\nid own\n");
        assert!(
            publish_guard(&own, "someone/own", "content")
                .unwrap()
                .is_none()
        );
        assert!(
            publish_guard(&neon, "someone/neon", "game")
                .unwrap()
                .is_none()
        );
    }
}
