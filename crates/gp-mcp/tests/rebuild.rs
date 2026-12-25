//! A game built again while its folder is served (GitHub issue 377), with
//! made-up steps: a page build that writes the model's hooks, and a gp that
//! takes its time over the module.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use gp_mcp::{Config, Reply, tools};
use serde_json::json;

const GP: &str = r#"#!/bin/sh
for dir; do :; done
case "$2 $3" in
  "model check") echo '{"problems": []}' ;;
  "game build")
    sleep 0.3
    if grep -q BROKEN "$dir/ext/src/lib.rs"; then echo "it doesn't compile" >&2; exit 2; fi
    grep -o 'own_rule_drift[0-9]*' "$dir/ext/src/lib.rs" > "$dir.wasm"
    echo "{\"module\": \"$dir.wasm\", \"make\": \"tuning\", \"said\": \"made up\"}" ;;
  *) exit 2 ;;
esac
"#;

const PREVIEW: &str = r#"
mkdir -p "$1"
grep '^ext = ' "$2/model.toml" | cut -d '"' -f 2 > "$1/preview.json"
echo page > "$1/index.html"
"#;

/// The scratch game `own_rule` as the copy `game`, its assets built.
fn config(root: &Path) -> (Config, PathBuf) {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/own_rule");
    let dir = root.join("work/game");
    fs::create_dir_all(dir.join("ext/src")).unwrap();
    for f in [
        "model.toml",
        "package.toml",
        "template.toml",
        "ext/src/lib.rs",
    ] {
        fs::copy(game.join(f), dir.join(f)).unwrap();
    }
    let built = gp_assets::authored::Authored::load(&game)
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    let assets = root.join("home/work/assets/own_rule");
    fs::create_dir_all(&assets).unwrap();
    for f in &files {
        fs::write(assets.join(&f.name), &f.bytes).unwrap();
    }
    let script = root.join("repo/scripts/web/build-preview.sh");
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, PREVIEW).unwrap();
    let gp = root.join("gp");
    fs::write(&gp, GP).unwrap();
    fs::set_permissions(&gp, fs::Permissions::from_mode(0o755)).unwrap();
    let c = Config {
        gp,
        repo: root.join("repo"),
        work: root.join("work"),
        home: root.join("home"),
        rom: None,
        assets: None,
        games: None,
        worker_games: None,
    };
    (c, dir)
}

fn build(c: &Config) -> Reply {
    tools::call(c, "build_publish", json!({"copy": "game", "tuning": true})).unwrap()
}

/// Renames the game's hook in its model and its code: the module built
/// before hasn't it.
fn rename_hook(dir: &Path, from: &str, to: &str) {
    for f in ["model.toml", "ext/src/lib.rs"] {
        let t = fs::read_to_string(dir.join(f)).unwrap();
        fs::write(dir.join(f), t.replace(from, to)).unwrap();
    }
}

/// GitHub issue 368: the page's build replays the template's baselines with
/// gp's own hooks alone, so a game with hook code of its own is given none.
#[test]
fn a_game_with_its_own_hooks_replays_no_template_baselines() {
    let root = tempfile::tempdir().unwrap();
    let (c, dir) = config(root.path());
    let baselines = c.repo.join("baselines/own_rule");
    fs::create_dir_all(&baselines).unwrap();
    fs::write(baselines.join("walk.toml"), "").unwrap();
    let named = |r: &Reply| {
        assert!(!r.is_error, "{}", r.json);
        r.json["manifest"]["baselines"].clone()
    };
    assert_eq!(named(&build(&c)), json!([]));
    fs::remove_file(dir.join("package.toml")).unwrap();
    assert_eq!(named(&build(&c)), json!(["walk"]));
}

