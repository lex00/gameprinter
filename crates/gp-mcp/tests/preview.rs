//! run_preview on games made here, with no ROM: a baseline of the game's
//! own (GitHub issue 387).

use std::fs;
use std::path::{Path, PathBuf};

use gp_mcp::{Config, Reply, tools};
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let at = to.join(e.file_name());
        if e.path().is_dir() {
            copy_tree(&e.path(), &at);
        } else {
            fs::copy(e.path(), at).unwrap();
        }
    }
}

/// A server's configuration with the authored game in `game` as its copy
/// `copy`, its pictures lifted from its own text. There is no `gp`.
fn with_copy(root: &Path, game: &Path, copy: &str) -> (Config, PathBuf) {
    let dir = root.join("work").join(copy);
    copy_tree(game, &dir);
    let built = gp_assets::authored::Authored::load(game)
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    let assets = dir.join("assets");
    fs::create_dir_all(&assets).unwrap();
    for f in &files {
        fs::write(assets.join(&f.name), &f.bytes).unwrap();
    }
    let config = Config {
        gp: root.join("no-gp"),
        repo: root.join("repo"),
        work: root.join("work"),
        home: root.join("home"),
        rom: None,
        assets: None,
        games: None,
        worker_games: None,
    };
    (config, dir)
}

fn preview(c: &Config, args: Value) -> Reply {
    tools::call(c, "run_preview", args).unwrap()
}

/// A copy's own baseline is played from the level it names, and ends with
/// the values it says; a name nothing has says each place looked in.
#[test]
fn a_copys_own_baseline_is_played() {
    let root = tempfile::tempdir().unwrap();
    let (c, dir) = with_copy(root.path(), &repo().join("templates/badge-in"), "office");
    let file = dir.join("baselines/hot_desks.toml");
    let kept = gp_interp::baseline::ModelBaseline::load(&file).unwrap();
    let paths: Vec<&str> = kept.expects.iter().map(|e| e.path.as_str()).collect();
    let r = preview(
        &c,
        json!({"copy": "office", "baseline": "hot_desks", "paths": paths}),
    );
    assert!(!r.is_error, "{}", r.json);
    assert_eq!(r.json["frames"], kept.frames);
    let state = &r.json["samples"][0]["state"];
    assert_eq!(state["level"], "hot_desks", "{state}");
    for e in &kept.expects {
        let got = match &state[&e.path] {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        assert_eq!(got, e.equals, "{}", e.path);
    }
    let r = preview(&c, json!({"copy": "office", "baseline": "nowhere"}));
    let said = r.json["error"].as_str().unwrap();
    assert!(said.contains("office/baselines/nowhere.toml"), "{said}");
}
