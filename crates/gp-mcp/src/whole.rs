//! A shared file written whole (GitHub issue 215's follow-up, in 276): to
//! a temp file in the same folder, then renamed over it, so a reader never
//! sees half of it and two writers at once leave one whole file. The temp
//! file's name holds the process and a count, so two writers never share
//! one. gp-cli's shared_writes test holds the home's shared files to it.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes `bytes` to `f` whole: a temp file beside it, renamed over it.
pub fn write(f: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = f.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let out = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, f));
    if out.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_is_written_whole_and_no_temp_is_left() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.json");
        super::write(&f, "one").unwrap();
        super::write(&f, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "two");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        assert!(super::write(&d.path().join("no/such/b"), "x").is_err());
    }
}
