//! `gp theme look play` on a game with its own code and no ROM: the page
//! it serves has the game's module (GitHub issue 349).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gp(home: &Path, args: &[&str]) -> Value {
    let o = Command::new(env!("CARGO_BIN_EXE_gp"))
        .env("GP_HOME", home)
        .env_remove("GP_STORE")
        .env_remove("GP_ROM_DIR")
        .env_remove("GP_STEP")
        .env_remove("GP_WORKER")
        .current_dir(repo())
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "gp {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&o.stdout).unwrap()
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
fn the_page_has_the_module_of_a_game_with_its_own_code() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    let game = d.path().join("words");
    copy(&repo().join("crates/gp-exts/scratch/words"), &game);
    let game = game.to_str().unwrap();
    gp(home.path(), &["template", "build", game]);
    let theme = d.path().join("theme");
    copy(&Path::new(game).join("themes/plate"), &theme.join("theme"));
    fs::write(
        theme.join("package.toml"),
        "[package]\nname = \"local/plate\"\nversion = \"0.1.0\"\ntitle = \"Plate\"\n",
    )
    .unwrap();
    let theme = theme.to_str().unwrap();
    let v = gp(
        home.path(),
        &[
            "theme",
            "look",
            "play",
            theme,
            "--game",
            game,
            "--anyway",
            "--background",
            "--minutes",
            "1",
        ],
    );
    let link = v["links"][0].as_str().unwrap();
    let at = link
        .strip_prefix("http://")
        .and_then(|l| l.split('/').next())
        .unwrap();
    let mut s = std::net::TcpStream::connect(at).unwrap();
    write!(s, "GET /module.wasm HTTP/1.0\r\nHost: {at}\r\n\r\n").unwrap();
    let mut got = Vec::new();
    s.read_to_end(&mut got).unwrap();
    let body = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let built = gp(home.path(), &["game", "build", "--tuning", game]);
    let module = fs::read(built["module"].as_str().unwrap()).unwrap();
    assert!(
        got[body..] == module[..],
        "the page's module.wasm isn't the game's: {}",
        String::from_utf8_lossy(&got[..body])
    );
}

/// A build's folder is served in the background under the page's own
/// headers, at the address the command gives (GitHub issue 469).
#[test]
fn a_built_folder_is_served_with_the_headers_its_page_needs() {
    let home = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("build");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("manifest.json"), "{\"copy\": \"made_up\"}\n").unwrap();
    fs::write(
        out.join("index.html"),
        "<!doctype html><title>made up</title>\n",
    )
    .unwrap();
    let work = d.path().join("work");
    let v = gp(
        home.path(),
        &[
            "host",
            "serve",
            "--port",
            "0",
            "--background",
            "--minutes",
            "1",
            "--work",
            work.to_str().unwrap(),
            "--play",
            out.to_str().unwrap(),
        ],
    );
    let link = v["play"][0].as_str().unwrap();
    let (at, path) = link
        .strip_prefix("http://")
        .and_then(|l| l.split_once('/'))
        .unwrap();
    let mut s = std::net::TcpStream::connect(at).unwrap();
    write!(s, "GET /{path} HTTP/1.0\r\nHost: {at}\r\n\r\n").unwrap();
    let mut got = String::new();
    s.read_to_string(&mut got).unwrap();
    let _ = Command::new("kill").arg(v["pid"].to_string()).status();
    for want in [
        "200 OK",
        "Cross-Origin-Opener-Policy: same-origin",
        "Cross-Origin-Embedder-Policy: require-corp",
        "<title>made up</title>",
    ] {
        assert!(got.contains(want), "{want}: {got}");
    }
}