#[test]
fn a_page_read_during_a_rebuild_never_has_a_model_its_module_lacks() {
    let root = tempfile::tempdir().unwrap();
    let (c, dir) = config(root.path());
    let r = build(&c);
    assert!(!r.is_error, "{}", r.json);
    let out = c.work.join(".publish/game/web-preview");
    let read = |f: &str| fs::read_to_string(out.join(f)).ok();
    assert_eq!(read("preview.json").unwrap().trim(), "own_rule_drift");

    rename_hook(&dir, "own_rule_drift", "own_rule_drift2");
    let over = AtomicBool::new(false);
    let (mut before, mut after) = (0, 0);
    std::thread::scope(|s| {
        let building = s.spawn(|| {
            let r = build(&c);
            over.store(true, Ordering::SeqCst);
            r
        });
        while !over.load(Ordering::SeqCst) || after == 0 {
            // The model read on both sides of the module, so a pair read
            // across the move isn't taken for one build.
            let (model, module, again) = (
                read("preview.json"),
                read("module.wasm"),
                read("preview.json"),
            );
            if model.is_none() || model != again {
                continue;
            }
            let model = model.unwrap();
            let module = module.unwrap_or_default();
            assert!(
                module.lines().any(|h| h == model.trim()),
                "the model has the hook {model} and the module beside it {module}"
            );
            if model.trim() == "own_rule_drift" {
                before += 1;
            } else {
                after += 1;
            }
        }
        let r = building.join().unwrap();
        assert!(!r.is_error, "{}", r.json);
    });
    assert!(before > 0 && after > 0, "{before} before, {after} after");

    // Code that doesn't compile leaves the build before it playing, and
    // nothing beside it.
    rename_hook(&dir, "own_rule_drift2", "own_rule_drift3");
    fs::write(dir.join("ext/src/lib.rs"), "BROKEN").unwrap();
    assert!(build(&c).is_error);
    assert_eq!(read("preview.json").unwrap().trim(), "own_rule_drift2");
    assert!(out.join(gp_mcp::publish::MANIFEST).is_file());
    let beside = fs::read_dir(out.parent().unwrap()).unwrap().count();
    assert_eq!(beside, 1, "a half build was left");
}

/// GitHub issue 353: a published gp builds a game to play with the pieces
/// published beside it, so a checkout whose own sources don't build stops
/// nothing; `from_source` runs the checkout's script.
#[test]
fn a_published_gp_builds_a_game_without_the_checkouts_sources() {
    let root = tempfile::tempdir().unwrap();
    let (mut c, _) = config(root.path());
    let script = root.path().join("repo/scripts/web/build-preview.sh");
    fs::write(&script, "echo 'half an edit' >&2; exit 2").unwrap();
    let bin = root.path().join("home/bin");
    let pieces = bin.join("gp-0123456789ab.pages/play-build");
    fs::create_dir_all(pieces.join("web/sub")).unwrap();
    fs::rename(&c.gp, bin.join("gp-0123456789ab")).unwrap();
    std::os::unix::fs::symlink("gp-0123456789ab", bin.join("gp")).unwrap();
    c.gp = bin.join("gp");
    // Published without its pieces, it builds from the checkout, as before.
    let r = tools::call(&c, "build_publish", json!({"copy": "game", "tuning": true}));
    assert!(r.unwrap().json.to_string().contains("half an edit"));

    let prep = pieces.join("gp-web-prep");
    fs::write(
        &prep,
        "#!/bin/sh\ngrep '^ext = ' \"$1/model.toml\" | cut -d '\"' -f 2 > \"$3/preview.json\"\necho prepped\n",
    )
    .unwrap();
    fs::set_permissions(&prep, fs::Permissions::from_mode(0o755)).unwrap();
    for (f, text) in [
        ("index.html", "page"),
        ("gp_web.wasm", "wasm"),
        ("sub/a.js", "a"),
    ] {
        fs::write(pieces.join("web").join(f), text).unwrap();
    }
    let r = build(&c);
    assert!(!r.is_error, "{}", r.json);
    let out = c.work.join(".publish/game/web-preview");
    let read = |f: &str| fs::read_to_string(out.join(f)).unwrap();
    assert_eq!(read("preview.json").trim(), "own_rule_drift");
    assert_eq!(read("gp_web.wasm"), "wasm");
    assert_eq!(read("sub/a.js"), "a");
    assert!(read("module.wasm").contains("own_rule_drift"));
    let wasm = &r.json["manifest"]["wasm"];
    assert_eq!(wasm["from"], "published", "{wasm}");
    assert_eq!(wasm["optimized"], false, "{wasm}");

    let asked = json!({"copy": "game", "tuning": true, "from_source": true});
    let e = tools::call(&c, "build_publish", asked);
    assert!(e.unwrap().json.to_string().contains("half an edit"));
}
