use std::collections::BTreeMap;

use super::*;
use crate::theme_board_kit::FigurePart;
use crate::theme_kit::Local;
use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};

const GAME: &str = "cab";
const THEME: &str = "alook";
const GREEN: [u8; 4] = [0, 200, 0, 255];
const BLUE: [u8; 4] = [0, 0, 200, 255];
const RED: [u8; 4] = [200, 0, 0, 255];
const KEY: [u8; 4] = [255, 0, 255, 255];

/// A made-up game, run and theme in a temporary folder.
struct World {
    _d: tempfile::TempDir,
    paths: Paths,
    run: PathBuf,
    theme: PathBuf,
    src: PathBuf,
    out: PathBuf,
}

/// A square figure of `colour` on the key colour, `side` pixels a side,
/// with a red mark two game pixels wide at its middle when `side` is 128:
/// a detail a sheet drawn at one pixel a game pixel can't hold.
fn figure(side: u32, colour: [u8; 4]) -> Rgba {
    let mut p = Rgba::new(side, side);
    p.pixels.fill(KEY);
    let (a, b) = (side / 8, side - side / 8);
    for y in a..b {
        for x in a..b {
            p.set(x, y, colour);
        }
    }
    if side == 128 {
        for y in 60..68 {
            for x in 60..68 {
                p.set(x, y, RED);
            }
        }
    }
    p
}

/// Every file below `dir` with its sha256.
fn snapshot(dir: &Path) -> BTreeMap<String, String> {
    files_below(dir)
        .into_iter()
        .map(|f| {
            let sha = element::sha_of(&fs::read(dir.join(&f)).unwrap());
            (f, sha)
        })
        .collect()
}

/// An element record: a prompt's kept result keyed, its object cut and
/// brought to 32 by 32, written as `file` for the line `feed`.
fn record(src: &Path, id: &str, result: &Rgba, file: &str, feed: &str) {
    let bytes = result.png();
    let sha = element::sha_of(&bytes);
    fs::create_dir_all(element::kept(src)).unwrap();
    fs::write(element::kept_path(src, &sha), bytes).unwrap();
    let text = format!(
        r#"format = "gp-element 1"
id = "{id}"

[source]
kind = "prompt"
model = "amodel"
ratio = "1:1"
quality = "medium"
prompt = "a thing on a flat magenta background"
call = "unknown"
result = "{sha}"

[[step]]
op = "key"
as = "keyed"
color = "ff00ff"

[[step]]
op = "cut"
as = "object"
object = 1

[[step]]
op = "scale"
as = "small"
size = [32, 32]
filter = "area_hard"

[[output]]
file = "{file}"
from = "small"
size = [32, 32]
sha256 = "{}"
feeds = ["{feed}"]
"#,
        "0".repeat(64)
    );
    element::from_text(&text).unwrap_or_else(|e| panic!("the made-up record {id}: {e}"));
    fs::write(element::record_path(src, id), text).unwrap();
}

