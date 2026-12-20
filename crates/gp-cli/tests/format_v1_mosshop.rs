//! Format v1 on Moss Hop (templates/mosshop, our own game; GitHub issue
//! 296). A theme whose actors are version 2 records (a body, a place and
//! poses, and no name of the board's) is built on the game's data layer
//! (`templates/mosshop/data/mosshop.toml`): `gp theme build` makes its
//! art.txt, and `gp theme look check` then finds the hero and the foe
//! drawn. Built again on a second, made-up data layer, the same actor
//! files make other `pic` lines, and no byte of them changes. Moss Hop has
//! one ROM, so the second set's names are made up. Needs cc65, like just
//! check.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-v1")
}

fn gp(home: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_gp"))
        .env("GP_HOME", home)
        .env("GP_ROM_DIR", home.join("roms"))
        .env_remove("GP_STORE")
        .env_remove("GP_GAMES_DIR")
        .args(args)
        .current_dir(repo())
        .output()
        .unwrap()
}

fn ok(o: &std::process::Output) {
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// A square picture of one opaque colour, `side` pixels a side.
fn square(path: &Path, side: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), side, side);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    let px = [240u8, 0, 200, 255].repeat((side * side) as usize);
    w.write_image_data(&px).unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// The look check's lines that say what is still to draw.
fn to_draw(home: &Path, theme: &Path) -> Vec<String> {
    said(home, theme, "still to draw")
}

/// The look check's lines that hold `what`.
fn said(home: &Path, theme: &Path, what: &str) -> Vec<String> {
    let o = gp(
        home,
        &[
            "--json",
            "theme",
            "look",
            "check",
            theme.to_str().unwrap(),
            "--game",
            "templates/mosshop",
        ],
    );
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&o.stderr)));
    let mut out = Vec::new();
    fn walk(v: &serde_json::Value, what: &str, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) if s.contains(what) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, what, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, what, out)),
            _ => {}
        }
    }
    walk(&v, what, &mut out);
    out
}

