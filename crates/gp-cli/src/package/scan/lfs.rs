//! A Git LFS pointer where a picture belongs (GitHub issue 127).
//!
//! A repo that keeps its pictures in Git LFS commits, for each, a pointer:
//! three lines of text that name the picture's SHA-256 and size. A checkout
//! writes the picture in its place. A tree can still hold the pointer: one
//! checked out with LFS turned off, or the model gate's tree after `git
//! apply --3way` wrote a merged pointer as it is. A scan of such a tree
//! reads the pointer's text, finds no ROM byte in it and says nothing of the
//! picture. So a scan asks git which files of its folder are kept in LFS and
//! refuses when one of them is its pointer on disk.

use std::path::Path;
use std::process::Command;

/// The first line of a Git LFS pointer.
pub(crate) const VERSION: &str = "version https://git-lfs.github.com/spec/v1";

/// No pointer is longer: Git LFS reads none over 1024 bytes.
const MAX_POINTER: usize = 1024;

/// The SHA-256 a Git LFS pointer names, when `bytes` is a pointer: text of at
/// most 1024 bytes whose first line is [`VERSION`], with an `oid sha256:`
/// line of 64 hex digits and a `size` line of digits.
pub(crate) fn pointer_oid(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_POINTER {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if lines.next()? != VERSION {
        return None;
    }
    let mut oid = None;
    let mut size = false;
    for l in lines {
        if let Some(h) = l.strip_prefix("oid sha256:") {
            let hex = h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
            oid = hex.then(|| h.to_ascii_lowercase());
        } else if let Some(n) = l.strip_prefix("size ") {
            size = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
        }
    }
    oid.filter(|_| size)
}

/// The files under `dir` that git's index holds with the attribute
/// `filter=lfs`, by their path under `dir`. None when `dir` is in no repo
/// or git can't say: a copy outside a repo has no index to ask.
pub(crate) fn lfs_paths(dir: &Path) -> Option<Vec<String>> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        // The folder's own repo, whatever git command this runs under.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .args(["ls-files", "-z", "--", ":(attr:filter=lfs)"])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    Some(
        String::from_utf8(o.stdout)
            .ok()?
            .split_terminator('\0')
            .map(str::to_owned)
            .collect(),
    )
}

/// The files under `dir` that are a Git LFS pointer on disk where the index
/// says the path is kept in LFS ([`lfs_paths`]): each path under `dir` with
/// the SHA-256 its pointer names. A picture is never one, and a file the
/// index doesn't hold, or holds outside LFS, is never asked about. Only a
/// file of at most 1024 bytes is opened.
pub(crate) fn pointers_in(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for rel in lfs_paths(dir).unwrap_or_default() {
        let p = dir.join(&rel);
        let small = p
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_POINTER as u64);
        if small
            && let Ok(b) = std::fs::read(&p)
            && let Some(oid) = pointer_oid(&b)
        {
            out.push((rel, oid));
        }
    }
    out
}

/// Why a folder with `pointers` ([`pointers_in`]) is not scanned.
pub(crate) fn refusal(dir: &Path, pointers: &[(String, String)]) -> String {
    let named: Vec<&str> = pointers.iter().take(5).map(|p| p.0.as_str()).collect();
    format!(
        "{} holds {} file{} that git keeps in Git LFS as {} pointer and not the picture ({}{}). A scan would compare the pointer's text with the ROMs and say nothing of the picture, so nothing is scanned. Write the pictures first: `git lfs checkout` in that checkout, or `git lfs pull` when its LFS store doesn't have them",
        dir.display(),
        pointers.len(),
        if pointers.len() == 1 { "" } else { "s" },
        if pointers.len() == 1 { "its" } else { "their" },
        named.join(", "),
        if pointers.len() > named.len() {
            format!(" and {} more", pointers.len() - named.len())
        } else {
            String::new()
        }
    )
}
