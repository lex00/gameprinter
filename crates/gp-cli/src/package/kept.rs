//! A package scan kept for the model gate that asked for it, so the gate
//! scans its patched tree once (GitHub issue 103, its point 2).
//!
//! A model gate ran the scan of a game's folder twice on the same bytes: the
//! games repo's commit hook ran `gp package scan` on a copy of what the
//! patches stage (the gate's `stack hook` step), and the gate then scanned
//! the same folder in its tree (`scan patched`). Here the hook's scan writes
//! down what it found, and the gate takes it in place of scanning again.
//!
//! The gate asks by two variables it gives the hook: [`KEEP_DIR`], the
//! folder to write in, and [`KEEP_FOR`], a word only this run of the gate
//! knows. A `gp package scan` that is given both, no ROM file and no module
//! writes its result under a [`FolderKey`]. The gate makes the key again
//! from its own tree and takes the result only when it is there under that
//! very key and says the scan passed ([`passed`]). Nothing else writes or
//! reads these files.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::Package;
use crate::Outcome;

/// The variable that names the folder a scan's result is kept in.
pub(crate) const KEEP_DIR: &str = "GP_SCAN_KEEP";

/// The variable that names who asked: a word of the gate's run.
pub(crate) const KEEP_FOR: &str = "GP_SCAN_KEEP_FOR";

/// How many kept results stay in the folder: the newest. One is read
/// within the gate's run that asked for it and never after.
const KEPT: usize = 16;

/// All that decides a scan of a game's folder with no ROM file given and no
/// module beside it, and who may read the result. Each part is here because
/// the result can change with it, or because it says whose result it is:
pub(crate) struct FolderKey {
    /// Who asked for the scan to be kept: one run of one gate. A result
    /// kept for another run is never read, so a result is never older than
    /// the run that reads it, and the gp that scanned is the gp that gates.
    pub asker: String,
    /// Every file of the folder by its path, its size and the hash of its
    /// bytes ([`content_mark`]).
    pub content: String,
    /// The rules the gp that scanned goes by ([`super::scan::rules_mark`]).
    pub rules: String,
    /// Each ROM the scan compares with ([`rom_marks`]).
    pub roms: Vec<String>,
}

impl FolderKey {
    /// The key as text, each part with its length so that none runs into
    /// the next.
    pub(crate) fn text(&self) -> String {
        let mut out = String::from("folder scan\n");
        for part in [
            &self.asker,
            &self.content,
            &self.rules,
            &self.roms.join(","),
        ] {
            out.push_str(&format!("{}:{part}\n", part.len()));
        }
        out
    }
}

/// What is under `dir`, for a scan's key: the hash of each file's path, size
/// and bytes, sorted. `.git` and `target` folders are left out, as the scan
/// leaves them out. None when the folder can't be walked or read, and when
/// it holds anything but folders and plain files: the scan reads through a
/// link to a file outside the folder, which no hash of the folder holds.
pub(crate) fn content_mark(dir: &Path) -> Option<String> {
    let mut all = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).ok()? {
            let e = e.ok()?;
            let kind = e.file_type().ok()?;
            if kind.is_dir() {
                let name = e.file_name();
                if name != ".git" && name != "target" {
                    stack.push(e.path());
                }
                continue;
            }
            if !kind.is_file() {
                return None;
            }
            let rel = e
                .path()
                .strip_prefix(dir)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = fs::read(e.path()).ok()?;
            all.push(format!(
                "{}:{rel}:{}:{}\n",
                rel.len(),
                bytes.len(),
                blake3::hash(&bytes).to_hex()
            ));
        }
    }
    all.sort();
    Some(blake3::hash(all.concat().as_bytes()).to_hex().to_string())
}

/// Each ROM under `roms` that the package names, as the scan finds them: the
/// hash the package names it by and the hash of its bytes. None when the
/// ROMs don't read.
pub(crate) fn rom_marks(pkg: &Package, roms: &Path) -> Option<Vec<String>> {
    let found = crate::roms::find(&pkg.rom_hashes(), &[], roms).ok()?;
    Some(
        found
            .iter()
            .map(|(id, rom)| {
                let mut h = blake3::Hasher::new();
                h.update(&(rom.bytes.len() as u64).to_le_bytes());
                h.update(&rom.bytes);
                h.update(rom.data());
                format!("{id}={}", h.finalize().to_hex())
            })
            .collect(),
    )
}

