//! cargo-about from its publisher's prebuilt archive (row
//! cargo-about-from-a-pinned-archive): the release build job installed it
//! with cargo install, 35 to 57 s a job. scripts/release/install-cargo-about.sh
//! takes the archive for the runner, which must have the SHA-256 that
//! scripts/release/cargo-about.sha256 pins, and a binary that says it is
//! cargo-about 0.9.2; chant-build.sh runs it and still stops when no
//! cargo-about is on PATH after.

use sha2::Digest;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

const HOST: &str = "x86_64-unknown-rooftop";
const NAME: &str = "cargo-about-0.9.2-x86_64-unknown-rooftop";

/// A made-up archive in its own folder under `dir`, holding NAME/cargo-about,
/// a script that prints `says`: the folder and the archive's SHA-256.
fn archive(dir: &Path, folder: &str, says: &str) -> (PathBuf, String) {
    let from = dir.join(folder);
    let inside = from.join("src").join(NAME);
    fs::create_dir_all(&inside).unwrap();
    let exe = inside.join("cargo-about");
    fs::write(&exe, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let tgz = from.join(format!("{NAME}.tar.gz"));
    let o = Command::new("tar")
        .arg("-czf")
        .arg(&tgz)
        .arg("-C")
        .arg(from.join("src"))
        .arg(NAME)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let sha = hex::encode(sha2::Sha256::digest(fs::read(&tgz).unwrap()));
    (from, sha)
}

/// The script, copied beside a cargo-about.sha256 pinning `sha` for NAME, run
/// with the archives in `from`: its exit code and what it said.
fn install(dir: &Path, sha: &str, from: &Path, bin: &Path) -> (i32, String) {
    let scripts = dir.join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::copy(
        root().join("scripts/release/install-cargo-about.sh"),
        scripts.join("install-cargo-about.sh"),
    )
    .unwrap();
    fs::write(
        scripts.join("cargo-about.sha256"),
        format!("{sha}  {NAME}.tar.gz\n"),
    )
    .unwrap();
    let o = Command::new("bash")
        .arg(scripts.join("install-cargo-about.sh"))
        .arg(bin)
        .arg(HOST)
        .env("GP_CARGO_ABOUT_FROM", format!("file://{}", from.display()))
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code().unwrap_or(-1), said)
}

#[test]
fn cargo_about_comes_from_a_pinned_archive() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let (good, sha) = archive(dir.path(), "good", "cargo-about 0.9.2");

    // The pinned archive: its binary in BIN, saying its version.
    let (code, said) = install(dir.path(), &sha, &good, &bin);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("cargo-about 0.9.2"), "{said}");
    assert!(bin.join("cargo-about").is_file(), "{said}");
    fs::remove_dir_all(&bin).unwrap();

    // An archive by the same name with any other SHA-256 stops the job and
    // puts nothing in BIN.
    let (tampered, _) = archive(dir.path(), "tampered", "cargo-about 0.9.2 (not theirs)");
    let (code, said) = install(dir.path(), &sha, &tampered, &bin);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("not the pinned"), "{said}");
    assert!(!bin.join("cargo-about").exists(), "{said}");

    // A pinned archive whose binary isn't cargo-about 0.9.2 stops it too, and
    // the binary is taken out again.
    let (other, other_sha) = archive(dir.path(), "other", "cargo-about 0.9.1");
    let (code, said) = install(dir.path(), &other_sha, &other, &bin);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("not cargo-about 0.9.2"), "{said}");
    assert!(!bin.join("cargo-about").exists(), "{said}");

    // No archive where it should be: the job stops.
    let (code, said) = install(dir.path(), &sha, &dir.path().join("nowhere"), &bin);
    assert_eq!(code, 2, "{said}");

    // The real table pins the four runners' archives, each by a whole
    // SHA-256, and the build job runs the script and checks PATH after it.
    let table = read("scripts/release/cargo-about.sha256");
    for host in [
        "aarch64-apple-darwin",
        "x86_64-unknown-linux-musl",
        "aarch64-unknown-linux-musl",
        "x86_64-pc-windows-msvc",
    ] {
        let name = format!("cargo-about-0.9.2-{host}.tar.gz");
        let line = table
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name.as_str()))
            .unwrap_or_else(|| panic!("cargo-about.sha256 pins no {name}"));
        let pinned = line.split_whitespace().next().unwrap();
        assert!(
            pinned.len() == 64 && pinned.bytes().all(|b| b.is_ascii_hexdigit()),
            "{name}: {pinned} isn't a SHA-256"
        );
    }
    let job = read("scripts/release/chant-build.sh");
    assert!(
        job.contains("scripts/release/install-cargo-about.sh")
            && job.contains("command -v cargo-about")
            && !job.contains("cargo install --locked cargo-about"),
        "chant-build.sh doesn't install cargo-about with install-cargo-about.sh and check PATH"
    );
    let script = read("scripts/release/install-cargo-about.sh");
    assert!(
        script.contains("--features cli"),
        "install-cargo-about.sh builds cargo-about without its cli feature"
    );
    let o = Command::new("bash")
        .arg("-n")
        .arg(root().join("scripts/release/install-cargo-about.sh"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}
