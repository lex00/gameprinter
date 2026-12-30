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

/// Moss Hop built from source, its art lifted, and a games checkout in
/// `d` with its data layer and a new theme, `blocks`.
struct Setup {
    home: PathBuf,
    games: PathBuf,
    game: PathBuf,
    theme: PathBuf,
    src: PathBuf,
}

fn setup(d: &Path) -> Setup {
    let home = d.join("home");
    let built = Command::new(repo().join("scripts/mosshop/build.sh"))
        .arg(d)
        .output()
        .expect("running scripts/mosshop/build.sh");
    assert!(
        built.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    std::fs::create_dir_all(home.join("roms/nes")).unwrap();
    let rom = home.join("roms/nes/mosshop.nes");
    std::fs::copy(d.join("mosshop.nes"), &rom).unwrap();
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
    let games = d.join("games");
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
    Setup {
        home,
        games,
        game,
        theme,
        src,
    }
}

/// The fixture's records into the theme's source, a square for each of its
/// pictures.
fn blocks(s: &Setup) {
    copy_dir(&fixture().join("blocks-src"), &s.src);
    for pic in [
        "hopper-stand",
        "hopper-dying",
        "slug-crawl",
        "slug-flat",
        "pillar",
        "haze",
    ] {
        square(&s.theme.join(format!("theme/art/{pic}.png")), 16 * 6);
    }
}

#[test]
fn moss_hop_s_actors_play_on_its_data_layer_and_build_on_a_second_unchanged() {
    let d = tempfile::tempdir().unwrap();
    let s = setup(d.path());
    let Setup {
        home,
        games,
        game,
        theme,
        src,
    } = &s;
    let before = to_draw(home, theme);
    assert!(
        before.iter().any(|l| l.contains("(entity.player)")) && before.len() >= 2,
        "{before:?}"
    );
    blocks(&s);

    let g = games.to_str().unwrap();
    let build = |write: bool| {
        let mut args = vec!["theme", "build", "mosshop", "blocks", "--games", g];
        if write {
            args.push("--write");
        }
        gp(home, &args)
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
    let after = to_draw(home, theme);
    assert!(
        !after.iter().any(|l| l.contains("(entity.")),
        "still to draw after the build: {after:?}"
    );
    // The room in pieces draws the screen in place of the board's own,
    // and the check counts its pieces (GitHub issue 305).
    let counted = said(home, theme, "drawn by place");
    assert!(
        counted
            .iter()
            .any(|l| l.starts_with("1 piece drawn by place on 1 screen")
                && l.ends_with("level-main.png")),
        "{counted:?}"
    );
    // The records name nothing of the board's.
    let check = gp(
        home,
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
    assert_eq!(actor_files(src), actor_files(&fixture().join("blocks-src")));
}

/// GitHub issue 310: the same theme under an oblique view. The data layer
/// says each kind's place once, the actors say none, and `gp theme view
/// check` plays a recorded run of the game and finds every body where the
/// view and the board say; a body with no place, and a place that is not
/// the board's, it names.
#[test]
fn moss_hop_s_bodies_are_placed_by_an_oblique_view() {
    let d = tempfile::tempdir().unwrap();
    let s = setup(d.path());
    blocks(&s);
    for n in ["hopper", "slug"] {
        let p = s.src.join(format!("actors/{n}.toml"));
        let text = std::fs::read_to_string(&p).unwrap();
        let place = "[place]\nlane = 0\ndistance = \"x\"\nheight = \"y\"\n\n";
        assert!(text.contains(place));
        std::fs::write(&p, text.replace(place, "")).unwrap();
    }
    std::fs::copy(
        fixture().join("oblique.toml"),
        s.src.join("views/oblique.toml"),
    )
    .unwrap();
    std::fs::copy(
        fixture().join("placed.toml"),
        s.game.join("data/placed.toml"),
    )
    .unwrap();
    let settings = s.src.join("theme.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(
        &settings,
        text.replace("data = \"mosshop\"", "data = \"placed\"")
            .replace("view = \"flat\"", "view = \"oblique\""),
    )
    .unwrap();
    let g = s.games.to_str().unwrap();
    let build = || {
        ok(&gp(
            &s.home,
            &[
                "theme", "build", "mosshop", "blocks", "--games", g, "--write",
            ],
        ));
        std::fs::read_to_string(s.theme.join("theme/art.txt")).unwrap()
    };
    let art = build();
    for line in [
        "#+ view oblique 8 60 1024 0 0 -8192 0 768 more 0 1\n",
        "#+ place frame-1-0.png 1 x y\n",
        "#+ place frame-3-0.png band:y:0:240:0 x y\n",
        "#+ board_lane 1 0 0 1 0 0 1\n",
    ] {
        assert!(art.contains(line), "{line}: {art}");
    }
    let rules = gp_present::art::ArtRules::read(&art).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);

    let play = recorded(d.path());
    let check = || view_check(&s, &play);
    let (passed, v) = check();
    assert!(passed, "{v:#}");
    assert_eq!(v["frames_by_place"], 300, "{v:#}");
    assert_eq!(v["board_lanes_checked"], true);
    // The hero on every frame, and slugs besides.
    assert!(v["places"].as_u64().unwrap() > 600, "{v:#}");

    // The slugs with no place, and the hero's not where the board has him.
    let layer = s.game.join("data/placed.toml");
    let text = std::fs::read_to_string(&layer).unwrap();
    let slug = "\n[body.place]\ndistance = \"x\"\nheight = \"y\"\n\n\
                [body.place.lane]\nband = \"y\"\nstart = 0\nstep = 240\nlanes = [0]\n";
    let lane = "lane = 1\norigin = [0, 0]";
    assert!(text.contains(slug) && text.contains(lane));
    std::fs::write(
        &layer,
        text.replace(slug, "")
            .replace(lane, "lane = 1\norigin = [0, 1]"),
    )
    .unwrap();
    build();
    let (passed, v) = check();
    assert!(!passed);
    let rules: std::collections::BTreeSet<&str> = v["wrong"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["rule"].as_str().unwrap())
        .collect();
    assert_eq!(
        rules.into_iter().collect::<Vec<_>>(),
        ["board_point", "no_place"]
    );
}

/// A copy of the game with a run of it recorded: right, with a hop now and
/// then.
fn recorded(d: &Path) -> PathBuf {
    let play = d.join("play");
    copy_dir(&repo().join("templates/mosshop"), &play);
    let manifest = std::fs::read_to_string(play.join("template.toml")).unwrap();
    let map = repo().join("assets/mosshop.toml").canonicalize().unwrap();
    std::fs::write(
        play.join("template.toml"),
        manifest.replace("../../assets/mosshop.toml", map.to_str().unwrap()),
    )
    .unwrap();
    std::fs::create_dir_all(play.join("baselines")).unwrap();
    std::fs::write(
        play.join("baselines/main.toml"),
        "format = \"0.1.0\"\nmodel = \"mosshop\"\nlevel = \"main\"\nrecorded = \"hand\"\n\
         frames = 300\nholds = [\"right@20-200\", \"a@60-75\", \"a@120-140\"]\ndigest = \"\"\n",
    )
    .unwrap();
    play
}

/// `gp theme view check` of the theme on the copy `play`: whether it
/// passed, and what it said.
fn view_check(s: &Setup, play: &Path) -> (bool, serde_json::Value) {
    let o = gp(
        &s.home,
        &[
            "--json",
            "theme",
            "view",
            "check",
            s.theme.to_str().unwrap(),
            "--game",
            play.to_str().unwrap(),
        ],
    );
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&o.stderr)));
    (o.status.success(), v)
}

