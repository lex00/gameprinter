//! A gate's tree holds each picture kept in Git LFS as the picture, never as
//! its pointer (GitHub issue 127).
//!
//! A patch made by `git diff --binary` in a checkout with LFS carries each
//! picture as the diff of its pointer, three lines of text; the picture
//! itself is in the LFS store of the repo the patch was made in. `git apply
//! --index` writes the picture: it runs the pointer through LFS's filter,
//! which reads the store. `git apply --3way` does not when it merges: a
//! file both sides bring is written as the merged blob, the pointer, and
//! the index then holds that file's size and time, so git calls the tree
//! clean and no later `git reset --hard` or `git checkout` writes it again.
//! That is how the model gate's tree came to hold six pictures as pointers
//! on 2026-12-03 (a dry run whose patch was already on the tip, merged
//! three ways and refused for a conflict in another file), and the gate's
//! own scans of that tree then read pointer text.
//!
//! So three things, each where the tree is made:
//!
//! - before a patch is applied, each pointer it brings must name a picture
//!   the store has ([`not_in_store`]), else the patch is refused with words
//!   that say how to make it ([`patch_words`]);
//! - after a patch is applied, and after the tree is checked out or cleaned,
//!   every pointer left in it is written as its picture from the store
//!   ([`pictures`]), and one that can't be is an error;
//! - the package scan refuses a folder that still holds one
//!   (package/scan/lfs.rs).

use std::fs;
use std::path::{Path, PathBuf};

use crate::gate::git;
use crate::package::scan::lfs;

/// The folder of the LFS store's objects for the repo `tree` is a checkout
/// of: `lfs/objects` in its common git folder, which every worktree shares,
/// or under `lfs.storage` when the repo sets one.
pub(crate) fn store(tree: &Path) -> Option<PathBuf> {
    let common = tree.join(git(tree, &["rev-parse", "--git-common-dir"]).ok()?);
    let lfs = match git(tree, &["config", "--get", "lfs.storage"]) {
        Ok(s) if !s.is_empty() => common.join(s),
        _ => common.join("lfs"),
    };
    Some(lfs.join("objects"))
}

/// Where a store keeps the picture with the SHA-256 `oid`.
pub(crate) fn object(store: &Path, oid: &str) -> PathBuf {
    store.join(&oid[..2]).join(&oid[2..4]).join(oid)
}

/// The pointers a diff brings: each file whose section holds a pointer's
/// first line, added or kept, and an added `oid sha256:` line, with the
/// SHA-256 it names. A picture changed is its pointer's `oid` and `size`
/// lines changed under the first line kept; a picture added is all three
/// added. A picture taken out adds no line and is not one.
pub(crate) fn patch_pointers(diff: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut path: Option<String> = None;
    let mut version = false;
    let mut oid: Option<String> = None;
    let mut end = |path: &mut Option<String>, version: bool, oid: &mut Option<String>| {
        if let (Some(p), true, Some(o)) = (path.take(), version, oid.take()) {
            out.push((p, o));
        }
    };
    for l in diff.lines() {
        if let Some(rest) = l.strip_prefix("diff --git a/") {
            end(&mut path, version, &mut oid);
            version = false;
            oid = None;
            path = rest.split_once(" b/").map(|(_, b)| b.to_owned());
        } else if l.strip_prefix(['+', ' ']) == Some(lfs::VERSION) {
            version = true;
        } else if let Some(h) = l.strip_prefix("+oid sha256:")
            && h.len() == 64
            && h.bytes().all(|b| b.is_ascii_hexdigit())
        {
            oid = Some(h.to_ascii_lowercase());
        }
    }
    end(&mut path, version, &mut oid);
    out
}

/// Of `paths`, those git keeps in LFS in `tree` (`git check-attr filter`).
/// All of them when git can't say.
fn kept_in_lfs(tree: &Path, paths: &[String]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["check-attr", "-z", "filter", "--"];
    args.extend(paths.iter().map(String::as_str));
    let Ok(out) = git(tree, &args) else {
        return paths.to_vec();
    };
    // PATH NUL filter NUL VALUE NUL, for each.
    let parts: Vec<&str> = out.split('\0').collect();
    parts
        .chunks(3)
        .filter(|c| c.len() == 3 && c[2] == "lfs")
        .map(|c| c[0].to_owned())
        .collect()
}

