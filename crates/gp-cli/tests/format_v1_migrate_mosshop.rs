//! Migrate, build and the look check on Moss Hop (templates/mosshop, our
//! own game; GitHub issue 305). A theme whose actors are version 1
//! records, their lines in copied blocks, is moved to format v1 by `gp
//! theme migrate --data`: each structured line becomes a pose or an entry
//! of one, the made-from facts go on the poses, and the build plan names
//! the data layer and the poses. Then `gp theme build --check` passes with
//! no hand edit, the records name nothing of the board's, and `gp theme
//! look check` finds the hero and the foe drawn and every `pic` line's
//! source said. Needs cc65, like just check.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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

fn text(o: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(o: &std::process::Output) {
    assert!(o.status.success(), "{}", text(o));
}

/// A picture of one opaque colour, `w` by `h` pixels.
fn square(path: &Path, w: u32, h: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let px = [240u8, 0, 200, 255].repeat((w * h) as usize);
    let mut out = enc.write_header().unwrap();
    out.write_image_data(&px).unwrap();
}

/// Every string of the look check's report.
fn look(home: &Path, theme: &Path) -> Vec<String> {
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
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let v: serde_json::Value =
        serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {}", text(&o)));
    let mut out = Vec::new();
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(&v, &mut out);
    out
}

const HOPPER: &str = r##"format = "gp-actor 1"
name = "hopper"
identity = "hopper"
sprites = ["frame-1-0.png", "frame-0-0.png"]

[[art]]
lines = """
# the hopper
pic frame-1-0.png art/hopper-stand.png 16 16 0 0
pic frame-0-0.png art/hopper-dying.png 16 16 0 0
# He blinks while a slug lies flat beside him.
#+ with frame-2-0.png*1+16 pic frame-1-0.png art/hopper-blink.png 16 16 0 0
#+ with frame-2-0.png*1-0 pic frame-1-0.png art/hopper-blink.png 16 16 0 0
# In the glade's left half he wears a hat.
#+ on level-glade.png x=0-127 pic frame-1-0.png art/hopper-hat.png 16 16 0 0"""

[[made_from]]
lines = """
# The hopper is drawn by hand.
placed frame-1-0.png frame-0-0.png
kept frame-1-0.png (A01's; A02 shares it)
placed frame-0-0.png with frame-3-0.png
not placed frame-0-0.png (not the slug's figure)"""
"##;

const SLUG: &str = r##"format = "gp-actor 1"
name = "slug"
sprites = ["frame-3-0.png", "frame-2-0.png"]

[[art]]
lines = """
pic frame-3-0.png art/slug-crawl.png 16 16 0 0
also frame-3-0.png art/slug-trail.png 16 8 0 8 every=4
#+ when lives == 1 pic frame-3-0.png art/slug-angry.png 16 16 0 0
pic frame-2-0.png art/slug-flat.png 16 16 0 0
#+ recolor frame-2-0.png 3=-
# A flat slug hides what stands behind it.
#+ mask_sprite frame-2-0.png edge=art"""

[[made_from]]
lines = "placed frame-3-0.png frame-2-0.png"
"##;

const SETTINGS: &str = r#"format = "gp-theme 1"

[build]
art_order = """
theme
actor hopper
actor slug
"""
made_from_order = """
theme
actor hopper
actor slug
"""

[[build.art]]
lines = """
gp-art 1
scale 6
limit off"""

[[build.made_from]]
lines = "gp-made-from 1"
"#;

#[test]
fn a_version_1_theme_migrates_builds_and_passes_the_look_check() {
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

    // A games checkout with a theme of version 1 actors and no data layer.
    let games = d.path().join("games");
    let game = games.join("mosshop");
    std::fs::create_dir_all(&game).unwrap();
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
    for side in ["made-from.txt", "frame-checks.txt"] {
        let _ = std::fs::remove_file(theme.join("theme").join(side));
    }
    std::fs::create_dir_all(src.join("actors")).unwrap();
    std::fs::write(src.join("actors/hopper.toml"), HOPPER).unwrap();
    std::fs::write(src.join("actors/slug.toml"), SLUG).unwrap();
    std::fs::write(src.join("theme.toml"), SETTINGS).unwrap();
    for pic in [
        "hopper-stand",
        "hopper-dying",
        "hopper-blink",
        "hopper-hat",
        "slug-crawl",
        "slug-trail",
        "slug-angry",
        "slug-flat",
    ] {
        // Each at its box times the scale: the trail's box is 16 by 8.
        let h = if pic == "slug-trail" { 8 } else { 16 };
        square(&theme.join(format!("theme/art/{pic}.png")), 16 * 6, h * 6);
    }
    let g = games.to_str().unwrap();
    let build = |more: &[&str]| {
        let mut args = vec!["theme", "build", "mosshop", "blocks", "--games", g];
        args.extend_from_slice(more);
        gp(&home, &args)
    };
    ok(&build(&["--write"]));
    let art = std::fs::read_to_string(theme.join("theme/art.txt")).unwrap();
    ok(&build(&["--check"]));

    // A dry run writes nothing.
    let dry = gp(
        &home,
        &[
            "theme", "migrate", "mosshop", "blocks", "--games", g, "--data", "mosshop",
        ],
    );
    ok(&dry);
    assert_eq!(
        std::fs::read_to_string(src.join("actors/hopper.toml")).unwrap(),
        HOPPER
    );
    let moved = gp(
        &home,
        &[
            "theme", "migrate", "mosshop", "blocks", "--games", g, "--data", "mosshop", "--write",
        ],
    );
    ok(&moved);
    let says = text(&moved);
    assert!(!says.contains("Not moved: 1"), "{says}");
    // GitHub issue 307: every line of the hopper's blocks moves.
    assert!(
        says.lines()
            .any(|l| l.contains("actors/hopper") && l.ends_with("moved, 0 not")),
        "{says}"
    );
    assert!(says.contains("actors/slug: is now version 2"), "{says}");

    // No hand edit: the records build the same art.txt, and the made-from
    // facts are on the poses.
    ok(&build(&["--check"]));
    assert_eq!(
        std::fs::read_to_string(theme.join("theme/art.txt")).unwrap(),
        art
    );
    let hopper = std::fs::read_to_string(src.join("actors/hopper.toml")).unwrap();
    assert!(hopper.starts_with("format = \"gp-actor 2\""), "{hopper}");
    assert!(!hopper.contains("frame-"), "{hopper}");
    assert!(hopper.contains("placed = true"), "{hopper}");
    // GitHub issue 307: the fit's facts in its own words and the note of
    // a fact are on the poses, and the build writes them again.
    for field in [
        "[[pose.kept]]",
        "[[pose.placed_with]]",
        "[[pose.not_placed]]",
        "picture_note",
    ] {
        assert!(hopper.contains(field), "{field}: {hopper}");
    }
    let made = gp_theme_cli::theme_build::side_text(theme.join("theme"), "made-from.txt").unwrap();
    for line in [
        "# The hopper is drawn by hand.",
        "placed frame-1-0.png frame-0-0.png",
        "kept frame-1-0.png (A01's; A02 shares it)",
        "placed frame-0-0.png with frame-3-0.png",
        "not placed frame-0-0.png (not the slug's figure)",
    ] {
        assert!(made.lines().any(|l| l == line), "{line}: {made}");
    }
    // GitHub issue 306: the `on` line is a pose limited to a room, the
    // `-0` keeps its sign, and the mask is on the slug's pose.
    assert!(
        hopper.contains("[pose.on]") || hopper.contains("on = {"),
        "{hopper}"
    );
    assert!(hopper.contains("minus_zero"), "{hopper}");
    let slug = std::fs::read_to_string(src.join("actors/slug.toml")).unwrap();
    assert!(
        slug.contains("mask = true") && slug.contains("mask_note"),
        "{slug}"
    );
    let settings = std::fs::read_to_string(src.join("theme.toml")).unwrap();
    assert!(settings.contains("data = \"mosshop\""), "{settings}");
    assert!(settings.contains("poses hopper\nposes slug"), "{settings}");
    ok(&gp(
        &home,
        &["theme", "actor", "check", "mosshop", "blocks", "--games", g],
    ));

    // The look check: the hero and the foe drawn, and each `pic` line's
    // picture said to come from somewhere.
    let report = look(&home, &theme);
    assert!(
        !report
            .iter()
            .any(|l| l.contains("still to draw") && l.contains("(entity.")),
        "{report:?}"
    );
    assert!(
        !report.iter().any(|l| l.contains("doesn't say came from")),
        "{report:?}"
    );
}
