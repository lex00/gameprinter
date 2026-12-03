//! A package scan kept for the model gate that asked for it, so the gate
//! scans its patched tree once (GitHub issue 103, its point 2).
//!
//! A model gate ran the scan of a game's folder twice on the same tree: the
//! games repo's commit hook ran `gp package scan` on a copy of what the
//! patches stage (the gate's `stack hook` step), and the gate then scanned
//! the same folder in its tree (`scan patched`). Here the hook's scan writes
//! down what it found, and the gate takes it in place of scanning again.
//!
//! The gate asks by three variables it gives the hook: [`KEEP_DIR`], the
//! folder to write in, [`KEEP_FOR`], a word only this run of the gate
//! knows, and [`KEEP_REL`], the game's folder in the repo. A `gp package
//! scan` that is given all three, no ROM file and no module writes its
//! result under a [`FolderKey`]. The gate makes the key again from its own
//! tree and takes the result only when it is there under that very key and
//! says the scan passed ([`passed`]). Nothing else writes or reads these
//! files.
//!
//! What the two sides agree on is git's own name of the folder's content:
//! each file the index holds for the folder, by its path, its mode and its
//! blob id ([`index_entries`]). The first form of the key was the hash of
//! the bytes on disk, and the first real landing took nothing: the hook's
//! copy is made by `git checkout-index`, which writes each picture kept in
//! Git LFS as the picture, while the gate's tree held six of them as their
//! pointer, a few lines of text, left by a three-way merge (gate_lfs.rs;
//! the gate's tree keeps none now). Both are the same commit's files. So the scanner reads the
//! index and proves its copy against it file by file ([`copy_is_of`]), and
//! the gate reads the same index after git says its tree is that and
//! nothing more.
//!
//! The index's blob for a picture in Git LFS is its pointer, and a copy made
//! where LFS's filter did not run holds that pointer too. A scan of it reads
//! three lines of text and passes whatever the picture holds. So the scanner
//! asks git which of the folder's paths are kept in LFS ([`lfs_paths`]),
//! refuses a copy that holds a pointer at one ([`copy_pointers`]), and
//! proves each such file to be the picture its pointer names (GitHub issue
//! 132).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::Package;
use super::scan::lfs::pointer_oid;
use crate::Outcome;

/// The variable that names the folder a scan's result is kept in.
pub(crate) const KEEP_DIR: &str = "GP_SCAN_KEEP";

/// The variable that names who asked: a word of the gate's run.
pub(crate) const KEEP_FOR: &str = "GP_SCAN_KEEP_FOR";

/// The variable that names the folder scanned as the repo has it: the
/// game's path from the repo's top, with `/` between its parts. The scan
/// runs in the repo (the hook's own folder) on a copy elsewhere.
pub(crate) const KEEP_REL: &str = "GP_SCAN_KEEP_REL";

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
    /// Every file git's index holds for the folder, by its path, mode and
    /// blob id ([`index_mark`]).
    pub content: String,
    /// The rules the gp that scanned goes by ([`super::scan::rules_mark`]).
    pub rules: String,
    /// Each ROM the scan compares with ([`rom_marks`]).
    pub roms: Vec<String>,
}

