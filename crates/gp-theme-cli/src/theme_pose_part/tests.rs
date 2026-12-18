use std::fs;
use std::path::{Path, PathBuf};

use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use super::{Ask, plan, run, theme_boxes, write};
use crate::theme_generate::{Sending, cut_rules_for, part_of, part_rules, sent_pictures};
use crate::theme_pose_refs as refs;

const SPRITE: &str = "sprite-host_part-03";
const BOXES: [[u32; 4]; 2] = [[0, 13, 7, 20], [12, 24, 31, 31]];

fn cell(id: &str, picture: &str, x: u32) -> Value {
    json!({
        "cell": id, "slot": "entity.lever", "label": "lever",
        "frames": [1], "frame_names": ["09"],
        "rect": [x, 0, 128, 128], "body": [x, 0, 128, 128], "size": [32, 32],
        "anchor": "top left", "baseline": 128, "pose": "the lever pulled down",
        "pictures": [[picture]],
    })
}

/// A made-up run with work in it and the theme its pieces are cut
/// through. A01 is a figure whose second part holds the lever, with a
/// record and a candidate; B01 is a lever's own picture, approved. The
/// theme hides the lever's two boxes of the figure's part and one box of
/// another sprite, and lays its own lever over the part.
fn made_up() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let run = d.path().join("run");
    fs::create_dir_all(run.join("sheets")).unwrap();
    let mut a01 = cell("A01", "sprite-host-01", 0);
    a01.as_object_mut().unwrap().remove("pictures");
    a01["size"] = json!([64, 32]);
    a01["frames"] = json!([]);
    a01["parts"] = json!([
        {"picture": "sprite-host-01", "at": [0, 0]},
        {"picture": SPRITE, "at": [32, 0]},
    ]);
    let sheets = json!({
        "format": "gp-sheets 1", "game": "agame", "style": null, "key": "#FF00FF",
        "refs": [], "pictures": [], "code": [],
        "sheets": [
            {"id": "sheet-01", "image": "sheet-01.png", "size": [512, 128], "scale": 4,
             "model": "m", "prompts": {}, "out": "sheet-01.out.png", "refs": [],
             "cells": [a01]},
            {"id": "sheet-02", "image": "sheet-02.png", "size": [512, 128], "scale": 4,
             "model": "m", "prompts": {}, "out": "sheet-02.out.png", "refs": [],
             "cells": [cell("B01", "sprite-lever-09", 0)]},
        ],
    });
    fs::write(
        run.join("sheets/sheets.json"),
        serde_json::to_string_pretty(&sheets).unwrap(),
    )
    .unwrap();
    fs::write(run.join("sheets/sheet-02.png"), b"an empty grid").unwrap();
    for (c, approved) in [("A01", false), ("B01", true)] {
        pose::write(
            &run,
            &pose::Record {
                cell: c.into(),
                approved,
                picked: "abc".into(),
                ..pose::Record::default()
            },
        )
        .unwrap();
        let orig = pose::original_path(&run, c);
        fs::create_dir_all(orig.parent().unwrap()).unwrap();
        fs::write(orig, b"an original").unwrap();
    }
    let theme = d.path().join("atheme");
    fs::create_dir_all(theme.join("theme/art/obj")).unwrap();
    fs::write(
        theme.join("theme/art.txt"),
        format!(
            "gp-art 1\nscale 4\npic stage room.png 512 480 0 0\n\
             # fit-cut recolor {SPRITE} box=0,13,7,20 1=- 2=- 3=-\n\
             # fit-cut recolor {SPRITE} box=12,24,31,31 1=- 2=- 3=-\n\
             # fit-cut recolor sprite-host-06 box=11,11,16,17 1=-\n\
             also {SPRITE} art/obj/lever-03.png 32 32 0 0\n"
        ),
    )
    .unwrap();
    fs::write(
        theme.join("theme/art/obj/lever-03.png"),
        b"the theme's lever",
    )
    .unwrap();
    (d, run, theme)
}

fn ask<'a>(boxes: &'a [String]) -> Ask<'a> {
    Ask {
        sprite: SPRITE,
        like: "B01",
        boxes,
        label: Some("lever, pulled"),
        pose: Some("the lever pulled down by a hand"),
    }
}

