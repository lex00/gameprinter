//! Moss Hop's level is authored data (templates/mosshop/level-data, which
//! scripts/mosshop/build.sh assembles the ROM's level from and gp level
//! reads with no build): the built ROM's lift gives back those files, byte
//! for byte. Needs cc65, like just check. (It was a part of the model
//! gate's end-to-end test, which went with the gate: GitHub issue 195.)

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn the_built_rom_lifts_to_moss_hops_authored_level() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let built = Command::new(repo().join("scripts/mosshop/build.sh"))
        .arg(root)
        .output()
        .expect("running scripts/mosshop/build.sh");
    assert!(
        built.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        said(&built)
    );
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let lift = root.join("lift");
    let o = Command::new(env!("CARGO_BIN_EXE_gp"))
        .env("GP_HOME", &home)
        .env("HOME", root)
        .env_remove("GP_STORE")
        .args(["assets", "lift"])
        .arg(root.join("mosshop.nes"))
        .arg("--map")
        .arg(repo().join("assets/mosshop.toml"))
        .arg("-o")
        .arg(&lift)
        .output()
        .unwrap();
    assert!(o.status.success(), "gp assets lift: {}", said(&o));
    for f in ["level.toml", "metatiles.toml", "slugs.toml"] {
        let authored =
            std::fs::read_to_string(repo().join("templates/mosshop/level-data").join(f)).unwrap();
        let lifted = std::fs::read_to_string(lift.join(f)).unwrap();
        assert_eq!(
            lifted, authored,
            "the built ROM's {f} isn't templates/mosshop/level-data/{f}"
        );
    }
}
