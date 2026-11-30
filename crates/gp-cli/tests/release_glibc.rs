//! The Linux release's glibc floor (row linux-archives-run-on-older-glibc):
//! 0.1.10's Linux gp, built on Ubuntu 24.04, needed glibc 2.39 and didn't
//! start on Homebrew's own 22.04 image. scripts/release/check-glibc.sh
//! fails a gp that needs a glibc above scripts/release/glibc-floor, the
//! archive check runs it, the build job builds against the floor, and the
//! install page says the same floor.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn floor() -> String {
    fs::read_to_string(root().join("scripts/release/glibc-floor"))
        .expect("scripts/release/glibc-floor")
        .trim()
        .to_string()
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// check-glibc.sh on a made-up binary holding these version names, with the
/// floor given or (None) the floor file's: its exit code and what it said.
fn check(names: &[&str], floor: Option<&str>) -> (i32, String) {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("gp");
    let mut bytes = b"\x7fELF\x02\x01\x01\0".to_vec();
    for n in names {
        bytes.extend_from_slice(b"\0\0padding\0");
        bytes.extend_from_slice(n.as_bytes());
        bytes.push(0);
    }
    fs::write(&bin, bytes).unwrap();
    let mut cmd = Command::new("bash");
    cmd.arg(root().join("scripts/release/check-glibc.sh"))
        .arg(&bin);
    if let Some(f) = floor {
        cmd.arg(f);
    }
    let o = cmd.output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code().unwrap_or(-1), said)
}

#[test]
fn a_linux_gp_above_the_floor_fails_the_glibc_check() {
    // What 0.1.10's gp asked for: 2.39 among older names.
    let (code, said) = check(&["GLIBC_2.2.5", "GLIBC_2.17", "GLIBC_2.39"], Some("2.31"));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("2.39"), "{said}");

    // 2.31 at most passes; 2.2.5 is older than 2.17, not newer.
    let (code, said) = check(&["GLIBC_2.2.5", "GLIBC_2.17", "GLIBC_2.31"], Some("2.31"));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("needs glibc 2.31"), "{said}");
    let (code, said) = check(&["GLIBC_2.2.5"], Some("2.17"));
    assert_eq!(code, 0, "{said}");

    // With no floor given, the floor file's.
    let f = floor();
    let (code, said) = check(&["GLIBC_2.17", &format!("GLIBC_{f}")], None);
    assert_eq!(code, 0, "{said}");
    let (code, said) = check(&["GLIBC_2.17", "GLIBC_2.39"], None);
    assert_eq!(code, 1, "{said}");

    // No glibc version at all: not a binary it can check.
    let (code, said) = check(&[], Some("2.31"));
    assert_eq!(code, 2, "{said}");
}

#[test]
fn the_release_builds_and_checks_against_one_glibc_floor() {
    let f = floor();
    assert_eq!(
        f, "2.31",
        "the floor the install page and docs/release.md give"
    );
    let mut wrong = Vec::new();
    let archive = read("scripts/release/check-archive.sh");
    if !archive.contains("scripts/release/check-glibc.sh") {
        wrong.push("check-archive.sh doesn't run check-glibc.sh".to_string());
    }
    let build = read("scripts/release/build.sh");
    if !(build.contains("cargo zigbuild") && build.contains("$target.$GP_RELEASE_GLIBC")) {
        wrong.push(
            "build.sh doesn't build a Linux gp with cargo zigbuild against GP_RELEASE_GLIBC".into(),
        );
    }
    let job = read("scripts/release/chant-build.sh");
    if !(job.contains("GP_RELEASE_GLIBC") && job.contains("scripts/release/glibc-floor")) {
        wrong.push("chant-build.sh doesn't set GP_RELEASE_GLIBC from glibc-floor".into());
    }
    if !job.contains("scripts/release/check-formula.sh") {
        wrong.push("chant-build.sh doesn't try the formula in Homebrew's image".into());
    }
    let page = read("site/src/content/docs/install.md");
    if !page.contains(&format!("glibc {f} or later")) {
        wrong.push(format!("the install page doesn't say glibc {f} or later"));
    }
    // The scripts the build job runs parse.
    for script in [
        "build.sh",
        "chant-build.sh",
        "check-archive.sh",
        "check-formula.sh",
        "check-glibc.sh",
    ] {
        let o = Command::new("bash")
            .arg("-n")
            .arg(root().join("scripts/release").join(script))
            .output()
            .unwrap();
        if !o.status.success() {
            wrong.push(format!(
                "{script} doesn't parse: {}",
                String::from_utf8_lossy(&o.stderr)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