/// The made-up world: a board-drawn game whose player shows code 02 in
/// colour banks 1 and 3, a cell of the sheets for each (A01 and A02), a
/// theme at scale 1 fitted from the sheet as it was first filled, and then
/// each pose given a 128 by 128 candidate of another colour, picked and
/// approved. The theme also has a picture placed by hand, a room's piece
/// and two pictures of element records: one whose kept result is large
/// and one whose kept result is small.
fn world() -> World {
    let d = tempfile::tempdir().unwrap();
    let game = d.path().join("games").join(GAME);
    fs::create_dir_all(&game).unwrap();
    fs::write(
        game.join(gp_model::MODEL_FILE),
        crate::theme_board_kit::tests::board_model(""),
    )
    .unwrap();
    let home = d.path().join("home");
    let paths = crate::test_paths(&home);
    let ldir = crate::theme_kit::local_dir(&paths, GAME);
    fs::create_dir_all(&ldir).unwrap();
    let local = Local {
        board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
        board_frames: [(
            "entity.player".to_owned(),
            vec!["02@1".to_owned(), "02@3".to_owned()],
        )]
        .into(),
        ..Local::default()
    };
    fs::write(
        ldir.join("local.json"),
        serde_json::to_string(&local).unwrap(),
    )
    .unwrap();

    // The run's sheet, filled once with a grey figure in each cell.
    let run = pose::run_dir(&home, GAME, THEME);
    let sheets = run.join("sheets");
    fs::create_dir_all(&sheets).unwrap();
    let grey = [90, 90, 90, 255];
    let mut grid = Rgba::new(64, 32);
    grid.pixels.fill(KEY);
    for y in 4..28 {
        for x in (4..28).chain(36..60) {
            grid.set(x, y, grey);
        }
    }
    fs::write(sheets.join("sheet-01.out.png"), grid.png()).unwrap();
    let cell = |id: &str, x: u32, bank: u8| SheetCell {
        cell: id.into(),
        slot: "entity.player".into(),
        label: "a pose".into(),
        frames: Vec::new(),
        frame_names: Vec::new(),
        rect: [x, 0, 32, 32],
        body: [x, 0, 32, 32],
        size: [32, 32],
        anchor: String::new(),
        baseline: 32,
        pose: String::new(),
        keep: None,
        pictures: Vec::new(),
        parts: vec![FigurePart {
            picture: format!("sprite-player-02@{bank}"),
            at: [0, 0],
            flip: false,
        }],
        mirrored: Vec::new(),
        member: None,
        unworded: false,
        only: Vec::new(),
    };
    let manifest = Manifest {
        format: SHEETS_FORMAT.into(),
        game: GAME.into(),
        style: None,
        key: "#FF00FF".into(),
        refs: Vec::new(),
        sheets: vec![Sheet {
            id: "sheet-01".into(),
            image: "sheet-01.png".into(),
            size: [64, 32],
            scale: 1,
            model: "gen4_image".into(),
            prompts: BTreeMap::new(),
            out: "sheet-01.out.png".into(),
            refs: Vec::new(),
            cells: vec![cell("A01", 0, 1), cell("A02", 32, 3)],
        }],
        pictures: Vec::new(),
        code: Vec::new(),
    };
    fs::write(
        sheets.join(SHEETS_FILE),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();

    // The theme at scale 1, with pictures no pose gives.
    let theme = gp_cli_kit::journeys::themes_root(&home).join(THEME);
    let tdir = theme.join("theme");
    fs::create_dir_all(tdir.join("art/obj")).unwrap();
    fs::create_dir_all(tdir.join("pieces")).unwrap();
    fs::write(
        theme.join("package.toml"),
        "# me/alook: A Look, a large-art theme for Cab.\n[package]\nname = \"me/alook\"\n",
    )
    .unwrap();
    fs::write(
        tdir.join(gp_present::looks::LOOK_FILE),
        "gp-look 1\nid alook\ntitle A Look\nart art.txt\n",
    )
    .unwrap();
    fs::write(
        tdir.join("art.txt"),
        "gp-art 1\nscale 1\nstage 2 40 30 60 20 16 30\n\
         pic sprite-hand-07 art/obj/hand.png 32 32 0 0\n\
         pic sprite-thing-08 art/obj/thing.png 32 32 0 0\n\
         pic sprite-tiny-09 art/obj/tiny.png 32 32 0 0\n\
         stage_piece wall pieces/wall.png 16 16\n",
    )
    .unwrap();
    for (f, side) in [
        ("art/obj/hand.png", 32),
        ("art/obj/thing.png", 32),
        ("art/obj/tiny.png", 32),
        ("pieces/wall.png", 16),
    ] {
        fs::write(tdir.join(f), figure(side, grey).png()).unwrap();
    }
    crate::theme_fit_large::fit_large(
        &game,
        &sheets,
        &theme,
        Some(1),
        None,
        crate::theme_fit_large::FitBy::default(),
        None,
        &[],
        None,
        None,
        None,
        &paths,
    )
    .unwrap_or_else(|e| panic!("the theme's first fit: {e:#}"));
    let rec = tdir.join(MADE_FROM);
    let made = fs::read_to_string(&rec).unwrap();
    fs::write(&rec, format!("{made}placed sprite-hand-07\n")).unwrap();

    // Each pose's candidate, larger than its cell, picked and approved.
    for (id, x, colour) in [("A01", 0u32, GREEN), ("A02", 32, BLUE)] {
        let pic = d.path().join(format!("{id}.png"));
        fs::write(&pic, figure(128, colour).png()).unwrap();
        let c = pose::add_candidate(
            &run,
            id,
            &pic,
            &pose::Made {
                model: "amodel",
                credits: 2,
                outline: None,
                prompt: "Redraw @orig.",
                refs: vec!["orig".into()],
            },
        )
        .unwrap();
        let frame = pose::frame_path(&run, id);
        fs::create_dir_all(frame.parent().unwrap()).unwrap();
        fs::write(
            &frame,
            json!({
                "paste": {
                    "sheet": sheets.join("sheet-01.out.png"),
                    "rect": [x, 0, 32, 32],
                    "grid": [64, 32],
                },
                "size": [32, 32],
            })
            .to_string(),
        )
        .unwrap();
        pose::approve(&run, id, Some(&c.sha256)).unwrap();
    }
    #[derive(clap::Parser)]
    struct Cli {
        #[command(flatten)]
        a: crate::theme_generate::GenerateArgs,
    }
    let mut a = <Cli as clap::Parser>::parse_from([
        "gp",
        game.to_str().unwrap(),
        "--style",
        THEME,
        "--enhance",
        "--silhouette",
    ])
    .a;
    a.theme = Some(theme.clone());
    a.sheets = Some(sheets.clone());
    fs::write(
        crate::theme_generate::enhance_args_path(&run),
        serde_json::to_string(&a).unwrap(),
    )
    .unwrap();

    // The source folder's element records.
    let src = game.join("themes").join(format!("{THEME}-src"));
    fs::create_dir_all(element::dir(&src)).unwrap();
    record(
        &src,
        "thing",
        &figure(256, BLUE),
        "art/obj/thing.png",
        "pic sprite-thing-08",
    );
    record(
        &src,
        "tiny",
        &figure(16, BLUE),
        "art/obj/tiny.png",
        "pic sprite-tiny-09",
    );
    record(
        &src,
        "wall",
        &figure(256, BLUE),
        "pieces/wall.png",
        "stage_piece wall",
    );
    let out = d.path().join("refit-out");
    World {
        _d: d,
        paths,
        run,
        theme,
        src,
        out,
    }
}

fn asked<'a>(w: &'a World, out: &'a Path, scale: u32, dry_run: bool) -> Refit<'a> {
    Refit {
        game: GAME,
        theme: THEME,
        scale,
        out,
        run: None,
        theme_dir: None,
        src: Some(&w.src),
        only: &[],
        dry_run,
    }
}

/// The `pic` line of `name` in a theme's art.txt.
fn pic_line(theme: &Path, name: &str) -> String {
    let art = fs::read_to_string(theme.join("theme/art.txt")).unwrap();
    art.lines()
        .find(|l| l.starts_with(&format!("pic {name} ")))
        .unwrap_or_else(|| panic!("no pic line for {name}:\n{art}"))
        .to_owned()
}

/// GitHub issue 228: each approved pose's picked picture is fitted into
/// the new folder at the scale under its own colour bank, with the file
/// names and `pic` lines the theme has; an element record whose kept
/// result is large enough is built again at the scale; everything else
/// is carried over; the list says which is which; and the run, the theme
/// and its source folder are byte for byte as they were.
#[test]
fn approved_poses_are_fitted_at_the_scale_under_their_banks_and_nothing_read_changes() {
    let w = world();
    let before = (snapshot(&w.run), snapshot(&w.theme), snapshot(&w.src));
    let o = run(&w.paths, &asked(&w, &w.out, 4, false)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(snapshot(&w.run), before.0, "the run changed");
    assert_eq!(snapshot(&w.theme), before.1, "the theme changed");
    assert_eq!(snapshot(&w.src), before.2, "the source folder changed");

    let art = fs::read_to_string(w.out.join("theme/art.txt")).unwrap();
    assert!(art.lines().any(|l| l == "scale 4"), "{art}");
    assert!(
        art.lines().any(|l| l == "stage 2 40 30 60 20 16 30"),
        "{art}"
    );
    assert!(!art.lines().any(|l| l == "scale 1"), "{art}");
    // The theme was at 1 and said nothing of the scale it is drawn at: it
    // is still drawn at 1 with no pick, and 4 is a pick.
    assert!(art.contains("scale 4\n#+ draw_scale 1\n"), "{art}");
    assert!(
        o.text.contains("art.txt gets `#+ draw_scale 1`"),
        "{}",
        o.text
    );
    for (name, file, colour) in [
        (
            "sprite-player-02@1",
            "art/sprite-player-02-bank1.png",
            GREEN,
        ),
        ("sprite-player-02@3", "art/sprite-player-02-bank3.png", BLUE),
    ] {
        assert_eq!(
            pic_line(&w.out, name),
            pic_line(&w.theme, name),
            "the line of {name} is not the theme's"
        );
        assert!(pic_line(&w.out, name).contains(file), "{art}");
        let p = Rgba::load(&w.out.join("theme").join(file)).unwrap();
        assert_eq!([p.width, p.height], [128, 128], "{name}");
        assert_eq!(p.get(30, 30), colour, "{name} is not its pose's pick");
        assert_eq!(
            p.get(63, 63),
            RED,
            "{name} lost the detail its picked picture has"
        );
    }
    assert!(
        !art.lines().any(|l| l.starts_with("pic sprite-player-02 ")),
        "a plain line was written:\n{art}"
    );
    let at = |f: &str| Rgba::load(&w.out.join("theme").join(f)).unwrap();
    assert_eq!(at("art/obj/thing.png").width, 128);
    assert_eq!(at("art/obj/thing.png").get(64, 64), BLUE);
    for f in ["art/obj/tiny.png", "art/obj/hand.png", "pieces/wall.png"] {
        assert_eq!(
            fs::read(w.out.join("theme").join(f)).unwrap(),
            fs::read(w.theme.join("theme").join(f)).unwrap(),
            "{f} was not carried over as it was"
        );
    }
    assert_eq!(
        fs::read(w.out.join("package.toml")).unwrap(),
        fs::read(w.theme.join("package.toml")).unwrap()
    );
    let sheets_line = |t: &Path| {
        fs::read_to_string(t.join("theme").join(MADE_FROM))
            .unwrap()
            .lines()
            .find(|l| l.starts_with("sheets "))
            .map(str::to_owned)
    };
    assert_eq!(sheets_line(&w.out), sheets_line(&w.theme));

    let list = fs::read_to_string(w.out.join(LIST_FILE)).unwrap();
    for line in [
        "fitted art/sprite-player-02-bank1.png 128x128",
        "fitted art/sprite-player-02-bank3.png 128x128",
        "built art/obj/thing.png 128x128 element thing",
    ] {
        assert!(list.lines().any(|l| l == line), "{line}:\n{list}");
    }
    for (start, has) in [
        ("stayed art/obj/tiny.png 32x32 ", "not large enough"),
        ("stayed art/obj/hand.png 32x32 ", "by hand"),
        ("stayed pieces/wall.png 16x16 ", "a room's piece"),
    ] {
        assert!(
            list.lines()
                .any(|l| l.starts_with(start) && l.contains(has)),
            "{start}... {has}:\n{list}"
        );
    }
    assert_eq!(o.json["fitted"], 2, "{}", o.text);
    assert_eq!(o.json["built"], 1, "{}", o.text);
    assert_eq!(o.json["stayed"], 3, "{}", o.text);
    assert_eq!(o.json["poses_fitted"], json!(["A01", "A02"]));
    assert!(pose::approved(&w.run, "A01") && pose::approved(&w.run, "A02"));
}

/// `--only` fits the poses named and leaves every other approved pose's
/// pictures as the theme has them, with why in the list; a name that is
/// no approved pose is refused with nothing written.
#[test]
fn only_the_poses_named_are_fitted_and_the_others_keep_the_themes_pictures() {
    let w = world();
    let only = ["A01".to_owned()];
    let o = run(
        &w.paths,
        &Refit {
            only: &only,
            ..asked(&w, &w.out, 4, false)
        },
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(o.json["poses_fitted"], json!(["A01"]));
    let p = Rgba::load(&w.out.join("theme/art/sprite-player-02-bank1.png")).unwrap();
    assert_eq!([p.width, p.height], [128, 128]);
    assert_eq!(
        fs::read(w.out.join("theme/art/sprite-player-02-bank3.png")).unwrap(),
        fs::read(w.theme.join("theme/art/sprite-player-02-bank3.png")).unwrap(),
        "A02's picture was not left as the theme's"
    );
    let list = fs::read_to_string(w.out.join(LIST_FILE)).unwrap();
    assert!(
        list.lines()
            .any(|l| l.starts_with("stayed art/sprite-player-02-bank3.png ")
                && l.contains("pose A02: its pose is approved and --only did not name it")),
        "{list}"
    );
    assert!(
        o.text.contains("1 approved pose --only did not name"),
        "{}",
        o.text
    );
    let none = ["Z99".to_owned()];
    let out = w.out.join("none");
    let Err(e) = run(
        &w.paths,
        &Refit {
            only: &none,
            ..asked(&w, &out, 4, false)
        },
    ) else {
        panic!("a pose the run has not was taken");
    };
    assert!(format!("{e:#}").contains("--only Z99"), "{e:#}");
    assert!(!out.exists());
}

/// A pose fitted again into the same bytes stayed because its fit wrote
/// the same picture, not because it did not write the file: a refit of a
/// refit at its own scale.
#[test]
fn a_picture_a_fit_wrote_with_the_bytes_it_had_is_said_so() {
    let w = world();
    let only = ["A01".to_owned()];
    let first = run(
        &w.paths,
        &Refit {
            only: &only,
            ..asked(&w, &w.out, 4, false)
        },
    )
    .unwrap();
    assert_eq!(first.exit, 0, "{}", first.text);
    let again = w.out.with_extension("again");
    let o = run(
        &w.paths,
        &Refit {
            only: &only,
            theme_dir: Some(&w.out),
            ..asked(&w, &again, 4, false)
        },
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let list = fs::read_to_string(again.join(LIST_FILE)).unwrap();
    assert!(
        list.lines()
            .any(|l| l.starts_with("stayed art/sprite-player-02-bank1.png ")
                && l.ends_with("pose A01: its pose was fitted and its fit wrote the same picture")),
        "{list}"
    );
    assert!(!list.contains("did not write this file"), "{list}");
}

/// A pose that is not approved has no picked picture to fit: its picture
/// stays the theme's, and the list says why.
#[test]
fn a_pose_that_is_not_approved_keeps_the_themes_picture() {
    let w = world();
    let mut r = pose::read(&w.run, "A02").unwrap();
    r.approved = false;
    pose::write(&w.run, &r).unwrap();
    let o = run(&w.paths, &asked(&w, &w.out, 4, false)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(o.json["poses_fitted"], json!(["A01"]));
    let f = "art/sprite-player-02-bank3.png";
    assert_eq!(
        fs::read(w.out.join("theme").join(f)).unwrap(),
        fs::read(w.theme.join("theme").join(f)).unwrap()
    );
    let list = fs::read_to_string(w.out.join(LIST_FILE)).unwrap();
    assert!(
        list.lines()
            .any(|l| l.starts_with(&format!("stayed {f} 32x32 "))
                && l.contains("pose A02: its pose is not approved")),
        "{list}"
    );
    assert_eq!(
        Rgba::load(&w.out.join("theme/art/sprite-player-02-bank1.png"))
            .unwrap()
            .width,
        128
    );
}

/// The folders the command reads are never the folder it writes, and a
/// folder with files in it is not written over.
#[test]
fn the_folder_is_refused_when_it_is_one_the_command_reads_or_has_files() {
    let w = world();
    let before = (snapshot(&w.run), snapshot(&w.theme), snapshot(&w.src));
    let full = w.out.join("full");
    fs::create_dir_all(&full).unwrap();
    fs::write(full.join("a.txt"), "x").unwrap();
    for (out, scale, says) in [
        (w.theme.clone(), 4, "approvals"),
        (
            w.theme.join("theme").join("big"),
            4,
            "inside the theme's folder",
        ),
        (w.run.join("big"), 4, "inside the run folder"),
        (
            w.run.parent().unwrap().to_owned(),
            4,
            "inside the run folder",
        ),
        (w.src.join("big"), 4, "inside the theme's source folder"),
        (full.clone(), 4, "has files in it"),
        (w.out.join("new"), 0, "a scale is 1 to"),
        (w.out.join("new"), 17, "a scale is 1 to"),
    ] {
        let o = run(&w.paths, &asked(&w, &out, scale, false)).unwrap();
        assert_eq!(o.exit, 1, "{}: {}", out.display(), o.text);
        assert!(o.text.starts_with("Nothing was written"), "{}", o.text);
        assert!(o.text.contains(says), "{says}: {}", o.text);
        assert_eq!(o.json["written"], false);
    }
    assert!(!w.out.join("new").exists());
    assert_eq!(snapshot(&full).len(), 1);
    assert_eq!(snapshot(&w.run), before.0);
    assert_eq!(snapshot(&w.theme), before.1);
    assert_eq!(snapshot(&w.src), before.2);
    // A run that is not there is an error, with nothing written.
    let Err(e) = run(
        &w.paths,
        &Refit {
            theme: "nolook",
            ..asked(&w, &w.out.join("new"), 4, false)
        },
    ) else {
        panic!("a theme with no run was taken");
    };
    assert!(format!("{e:#}").contains("no run of that theme"), "{e:#}");
}

/// --dry-run lists the poses with their banks and the records, and writes
/// nothing anywhere.
#[test]
fn a_dry_run_lists_the_poses_and_records_and_writes_nothing() {
    let w = world();
    let home = w.paths.home.clone();
    let before = (snapshot(&home), snapshot(&w.src));
    let o = run(&w.paths, &asked(&w, &w.out, 4, true)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(!w.out.exists(), "the dry run made the folder");
    assert_eq!(snapshot(&home), before.0, "the home changed");
    assert_eq!(snapshot(&w.src), before.1);
    for line in [
        "2 approved poses to fit at scale 4",
        "its cell is colour bank 1's",
        "its cell is colour bank 3's",
        "1 element record would be built again at scale 4 (thing)",
        "dry run: nothing written",
    ] {
        assert!(o.text.contains(line), "{line}:\n{}", o.text);
    }
    assert_eq!(o.json["dry_run"], true);
    assert_eq!(o.json["written"], false);
    assert_eq!(o.json["poses"].as_array().unwrap().len(), 2);
}

/// A record's sizes grow by the scales' ratio, and a record gp can't make
/// at another size says why.
#[test]
fn a_records_sizes_grow_by_the_ratio_or_it_says_why_not() {
    let w = world();
    let (records, problems) = element::read_all(&w.src);
    assert!(problems.is_empty(), "{problems:?}");
    let by = |id: &str| records.iter().find(|r| r.id == id).unwrap();
    let big = scaled(by("thing"), 2, 8).unwrap();
    assert_eq!(big.outputs[0].size, [128, 128]);
    assert!(
        big.steps
            .iter()
            .any(|s| matches!(s, Step::Scale { size, .. } if *size == [128, 128]))
    );
    let e = scaled(by("thing"), 3, 8).unwrap_err();
    assert!(e.contains("no whole number"), "{e}");
    let e = scaled(by("wall"), 1, 4).unwrap_err();
    assert!(
        e.contains("a room's pieces keep the rooms' own scale"),
        "{e}"
    );
    assert!(sprite_line("#+ with sprite-a-01"));
    assert!(sprite_line("timed sprite-a-01 0 2"));
    assert!(!sprite_line("#+ room_fill 3"));
}

/// GitHub issue 228: an approval into a theme drawn at more pixels a game
/// pixel than the pose's sheet fits from a larger copy of that sheet, so
/// the picture keeps the detail of its pick; the theme's record names the
/// run's sheets all the same, and a sheet at the theme's scale has no copy.
#[test]
fn an_approval_at_a_larger_scale_fits_from_a_larger_sheet() {
    let w = world();
    let a = asked(&w, &w.out, 4, false);
    let p = places(&w.paths, &a).unwrap();
    let big = w.out.join("big");
    copy_tree(&w.theme, &big).unwrap();
    let art = big.join("theme").join("art.txt");
    fs::write(&art, with_scale(&fs::read_to_string(&art).unwrap(), 4)).unwrap();
    assert_eq!(theme_scale(&big), Some(4));
    let sha = pose::read(&w.run, "A01").unwrap().picked;
    let pick = pose::picture(&w.run, "A01", &sha);
    let was = snapshot(&w.run);

    // The sheet is drawn at 1, the theme at 1: the run's own sheets do.
    assert!(sheets_at_scale(&w.run, "A01", &pick, 1).unwrap().is_none());

    let d = sheets_at_scale(&w.run, "A01", &pick, 4).unwrap().unwrap();
    let sheets = d.path().join("sheets");
    let m = Manifest::load(&sheets).unwrap();
    assert_eq!((m.sheets[0].scale, m.sheets[0].size), (4, [256, 128]));
    let line = fs::read_to_string(big.join("theme").join(MADE_FROM))
        .unwrap()
        .lines()
        .find(|l| l.starts_with("sheets "))
        .map(str::to_owned);
    crate::theme_fit_large::fit_large(
        &p.game,
        &sheets,
        &big,
        None,
        None,
        crate::theme_fit_large::FitBy::default(),
        Some(1),
        &["A01".to_owned()],
        None,
        None,
        None,
        &w.paths,
    )
    .unwrap();
    after_fit_at_scale(&w.run, &sheets, &big.join("theme"), line.as_deref());
    let pic = Rgba::load(&big.join("theme/art/sprite-player-02-bank1.png")).unwrap();
    assert_eq!([pic.width, pic.height], [128, 128]);
    assert_eq!(pic.get(30, 30), GREEN);
    assert_eq!(pic.get(63, 63), RED, "the detail of the pick is lost");
    let made = fs::read_to_string(big.join("theme").join(MADE_FROM)).unwrap();
    let sheets_line = made.lines().find(|l| l.starts_with("sheets ")).unwrap();
    assert!(
        !sheets_line.contains(&d.path().display().to_string()),
        "the record names the temporary sheets: {sheets_line}"
    );
    // The run is as it was but for the make-again list the fit keeps.
    let mut now = snapshot(&w.run);
    now.retain(|f, _| !f.ends_with(crate::theme_fit_large::MAKE_AGAIN));
    let mut was = was;
    was.retain(|f, _| !f.ends_with(crate::theme_fit_large::MAKE_AGAIN));
    assert_eq!(now, was, "the run changed");
}

/// The scale a theme is drawn at when none is picked goes through a refit
/// so the page shows the theme as it did: a line no larger than the new
/// scale stays, one larger goes, and a theme with no line made larger gets
/// one saying the scale it had.
#[test]
fn a_refit_keeps_the_scale_the_theme_is_drawn_at_with_no_pick() {
    let at = |art: &str, scale| with_scale(art, scale);
    let plain = "gp-art 1\nscale 4\npic a b.png 16 16 0 0\n";
    // Larger: the scale it had, under the scale line.
    assert_eq!(
        at(plain, 8),
        "gp-art 1\nscale 8\n#+ draw_scale 4\npic a b.png 16 16 0 0\n"
    );
    // The same scale, or smaller: no line.
    assert_eq!(at(plain, 4), plain);
    assert_eq!(at(plain, 2), "gp-art 1\nscale 2\npic a b.png 16 16 0 0\n");
    // A line of the theme's own stays where it is while it fits.
    let said = "gp-art 1\nscale 8\npic a b.png 16 16 0 0\n#+ draw_scale 4\n";
    assert_eq!(at(said, 8), said);
    assert_eq!(
        at(said, 16),
        "gp-art 1\nscale 16\npic a b.png 16 16 0 0\n#+ draw_scale 4\n"
    );
    assert_eq!(
        at(said, 4),
        "gp-art 1\nscale 4\npic a b.png 16 16 0 0\n#+ draw_scale 4\n"
    );
    // Over the new scale it goes.
    assert_eq!(at(said, 2), "gp-art 1\nscale 2\npic a b.png 16 16 0 0\n");
    // A theme that said no scale gets the scale line alone.
    assert_eq!(
        at("gp-art 1\npic a b.png 16 16 0 0\n", 4),
        "gp-art 1\nscale 4\npic a b.png 16 16 0 0\n"
    );
}

/// GitHub issue 239. A pose's picture a script wrote under the fit's own
/// file name and named `placed`, with no `cell` line, is fitted from the
/// approved pose's pick, and the record then has the pose's `cell` line
/// and no `placed` one for it. A picture the theme draws from a file of
/// its own stays, and the list and the text say which pose's fit left
/// it, and why.
#[test]
fn a_recolour_under_the_fits_file_is_fitted_and_a_picture_of_the_themes_own_is_said() {
    let w = world();
    let tdir = w.theme.join("theme");
    let rec = tdir.join(MADE_FROM);
    let made = fs::read_to_string(&rec).unwrap();
    let made: String = made
        .lines()
        .filter(|l| !l.starts_with("cell ") && !l.starts_with("fit "))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&rec, format!("{made}placed sprite-player-02@1\n")).unwrap();
    // A02's picture is drawn from a file of the theme's own, and the fit's
    // file for it is gone (one left in the theme would be written again as
    // a file only, a part the theme draws through another picture).
    fs::remove_file(tdir.join("art/sprite-player-02-bank3.png")).unwrap();
    let art = fs::read_to_string(tdir.join("art.txt"))
        .unwrap()
        .replace("art/sprite-player-02-bank3.png", "art/obj/own-bank3.png");
    fs::write(tdir.join("art.txt"), art).unwrap();
    fs::write(
        tdir.join("art/obj/own-bank3.png"),
        figure(32, [90, 90, 90, 255]).png(),
    )
    .unwrap();

    let o = run(&w.paths, &asked(&w, &w.out, 4, false)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let p = Rgba::load(&w.out.join("theme/art/sprite-player-02-bank1.png")).unwrap();
    assert_eq!(p.get(30, 30), GREEN, "the recolour stayed:\n{}", o.text);
    let rec = fs::read_to_string(w.out.join("theme").join(MADE_FROM)).unwrap();
    assert!(
        rec.lines()
            .any(|l| l.starts_with("cell sheet-01 A01 sprite-player-02@1")),
        "{rec}"
    );
    assert!(
        !rec.lines()
            .any(|l| l.starts_with("placed") && l.contains("sprite-player-02@1")),
        "{rec}"
    );

    assert_eq!(
        fs::read(w.out.join("theme/art/obj/own-bank3.png")).unwrap(),
        fs::read(tdir.join("art/obj/own-bank3.png")).unwrap()
    );
    let list = fs::read_to_string(w.out.join(LIST_FILE)).unwrap();
    assert!(
        list.lines().any(|l| l.starts_with("stayed art/obj/own-bank3.png ")
            && l.contains("pose A02: its pose was fitted and its fit did not write this file: art.txt draws it from art/obj/own-bank3.png")),
        "{list}"
    );
    assert!(
        o.text
            .contains("warning: 1 picture of the poses fitted not written by their fit")
            && o.text
                .contains("  A02 sprite-player-02@3: art.txt draws it from art/obj/own-bank3.png"),
        "{}",
        o.text
    );
    assert_eq!(o.json["not_written"][0]["cell"], "A02", "{}", o.json);
}

/// GitHub issue 231. A pose drawn whole (no parts) whose picture the theme
/// draws from a file of its own, as a ported game's theme draws its tap's
/// sprite-tap-09 from art/obj/tap-09.png: a fit with --only, as an
/// approval runs it, keeps the theme's `pic` line and file and says the
/// picture was not written and why, as a part's fit does. The fit's own
/// file, left by an earlier fit and drawn by no line, is written again as
/// a file only, and the picture is still said not written: the game draws
/// the theme's own file there.
#[test]
fn a_whole_pictures_fit_keeps_the_themes_own_file_and_line() {
    let w = world();
    let game = w._d.path().join("games").join(GAME);
    let sheets = w.run.join("sheets");
    let mpath = sheets.join(SHEETS_FILE);
    let mut m: Manifest = serde_json::from_str(&fs::read_to_string(&mpath).unwrap()).unwrap();
    let mut whole = m.sheets[0].cells[0].clone();
    whole.cell = "A03".into();
    whole.parts.clear();
    whole.frames = vec![0];
    whole.pictures = vec![vec!["sprite-thing-08".into()]];
    m.sheets[0].cells.push(whole);
    fs::write(&mpath, serde_json::to_string(&m).unwrap()).unwrap();
    let tdir = w.theme.join("theme");
    let fit = |tdir: &Path| {
        crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            tdir.parent().unwrap(),
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &["A03".to_owned()],
            None,
            None,
            None,
            &w.paths,
        )
        .unwrap()
    };
    let art_before = fs::read_to_string(tdir.join("art.txt")).unwrap();
    let own = fs::read(tdir.join("art/obj/thing.png")).unwrap();
    let o = fit(&tdir);
    assert_eq!(o.exit, 0, "{}", o.text);
    let art = fs::read_to_string(tdir.join("art.txt")).unwrap();
    assert!(
        art.lines()
            .any(|l| l == "pic sprite-thing-08 art/obj/thing.png 32 32 0 0"),
        "{art}"
    );
    assert!(!art.contains("art/sprite-thing-08.png"), "{art}");
    assert_eq!(art, art_before);
    assert_eq!(fs::read(tdir.join("art/obj/thing.png")).unwrap(), own);
    assert!(!tdir.join("art/sprite-thing-08.png").exists());
    assert_eq!(o.json["not_written"][0]["cell"], "A03", "{}", o.json);
    assert_eq!(o.json["not_written"][0]["picture"], "sprite-thing-08");
    let why = o.json["not_written"][0]["why"].as_str().unwrap();
    assert!(
        why.contains("art.txt draws it from art/obj/thing.png, a file of the theme's own")
            && why.contains("changes nothing the game draws there"),
        "{why}"
    );
    let rec = fs::read_to_string(tdir.join(MADE_FROM)).unwrap();
    assert!(
        !rec.lines().any(|l| l.starts_with("cell sheet-01 A03")),
        "{rec}"
    );

    // The fit's own file, there and drawn by no line, is written again.
    let mut stale = Rgba::new(32, 32);
    stale.pixels.fill([1, 2, 3, 255]);
    fs::write(tdir.join("art/sprite-thing-08.png"), stale.png()).unwrap();
    let o = fit(&tdir);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(
        fs::read_to_string(tdir.join("art.txt")).unwrap(),
        art_before
    );
    assert_ne!(
        Rgba::load(&tdir.join("art/sprite-thing-08.png"))
            .unwrap()
            .get(0, 0),
        [1, 2, 3, 255]
    );
    assert_eq!(
        o.json["not_written"][0]["picture"], "sprite-thing-08",
        "{}",
        o.json
    );
}

/// GitHub issue 317: the fit asks a cell's enhance record whether the cell
/// holds a pasted picture. A run read from a games checkout has none, and
/// every cell a refit fits is one it pasted, so the sheets it fits from
/// get a record either way: the run's own, or an empty one.
#[test]
fn a_pasted_cell_has_an_enhance_record_with_or_without_the_run_s() {
    let d = tempfile::tempdir().unwrap();
    let to = d.path().join("R01.enhanced.json");
    pasted_record(&d.path().join("none.json"), &to).unwrap();
    assert_eq!(fs::read_to_string(&to).unwrap(), "{}\n");
    let from = d.path().join("run.json");
    fs::write(&from, "{\"character\":[\"a.png\"]}").unwrap();
    pasted_record(&from, &to).unwrap();
    assert_eq!(
        fs::read_to_string(&to).unwrap(),
        "{\"character\":[\"a.png\"]}"
    );
}

/// GitHub issue 317, end to end: a home that never ran the theme has only
/// the run its source folder keeps (`THEME-src/pose-run`: the run's
/// committed text and the picked pictures, no sheet picture and no side
/// file beside a cell). A refit from that run alone writes the pictures a
/// refit from the home's whole run writes, byte for byte.
#[test]
fn a_run_kept_in_the_source_folder_alone_fits_the_same_pictures() {
    let w = world();
    // As an enhance run leaves a home: a record beside each cell it pasted.
    // The theme clears a box of the player's sprite, which a sheet's
    // drawing is cut by and a pasted cell is not.
    fs::create_dir_all(w.run.join("sheets/cells")).unwrap();
    for id in ["A01", "A02"] {
        fs::write(w.run.join(format!("sheets/cells/{id}.enhanced.json")), "{}").unwrap();
    }
    let art = w.theme.join("theme/art.txt");
    let clear: Vec<String> = (1..16).map(|p| format!("{p}=-")).collect();
    let text = fs::read_to_string(&art).unwrap();
    fs::write(
        &art,
        format!(
            "{text}#+ recolor sprite-player-02 box=8,8,23,23 {}\n",
            clear.join(" ")
        ),
    )
    .unwrap();
    let whole = run(&w.paths, &asked(&w, &w.out, 4, false)).unwrap();
    assert_eq!(whole.exit, 0, "{}", whole.text);
    let uncut = Rgba::load(&w.out.join("theme/art/sprite-player-02-bank1.png")).unwrap();
    assert_eq!(
        uncut.get(63, 63),
        RED,
        "the home's run fitted a cut picture"
    );

    let kept = pose::source_run(&w.src);
    let all = files_below(&w.run);
    let mut copied = Vec::new();
    for f in &all {
        let picture = f.ends_with(".png") && !f.starts_with("sheets/");
        if pose::committed(f) || picture {
            let to = kept.join(f);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(w.run.join(f), &to).unwrap();
            copied.push(f.clone());
        }
    }
    assert!(
        copied.iter().any(|f| f.ends_with("A01.toml"))
            && !copied
                .iter()
                .any(|f| f.starts_with("sheets/") && f.ends_with(".png")),
        "the kept run isn't the committed one: {copied:?} of {all:?}"
    );
    fs::remove_dir_all(&w.run).unwrap();

    let out = w._d.path().join("refit-out-kept");
    let mut ask = asked(&w, &out, 4, false);
    ask.theme_dir = Some(&w.theme);
    let alone = run(&w.paths, &ask).unwrap();
    assert_eq!(alone.exit, 0, "{}", alone.text);
    assert_eq!(
        alone.json["poses_fitted"],
        json!(["A01", "A02"]),
        "{}",
        alone.text
    );
    assert_eq!(
        snapshot(&out.join("theme")),
        snapshot(&w.out.join("theme")),
        "the source folder's run alone fitted other pictures:\n{}",
        alone.text
    );
}