/// The pointers the patch `diff` brings ([`patch_pointers`]) for files git
/// keeps in LFS in `tree`, whose picture the store of `tree`'s repo doesn't
/// have: each file and the SHA-256 its pointer names. Read before the patch
/// is applied. A patch that doesn't read brings none.
pub(crate) fn not_in_store(tree: &Path, diff: &Path) -> Vec<(String, String)> {
    let Ok(bytes) = fs::read(diff) else {
        return Vec::new();
    };
    let brought = patch_pointers(&String::from_utf8_lossy(&bytes));
    if brought.is_empty() {
        return Vec::new();
    }
    let Some(store) = store(tree) else {
        return Vec::new();
    };
    let paths: Vec<String> = brought.iter().map(|p| p.0.clone()).collect();
    let lfs = kept_in_lfs(tree, &paths);
    brought
        .into_iter()
        .filter(|(p, oid)| lfs.contains(p) && !object(&store, oid).is_file())
        .collect()
}

/// A list's first five names, and how many more.
fn named(files: &[(String, String)]) -> String {
    let first: Vec<String> = files
        .iter()
        .take(5)
        .map(|(p, oid)| format!("{p}, picture {}", &oid[..12]))
        .collect();
    let more = files.len() - first.len();
    format!(
        "{}{}",
        first.join("; "),
        if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        }
    )
}

/// Why a patch with the pointers `missing` ([`not_in_store`]) is refused,
/// and how to make it so it is not.
pub(crate) fn patch_words(tree: &Path, missing: &[(String, String)]) -> String {
    let n = missing.len();
    format!(
        "the patch carries {n} Git LFS pointer{} whose picture is not in the LFS store of the repo it lands in ({}; the store is {}). A patch made by `git diff --binary` in a checkout with LFS holds a picture as its pointer, three lines of text, and never the picture, so the picture must be in that store before the patch is gated. Make the patch in a worktree of the checkout the gate lands on (`git worktree add`): there `git add` puts each picture in the store all its worktrees share, and `git diff --cached --binary` then names pictures the gate can read. For pictures made in another clone or outside a repo, bring them into the checkout first with `gp theme look take`, which writes each one into the store too, and make the patch there",
        if n == 1 { "" } else { "s" },
        named(missing),
        store(tree).map_or_else(|| "not found".to_owned(), |s| s.display().to_string()),
    )
}

/// The picture with the SHA-256 `oid` from `store`, when the store has it
/// and its bytes have that hash.
fn picture(store: &Path, oid: &str) -> Option<Vec<u8>> {
    use sha2::Digest as _;
    let bytes = fs::read(object(store, oid)).ok()?;
    (hex::encode(sha2::Sha256::digest(&bytes)) == oid).then_some(bytes)
}

/// What the index of `tree` holds for each of `paths`: its mode and blob id.
fn index_ids(tree: &Path, paths: &[String]) -> Vec<(String, String, String)> {
    let mut args = vec!["--literal-pathspecs", "ls-files", "-s", "-z", "--"];
    args.extend(paths.iter().map(String::as_str));
    git(tree, &args)
        .unwrap_or_default()
        .split_terminator('\0')
        .filter_map(|l| {
            // MODE ID STAGE<TAB>PATH
            let (head, path) = l.split_once('\t')?;
            let mut parts = head.split(' ');
            Some((
                path.to_owned(),
                parts.next()?.to_owned(),
                parts.next()?.to_owned(),
            ))
        })
        .collect()
}

/// After `paths` were written as pictures: the index told each file's new
/// size and time, with its blob left as it was. Git takes a file whose size
/// is not the one its index holds for changed without reading it, so a
/// picture written over a pointer the index measured reads as changed until
/// the file is added again. Adding it runs LFS's filter, which makes the
/// same pointer from the picture. Where it makes anything else (a repo with
/// no LFS, a pointer written another way) the entry is put back as it was,
/// and git then says the file differs, which is so.
fn remeasure(tree: &Path, paths: &[String]) {
    for chunk in paths.chunks(200) {
        let before = index_ids(tree, chunk);
        let mut args = vec!["update-index", "-q", "--"];
        args.extend(chunk.iter().map(String::as_str));
        let _ = git(tree, &args);
        let after = index_ids(tree, chunk);
        for (path, mode, id) in before {
            if !after.iter().any(|a| a.0 == path && a.2 == id) {
                let _ = git(
                    tree,
                    &[
                        "update-index",
                        "--cacheinfo",
                        &format!("{mode},{id},{path}"),
                    ],
                );
            }
        }
    }
}

