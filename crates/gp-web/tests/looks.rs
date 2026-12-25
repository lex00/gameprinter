//! The looks the play build offers (GitHub issue 356): `gp-web-prep` on the
//! scratch game `words` with its look `plate` in each layout a finished
//! look has. No ROM.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn words() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/words")
}

/// A folder and all in it, copied.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.path().is_dir() {
            copy(&e.path(), &t);
        } else {
            fs::copy(e.path(), t).unwrap();
        }
    }
}

#[test]
fn a_look_is_offered_as_gp_theme_look_new_writes_it_and_by_a_pointer() {
    let d = tempfile::tempdir().unwrap();
    let (game, assets, out) = (
        d.path().join("words"),
        d.path().join("assets"),
        d.path().join("out"),
    );
    copy(&words(), &game);
    let built = gp_assets::authored::Authored::load(&game)
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    fs::create_dir_all(&assets).unwrap();
    for f in &files {
        fs::write(assets.join(&f.name), &f.bytes).unwrap();
    }
    // `made`: package.toml and theme/, as `gp theme look new` writes them.
    // `pointed`: the same with the pointer that was the way round this.
    let themes = game.join("themes");
    for name in ["made", "pointed"] {
        copy(&themes.join("plate"), &themes.join(name).join("theme"));
        fs::write(
            themes.join(name).join("package.toml"),
            format!("[package]\nname = \"local/{name}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
    }
    fs::write(themes.join("pointed/same_as.toml"), "theme = \"theme\"\n").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_gp-web-prep"))
        .env("GP_HOME", d.path().join("home"))
        .args([&game, &assets, &out])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{said}");
    assert_eq!(said, "", "nothing to say of looks that are offered");
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("themes/index.json")).unwrap()).unwrap();
    let ids: Vec<&str> = index["themes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["made", "plate", "pointed"]);
    for id in ids {
        for f in ["look.txt", "art.txt", "art/plate.png"] {
            assert!(out.join("themes").join(id).join(f).is_file(), "{id}/{f}");
        }
    }
}