/// Every file under a folder with its bytes.
fn files(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                todo.push(e.path());
            } else {
                out.insert(e.path(), fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

fn sheets_of(run: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(run.join("sheets/sheets.json")).unwrap()).unwrap()
}

/// The new cell, as the generate step reads it.
fn part_cell(run: &Path, name: &str) -> crate::theme_generate::Cell {
    let v = sheets_of(run);
    let c = v["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["cells"].as_array().unwrap())
        .find(|c| c["cell"] == name)
        .unwrap()
        .clone();
    serde_json::from_value(c).unwrap()
}

#[test]
fn without_write_it_says_the_cell_and_writes_nothing() {
    let (_d, run, theme) = made_up();
    let before = files(&run);
    let out = run_text(&run, &theme, &[], false);
    assert!(
        out.contains("one new cell, C01, in the new sheet sheet-03"),
        "{out}"
    );
    assert!(out.contains("0,13,7,20 and 12,24,31,31"), "{out}");
    assert!(
        out.contains("the boxes of the theme's cut rules for it"),
        "{out}"
    );
    assert!(out.contains("Nothing was written"), "{out}");
    assert_eq!(files(&run), before);
}

fn run_text(run_dir: &Path, theme: &Path, boxes: &[String], write_it: bool) -> String {
    run(run_dir, theme, &ask(boxes), write_it).unwrap().text
}

#[test]
fn the_cell_is_added_in_a_sheet_of_its_own_and_every_other_cell_keeps_its_name_and_work() {
    let (_d, run, theme) = made_up();
    let before = files(&run);
    let was = sheets_of(&run);
    let out = run_text(&run, &theme, &[], true);
    assert!(out.contains("Written"), "{out}");
    let now = sheets_of(&run);
    // The sheets that were there are as they were, cell for cell.
    assert_eq!(now["sheets"][0], was["sheets"][0]);
    assert_eq!(now["sheets"][1], was["sheets"][1]);
    assert_eq!(now["sheets"].as_array().unwrap().len(), 3);
    let s = &now["sheets"][2];
    assert_eq!(s["id"], "sheet-03");
    assert_eq!(s["image"], "sheet-03.png");
    assert_eq!(s["out"], "sheet-03.out.png");
    assert_eq!(s["scale"], 4);
    let c = &s["cells"][0];
    assert_eq!(s["cells"].as_array().unwrap().len(), 1);
    assert_eq!(c["cell"], "C01");
    assert_eq!(c["pictures"], json!([[SPRITE]]));
    assert_eq!(c["only"], json!(BOXES));
    assert_eq!(c["slot"], "entity.lever");
    assert_eq!(c["size"], json!([32, 32]));
    assert_eq!(c["rect"], was["sheets"][1]["cells"][0]["rect"]);
    assert_eq!(c["frames"], json!([]));
    assert_eq!(c["frame_names"], json!(["03"]));
    assert_eq!(c["label"], "lever, pulled");
    assert_eq!(c["pose"], "the lever pulled down by a hand");
    // Only the sheets' file changed and the new sheet's grid came.
    let after = files(&run);
    for (f, bytes) in &before {
        if !f.ends_with("sheets.json") {
            assert_eq!(after.get(f), Some(bytes), "{}", f.display());
        }
    }
    let new: Vec<_> = after.keys().filter(|f| !before.contains_key(*f)).collect();
    assert_eq!(new, [&run.join("sheets/sheet-03.png")]);
    assert!(pose::approved(&run, "B01"));
    // Both readers of the sheets take the new cell.
    crate::theme_sheet::Manifest::load(&run.join("sheets")).unwrap();
    assert_eq!(part_cell(&run, "C01").only, BOXES);
    assert!(crate::theme_pose_editor::is_part(&run, "C01"));
    assert!(!crate::theme_pose_editor::is_part(&run, "B01"));
    // A second run finds the cell and changes nothing.
    let again = files(&run);
    let out = run_text(&run, &theme, &[], true);
    assert!(out.contains("nothing to do. C01 is the cell"), "{out}");
    assert_eq!(files(&run), again);
}

#[test]
fn the_boxes_are_the_themes_own_unless_given_and_a_bad_ask_is_refused() {
    let (_d, run, theme) = made_up();
    assert_eq!(theme_boxes(&theme, SPRITE), BOXES);
    assert_eq!(theme_boxes(&theme, "sprite-host-06"), [[11, 11, 16, 17]]);
    let given = ["1,2,3,4".to_owned()];
    let p = plan(&run, &theme, &ask(&given)).unwrap();
    assert_eq!(p.boxes, [[1, 2, 3, 4]]);
    assert_eq!(p.boxes_from, "given with --box");
    let err = |a: &Ask| format!("{:#}", plan(&run, &theme, a).unwrap_err());
    // A sprite the theme has no cut rule for, with no box given.
    let e = err(&Ask {
        sprite: "sprite-host-01",
        ..ask(&[])
    });
    assert!(
        e.contains("has no cut rule for it") && e.contains("--box"),
        "{e}"
    );
    // A box past the picture, and one that is no box.
    let past = ["0,0,32,8".to_owned()];
    let e = err(&ask(&past));
    assert!(
        e.contains("both corners inside the picture, which is 32 by 32"),
        "{e}"
    );
    let short = ["0,0,8".to_owned()];
    assert!(err(&ask(&short)).contains("four whole numbers"));
    // A cell to copy that is a figure of parts, or is not there.
    let e = err(&Ask {
        like: "A01",
        ..ask(&[])
    });
    assert!(e.contains("a figure of several pictures"), "{e}");
    let e = err(&Ask {
        like: "Z09",
        ..ask(&[])
    });
    assert!(e.contains("has no cell of that name"), "{e}");
    let e = err(&Ask {
        sprite: "sprite-host_part-03@2",
        ..ask(&[])
    });
    assert!(e.contains("with no colour bank"), "{e}");
    // A plan writes nothing.
    assert!(!run.join("sheets/sheet-03.png").exists());
    write(&run, &plan(&run, &theme, &ask(&[])).unwrap()).unwrap();
    assert!(run.join("sheets/sheet-03.png").is_file());
}

/// A recolor line's name, box and whether it hides every pen.
fn rule(l: &str) -> Option<(String, [u32; 4], bool)> {
    let mut w = l.strip_prefix("#+ recolor ")?.split_whitespace();
    let name = w.next()?.to_owned();
    let b: Vec<u32> = w
        .next()?
        .strip_prefix("box=")?
        .split(',')
        .map(|n| n.parse().unwrap())
        .collect();
    let pens: Vec<&str> = w.collect();
    let all = (1..16).all(|p| pens.contains(&format!("{p}=-").as_str()));
    Some((name, [b[0], b[1], b[2], b[3]], all))
}

/// A stand-in for `gp theme look piece` that follows the cut rules it is
/// given: each part a 32 by 32 picture with every pixel drawn, each in a
/// colour of its place, and a rule's box of a part's picture cleared to
/// the flat magenta.
fn stand_in(ask: &refs::Ask) -> Result<Rgba, String> {
    let k = ask.scale.unwrap_or(4);
    let rules: Vec<(String, [u32; 4], bool)> = ask
        .rules
        .and_then(|t| fs::read_to_string(t.join("theme").join("art.txt")).ok())
        .unwrap_or_default()
        .lines()
        .filter_map(rule)
        .collect();
    let name = ask.parts[0].split('@').next().unwrap_or_default();
    let mut img = Rgba::new(32 * k, 32 * k);
    for y in 0..32 * k {
        for x in 0..32 * k {
            let (gx, gy) = (x / k, y / k);
            let hidden = rules
                .iter()
                .any(|(n, b, _)| n == name && gx >= b[0] && gx <= b[2] && gy >= b[1] && gy <= b[3]);
            let px = if hidden {
                [255, 0, 255, 255]
            } else {
                [40, 100 + gx as u8, 100 + gy as u8, 255]
            };
            img.set(x, y, px);
        }
    }
    Ok(img)
}

fn in_boxes(x: u32, y: u32) -> bool {
    BOXES
        .iter()
        .any(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3])
}

#[test]
fn the_rules_of_a_part_hide_every_pixel_outside_its_boxes_and_none_inside() {
    let lines = part_rules(SPRITE, &BOXES, [32, 32]);
    let rules: Vec<_> = lines.iter().map(|l| rule(l).unwrap()).collect();
    for (name, b, all) in &rules {
        assert_eq!(name, SPRITE);
        assert!(all, "a rule hides every pen");
        assert!(b[0] <= b[2] && b[1] <= b[3] && b[2] < 32 && b[3] < 32);
    }
    for y in 0..32 {
        for x in 0..32 {
            let hidden = rules
                .iter()
                .filter(|(_, b, _)| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3])
                .count();
            assert_eq!(hidden, usize::from(!in_boxes(x, y)), "at {x},{y}");
        }
    }
    // A part that is the whole picture has no rule.
    assert!(part_rules(SPRITE, &[[0, 0, 31, 31]], [32, 32]).is_empty());
}