/// GitHub issues 311 and 329: the theme builds on a camera's view with a
/// floor, `gp theme view check` plays it, and a plane that can't be made is
/// refused by what is wrong with it.
#[test]
fn moss_hop_is_built_on_a_camera_s_view_with_a_floor() {
    let d = tempfile::tempdir().unwrap();
    let s = setup(d.path());
    blocks(&s);
    for n in ["hopper", "slug"] {
        let p = s.src.join(format!("actors/{n}.toml"));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("height = \"y\"\n"));
        std::fs::write(&p, text.replace("height = \"y\"\n", "")).unwrap();
    }
    let view = "format = \"gp-view 2\"\nname = \"hall\"\nkind = \"perspective\"\nnearer = \"less\"\n\
        vanish = [128, 60]\nfocal = 100\nheight = 60\neye = -200\n\n[[track]]\nlane = 0\nacross = 0\n";
    std::fs::write(s.src.join("views/hall.toml"), view).unwrap();
    square(&s.theme.join("theme/art/floor.png"), 64);
    let floor = "format = \"gp-line-layer 2\"\nname = \"floor\"\nart = \"art/floor.png\"\n\n\
        [plane]\nsize = [64, 64]\nalong = 32\nacross = 32\n";
    let record = s.src.join("line-layers/floor.toml");
    std::fs::write(&record, floor).unwrap();
    let settings = s.src.join("theme.toml");
    let flat = std::fs::read_to_string(&settings).unwrap();
    let hall = flat.replace("view = \"flat\"", "view = \"hall\"");
    assert_ne!(flat, hall);
    let build = || {
        let g = s.games.to_str().unwrap();
        gp(
            &s.home,
            &[
                "theme", "build", "mosshop", "blocks", "--games", g, "--write",
            ],
        )
    };
    let refused = |want: &str| {
        let o = build();
        let e =
            String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
        assert!(!o.status.success() && e.contains(want), "{want}: {e}");
    };
    refused("a plane needs a view of the kind perspective or camera");
    std::fs::write(&settings, hall).unwrap();
    std::fs::write(&record, format!("{floor}height = 60\n")).unwrap();
    refused("edge on");
    std::fs::write(&record, floor.replace("[64, 64]", "[64, 32]")).unwrap();
    refused("is 64 by 64");
    std::fs::write(&record, floor).unwrap();
    ok(&build());
    let art = std::fs::read_to_string(s.theme.join("theme/art.txt")).unwrap();
    for line in [
        "#+ view perspective 128 60 100 60 -200 less\n#+ track 0 0\n",
        "#+ plane - floor art/floor.png 64 64 0 32 32\n",
        "#+ line_layer level-main.png haze art/haze.png - 0\n",
    ] {
        assert!(art.contains(line), "{line}: {art}");
    }
    let rules = gp_present::art::ArtRules::read(&art).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let play = recorded(d.path());
    let (passed, v) = view_check(&s, &play);
    assert!(passed, "{v:#}");
    assert_eq!(v["frames_by_place"], 300, "{v:#}");

    // GitHub issue 412: a room whose screen is no picture of the game's.
    // What is on it is never drawn, and the look check names the screen.
    let lost = || said(&s.home, &s.theme, "this game doesn't have");
    assert!(lost().is_empty(), "{:?}", lost());
    let layer = s.game.join("data/mosshop.toml");
    let text = std::fs::read_to_string(&layer).unwrap();
    let screen = "screen = \"level-main.png\"";
    assert!(text.contains(screen));
    std::fs::write(&layer, text.replace(screen, "screen = \"main\"")).unwrap();
    ok(&build());
    let art = std::fs::read_to_string(s.theme.join("theme/art.txt")).unwrap();
    assert!(art.contains("#+ line_layer main haze "), "{art}");
    let lost = lost();
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(
        lost[0].contains("(main, nearest level-main.png)"),
        "{lost:?}"
    );
}