impl FolderKey {
    /// The key as text, each part with its length so that none runs into
    /// the next. The first line is the form of the proof a scan makes of
    /// its copy before it keeps anything ([`copy_is_of`]). It was `folder
    /// scan` while a copy holding a Git LFS pointer for a picture was taken
    /// as proved (GitHub issue 132), so nothing kept then has a key of now.
    pub(crate) fn text(&self) -> String {
        let mut out = String::from("folder scan 2\n");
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

/// The files git's index holds for the folder `rel` of the repo that `repo`
/// is in: each by its path under `rel`, with its blob id. None when git
/// can't say, when the folder has no file, and when any entry is not a
/// plain file with an id of 40 hex digits: a link (the scan reads through
/// one to a file outside the folder), a repo inside the repo, a file in a
/// merge.
pub(crate) fn index_entries(repo: &Path, rel: &str) -> Option<BTreeMap<String, String>> {
    let rel = rel.trim_matches('/');
    if rel.is_empty() {
        return None;
    }
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-s", "-z", "--full-name", "--"])
        .arg(format!(":(top,literal){rel}"))
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    let mut out = BTreeMap::new();
    for line in String::from_utf8(o.stdout).ok()?.split_terminator('\0') {
        // MODE ID STAGE<TAB>PATH
        let (head, path) = line.split_once('\t')?;
        let mut parts = head.split(' ');
        let (mode, id, stage) = (parts.next()?, parts.next()?, parts.next()?);
        let plain = matches!(mode, "100644" | "100755");
        let hex = id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit());
        if !plain || !hex || stage != "0" {
            return None;
        }
        let under = path.strip_prefix(rel)?.strip_prefix('/')?;
        out.insert(under.to_owned(), id.to_owned());
    }
    (!out.is_empty()).then_some(out)
}

/// The name of a folder's content as the index has it: the hash of each
/// file's path and blob id. A file's mode is left out: the scan reads no
/// mode, and a copy has none to prove.
pub(crate) fn index_mark(entries: &BTreeMap<String, String>) -> String {
    let mut h = blake3::Hasher::new();
    for (path, id) in entries {
        h.update(format!("{}:{path}:{id}\n", path.len()).as_bytes());
    }
    h.finalize().to_hex().to_string()
}

/// Git's id of a blob of `bytes`, in a repo of SHA-1 ids.
fn blob_id(bytes: &[u8]) -> String {
    use sha1::Digest as _;
    let mut h = sha1::Sha1::new();
    h.update(format!("blob {}\0", bytes.len()).as_bytes());
    h.update(bytes);
    hex::encode(h.finalize())
}

/// The pointer Git LFS commits in place of a file of `bytes`.
fn lfs_pointer(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {}\n",
        hex::encode(sha2::Sha256::digest(bytes)),
        bytes.len()
    )
}

/// The paths under the folder `rel` of the repo that `repo` is in that
/// git's index holds with the attribute `filter=lfs`, each as
/// [`index_entries`] names it. None when git can't say. The whole repo is
/// asked and the folder's paths taken from the answer, so no letter of `rel`
/// is a pattern.
pub(crate) fn lfs_paths(repo: &Path, rel: &str) -> Option<BTreeSet<String>> {
    let rel = rel.trim_matches('/');
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "-z", "--full-name", "--"])
        .arg(":(top,attr:filter=lfs)")
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    Some(
        String::from_utf8(o.stdout)
            .ok()?
            .split_terminator('\0')
            .filter_map(|p| p.strip_prefix(rel)?.strip_prefix('/'))
            .map(str::to_owned)
            .collect(),
    )
}

/// The files of the copy `dir` at a path of `lfs` ([`lfs_paths`]) that are a
/// Git LFS pointer by their lines ([`pointer_oid`]): the copy was made where
/// LFS's filter did not run.
fn copy_pointers<'a>(dir: &Path, lfs: &'a BTreeSet<String>) -> Vec<&'a str> {
    lfs.iter()
        .filter(|rel| {
            let p = dir.join(rel);
            p.symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 1024)
                && fs::read(&p).is_ok_and(|b| pointer_oid(&b).is_some())
        })
        .map(String::as_str)
        .collect()
}

/// Why a copy with `pointers` ([`copy_pointers`]) is not scanned.
fn pointer_words(dir: &Path, rel: &str, pointers: &[&str]) -> String {
    let named = &pointers[..pointers.len().min(5)];
    format!(
        "{} is a copy of what git's index holds for {rel}, and {} file{} git keeps in Git LFS {} a pointer in it where the picture belongs ({}{}). Git LFS's filter did not run when the copy was made. A scan would compare the pointer's text with the ROMs and say nothing of the picture, so nothing is scanned and nothing is kept. Commit where Git LFS works: `git lfs install` in the checkout, and `git lfs pull` when its LFS store doesn't have the pictures",
        dir.display(),
        pointers.len(),
        if pointers.len() == 1 { "" } else { "s" },
        if pointers.len() == 1 { "is" } else { "are" },
        named.join(", "),
        if pointers.len() > named.len() {
            format!(" and {} more", pointers.len() - named.len())
        } else {
            String::new()
        }
    )
}