/// Every Git LFS pointer in `tree` where git keeps a picture
/// (package/scan/lfs.rs `pointers_in`) written as its picture from the
/// store, which is what LFS's own filter writes: the store's file whose
/// SHA-256 the pointer names, whole or not at all (written beside the file
/// and renamed over it). Then the index is told the files' new sizes and
/// times ([`remeasure`]), so the tree is still clean to git. How many were
/// written, or, when one can't be, which and why: its picture is not in the
/// store, or the file doesn't write. Nothing is fetched from anywhere.
pub(crate) fn pictures(tree: &Path) -> std::result::Result<usize, String> {
    let left = lfs::pointers_in(tree);
    if left.is_empty() {
        return Ok(0);
    }
    let Some(store) = store(tree) else {
        return Err(tree_words(tree, &left, None));
    };
    let mut failed = Vec::new();
    let mut written = Vec::new();
    for (rel, oid) in left {
        let to = tree.join(&rel);
        let tmp = to.with_extension(format!("lfs-{}", std::process::id()));
        let done = picture(&store, &oid)
            .is_some_and(|b| fs::write(&tmp, b).is_ok() && fs::rename(&tmp, &to).is_ok());
        if done {
            written.push(rel);
        } else {
            let _ = fs::remove_file(&tmp);
            failed.push((rel, oid));
        }
    }
    remeasure(tree, &written);
    if failed.is_empty() {
        Ok(written.len())
    } else {
        Err(tree_words(tree, &failed, Some(&store)))
    }
}

