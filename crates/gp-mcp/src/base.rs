//! The version a write starts from (GitHub issue 215). A file's version is
//! the hash of its bytes as read. A write through gp's edit tools carries
//! the version of what it read (`base`, from surface_describe or the reply
//! of the write before), and is refused, naming both versions, when the
//! file moved underneath: another writer changed it since. The writer reads
//! it again and retries; nothing is written over and nothing reaches the
//! person. A write with no `base` starts from what the tool read when the
//! call began, and is refused the same way when the file moves while the
//! call checks its change.

use std::path::Path;

use serde_json::{Value, json};
use sha2::Digest as _;

/// The version of a file's bytes: `sha256:` and the first 16 hex digits of
/// their SHA-256.
pub fn version(bytes: &[u8]) -> String {
    let h: String = sha2::Sha256::digest(bytes)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{h}")
}

/// The version of the file at `path` now; `none` when it isn't there.
pub fn version_of(path: &Path) -> String {
    std::fs::read(path).map_or_else(|_| "none".to_owned(), |b| version(&b))
}

/// The refusal of a write to `file` that started from version `base` and
/// found `now`: nothing written, both versions named, and what to do.
pub fn moved(file: &str, base: &str, now: &str) -> Value {
    json!({
        "ok": false,
        "written": false,
        "moved": {"file": file, "base": base, "now": now},
        "problems": [{
            "file": file,
            "path": "",
            "message": format!(
                "{file} moved underneath: the write started from version {base} and the file is version {now} now, so another writer changed it. Nothing was written: read it again and make the change on what it holds now"
            ),
        }],
    })
}

/// Ok when `base` (if given) is the version of `bytes`, the file as read;
/// else the refusal ([`moved`]).
pub fn check(file: &str, base: Option<&str>, bytes: &[u8]) -> Result<(), Value> {
    let Some(base) = base.map(str::trim).filter(|b| !b.is_empty()) else {
        return Ok(());
    };
    let now = version(bytes);
    if base == now {
        Ok(())
    } else {
        Err(moved(file, base, &now))
    }
}

/// Ok when the file at `path` still holds `read` (the bytes the write
/// started from), else the refusal naming both versions.
pub fn unmoved(file: &str, path: &Path, read: &[u8]) -> Result<(), Value> {
    let now = version_of(path);
    let base = version(read);
    if now == base {
        Ok(())
    } else {
        Err(moved(file, &base, &now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A base that is the file's version passes, another is refused with
    /// both versions named, and none is no check.
    #[test]
    fn a_write_from_an_older_version_is_refused_naming_both() {
        let v = version(b"a = 1\n");
        assert!(v.starts_with("sha256:") && v.len() == 23);
        assert!(check("model.toml", Some(&v), b"a = 1\n").is_ok());
        assert!(check("model.toml", None, b"a = 2\n").is_ok());
        let r = check("model.toml", Some(&v), b"a = 2\n").unwrap_err();
        assert_eq!(r["written"], false);
        assert_eq!(r["moved"]["base"], v.as_str());
        assert_eq!(r["moved"]["now"], version(b"a = 2\n").as_str());
        let says = r["problems"][0]["message"].as_str().unwrap();
        assert!(
            says.contains(&v) && says.contains(&version(b"a = 2\n")),
            "{says}"
        );
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("model.toml");
        std::fs::write(&f, "a = 1\n").unwrap();
        assert!(unmoved("model.toml", &f, b"a = 1\n").is_ok());
        std::fs::write(&f, "a = 3\n").unwrap();
        assert_eq!(
            unmoved("model.toml", &f, b"a = 1\n").unwrap_err()["moved"]["now"],
            version(b"a = 3\n").as_str()
        );
    }
}
