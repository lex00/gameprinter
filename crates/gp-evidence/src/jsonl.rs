//! A file kept as lines (most often JSON lines, one JSON value per line):
//! read with the lines that don't parse reported, and lines added. Every
//! line gp appends to a file goes through [`append`] or [`append_value`]:
//! the line and its newline in one write, so two writers appending at once
//! never interleave inside a line. A repo check
//! (`tests::every_append_goes_through_this_module`) fails on a new append
//! written by hand.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Line numbers (from 1) and parse errors of index lines that can't be read.
pub type BadLines = Vec<(usize, String)>;

/// Every line of the file at `path` that reads as a `T`, in order, and the
/// lines that don't. Blank lines are passed over; no file is no lines.
pub fn read_checked<T: DeserializeOwned>(path: &Path) -> io::Result<(Vec<T>, BadLines)> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e),
    };
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (i, l) in text.lines().enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        match serde_json::from_str(l) {
            Ok(line) => good.push(line),
            Err(e) => bad.push((i + 1, e.to_string())),
        }
    }
    Ok((good, bad))
}

/// Appends `text` (one or more lines) to the file at `path` in one write,
/// making the file and its folder when they aren't there. A newline is
/// added at its end when it has none. When the file ends in an unfinished
/// line (a writer stopped halfway), a newline goes first, so the new line
/// is not joined to that tail: a reader then passes over only the tail.
pub fn append(path: &Path, text: &str) -> io::Result<()> {
    append_with(path, text, false)
}

/// [`append`], with the file synced to disk before it returns: a line
/// that must be on disk before what it records is done (the theme run
/// ledger's, before the paid call it records is made).
pub fn append_synced(path: &Path, text: &str) -> io::Result<()> {
    append_with(path, text, true)
}

fn append_with(path: &Path, text: &str, sync: bool) -> io::Result<()> {
    if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(d)?;
    }
    let mut f = OpenOptions::new()
        .read(true)
        .create(true)
        .append(true)
        .open(path)?;
    // Held from the look at the file's end to the write: without it an
    // append that reads the tail while another's write is half in the file
    // takes it for an unfinished line and puts an empty line before its
    // own (seen on Linux, GitHub issue 118). Let go when `f` is dropped;
    // a target with no file locks appends without one.
    let _ = f.lock();
    let mut out = String::with_capacity(text.len() + 2);
    if !ends_whole(&mut f)? {
        out.push('\n');
    }
    out.push_str(text);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    // One write per append, so concurrent appends can't interleave in a line.
    f.write_all(out.as_bytes())?;
    if sync {
        f.sync_data()?;
    }
    Ok(())
}

/// Appends `value` as one JSON line to the file at `path`, as [`append`].
pub fn append_value<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    append(path, &serde_json::to_string(value)?)
}

/// Appends to the file at `path` only when it is there: a line for a file
/// another writer made and may have taken away.
pub fn append_existing(path: &Path, text: &str) -> io::Result<()> {
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not there", path.display()),
        ));
    }
    append(path, text)
}