/// Whether the folder `dir` is a copy of `entries` and nothing more: it
/// holds a plain file for each entry and no other file or link, and each
/// file is its entry's blob, byte for byte. A file at a path of `lfs`, the
/// paths git keeps in Git LFS ([`lfs_paths`]), is instead the file whose
/// pointer is that blob: the pointer names the file's SHA-256 and size, so
/// no other file has it, and the pointer itself is not that file. Such a
/// path whose blob is no pointer (a file committed before LFS kept it) is
/// that blob byte for byte. Every byte of the folder is read.
pub(crate) fn copy_is_of(
    dir: &Path,
    entries: &BTreeMap<String, String>,
    lfs: &BTreeSet<String>,
) -> bool {
    let walk = || -> Option<usize> {
        let mut seen = 0;
        let mut stack = vec![dir.to_owned()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).ok()? {
                let e = e.ok()?;
                let kind = e.file_type().ok()?;
                if kind.is_dir() {
                    stack.push(e.path());
                    continue;
                }
                if !kind.is_file() {
                    return None;
                }
                let rel = e
                    .path()
                    .strip_prefix(dir)
                    .ok()?
                    .to_str()?
                    .replace('\\', "/");
                let id = entries.get(&rel)?;
                let bytes = fs::read(e.path()).ok()?;
                let is = if lfs.contains(&rel) {
                    blob_id(lfs_pointer(&bytes).as_bytes()) == *id
                        || (blob_id(&bytes) == *id && pointer_oid(&bytes).is_none())
                } else {
                    blob_id(&bytes) == *id
                };
                if !is {
                    return None;
                }
                seen += 1;
            }
        }
        Some(seen)
    };
    walk() == Some(entries.len())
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

/// The key of a scan of the package in `dir`, whose files are those the
/// index of `repo` holds for its folder `rel`, for `asker`, by the rules of
/// this gp. It says nothing of whether `dir` is those files: the scanner
/// proves its copy ([`copy_is_of`]) and the gate asks git about its tree
/// before either trusts the key. None, and then nothing is kept or taken,
/// when any part can't be said ([`index_entries`], [`rom_marks`]), when no
/// one asks, and for content that names no ROM of its own (a theme): its
/// scan reads the game's package above it, which is not in the folder.
pub(crate) fn folder_key(
    repo: &Path,
    rel: &str,
    dir: &Path,
    roms: &Path,
    asker: &str,
) -> Option<FolderKey> {
    folder_key_with(repo, rel, dir, roms, asker, super::scan::rules_mark())
}

/// [`folder_key`] with `rules` as the mark of the scan's rules.
pub(crate) fn folder_key_with(
    repo: &Path,
    rel: &str,
    dir: &Path,
    roms: &Path,
    asker: &str,
    rules: &str,
) -> Option<FolderKey> {
    let entries = index_entries(repo, rel)?;
    key_of(&entries, dir, roms, asker, rules)
}

fn key_of(
    entries: &BTreeMap<String, String>,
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
        content: index_mark(entries),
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

/// Who asks a scan to keep its result.
pub(crate) struct Asked {
    /// The folder to keep in ([`KEEP_DIR`]).
    pub keep: PathBuf,
    /// The asker's word ([`KEEP_FOR`]).
    pub asker: String,
    /// The repo whose index names what is scanned: the folder the scan
    /// runs in.
    pub repo: PathBuf,
    /// The folder scanned, as that repo has it ([`KEEP_REL`]).
    pub rel: String,
}

/// `gp package scan DIR` as [`super::scan::run_with`] runs it, its result
/// kept when a gate asks ([`KEEP_DIR`], [`KEEP_FOR`], [`KEEP_REL`]). Only
/// the scan the gate would make of the same folder is kept: one with no ROM
/// file given and no module. The scan itself is the same either way.
pub fn scan_keeping(
    dir: &Path,
    given: &[PathBuf],
    wasm: &[PathBuf],
    paths: &Paths,
    game_roms: bool,
) -> Result<Outcome> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let asked = match (
        std::env::var_os(KEEP_DIR),
        var(KEEP_FOR),
        var(KEEP_REL),
        std::env::current_dir(),
    ) {
        (Some(keep), Some(asker), Some(rel), Ok(repo)) if given.is_empty() && wasm.is_empty() => {
            Some(Asked {
                keep: PathBuf::from(keep),
                asker,
                repo,
                rel,
            })
        }
        _ => None,
    };
    scan_keeping_for(dir, given, wasm, paths, game_roms, asked)
}