/// Why a tree still holds the pointers `left`, and what to do.
fn tree_words(tree: &Path, left: &[(String, String)], store: Option<&Path>) -> String {
    let n = left.len();
    format!(
        "{} holds {n} file{} as {} Git LFS pointer and not the picture, and the LFS store {} doesn't have {} ({}). Nothing that reads a picture may read such a tree. Run `git lfs pull` in the checkout the gate lands on, so its store has every picture of its branch, and run the gate again",
        tree.display(),
        if n == 1 { "" } else { "s" },
        if n == 1 { "its" } else { "their" },
        store.map_or_else(|| "(not found)".to_owned(), |s| s.display().to_string()),
        if n == 1 {
            "the picture"
        } else {
            "the pictures"
        },
        named(left),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn g(repo: &Path, args: &[&str]) -> String {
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

    /// The pointer Git LFS commits for `bytes`, and the SHA-256 it names.
    fn pointer(bytes: &[u8]) -> (String, String) {
        use sha2::Digest as _;
        let oid = hex::encode(sha2::Sha256::digest(bytes));
        (
            format!("{}\noid sha256:{oid}\nsize {}\n", lfs::VERSION, bytes.len()),
            oid,
        )
    }

    const SKY: &[u8] = &[0x89, b'P', b'N', b'G', 7, 0xff, 0xfe, 9];
    const SEA: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3, 0xfd, 0xfc];

    /// A made-up repo whose themes' pictures are kept in Git LFS by its
    /// attributes, with a made-up game. No LFS runs here: the repo's own
    /// config turns the filter into one that changes nothing, whatever the
    /// machine's config says, so a pointer is committed and checked out as
    /// the text it is. sky.png is committed as its pointer, and the tree
    /// holds the pointer.
    fn repo(root: &Path) -> PathBuf {
        let repo = root.join("repo");
        fs::create_dir_all(repo.join("rooftop/themes/dusk")).unwrap();
        g(&repo, &["init", "-q", "-b", "main"]);
        for (k, v) in [
            ("filter.lfs.clean", "cat"),
            ("filter.lfs.smudge", "cat"),
            ("filter.lfs.process", ""),
            ("filter.lfs.required", "false"),
        ] {
            g(&repo, &["config", k, v]);
        }
        fs::write(
            repo.join(".gitattributes"),
            "*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        fs::write(
            repo.join("rooftop/package.toml"),
            "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(repo.join("rooftop/notes.txt"), "one\ntwo\nthree\n").unwrap();
        fs::write(repo.join("rooftop/themes/dusk/sky.png"), pointer(SKY).0).unwrap();
        g(&repo, &["add", "-A"]);
        g(&repo, &["commit", "-q", "-m", "one"]);
        repo
    }

    /// `bytes` put in the repo's LFS store, as `git add` with LFS does.
    fn stored(repo: &Path, bytes: &[u8]) {
        let f = object(&store(repo).unwrap(), &pointer(bytes).1);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, bytes).unwrap();
    }

    #[test]
    fn a_patchs_pointers_are_the_pictures_it_adds_or_changes() {
        let (sky, sky_oid) = pointer(SKY);
        let (_, sea_oid) = pointer(SEA);
        let added: String = sky.lines().map(|l| format!("+{l}\n")).collect();
        let diff = format!(
            "diff --git a/rooftop/notes.txt b/rooftop/notes.txt\n--- a/rooftop/notes.txt\n+++ b/rooftop/notes.txt\n@@ -1 +1 @@\n-one\n+uno\n\
             diff --git a/rooftop/themes/dusk/new.png b/rooftop/themes/dusk/new.png\nnew file mode 100644\n--- /dev/null\n+++ b/rooftop/themes/dusk/new.png\n@@ -0,0 +1,3 @@\n{added}\
             diff --git a/rooftop/themes/dusk/sky.png b/rooftop/themes/dusk/sky.png\n--- a/rooftop/themes/dusk/sky.png\n+++ b/rooftop/themes/dusk/sky.png\n@@ -1,3 +1,3 @@\n {}\n-oid sha256:{sky_oid}\n-size 8\n+oid sha256:{sea_oid}\n+size 9\n\
             diff --git a/rooftop/themes/dusk/gone.png b/rooftop/themes/dusk/gone.png\ndeleted file mode 100644\n--- a/rooftop/themes/dusk/gone.png\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-{}\n-oid sha256:{sky_oid}\n-size 8\n\
             diff --git a/rooftop/readme.md b/rooftop/readme.md\n--- a/rooftop/readme.md\n+++ b/rooftop/readme.md\n@@ -1 +1,2 @@\n a line\n+oid sha256:{sea_oid}\n",
            lfs::VERSION,
            lfs::VERSION,
        );
        assert_eq!(
            patch_pointers(&diff),
            vec![
                ("rooftop/themes/dusk/new.png".to_owned(), sky_oid.clone()),
                ("rooftop/themes/dusk/sky.png".to_owned(), sea_oid.clone()),
            ],
            "an added picture and a changed one; not a text file, a picture taken out, or an oid line with no pointer's first line"
        );
        assert!(patch_pointers("").is_empty());
    }

    #[test]
    fn a_patch_whose_pointer_names_no_picture_in_the_store_is_refused_before_it_is_applied() {
        let t = tempfile::tempdir().unwrap();
        let repo = repo(t.path());
        // The patch: sky.png becomes another picture, and a text file that
        // is not in LFS happens to hold a pointer's lines.
        let (sea, sea_oid) = pointer(SEA);
        fs::write(repo.join("rooftop/themes/dusk/sky.png"), &sea).unwrap();
        fs::write(repo.join("rooftop/pointer.txt"), &sea).unwrap();
        g(&repo, &["add", "-A"]);
        let patch = t.path().join("sea.patch");
        fs::write(&patch, g(&repo, &["diff", "--cached", "--binary"]) + "\n").unwrap();
        g(&repo, &["reset", "-q", "--hard"]);
        g(&repo, &["clean", "-fdq"]);

        // The store has no picture of that name: only the LFS file counts.
        let missing = not_in_store(&repo, &patch);
        assert_eq!(
            missing,
            vec![("rooftop/themes/dusk/sky.png".to_owned(), sea_oid.clone())]
        );
        let words = patch_words(&repo, &missing);
        for part in [
            "carries 1 Git LFS pointer whose picture is not in the LFS store",
            "rooftop/themes/dusk/sky.png",
            &sea_oid[..12],
            "git worktree add",
            "git diff --cached --binary",
            "gp theme look take",
        ] {
            assert!(words.contains(part), "{part}: {words}");
        }
        // The gate's apply refuses it with those words and leaves the tree
        // as it was.
        let why = crate::gate::apply_how(&repo, &patch, true).unwrap_err();
        assert_eq!(why, words);
        assert_eq!(g(&repo, &["status", "--porcelain"]), "");
        assert_eq!(
            fs::read_to_string(repo.join("rooftop/themes/dusk/sky.png")).unwrap(),
            pointer(SKY).0
        );

        // With the picture in the store nothing is missing, the patch
        // applies, and the tree holds the picture, not the pointer the
        // patch's text brought.
        stored(&repo, SEA);
        assert!(not_in_store(&repo, &patch).is_empty());
        assert_eq!(crate::gate::apply_how(&repo, &patch, true).unwrap(), None);
        assert_eq!(
            fs::read(repo.join("rooftop/themes/dusk/sky.png")).unwrap(),
            SEA
        );
        // The text file outside LFS is the text it was.
        assert_eq!(
            fs::read_to_string(repo.join("rooftop/pointer.txt")).unwrap(),
            sea
        );
        // A patch that doesn't read brings nothing.
        assert!(not_in_store(&repo, &t.path().join("none.patch")).is_empty());
    }

    #[test]
    fn a_trees_pointers_are_written_as_their_pictures_from_the_store_or_named() {
        let t = tempfile::tempdir().unwrap();
        let repo = repo(t.path());
        let sky = repo.join("rooftop/themes/dusk/sky.png");
        assert_eq!(
            lfs::pointers_in(&repo),
            vec![("rooftop/themes/dusk/sky.png".to_owned(), pointer(SKY).1)]
        );

        // The store has no such picture: the error names the file, the
        // picture and what to run, and the pointer stays.
        let why = pictures(&repo).unwrap_err();
        for part in [
            "holds 1 file as its Git LFS pointer and not the picture",
            "rooftop/themes/dusk/sky.png",
            &pointer(SKY).1[..12],
            "git lfs pull",
        ] {
            assert!(why.contains(part), "{part}: {why}");
        }
        assert_eq!(fs::read_to_string(&sky).unwrap(), pointer(SKY).0);
        // The gate's checkout says the same and fails.
        let head = g(&repo, &["rev-parse", "HEAD"]);
        let e = crate::gate::checkout(&repo, &repo, &head).unwrap_err();
        assert!(format!("{e:#}").contains("Git LFS pointer"), "{e:#}");

        // A file in the store under that name with other bytes is not it.
        let f = object(&store(&repo).unwrap(), &pointer(SKY).1);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, SEA).unwrap();
        assert!(pictures(&repo).is_err());
        assert_eq!(fs::read_to_string(&sky).unwrap(), pointer(SKY).0);

        // The picture in the store: written, once.
        stored(&repo, SKY);
        assert_eq!(pictures(&repo), Ok(1));
        assert_eq!(fs::read(&sky).unwrap(), SKY);
        assert!(lfs::pointers_in(&repo).is_empty());
        assert_eq!(pictures(&repo), Ok(0));

        // The gate's checkout and its clean leave pictures: a pointer put
        // back by hand is written again.
        fs::write(&sky, pointer(SKY).0).unwrap();
        crate::gate::checkout(&repo, &repo, &head).unwrap();
        assert_eq!(fs::read(&sky).unwrap(), SKY);
        fs::write(&sky, pointer(SKY).0).unwrap();
        crate::gate::clean(&repo);
        assert_eq!(fs::read(&sky).unwrap(), SKY);
    }

    /// A merge the gate refuses leaves pictures too. This repo has no LFS,
    /// so its git writes every file of a pointer's path as the pointer: the
    /// tree holds two pointers when the refused merge is reset, as the
    /// gate's did, and both are pictures when [`crate::gate::apply_how`]
    /// returns its refusal.
    #[test]
    fn a_refused_three_way_merge_leaves_pictures_and_not_the_pointers_it_wrote() {
        let t = tempfile::tempdir().unwrap();
        let repo = repo(t.path());
        stored(&repo, SKY);
        stored(&repo, SEA);
        let sky = repo.join("rooftop/themes/dusk/sky.png");
        let sea = repo.join("rooftop/themes/dusk/sea.png");
        let notes = repo.join("rooftop/notes.txt");

        // The worker's patch: a new picture and a line of the notes.
        fs::write(&sea, pointer(SEA).0).unwrap();
        fs::write(&notes, "one\ntwo, the worker's\nthree\n").unwrap();
        g(&repo, &["add", "-A"]);
        let patch = t.path().join("sea.patch");
        fs::write(&patch, g(&repo, &["diff", "--cached", "--binary"]) + "\n").unwrap();
        g(&repo, &["reset", "-q", "--hard"]);
        g(&repo, &["clean", "-fdq"]);
        // The tip moves: the same picture, and another change to the line.
        fs::write(&sea, pointer(SEA).0).unwrap();
        fs::write(&notes, "one\ntwo, the tip's\nthree\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(&repo, &["commit", "-q", "-m", "two"]);
        assert_eq!(lfs::pointers_in(&repo).len(), 2);

        let why = crate::gate::apply_how(&repo, &patch, true).unwrap_err();
        assert!(why.contains("conflicts in rooftop/notes.txt"), "{why}");
        assert_eq!(fs::read(&sea).unwrap(), SEA, "the picture, not its pointer");
        assert_eq!(fs::read(&sky).unwrap(), SKY);
        assert!(lfs::pointers_in(&repo).is_empty());
        assert_eq!(
            fs::read_to_string(&notes).unwrap(),
            "one\ntwo, the tip's\nthree\n",
            "the tip's file, the merge taken back"
        );
    }

    /// The case that left six pointers in the gate's tree on 2026-12-03,
    /// with Git LFS itself: a patch whose picture is on the tip already is
    /// merged three ways. Git writes the picture both sides added as the
    /// merged blob, its pointer, and calls the tree clean, so `git reset
    /// --hard` leaves the pointer. With a conflict in another file the
    /// gate refuses the patch, and with none it goes on with the merge;
    /// either way its tree holds the picture. Skipped where git-lfs isn't
    /// installed.
    #[test]
    fn with_git_lfs_a_three_way_merge_of_a_picture_already_on_the_tip_leaves_the_picture() {
        let has_lfs = Command::new("git")
            .args(["lfs", "version"])
            .stdin(std::process::Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success());
        if !has_lfs {
            eprintln!("git-lfs isn't installed: skipped");
            return;
        }
        for conflict in [true, false] {
            let t = tempfile::tempdir().unwrap();
            let repo = t.path().join("repo");
            let art = repo.join("rooftop/themes/dusk");
            fs::create_dir_all(&art).unwrap();
            g(&repo, &["init", "-q", "-b", "main"]);
            g(&repo, &["lfs", "install", "--local"]);
            fs::write(
                repo.join(".gitattributes"),
                "*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
            )
            .unwrap();
            let notes = repo.join("rooftop/notes.txt");
            fs::write(&notes, "one\ntwo\nthree\nfour\nfive\nsix\nseven\n").unwrap();
            fs::write(art.join("sky.png"), SKY).unwrap();
            g(&repo, &["add", "-A"]);
            g(&repo, &["commit", "-q", "-m", "one"]);

            // The worker's patch: a new picture and line two of the notes.
            fs::write(art.join("sea.png"), SEA).unwrap();
            fs::write(&notes, "one\nTWO\nthree\nfour\nfive\nsix\nseven\n").unwrap();
            g(&repo, &["add", "-A"]);
            let patch = t.path().join("sea.patch");
            fs::write(&patch, g(&repo, &["diff", "--cached", "--binary"]) + "\n").unwrap();
            assert!(
                fs::read_to_string(&patch).unwrap().contains(lfs::VERSION),
                "the patch carries the picture as its pointer"
            );
            g(&repo, &["reset", "-q", "--hard"]);
            g(&repo, &["clean", "-fdq"]);
            // The tip moves: the same picture, and a line of the notes, the
            // worker's own line or one far from it.
            fs::write(art.join("sea.png"), SEA).unwrap();
            let tips = if conflict {
                "one\ntwo, the tip's\nthree\nfour\nfive\nsix\nseven\n"
            } else {
                "one\ntwo\nthree\nfour\nfive\nsix\nseven, the tip's\n"
            };
            fs::write(&notes, tips).unwrap();
            g(&repo, &["add", "-A"]);
            g(&repo, &["commit", "-q", "-m", "two"]);
            assert!(not_in_store(&repo, &patch).is_empty());

            let how = crate::gate::apply_how(&repo, &patch, true);
            if conflict {
                let why = how.unwrap_err();
                assert!(why.contains("conflicts in rooftop/notes.txt"), "{why}");
            } else {
                let note = how.unwrap().unwrap();
                assert!(note.contains("merged three ways"), "{note}");
            }
            assert_eq!(
                fs::read(art.join("sea.png")).unwrap(),
                SEA,
                "the picture, not its pointer (conflict: {conflict})"
            );
            assert_eq!(fs::read(art.join("sky.png")).unwrap(), SKY);
            assert!(lfs::pointers_in(&repo).is_empty());
            // And git calls each picture unchanged.
            let status = g(&repo, &["status", "--porcelain", "--", "rooftop/themes"]);
            assert_eq!(status, "", "conflict: {conflict}");
        }
    }
}