#[test]
fn moss_hop_s_actors_play_on_its_data_layer_and_build_on_a_second_unchanged() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let built = Command::new(repo().join("scripts/mosshop/build.sh"))
        .arg(d.path())
        .output()
        .expect("running scripts/mosshop/build.sh");
    assert!(
        built.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::create_dir_all(home.join("roms/nes")).unwrap();
    let rom = home.join("roms/nes/mosshop.nes");
    std::fs::copy(d.path().join("mosshop.nes"), &rom).unwrap();
    let assets = home.join("work/assets/mosshop");
    let a = assets.to_str().unwrap();
    ok(&gp(
        &home,
        &[
            "assets",
            "lift",
            rom.to_str().unwrap(),
            "--map",
            "assets/mosshop.toml",
            "-o",
            a,
            "--force",
        ],
    ));
    ok(&gp(
        &home,
        &["sprites", "capture", "templates/mosshop", "--assets", a],
    ));

    // A games checkout with the game's data layer beside its themes.
    let games = d.path().join("games");
    let game = games.join("mosshop");
    copy_dir(&repo().join("templates/mosshop/data"), &game.join("data"));
    std::fs::write(game.join("roms.toml"), "").unwrap();
    let theme = game.join("themes/blocks");
    let src = game.join("themes/blocks-src");
    ok(&gp(
        &home,
        &[
            "theme",
            "look",
            "new",
            theme.to_str().unwrap(),
            "--game",
            "templates/mosshop",
            "--name",
            "local/blocks",
            "--title",
            "Blocks",
        ],
    ));
    let before = to_draw(&home, &theme);
    assert!(
        before.iter().any(|l| l.contains("(entity.player)")) && before.len() >= 2,
        "{before:?}"
    );
    copy_dir(&fixture().join("blocks-src"), &src);
    for pic in [
        "hopper-stand",
        "hopper-dying",
        "slug-crawl",
        "slug-flat",
        "pillar",
        "haze",
    ] {
        square(&theme.join(format!("theme/art/{pic}.png")), 16 * 6);
    }

    let g = games.to_str().unwrap();
    let build = |write: bool| {
        let mut args = vec!["theme", "build", "mosshop", "blocks", "--games", g];
        if write {
            args.push("--write");
        }
        gp(&home, &args)
    };
    ok(&build(true));
    let art = std::fs::read_to_string(theme.join("theme/art.txt")).unwrap();
    assert_eq!(
        art,
        "gp-art 1\nscale 6\nlimit off\n\
         pic frame-1-0.png art/hopper-stand.png 16 16 0 0\n\
         #+ place frame-1-0.png 0 x y\n\
         pic frame-0-0.png art/hopper-dying.png 16 16 0 0\n\
         #+ place frame-0-0.png 0 x y\n\
         pic frame-3-0.png art/slug-crawl.png 16 16 0 0\n\
         #+ place frame-3-0.png 0 x y\n\
         pic frame-2-0.png art/slug-flat.png 16 16 0 0\n\
         #+ place frame-2-0.png 0 x y\n\
         #+ view flat\n\
         #+ lane 0 0 0 1 0 0 1 more\n\
         #+ piece level-main.png pillar art/pillar.png 16 48 120 144 0 120 over\n\
         #+ line_layer level-main.png haze art/haze.png - 0\n\
         #+ line_key haze 40 0 1024 0\n\
         #+ line_key haze 48 128 2048 0\n"
    );
    // The page and the tools read every line of it: none is passed over.
    let rules = gp_present::art::ArtRules::read(&art).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    assert!(rules.depth.view);
    assert_eq!(
        (
            rules.depth.pieces.len(),
            rules.depth.layers.len(),
            rules.depth.places.len()
        ),
        (1, 1, 4)
    );
    // The game takes the theme: the hero and the foe are drawn. The
    // digits are no actor's, and still wait.
    let after = to_draw(&home, &theme);
    assert!(
        !after.iter().any(|l| l.contains("(entity.")),
        "still to draw after the build: {after:?}"
    );
    // The room in pieces draws the screen in place of the board's own,
    // and the check counts its pieces (GitHub issue 305).
    let counted = said(&home, &theme, "drawn by place");
    assert!(
        counted
            .iter()
            .any(|l| l.starts_with("1 piece drawn by place on 1 screen")
                && l.ends_with("level-main.png")),
        "{counted:?}"
    );
    // The records name nothing of the board's.
    let check = gp(
        &home,
        &["theme", "actor", "check", "mosshop", "blocks", "--games", g],
    );
    ok(&check);

    // The second data layer: the same actor files, other pictures.
    let actor_files = |dir: &Path| -> Vec<(String, String)> {
        ["hopper", "slug"]
            .iter()
            .map(|n| {
                let p = dir.join(format!("actors/{n}.toml"));
                ((*n).to_owned(), std::fs::read_to_string(p).unwrap())
            })
            .collect()
    };
    std::fs::copy(fixture().join("second.toml"), game.join("data/second.toml")).unwrap();
    let settings = src.join("theme.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(
        &settings,
        text.replace("data = \"mosshop\"", "data = \"second\""),
    )
    .unwrap();
    ok(&build(true));
    let art = std::fs::read_to_string(theme.join("theme/art.txt")).unwrap();
    assert_eq!(
        art,
        "gp-art 1\nscale 6\nlimit off\n\
         pic sprite-hero-04 art/hopper-stand.png 16 16 0 0\n\
         #+ place sprite-hero-04 0 x y\n\
         pic sprite-hero-05 art/hopper-stand.png 16 16 0 0\n\
         #+ place sprite-hero-05 0 x y\n\
         pic sprite-hero-11 art/hopper-dying.png 16 16 0 0\n\
         #+ place sprite-hero-11 0 x y\n\
         pic sprite-foe-20 art/slug-crawl.png 16 16 0 0\n\
         #+ place sprite-foe-20 0 x y\n\
         pic sprite-foe-21 art/slug-flat.png 16 16 0 0\n\
         #+ place sprite-foe-21 0 x y\n\
         #+ view flat\n\
         #+ lane 0 0 0 1 0 0 1 more\n\
         #+ piece screen-07 pillar art/pillar.png 16 48 120 144 0 120 over\n\
         #+ line_layer screen-07 haze art/haze.png - 0\n\
         #+ line_key haze 40 0 1024 0\n\
         #+ line_key haze 48 128 2048 0\n"
    );
    assert_eq!(
        actor_files(&src),
        actor_files(&fixture().join("blocks-src"))
    );
}