/// GitHub issue 338: a theme's far layers are records of its settings, and
/// `gp theme build` writes each into art.txt on its room's screen. The look
/// check says so of one the level's own solid sky covers, until the theme
/// draws the level with a clear one.
#[test]
fn moss_hop_s_far_layer_is_built_into_art_txt() {
    let d = tempfile::tempdir().unwrap();
    let s = setup(d.path());
    blocks(&s);
    let settings = s.src.join("theme.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    let room = std::fs::read_to_string(s.game.join("data/mosshop.toml"))
        .unwrap()
        .parse::<toml::Table>()
        .unwrap()["room"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    // A plain theme, drawn on no view.
    std::fs::remove_dir_all(s.src.join("rooms")).unwrap();
    std::fs::remove_dir_all(s.src.join("line-layers")).unwrap();
    let plan = |far: &str| {
        text.replace("view = \"flat\"\n", "")
            .replace("poses slug\n", "poses slug\nfar_layers\n")
            + far
    };
    let hills = format!(
        "\n\n[[build.far_layer]]\nname = \"hills\"\nart = \"art/haze.png\"\nsize = [96, 96]\n\
         at = [0, 96]\nrate = [512, 1024]\nrepeat = \"along\"\nroom = \"{room}\"\n"
    );
    std::fs::write(&settings, plan(&hills)).unwrap();
    let build = || {
        let g = s.games.to_str().unwrap();
        gp(
            &s.home,
            &[
                "theme", "build", "mosshop", "blocks", "--games", g, "--write",
            ],
        )
    };
    ok(&build());
    let art_txt = s.theme.join("theme/art.txt");
    let art = std::fs::read_to_string(&art_txt).unwrap();
    let line = "#+ far_layer level-main.png hills art/haze.png 96 96 0 96 512 1024 along behind\n";
    assert!(art.contains(line) && !art.contains("#+ view"), "{art}");
    let rules = gp_present::art::ArtRules::read(&art).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let covered = || said(&s.home, &s.theme, "nothing of it is seen");
    assert_eq!(covered().len(), 1, "{:?}", covered());
    std::fs::write(
        &art_txt,
        format!("{art}pic level-main.png art/haze.png 512 240 0 0\n"),
    )
    .unwrap();
    assert!(covered().is_empty(), "{:?}", covered());

    // Or says where the level's own picture is sky (GitHub issue 359).
    let sky = format!("\n[[build.sky]]\nroom = \"{room}\"\nboxes = [[0, 0, 512, 208]]\n");
    std::fs::write(&settings, plan(&format!("{hills}{sky}"))).unwrap();
    ok(&build());
    let art = std::fs::read_to_string(&art_txt).unwrap();
    assert!(art.contains("#+ sky level-main.png 0 0 512 208\n"), "{art}");
    assert!(covered().is_empty(), "{:?}", covered());
    let idle = || said(&s.home, &s.theme, "nothing to make clear");
    assert!(idle().is_empty(), "{:?}", idle());
    std::fs::write(&art_txt, format!("{art}#+ sky level-9.png\n")).unwrap();
    assert_eq!(idle().len(), 1, "{:?}", idle());

    // One on a lane, with no view.
    std::fs::write(&settings, plan(&format!("{hills}lane = 0\n"))).unwrap();
    let o = build();
    let e = String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout);
    assert!(!o.status.success() && e.contains("names no view"), "{e}");
}
