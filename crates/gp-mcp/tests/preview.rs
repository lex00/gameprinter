//! run_preview on games made here, with no ROM: a baseline of the game's
//! own (GitHub issue 387), the picture of a game its hook and a look draw, the
//! stick and the pointer, and the state read by default (GitHub issue 369).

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

/// A scratch game as a copy. With no package.toml its hooks are the ones gp
/// links, so no module is built here.
fn scratch(root: &Path, name: &str) -> (Config, PathBuf) {
    let (c, dir) = with_copy(
        root,
        &repo().join("crates/gp-exts/scratch").join(name),
        name,
    );
    fs::remove_file(dir.join("package.toml")).unwrap();
    (c, dir)
}

fn picture(r: &Reply) -> gp_theme::pix::Rgba {
    assert!(!r.is_error, "{}", r.json);
    assert_eq!(r.images.len(), 1, "{}", r.json);
    gp_theme::pix::Rgba::from_png(&r.images[0].png).unwrap()
}

/// The stick and the pointer are held as in a baseline: the ball rolls with
/// the one and goes to the spot of the other. A stick the game doesn't
/// read is refused, never dropped.
#[test]
fn a_stick_and_the_pointer_are_held() {
    let root = tempfile::tempdir().unwrap();
    let (c, _) = scratch(root.path(), "aim");
    let run = |holds: Value| {
        let at = json!({"copy": "aim", "frames": 200, "holds": holds});
        preview(&c, at)
    };
    let x = |r: &Reply| -> f64 {
        let v = &r.json["samples"][0]["state"]["entities.player[0].x"];
        v.as_str()
            .unwrap_or_else(|| panic!("{}", r.json))
            .parse()
            .unwrap()
    };
    let still = run(json!([]));
    assert!(still.json["not_run"].is_null(), "{}", still.json);
    let rolled = run(json!(["left_x=127@10-19"]));
    assert_eq!(x(&rolled), x(&still) + 20.0);
    let sent = run(json!(["press=200,60@10-14"]));
    assert_eq!(x(&sent), 192.0);
    assert_eq!(
        sent.json["samples"][0]["state"]["counters.presses"], 1,
        "{}",
        sent.json
    );
    let r = run(json!(["right_y=9@1-2"]));
    assert!(r.is_error, "{}", r.json);
}

/// With no paths the reply is small and says what it leaves out; `*` is
/// every value.
#[test]
fn the_state_read_by_default_is_small() {
    let root = tempfile::tempdir().unwrap();
    let (c, _) = scratch(root.path(), "glide");
    let r = preview(&c, json!({"copy": "glide", "frames": 3}));
    let state = r.json["samples"][0]["state"].as_object().unwrap();
    assert!(state.contains_key("counters.high"), "{state:?}");
    assert!(state.contains_key("rules.game.state"), "{state:?}");
    assert!(state.contains_key("entities.player[0].x"), "{state:?}");
    assert!(!state.keys().any(|k| k.starts_with("entities.post")));
    let note = r.json["state_note"].as_str().unwrap();
    assert!(note.contains("post (3)"), "{note}");
    let all = preview(&c, json!({"copy": "glide", "frames": 3, "paths": ["*"]}));
    let whole = all.json["samples"][0]["state"].as_object().unwrap();
    assert!(whole.contains_key("entities.post[2].y"));
    assert!(whole.len() > state.len());
    assert!(all.json["state_note"].is_null());
}

/// A game its hook moves, in a look with a camera: the picture is the
/// look's, with the sky over the ground and the ground turned as the
/// glider is, where the game's own pictures are its stub tiles.
#[test]
fn the_picture_is_the_look_the_page_shows() {
    let root = tempfile::tempdir().unwrap();
    let (c, dir) = scratch(root.path(), "glide");
    let look = dir.join("themes/flight/theme");
    fs::create_dir_all(look.join("art")).unwrap();
    fs::write(
        look.join("look.txt"),
        "gp-look 1\nid flight\ntitle Flight\nart art.txt\n",
    )
    .unwrap();
    fs::copy(dir.join("flight.txt"), look.join("art.txt")).unwrap();
    let flat = |name: &str, [w, h]: [u32; 2], px: [u8; 4]| {
        let mut p = gp_theme::pix::Rgba::new(w, h);
        p.pixels.fill(px);
        fs::write(look.join("art").join(name), p.png()).unwrap();
    };
    const SKY: [u8; 4] = [90, 160, 230, 255];
    const FIELD: [u8; 4] = [60, 150, 70, 255];
    const POST: [u8; 4] = [230, 40, 50, 255];
    flat("clouds.png", [16, 16], SKY);
    flat("field.png", [16, 16], FIELD);
    flat("hills.png", [16, 16], [0; 4]);
    for side in ["front", "corner", "side", "far-corner", "back"] {
        flat(&format!("{side}.png"), [24, 48], POST);
    }
    let ask = |theme: Value| {
        let mut a = json!({"copy": "glide", "frames": 60, "picture": true});
        if !theme.is_null() {
            a["theme"] = theme;
        }
        preview(&c, a)
    };
    let r = ask(Value::Null);
    let p = picture(&r);
    assert_eq!(r.json["picture_theme"], "flight", "{}", r.json);
    assert!(r.json["picture_note"].is_null(), "{}", r.json);
    assert_eq!(r.json["picture"]["width"], p.width);
    assert_eq!((p.width, p.height), (1024, 960));
    assert_eq!(p.get(4, 4), SKY);
    assert_eq!(p.get(4, p.height - 5), FIELD);
    let posts = p.pixels.iter().filter(|c| **c == POST).count();
    assert!(posts > 200, "{posts} pixels of the posts");

    let r = ask(json!("original"));
    let own = picture(&r);
    assert_eq!(r.json["picture_theme"], "original");
    assert_eq!((own.width, own.height), (256, 240));
    let first = own.pixels[0];
    assert!(own.pixels.iter().any(|c| *c != first), "one flat colour");

    let r = ask(json!("nowhere"));
    let said = r.json["error"].as_str().unwrap();
    assert!(r.is_error && said.contains("flight, original"), "{said}");
}
