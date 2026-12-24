//! A game made here whose built assets are gone from `$GP_HOME/work/assets`
//! plays: run_preview and build_publish make them again from its
//! authored.toml (GitHub issue 388).
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use gp_mcp::{Config, tools};
use serde_json::json;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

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

/// A server's configuration in a home of its own, with the game in
/// `from` as its copy `game` and none of its assets built.
fn config(root: &Path, from: &str) -> Config {
    let home = root.join("home");
    let work = home.join("work/mcp");
    copy(&repo().join(from), &work.join("game"));
    // gp in that home, as the server's own environment would have it.
    let gp = root.join("gp");
    fs::write(
        &gp,
        format!(
            "#!/bin/sh\nunset GP_STEP GP_WORKER\nGP_HOME='{}' exec '{}' \"$@\"\n",
            home.display(),
            env!("CARGO_BIN_EXE_gp")
        ),
    )
    .unwrap();
    fs::set_permissions(&gp, fs::Permissions::from_mode(0o755)).unwrap();
    Config {
        gp,
        repo: repo(),
        work,
        home,
        rom: None,
        assets: None,
        games: None,
        worker_games: None,
    }
}

#[test]
fn a_preview_makes_the_assets_that_are_gone() {
    let root = tempfile::tempdir().unwrap();
    let c = config(root.path(), "templates/badge-in");
    let built = c.home.join("work/assets/badge-in");
    assert!(!built.exists());
    let args = json!({"copy": "game", "frames": 5});
    let r = tools::call(&c, "run_preview", args.clone()).unwrap();
    assert!(!r.is_error, "{}", r.json);
    assert_eq!(r.json["frames"], 5);
    assert!(built.join("assets.toml").is_file());

    // Text that can't be built says so, and what builds it: never a lift
    // from a ROM.
    fs::remove_dir_all(&built).unwrap();
    fs::write(c.work.join("game/authored.toml"), "format = 7\n").unwrap();
    let r = tools::call(&c, "run_preview", args).unwrap();
    let said = r.json["error"].as_str().unwrap_or_default();
    assert!(
        said.contains("gp template build") && !said.contains("gp assets lift"),
        "{}",
        r.json
    );
}

/// PLAY on the game's page builds with these same arguments.
#[test]
fn play_makes_the_assets_that_are_gone() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let c = config(root.path(), "crates/gp-exts/scratch/own_rule");
    let r = tools::call(&c, "build_publish", json!({"copy": "game", "tuning": true})).unwrap();
    assert!(!r.is_error && r.json["ok"] == json!(true), "{}", r.json);
    let out = c.work.join(".publish/game/web-preview");
    for f in ["index.html", "preview.json", "module.wasm", "manifest.json"] {
        assert!(out.join(f).is_file(), "{f} is missing");
    }
}