#[test]
fn a_parts_view_leaves_out_the_themes_rules_for_its_sprite_and_hides_the_rest_of_it() {
    let (d, run, theme) = made_up();
    write(&run, &plan(&run, &theme, &ask(&[])).unwrap()).unwrap();
    let c = part_cell(&run, "C01");
    let part = part_of(&c).unwrap();
    assert_eq!(part, (SPRITE, &BOXES[..], [32, 32]));
    assert!(part_of(&part_cell(&run, "B01")).is_none());
    let scratch = d.path().join("scratch");
    fs::create_dir_all(&scratch).unwrap();
    let view = cut_rules_for(&theme, &scratch, Some(part)).unwrap();
    let art = fs::read_to_string(view.0.join("theme/art.txt")).unwrap();
    // The theme's rules that hide the lever are gone, another sprite's
    // stays, and no line draws the theme's own lever.
    assert!(!art.contains("box=0,13,7,20 1=- 2=- 3=-\n"), "{art}");
    assert!(
        art.contains("#+ recolor sprite-host-06 box=11,11,16,17 1=-"),
        "{art}"
    );
    assert!(!art.contains("also ") && !art.contains("pic "), "{art}");
    assert!(art.starts_with("gp-art 1\nscale 4\n"), "{art}");
    // Drawn through the view, the piece has the boxes' pixels only.
    let parts = [format!("{SPRITE}@0,0")];
    let raw = stand_in(&refs::Ask {
        parts: &parts,
        least: None,
        scale: Some(1),
        sheet: None,
        rules: Some(&view.0),
    })
    .unwrap();
    for y in 0..32 {
        for x in 0..32 {
            let drawn = raw.pixels[(y * 32 + x) as usize] != [255, 0, 255, 255];
            assert_eq!(drawn, in_boxes(x, y), "at {x},{y}");
        }
    }
    // The theme's own view of the sprite is the opposite: the boxes gone.
    let whole = crate::theme_generate::cut_rules_only(&theme, &scratch).unwrap();
    let raw = stand_in(&refs::Ask {
        parts: &parts,
        least: None,
        scale: Some(1),
        sheet: None,
        rules: Some(&whole.0),
    })
    .unwrap();
    assert_eq!(raw.pixels[13 * 32], [255, 0, 255, 255]);
    assert_ne!(raw.pixels[0], [255, 0, 255, 255]);
}