/// Whether the open file is empty or ends in a newline.
fn ends_whole(f: &mut fs::File) -> io::Result<bool> {
    if f.metadata()?.len() == 0 {
        return Ok(true);
    }
    f.seek(SeekFrom::End(-1))?;
    let mut last = [0u8; 1];
    f.read_exact(&mut last)?;
    Ok(last[0] == b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_append_and_read_back_with_the_bad_ones_numbered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index").join("x.jsonl");
        assert_eq!(read_checked::<u32>(&path).unwrap(), (vec![], vec![]));
        append(&path, "1\n").unwrap();
        append(&path, "\n{not json\n2\n").unwrap();
        let (good, bad) = read_checked::<u32>(&path).unwrap();
        assert_eq!(good, vec![1, 2]);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].0, 3);
    }

    /// A line gets its newline, a value is one JSON line, and a line after
    /// an unfinished tail starts on a line of its own.
    #[test]
    fn a_line_after_an_unfinished_tail_is_not_joined_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.jsonl");
        append(&path, "1").unwrap();
        append_value(&path, &2).unwrap();
        fs::write(&path, fs::read_to_string(&path).unwrap() + "{\"half\":").unwrap();
        append_value(&path, &3).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "1\n2\n{\"half\":\n3\n");
        let (good, bad) = read_checked::<u32>(&path).unwrap();
        assert_eq!(good, vec![1, 2, 3]);
        assert_eq!(bad.len(), 1);
        assert!(append_existing(&dir.path().join("none.jsonl"), "1").is_err());
        assert!(!dir.path().join("none.jsonl").exists());
    }

    /// Lines appended from many threads at once each read back whole.
    #[test]
    fn lines_appended_from_many_threads_at_once_are_each_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.jsonl");
        let threads: Vec<_> = (0..8)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..200 {
                        let pad = "x".repeat(100 + (i * 37 + t * 11) % 900);
                        append_value(&path, &serde_json::json!({"t": t, "i": i, "pad": pad}))
                            .unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let (good, bad) = read_checked::<serde_json::Value>(&path).unwrap();
        assert_eq!((good.len(), bad.len()), (1600, 0));
    }

    /// Files that open a file to append by hand, with how many times. None
    /// of them appends a line another writer reads as lines; every other
    /// append in the workspace's crates goes through this module. A new
    /// hand-written append fails here: use [`append`] or [`append_value`],
    /// or add the file with its reason.
    const HAND_APPENDS: &[(&str, usize)] = &[
        // The one append.
        ("gp-evidence/src/jsonl.rs", 1),
        // Tests that write a torn or bad line on purpose.
        ("gp-capture/src/lib.rs", 1),
        ("gp-evidence/src/recordings.rs", 2),
        ("gp-theme-cli/src/theme_verdicts.rs", 1),
        ("gp-cli/tests/store.rs", 4),
        // Touch: sets a file's time and writes nothing (with their tests).
        ("gp-module/src/cache.rs", 1),
        ("gp-module/src/lib.rs", 1),
        ("gp-cli/src/tape.rs", 2),
        ("gp-cli-kit/src/clip.rs", 1),
        // A watch session's one writer streams its events, holding the
        // session's writer lock.
        ("gp-cli/src/watch.rs", 2),
        // A command's output log, which its child process writes to too.
        ("gp-theme-cli/src/theme_serve.rs", 1),
        ("gp-cli/src/github_checks.rs", 1),
        // A video's pieces as the page sends them, raw bytes each at the
        // offset the file has reached, not lines (#257).
        ("gp-cli/src/mechanic/play_video.rs", 1),
    ];

    /// No file in the workspace's crates opens a file to append by hand,
    /// but those in [`HAND_APPENDS`], each as many times as it says.
    #[test]
    fn every_append_goes_through_this_module() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let needle = concat!(".append", "(true)");
        let mut found = Vec::new();
        let mut stack = vec![crates.clone()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name();
                if p.is_dir() {
                    if name != "target" && name != "node_modules" {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let n = fs::read_to_string(&p)
                        .unwrap_or_default()
                        .lines()
                        .filter(|l| l.contains(needle))
                        .count();
                    if n > 0 {
                        let rel = p.strip_prefix(&crates).unwrap();
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        found.push((rel, n));
                    }
                }
            }
        }
        found.sort();
        let wrong: Vec<String> = found
            .iter()
            .filter(|(f, n)| !HAND_APPENDS.iter().any(|(a, k)| a == f && k == n))
            .map(|(f, n)| format!("{f}: {n}"))
            .collect();
        assert!(
            wrong.is_empty(),
            "an append by hand (use gp_evidence::jsonl::append or append_value, or list the file in HAND_APPENDS with its reason): {wrong:?}"
        );
    }
}