/// [`scan_keeping`] with who asks given. The index is read before the scan,
/// and a copy that holds a Git LFS pointer where the index keeps a picture
/// is refused there ([`pointer_words`]): the scan fails and nothing is kept.
/// After it the folder scanned is proved to be the index's files, every
/// byte ([`copy_is_of`]), and the index is read again: the result is kept
/// only when the proof holds and the index is as it was, so a scan of
/// anything but those files leaves no result. A folder that is not `rel`
/// by its last parts is never one.
fn scan_keeping_for(
    dir: &Path,
    given: &[PathBuf],
    wasm: &[PathBuf],
    paths: &Paths,
    game_roms: bool,
    asked: Option<Asked>,
) -> Result<Outcome> {
    let asked = asked.filter(|a| dir.ends_with(a.rel.trim_matches('/')));
    let before = asked.as_ref().and_then(|a| index_entries(&a.repo, &a.rel));
    let lfs = asked.as_ref().and_then(|a| lfs_paths(&a.repo, &a.rel));
    if let (Some(a), Some(lfs)) = (&asked, &lfs) {
        let pointers = copy_pointers(dir, lfs);
        if !pointers.is_empty() {
            anyhow::bail!(pointer_words(dir, &a.rel, &pointers));
        }
    }
    let o = super::scan::run_with(dir, given, wasm, paths, game_roms)?;
    if let (Some(a), Some(before), Some(lfs)) = (&asked, before, lfs)
        && copy_is_of(dir, &before, &lfs)
        && index_entries(&a.repo, &a.rel).as_ref() == Some(&before)
        && let Some(key) = key_of(
            &before,
            dir,
            &paths.roms,
            &a.asker,
            super::scan::rules_mark(),
        )
    {
        keep(
            &a.keep,
            &key,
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

    fn git(repo: &Path, args: &[&str]) -> String {
        let o = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }

    /// A picture's bytes, and the pointer the made-up repo commits for it.
    const SKY: [u8; 4] = [7, 0xff, 0xfe, 9];

    /// A made-up repo with a made-up game's folder that names no ROM, all
    /// of it in the index, in a made-up home. Its attributes keep a theme's
    /// pictures in Git LFS, and its picture is committed as a Git LFS
    /// pointer, written here by hand. No LFS runs: the repo's own config
    /// turns the filter into one that changes nothing, whatever the
    /// machine's config says.
    fn game(root: &Path) -> (PathBuf, PathBuf, Paths) {
        let repo = root.join("repo");
        let g = repo.join("rooftop");
        fs::create_dir_all(g.join("themes/dusk")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        for (k, v) in [
            ("filter.lfs.clean", "cat"),
            ("filter.lfs.smudge", "cat"),
            ("filter.lfs.process", ""),
            ("filter.lfs.required", "false"),
        ] {
            git(&repo, &["config", k, v]);
        }
        fs::write(
            repo.join(".gitattributes"),
            "*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        fs::write(
            g.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        fs::write(g.join("themes/dusk/sky.png"), lfs_pointer(&SKY)).unwrap();
        fs::write(repo.join("top.txt"), "outside the game\n").unwrap();
        git(&repo, &["add", "-A"]);
        let home = root.join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: root.join("roms"),
        };
        (repo, g, paths)
    }

    /// A copy of the game's folder as the hook makes one, at `to`, its
    /// picture written as the picture, as LFS writes it.
    fn copy(g: &Path, to: &Path) -> PathBuf {
        let c = to.join("rooftop");
        fs::create_dir_all(c.join("themes/dusk")).unwrap();
        for f in ["package.toml", "model.toml"] {
            fs::copy(g.join(f), c.join(f)).unwrap();
        }
        fs::write(c.join("themes/dusk/sky.png"), SKY).unwrap();
        c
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

    /// The ids are git's own, and a pointer is the one Git LFS writes: the
    /// pointer of a real picture of 13905 bytes was 130 bytes.
    #[test]
    fn a_blobs_id_is_gits_and_a_pointer_is_git_lfss() {
        let t = tempfile::tempdir().unwrap();
        git(t.path(), &["init", "-q"]);
        for bytes in [&b""[..], b"a = 1\n", &SKY] {
            let f = t.path().join("f");
            fs::write(&f, bytes).unwrap();
            assert_eq!(blob_id(bytes), git(t.path(), &["hash-object", "f"]));
        }
        assert_eq!(
            lfs_pointer(b"hello\n"),
            "version https://git-lfs.github.com/spec/v1\n\
             oid sha256:5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03\n\
             size 6\n"
        );
        assert_eq!(lfs_pointer(&[0u8; 13905]).len(), 130);
    }

    /// The key of a real folder is the index's files of it, whatever form
    /// the folder on disk has them in.
    #[test]
    fn a_folders_key_is_the_index_s_files_and_none_when_it_cant_be_said() {
        let t = tempfile::tempdir().unwrap();
        let (repo, g, paths) = game(t.path());
        let key =
            |asker: &str| folder_key(&repo, "rooftop", &g, &paths.roms, asker).map(|k| k.text());
        let first = key("run-1").unwrap();
        assert_eq!(key("run-1").unwrap(), first, "the same twice");
        assert!(first.contains(super::super::scan::rules_mark()));
        assert_ne!(key("run-2").unwrap(), first, "another asker");
        assert!(key("").is_none(), "no asker");
        assert_ne!(
            folder_key_with(&repo, "rooftop", &g, &paths.roms, "run-1", "9:0")
                .unwrap()
                .text(),
            first,
            "other rules"
        );
        let entries = index_entries(&repo, "rooftop").unwrap();
        assert_eq!(
            entries.keys().collect::<Vec<_>>(),
            ["model.toml", "package.toml", "themes/dusk/sky.png"],
            "the folder's files by their path under it, and none outside it"
        );
        assert_eq!(index_entries(&repo, "rooftop/"), Some(entries.clone()));
        // Run from a folder inside the repo, the same.
        assert_eq!(index_entries(&g, "rooftop"), Some(entries.clone()));
        // The hook's copy, with the picture as the picture, has the same
        // key from the same index: this is the miss of the first landing.
        let c = copy(&g, &t.path().join("staged"));
        assert_eq!(
            folder_key(&repo, "rooftop", &c, &paths.roms, "run-1")
                .unwrap()
                .text(),
            first,
            "a copy"
        );

        // One byte of a file staged at the same size is another key, and
        // so are a file renamed, added or taken away.
        let again = |what: &str| {
            git(&repo, &["add", "-A"]);
            let k = key("run-1").unwrap();
            assert_ne!(k, first, "{what}");
            k
        };
        fs::write(g.join("model.toml"), "a = 2\n").unwrap();
        again("a byte changed");
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        fs::rename(g.join("model.toml"), g.join("model2.toml")).unwrap();
        again("a file renamed");
        fs::rename(g.join("model2.toml"), g.join("model.toml")).unwrap();
        fs::write(g.join("notes.txt"), "").unwrap();
        again("an empty file added");
        fs::remove_file(g.join("notes.txt")).unwrap();
        git(&repo, &["add", "-A"]);
        assert_eq!(key("run-1").unwrap(), first, "put back");
        // A file changed and not staged is not the index's: the key is of
        // the index, and what is on disk is each side's to prove.
        fs::write(g.join("model.toml"), "a = 3\n").unwrap();
        assert_eq!(key("run-1").unwrap(), first);
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        // A file outside the folder changes nothing, nor does a folder
        // whose name only starts the same.
        fs::create_dir_all(repo.join("rooftop2")).unwrap();
        fs::write(repo.join("rooftop2/x.toml"), "b = 1\n").unwrap();
        fs::write(repo.join("top.txt"), "changed\n").unwrap();
        git(&repo, &["add", "-A"]);
        assert_eq!(key("run-1").unwrap(), first, "outside the folder");

        // No key: a folder the index has nothing of, no repo, a link in
        // the index, a theme.
        assert!(index_entries(&repo, "none").is_none());
        assert!(index_entries(&repo, "").is_none());
        assert!(index_entries(t.path(), "rooftop").is_none(), "no repo");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("model.toml", g.join("link.toml")).unwrap();
            git(&repo, &["add", "-A"]);
            assert!(key("run-1").is_none(), "a link");
            fs::remove_file(g.join("link.toml")).unwrap();
            git(&repo, &["add", "-A"]);
            assert_eq!(key("run-1").unwrap(), first);
        }
        fs::write(
            g.join("package.toml"),
            "[package]\nname = \"dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\n",
        )
        .unwrap();
        git(&repo, &["add", "-A"]);
        assert!(key("run-1").is_none(), "a theme");
    }

    /// A folder is a copy of the index's files only byte for byte, with a
    /// picture in Git LFS as the picture its pointer names and never as the
    /// pointer, and with no file more or fewer.
    #[test]
    fn a_copy_is_proved_against_the_index_byte_for_byte() {
        let t = tempfile::tempdir().unwrap();
        let (repo, g, _) = game(t.path());
        let entries = index_entries(&repo, "rooftop").unwrap();
        let lfs = lfs_paths(&repo, "rooftop").unwrap();
        assert_eq!(lfs.iter().collect::<Vec<_>>(), ["themes/dusk/sky.png"]);
        assert_eq!(lfs_paths(&g, "rooftop/"), Some(lfs.clone()));
        assert!(lfs_paths(t.path(), "rooftop").is_none(), "no repo");
        assert!(
            !copy_is_of(&g, &entries, &lfs),
            "the tree, its picture a pointer (GitHub issue 132)"
        );
        let c = copy(&g, &t.path().join("staged"));
        assert!(
            copy_is_of(&c, &entries, &lfs),
            "the copy, its picture a picture"
        );
        // A path git keeps outside LFS is its blob and nothing else: the
        // pointer's text is that file, and the file the text names is not.
        let none = BTreeSet::new();
        assert!(copy_is_of(&g, &entries, &none));
        assert!(!copy_is_of(&c, &entries, &none));

        let sky = c.join("themes/dusk/sky.png");
        fs::write(&sky, [7u8, 0xff, 0xfe, 8]).unwrap();
        assert!(
            !copy_is_of(&c, &entries, &lfs),
            "another picture of the same size"
        );
        fs::write(&sky, lfs_pointer(&[7u8, 0xff, 0xfe, 8])).unwrap();
        assert!(!copy_is_of(&c, &entries, &lfs), "another picture's pointer");
        fs::write(&sky, SKY).unwrap();
        assert!(copy_is_of(&c, &entries, &lfs));

        fs::write(c.join("model.toml"), "a = 2\n").unwrap();
        assert!(!copy_is_of(&c, &entries, &lfs), "a byte of a text file");
        fs::write(c.join("model.toml"), "a = 1\n").unwrap();
        fs::write(c.join("extra.toml"), "").unwrap();
        assert!(
            !copy_is_of(&c, &entries, &lfs),
            "a file the index doesn't hold"
        );
        fs::remove_file(c.join("extra.toml")).unwrap();
        fs::create_dir_all(c.join("ext/target")).unwrap();
        fs::write(c.join("ext/target/built"), "x").unwrap();
        assert!(
            !copy_is_of(&c, &entries, &lfs),
            "nor one in a target folder"
        );
        fs::remove_file(c.join("ext/target/built")).unwrap();
        assert!(copy_is_of(&c, &entries, &lfs), "empty folders are no file");
        fs::remove_file(c.join("model.toml")).unwrap();
        assert!(!copy_is_of(&c, &entries, &lfs), "a file missing");
        fs::write(c.join("model.toml"), "a = 1\n").unwrap();
        #[cfg(unix)]
        {
            fs::remove_file(c.join("model.toml")).unwrap();
            std::os::unix::fs::symlink(g.join("model.toml"), c.join("model.toml")).unwrap();
            assert!(!copy_is_of(&c, &entries, &lfs), "a link to the right bytes");
        }
        assert!(!copy_is_of(&t.path().join("none"), &entries, &lfs));

        // A picture committed as its own bytes at a path LFS keeps (the
        // made-up filter changes nothing) is those bytes in a copy.
        fs::write(g.join("themes/dusk/sky.png"), SKY).unwrap();
        git(&repo, &["add", "-A"]);
        let raw = index_entries(&repo, "rooftop").unwrap();
        let c = copy(&g, &t.path().join("raw"));
        assert!(copy_is_of(&c, &raw, &lfs), "a picture never in LFS");
        fs::write(c.join("themes/dusk/sky.png"), lfs_pointer(&SKY)).unwrap();
        assert!(!copy_is_of(&c, &raw, &lfs), "and not its pointer");
    }

    /// The made-up game with a text file outside LFS that holds the three
    /// lines of a pointer, staged, and a copy of it all at `to`.
    fn game_with_pointer_text(root: &Path, to: &str) -> (PathBuf, PathBuf, PathBuf, Paths) {
        let (repo, g, paths) = game(root);
        fs::write(g.join("notes.txt"), lfs_pointer(b"a note on pointers")).unwrap();
        git(&repo, &["add", "-A"]);
        let c = copy(&g, &root.join(to));
        fs::copy(g.join("notes.txt"), c.join("notes.txt")).unwrap();
        (repo, g, c, paths)
    }

    /// The hook's copy made where LFS's filter did not run holds each
    /// picture as its pointer, which is the index's blob. Its scan fails
    /// with the way out and keeps nothing (GitHub issue 132). The copy with
    /// the picture is kept as before, one with other bytes of the same size
    /// is scanned and not kept, and a text file git keeps outside LFS that
    /// holds a pointer's three lines is left as the text it is.
    #[test]
    fn a_copy_with_a_pointer_where_lfs_keeps_a_picture_fails_its_scan_and_keeps_nothing() {
        let t = tempfile::tempdir().unwrap();
        let (repo, g, c, paths) = game_with_pointer_text(t.path(), "staged");
        let keep_dir = t.path().join("gate/scans/folders");
        let asked = || {
            Some(Asked {
                keep: keep_dir.clone(),
                asker: "run-1".to_owned(),
                repo: repo.clone(),
                rel: "rooftop".to_owned(),
            })
        };
        let gates = || folder_key(&repo, "rooftop", &g, &paths.roms, "run-1").unwrap();
        let sky = c.join("themes/dusk/sky.png");

        fs::write(&sky, lfs_pointer(&SKY)).unwrap();
        let why = scan_keeping_for(&c, &[], &[], &paths, true, asked())
            .err()
            .expect("a copy with a pointer for a picture is not scanned")
            .to_string();
        assert!(why.contains("themes/dusk/sky.png"), "{why}");
        assert!(!why.contains("notes.txt"), "{why}");
        assert!(
            why.contains("git lfs pull") && why.contains("git lfs install"),
            "{why}"
        );
        assert!(!keep_dir.exists(), "nothing kept");
        assert!(!passed(&keep_dir, &gates()));
        // Not asked to keep, the same copy is scanned as any folder outside
        // a repo is: there is no index to ask.
        assert!(scan_keeping_for(&c, &[], &[], &paths, true, None).is_ok());

        fs::write(&sky, [7u8, 0xff, 0xfe, 8]).unwrap();
        let o = scan_keeping_for(&c, &[], &[], &paths, true, asked()).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(!keep_dir.exists(), "other bytes of the same size: not kept");

        fs::write(&sky, SKY).unwrap();
        let o = scan_keeping_for(&c, &[], &[], &paths, true, asked()).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            passed(&keep_dir, &gates()),
            "the picture, and the pointer's lines in a text file"
        );
    }

    /// A pass kept while a copy with pointers was taken as proved is under
    /// the first form of the key, `folder scan`. It is not read: not where
    /// it was written, and not when the same words lie in the file a key of
    /// now names.
    #[test]
    fn a_pass_kept_under_the_first_form_of_the_key_is_not_taken() {
        let t = tempfile::tempdir().unwrap();
        let now = key().text();
        let first = now.replacen("folder scan 2\n", "folder scan\n", 1);
        assert_ne!(first, now, "the key's form has a number");
        let old = json!({"key": first, "at": "2026-12-03T00:00:00Z", "exit": 0, "rewrite": 0})
            .to_string();
        let h = blake3::hash(first.as_bytes()).to_hex();
        fs::write(t.path().join(format!("{}.json", &h[..32])), &old).unwrap();
        assert!(!passed(t.path(), &key()), "where the first form kept it");
        fs::write(file_of(t.path(), &key()), &old).unwrap();
        assert!(!passed(t.path(), &key()), "under a key of now");
        keep(t.path(), &key(), 0, 0);
        assert!(passed(t.path(), &key()));
    }

    /// The same with real Git LFS, the copy made as the hook makes it, by
    /// `git checkout-index`: with LFS's filter the copy holds the picture
    /// and its pass is kept, and with the filter turned off it holds the
    /// pointer and its scan fails. Skipped where git-lfs isn't installed.
    #[test]
    fn with_git_lfs_a_copy_checked_out_without_the_filter_is_refused() {
        let has_lfs = Command::new("git")
            .args(["lfs", "version"])
            .stdin(std::process::Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success());
        if !has_lfs {
            eprintln!("git-lfs isn't installed: skipped");
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        let g = repo.join("rooftop");
        fs::create_dir_all(g.join("themes/dusk")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["lfs", "install", "--local"]);
        fs::write(
            repo.join(".gitattributes"),
            "*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        fs::write(
            g.join("package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(g.join("themes/dusk/sky.png"), SKY).unwrap();
        git(&repo, &["add", "-A"]);
        let home = t.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: t.path().join("roms"),
        };
        let keep_dir = t.path().join("gate/scans/folders");
        let asked = || {
            Some(Asked {
                keep: keep_dir.clone(),
                asker: "run-1".to_owned(),
                repo: repo.clone(),
                rel: "rooftop".to_owned(),
            })
        };
        let out = |to: &str, off: bool| {
            let prefix = format!("{}/", t.path().join(to).display());
            let mut args = Vec::new();
            if off {
                args.extend([
                    "-c",
                    "filter.lfs.smudge=cat",
                    "-c",
                    "filter.lfs.process=",
                    "-c",
                    "filter.lfs.required=false",
                ]);
            }
            args.extend(["checkout-index", "-a", "--prefix", &prefix]);
            git(&repo, &args);
            t.path().join(to).join("rooftop")
        };

        let c = out("unfiltered", true);
        let sky = fs::read(c.join("themes/dusk/sky.png")).unwrap();
        assert_eq!(
            sky,
            lfs_pointer(&SKY).as_bytes(),
            "the copy has the pointer"
        );
        let why = scan_keeping_for(&c, &[], &[], &paths, true, asked())
            .err()
            .expect("refused")
            .to_string();
        assert!(why.contains("themes/dusk/sky.png"), "{why}");
        assert!(!keep_dir.exists(), "nothing kept");

        let c = out("filtered", false);
        assert_eq!(fs::read(c.join("themes/dusk/sky.png")).unwrap(), SKY);
        let o = scan_keeping_for(&c, &[], &[], &paths, true, asked()).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let key = folder_key(&repo, "rooftop", &c, &paths.roms, "run-1").unwrap();
        assert!(passed(&keep_dir, &key), "the picture's scan is kept");
    }

    /// A real scan of a made-up folder that names no ROM, run as the hook
    /// runs it: on a copy of the index's files, in the repo. Asked, it
    /// keeps what it found under the index's key, and the gate's side
    /// reads it by the key it makes from its tree, whose picture is still
    /// a pointer. Not asked, or run on a copy that is not the index's
    /// files, it keeps nothing.
    #[test]
    fn a_scan_keeps_its_result_only_when_a_gate_asks_and_its_copy_is_the_index_s() {
        let t = tempfile::tempdir().unwrap();
        let (repo, g, paths) = game(t.path());
        let keep_dir = t.path().join("gate/scans/folders");
        let asked = |rel: &str| {
            Some(Asked {
                keep: keep_dir.clone(),
                asker: "run-1".to_owned(),
                repo: repo.clone(),
                rel: rel.to_owned(),
            })
        };
        // The gate's side: its own tree, the same index.
        let gates = |asker: &str| folder_key(&repo, "rooftop", &g, &paths.roms, asker).unwrap();
        let c = copy(&g, &t.path().join("staged"));

        let plain = scan_keeping_for(&c, &[], &[], &paths, true, None).unwrap();
        assert!(!keep_dir.exists(), "not asked, nothing kept");

        // A copy with a byte that is not the index's: scanned, not kept.
        fs::write(c.join("model.toml"), "a = 2\n").unwrap();
        scan_keeping_for(&c, &[], &[], &paths, true, asked("rooftop")).unwrap();
        assert!(!passed(&keep_dir, &gates("run-1")), "another tree's scan");
        fs::write(c.join("model.toml"), "a = 1\n").unwrap();
        // Asked about another folder than the one scanned: not kept.
        fs::create_dir_all(repo.join("cellar")).unwrap();
        fs::write(repo.join("cellar/x.toml"), "b = 1\n").unwrap();
        git(&repo, &["add", "-A"]);
        scan_keeping_for(&c, &[], &[], &paths, true, asked("cellar")).unwrap();
        assert!(!keep_dir.exists(), "nothing kept yet");

        let o = scan_keeping_for(&c, &[], &[], &paths, true, asked("rooftop")).unwrap();
        assert_eq!(o.text, plain.text, "the scan is the same, asked or not");
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(passed(&keep_dir, &gates("run-1")), "kept as passed");
        assert!(
            !passed(&keep_dir, &gates("run-2")),
            "another run of the gate reads nothing"
        );

        // The index moves on after the scan: the tree is another, nothing
        // is read for it.
        fs::write(g.join("model.toml"), "a = 2\n").unwrap();
        git(&repo, &["add", "-A"]);
        assert!(!passed(&keep_dir, &gates("run-1")), "the tree changed");
        fs::write(g.join("model.toml"), "a = 1\n").unwrap();
        git(&repo, &["add", "-A"]);
        assert!(passed(&keep_dir, &gates("run-1")));

        // A scan that fails is kept as failed: here one whose roms.toml
        // disagrees with its package.
        let bad = "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n\n[[rom.entry]]\nid = \"main\"\nrole = \"scored\"\nsha256 = \"00\"\n";
        for d in [&g, &c] {
            fs::write(d.join("package.toml"), bad).unwrap();
            fs::write(d.join("roms.toml"), "").unwrap();
        }
        git(&repo, &["add", "-A"]);
        let failed = scan_keeping_for(&c, &[], &[], &paths, true, asked("rooftop")).unwrap();
        assert_eq!(failed.exit, 1, "{}", failed.text);
        assert!(file_of(&keep_dir, &gates("run-1")).is_file(), "kept");
        assert!(!passed(&keep_dir, &gates("run-1")), "and not a pass");
    }
}