#[test]
fn a_parts_original_is_made_again_and_proved_by_hash_from_the_line_that_made_it() {
    let (d, run, theme) = made_up();
    write(&run, &plan(&run, &theme, &ask(&[])).unwrap()).unwrap();
    let c = part_cell(&run, "C01");
    let scratch = d.path().join("scratch");
    fs::create_dir_all(&scratch).unwrap();
    // What a call does for the cell: its piece drawn through its view,
    // and the view's lines kept with the pair's hashes.
    let view = cut_rules_for(&theme, &scratch, part_of(&c)).unwrap();
    let lines: Vec<String> = fs::read_to_string(view.0.join("theme/art.txt"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    let parts = crate::theme_generate::piece_parts(&c, &std::collections::BTreeSet::new());
    assert_eq!(parts, [format!("{SPRITE}@0,0")]);
    let raw = stand_in(&refs::Ask {
        parts: &parts,
        least: None,
        scale: Some(4),
        sheet: None,
        rules: Some(&view.0),
    })
    .unwrap();
    drop(view);
    let sending = Sending {
        piece_k: 4,
        figure_box: None,
        rotate: 0,
        gray: false,
        model: "seedream5.5",
        ratio: None,
        enlarge: true,
        lines: false,
        ground: None,
    };
    let sent = sent_pictures(&raw, &sending);
    let made = refs::made_of(&sent, &sending, &parts, None, Some(lines), Some(4));
    refs::note_made(&run, "C01", &made).unwrap();
    let sent_ref = |tag: &str, sha: &str| pose::SentRef {
        tag: tag.to_owned(),
        sha256: sha.to_owned(),
        from: tag.to_owned(),
        ..pose::SentRef::default()
    };
    pose::write(
        &run,
        &pose::Record {
            cell: "C01".into(),
            model: "seedream5.5".into(),
            approved_recipe: Some(pose::ApprovedRecipe {
                model: "seedream5.5".into(),
                settings: pose::Kept::Is(
                    [("ratio".to_owned(), made.ratio.clone())]
                        .into_iter()
                        .collect(),
                ),
                references: pose::Kept::Is(vec![
                    sent_ref("orig", &made.sha256),
                    sent_ref("outline", &made.outline),
                ]),
                ..pose::ApprovedRecipe::default()
            }),
            ..pose::Record::default()
        },
    )
    .unwrap();
    // The check names the theme itself, whose rules hide the boxes: only
    // the line's rules make the pair again.
    let plan = refs::Plan {
        records: run.clone(),
        home_run: run.clone(),
        sheets: vec![None],
        themes: vec![Some(theme.clone()), None],
        rotates: vec![0],
        grays: vec![false],
        model: "seedream5.5".into(),
        cells: vec!["C01".into()],
        write: false,
    };
    let found = refs::check(&plan, &stand_in).unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    for l in &found {
        assert_eq!(l.state, "equal", "{l:?}");
        let h = l.how.as_ref().unwrap();
        assert!(h.recorded);
        assert_eq!(h.rules, "recorded");
    }
    // Without the line, no theme's rules make it: it is said different.
    fs::remove_file(refs::made_path(&run, "C01")).unwrap();
    let found = refs::check(&plan, &stand_in).unwrap();
    assert!(found.iter().all(|l| l.state != "equal"), "{found:?}");
}