/// The key of a scan of the folder `dir` as it stands, for `asker`, by the
/// rules of this gp. None, and then nothing is kept or taken, when any part
/// can't be said ([`content_mark`], [`rom_marks`]), when no one asks, and
/// for content that names no ROM of its own (a theme): its scan reads the
/// game's package above it, which is not in the folder.
pub(crate) fn folder_key(dir: &Path, roms: &Path, asker: &str) -> Option<FolderKey> {
    folder_key_with(dir, roms, asker, super::scan::rules_mark())
}

/// [`folder_key`] with `rules` as the mark of the scan's rules.
pub(crate) fn folder_key_with(
    dir: &Path,
    roms: &Path,
    asker: &str,
    rules: &str,
) -> Option<FolderKey> {
    if asker.is_empty() {
        return None;
    }
    let pkg = Package::load(dir).ok()?;
    if pkg.kind == "content" && pkg.entries.is_empty() {
        return None;
    }
    Some(FolderKey {
        asker: asker.to_owned(),
        roms: rom_marks(&pkg, roms)?,
        content: content_mark(dir)?,
        rules: rules.to_owned(),
    })
}

fn file_of(keep: &Path, key: &FolderKey) -> PathBuf {
    let h = blake3::hash(key.text().as_bytes()).to_hex();
    keep.join(format!("{}.json", &h[..32]))
}

/// Keeps what a scan under `key` found: its exit and how many needs-rewrite
/// items it listed. A failed scan is kept as failed. Whole or not at all:
/// written beside the file and renamed over it.
pub(crate) fn keep(keep: &Path, key: &FolderKey, exit: u8, rewrite: u64) {
    if fs::create_dir_all(keep).is_err() {
        return;
    }
    let f = file_of(keep, key);
    let v = json!({
        "key": key.text(),
        "at": crate::open::now_rfc3339(),
        "exit": exit,
        "rewrite": rewrite,
    });
    let tmp = f.with_extension(format!("tmp-{}", std::process::id()));
    if fs::write(&tmp, v.to_string()).is_err() || fs::rename(&tmp, &f).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    let mut all: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(keep)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, p) in all.into_iter().skip(KEPT) {
        let _ = fs::remove_file(p);
    }
}

/// Whether a scan kept under `key` passed: exit 0 and no needs-rewrite item.
/// False when none is kept, when the file doesn't read, when its key's text
/// is not this key's whole text, and when the scan it holds failed.
pub(crate) fn passed(keep: &Path, key: &FolderKey) -> bool {
    let read = || -> Option<bool> {
        let v: Value = serde_json::from_slice(&fs::read(file_of(keep, key)).ok()?).ok()?;
        (v["key"].as_str()? == key.text()).then_some(())?;
        Some(v["exit"].as_u64()? == 0 && v["rewrite"].as_u64()? == 0)
    };
    read().unwrap_or(false)
}

/// `gp package scan DIR` as [`super::scan::run_with`] runs it, its result
/// kept when a gate asks ([`KEEP_DIR`], [`KEEP_FOR`]). Only the scan the
/// gate would make of the same folder is kept: one with no ROM file given
/// and no module. The folder's key is made before the scan and again after
/// it, and nothing is kept when the two differ, so a file that changed while
/// the scan ran leaves no result. The scan itself is the same either way.
pub fn scan_keeping(
    dir: &Path,
    given: &[PathBuf],
    wasm: &[PathBuf],
    paths: &Paths,
    game_roms: bool,
) -> Result<Outcome> {
    let asked = match (std::env::var_os(KEEP_DIR), std::env::var(KEEP_FOR)) {
        (Some(d), Ok(asker)) if given.is_empty() && wasm.is_empty() => {
            Some((PathBuf::from(d), asker))
        }
        _ => None,
    };
    scan_keeping_for(dir, given, wasm, paths, game_roms, asked)
}

