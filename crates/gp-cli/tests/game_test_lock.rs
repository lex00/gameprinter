//! `gp game test` runs on every folder `gp game build` builds: one with no
//! Cargo.lock, and one whose lock doesn't fit the kit (GitHub issue 350).

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn gp(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gp"))
        .env("GP_HOME", home)
        .env_remove("GP_STORE")
        .env_remove("GP_ROM_DIR")
        .env_remove("GP_STEP")
        .env_remove("GP_WORKER")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args(args)
        .output()
        .unwrap()
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn a_game_with_no_lock_or_a_stale_one_runs_its_tests() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let o = gp(home, &["game", "new", "my_hop", "--empty"]);
    assert!(o.status.success(), "{}", said(&o));
    let dir = home.join("work/mcp/my_hop");
    let game = dir.to_str().unwrap();
    let o = gp(home, &["game", "hooks", game]);
    assert!(o.status.success(), "{}", said(&o));
    let lib = dir.join("ext/src/lib.rs");
    let code = fs::read_to_string(&lib).unwrap();
    fs::write(
        &lib,
        format!("{code}\n#[test]\nfn it_counts() {{\n    assert_eq!(exts().len(), 1);\n}}\n"),
    )
    .unwrap();

    let lock = dir.join("Cargo.lock");
    assert!(!lock.exists());
    let o = gp(home, &["game", "test", game]);
    assert!(o.status.success(), "{}", said(&o));
    assert!(said(&o).contains("ext: 1 tests pass"), "{}", said(&o));
    assert!(said(&o).contains("the package has none"), "{}", said(&o));
    assert!(!lock.exists(), "the package's folder is left as it was");

    fs::write(&lock, "version = 4\n").unwrap();
    let o = gp(home, &["game", "test", game]);
    assert!(o.status.success(), "{}", said(&o));
    assert!(said(&o).contains("doesn't fit"), "{}", said(&o));
    assert_eq!(fs::read_to_string(&lock).unwrap(), "version = 4\n");
}