/// [`scan_keeping`] with who asks given: the folder to keep in and the
/// asker's word.
fn scan_keeping_for(
    dir: &Path,
    given: &[PathBuf],
    wasm: &[PathBuf],
    paths: &Paths,
    game_roms: bool,
    asked: Option<(PathBuf, String)>,
) -> Result<Outcome> {
    let before = asked
        .as_ref()
        .and_then(|(_, asker)| folder_key(dir, &paths.roms, asker));
    let o = super::scan::run_with(dir, given, wasm, paths, game_roms)?;
    if let (Some((keep_dir, asker)), Some(before)) = (&asked, before)
        && folder_key(dir, &paths.roms, asker).is_some_and(|k| k.text() == before.text())
    {
        keep(
            keep_dir,
            &before,
            o.exit,
            o.json["rewrite"].as_u64().unwrap_or(u64::MAX),
        );
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> FolderKey {
        FolderKey {
            asker: "run-1".into(),
            content: "aaaa".into(),
            rules: "1:0123".into(),
            roms: vec!["r1=h1".into(), "r2=h2".into()],
        }
    }

    /// A made-up game's folder that names no ROM, in a made-up home.
    fn game(root: &Path) -> (PathBuf, Paths) {
        let g = root.join("rooftop");
        fs::create_dir_all(g.join("themes/dusk")).unwrap();
        fs::write(
            g.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        fs::write(g.join("themes/dusk/sky.png"), [7u8, 0xff, 0xfe, 9]).unwrap();
        let home = root.join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: root.join("roms"),
        };
        (g, paths)
    }

    /// A kept pass is read only under the very key it was kept with. Made-up
    /// keys in a made-up folder: no scan runs here.
    #[test]
    fn a_kept_pass_is_taken_for_the_same_tree_rules_roms_and_asker() {
        let t = tempfile::tempdir().unwrap();
        let keep_dir = t.path().join("scans/folders");
        assert!(!passed(&keep_dir, &key()), "nothing kept before");
        keep(&keep_dir, &key(), 0, 0);
        assert!(passed(&keep_dir, &key()), "the same key");
        assert!(passed(&keep_dir, &key()), "and read again");
    }

    #[test]
    fn a_kept_pass_is_not_taken_for_another_tree() {
        let t = tempfile::tempdir().unwrap();
        keep(t.path(), &key(), 0, 0);
        let other = FolderKey {
            content: "aaab".into(),
            ..key()
        };
        assert!(!passed(t.path(), &other));
        // Nor for the same tree compared with another ROM, with one ROM
        // fewer, or asked for by another run of the gate.
        for (what, k) in [
            (
                "a ROM's bytes",
                FolderKey {
                    roms: vec!["r1=h1".into(), "r2=h9".into()],
                    ..key()
                },
            ),
            (
                "a ROM not found",
                FolderKey {
                    roms: vec!["r1=h1".into()],
                    ..key()
                },
            ),
            (
                "another run",
                FolderKey {
                    asker: "run-2".into(),
                    ..key()
                },
            ),
        ] {
            assert!(!passed(t.path(), &k), "{what}");
        }
        assert!(passed(t.path(), &key()), "the first is still there");
    }

    #[test]
    fn a_kept_pass_is_not_taken_for_other_rules() {
        let t = tempfile::tempdir().unwrap();
        keep(t.path(), &key(), 0, 0);
        for rules in ["2:0123", "1:0124", ""] {
            let other = FolderKey {
                rules: rules.into(),
                ..key()
            };
            assert!(!passed(t.path(), &other), "{rules}");
        }
    }

    #[test]
    fn a_kept_scan_that_failed_is_not_taken() {
        let t = tempfile::tempdir().unwrap();
        for (exit, rewrite) in [(1, 0), (1, 3), (0, 2)] {
            keep(t.path(), &key(), exit, rewrite);
            assert!(!passed(t.path(), &key()), "exit {exit}, {rewrite} items");
        }
        // The same key kept again as a pass is one, and a file that isn't
        // in the kept form is none: a key's text that is not the whole key,
        // a count that is no number, no JSON.
        keep(t.path(), &key(), 0, 0);
        assert!(passed(t.path(), &key()));
        let f = file_of(t.path(), &key());
        for bad in [
            json!({"key": "folder scan\n", "exit": 0, "rewrite": 0}).to_string(),
            json!({"key": key().text(), "exit": 0}).to_string(),
            json!({"key": key().text(), "exit": "0", "rewrite": 0}).to_string(),
            "not json".to_owned(),
        ] {
            fs::write(&f, &bad).unwrap();
            assert!(!passed(t.path(), &key()), "{bad}");
        }
    }

    /// The key of a real folder holds every byte the scan reads of it.
    #[test]
    fn a_folders_key_is_another_for_any_byte_path_or_rule_and_none_when_it_cant_be_said() {
        let t = tempfile::tempdir().unwrap();
        let (g, paths) = game(t.path());
        let key = |asker: &str| folder_key(&g, &paths.roms, asker).map(|k| k.text());
        let first = key("run-1").unwrap();
        assert_eq!(key("run-1").unwrap(), first, "the same twice");
        assert!(first.contains(super::super::scan::rules_mark()));
        assert_ne!(key("run-2").unwrap(), first, "another asker");
        assert!(key("").is_none(), "no asker");
        assert_ne!(
            folder_key_with(&g, &paths.roms, "run-1", "9:0")
                .unwrap()
                .text(),
            first,
            "other rules"
        );
        // One byte of a picture changed at the same size: the kept tip's
        // scan goes by path and size, this one by the bytes.
        fs::write(g.join("themes/dusk/sky.png"), [7u8, 0xff, 0xfe, 8]).unwrap();
        assert_ne!(key("run-1").unwrap(), first, "a byte changed");
        fs::write(g.join("themes/dusk/sky.png"), [7u8, 0xff, 0xfe, 9]).unwrap();
        assert_eq!(key("run-1").unwrap(), first);
        fs::rename(g.join("themes/dusk/sky.png"), g.join("themes/dusk/sea.png")).unwrap();
        assert_ne!(key("run-1").unwrap(), first, "a file renamed");
        fs::rename(g.join("themes/dusk/sea.png"), g.join("themes/dusk/sky.png")).unwrap();
        fs::write(g.join("notes.txt"), "").unwrap();
        assert_ne!(key("run-1").unwrap(), first, "an empty file added");
        fs::remove_file(g.join("notes.txt")).unwrap();
        // What the scan never reads changes nothing.
        fs::create_dir_all(g.join("ext/target")).unwrap();
        fs::write(g.join("ext/target/built"), "x").unwrap();
        assert_eq!(key("run-1").unwrap(), first, "target is skipped");
        // The same files in another place are the same key: the hook scans
        // a copy of what is staged, the gate its tree.
        let copy = t.path().join("copy/rooftop");
        fs::create_dir_all(copy.join("themes/dusk")).unwrap();
        for f in ["package.toml", "model.toml", "themes/dusk/sky.png"] {
            fs::copy(g.join(f), copy.join(f)).unwrap();
        }
        assert_eq!(
            folder_key(&copy, &paths.roms, "run-1").unwrap().text(),
            first,
            "a copy"
        );
        // A link has no key, and a folder with no package has none.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path().join("home"), g.join("out")).unwrap();
            assert!(key("run-1").is_none(), "a link");
            fs::remove_file(g.join("out")).unwrap();
            assert_eq!(key("run-1").unwrap(), first);
        }
        assert!(folder_key(&t.path().join("none"), &paths.roms, "run-1").is_none());
        // Content that names no ROM of its own is scanned against the game
        // above it, so it has no key.
        fs::write(
            g.join("package.toml"),
            "[package]\nname = \"dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\n",
        )
        .unwrap();
        assert!(key("run-1").is_none(), "a theme");
    }

    /// A real scan of a made-up folder that names no ROM: asked, it keeps
    /// what it found under the folder's key, and the gate's side reads it
    /// from a copy of the folder; not asked, or given a module, it keeps
    /// nothing.
    #[test]
    fn a_scan_keeps_its_result_only_when_a_gate_asks() {
        let t = tempfile::tempdir().unwrap();
        let (g, paths) = game(t.path());
        let keep_dir = t.path().join("gate/scans/folders");
        let asked = || Some((keep_dir.clone(), "run-1".to_owned()));
        let key = || folder_key(&g, &paths.roms, "run-1").unwrap();

        let plain = scan_keeping_for(&g, &[], &[], &paths, true, None).unwrap();
        assert!(!keep_dir.exists(), "not asked, nothing kept");

        let o = scan_keeping_for(&g, &[], &[], &paths, true, asked()).unwrap();
        assert_eq!(o.text, plain.text, "the scan is the same, asked or not");
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(passed(&keep_dir, &key()), "kept as passed");
        assert!(
            !passed(&keep_dir, &folder_key(&g, &paths.roms, "run-2").unwrap()),
            "another run of the gate reads nothing"
        );

        // A file changed after the scan: the tree is another, nothing read.
        fs::write(g.join("model.toml"), "a = 2\n").unwrap();
        assert!(!passed(&keep_dir, &key()), "the tree changed");
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        assert!(passed(&keep_dir, &key()));

        // A scan that fails is kept as failed. A link is a needs-rewrite
        // item, and a folder with one has no key at all, so the failing
        // scan here is one whose roms.toml disagrees with its package.
        let bad = t.path().join("bad/rooftop");
        fs::create_dir_all(&bad).unwrap();
        fs::write(
            bad.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n\n[[rom.entry]]\nid = \"main\"\nrole = \"scored\"\nsha256 = \"00\"\n",
        )
        .unwrap();
        fs::write(bad.join("roms.toml"), "").unwrap();
        let failed = scan_keeping_for(&bad, &[], &[], &paths, true, asked()).unwrap();
        assert_eq!(failed.exit, 1, "{}", failed.text);
        let bad_key = folder_key(&bad, &paths.roms, "run-1").unwrap();
        assert!(file_of(&keep_dir, &bad_key).is_file(), "kept");
        assert!(!passed(&keep_dir, &bad_key), "and not a pass");
    }
}
