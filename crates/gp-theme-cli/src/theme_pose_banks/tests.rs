use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gp_mcp::{layers, pose};
use serde_json::{Value, json};

use super::{Added, plan, run, words, write};
use crate::theme_pose_editor::{BankCtx, pose_bank, pose_bank_for};
use crate::theme_sheet::Manifest;

fn cell(id: &str, pose: &str, parts: &Value, x: u32) -> Value {
    json!({
        "cell": id, "slot": "entity.guest", "label": "guest",
        "frames": [], "frame_names": [],
        "rect": [x, 0, 64, 32], "body": [x, 0, 64, 32], "size": [64, 32],
        "anchor": "top left", "baseline": 32, "pose": pose, "parts": parts,
    })
}

/// A made-up run with work in it, and the theme its poses are fitted
/// into. A01 is aguest's, approved and fitted under bank 3, its codes
/// shown in banks 0, 1 and 3. A02 has the same codes' second pose, never
/// made, with a kept original. A03 is a figure of one bank. A04 is
/// approved and was fitted with no bank. A05 has words with no name. A06
/// is a frame of the first guest's, a picture alone, shown most in bank 0.
fn made_up() -> (tempfile::TempDir, PathBuf, BankCtx, BTreeMap<String, u8>) {
    let d = tempfile::tempdir().unwrap();
    let run = d.path().join("run");
    fs::create_dir_all(run.join("sheets")).unwrap();
    let mut a01 = cell(
        "A01",
        "first guest: waiting",
        &json!([
            {"picture": "sprite-guest-1a", "at": [0, 0]},
            {"picture": "sprite-guest-2b", "at": [32, 0]},
        ]),
        0,
    );
    a01["mirrored"] = json!([{"picture": "sprite-guest-1a", "at": [32, 0], "flip": true}]);
    let one = |n: &str| json!([{"picture": n, "at": [0, 0]}]);
    let mut a06 = cell("A06", "first guest: walking", &json!([]), 320);
    a06.as_object_mut().unwrap().remove("parts");
    a06["frames"] = json!([4]);
    a06["frame_names"] = json!(["1f"]);
    a06["pictures"] = json!([["sprite-guest-1f"]]);
    let sheets = json!({
        "format": "gp-sheets 1", "game": "agame", "style": null, "key": "#FF00FF",
        "refs": [], "pictures": [], "code": [],
        "sheets": [{
            "id": "sheet-01", "image": "sheet-01.png", "size": [512, 64], "scale": 1,
            "model": "m", "prompts": {}, "out": "sheet-01.out.png", "refs": [],
            "cells": [
                a01,
                cell("A02", "first guest: drinking", &one("sprite-guest-1b"), 64),
                cell("A03", "the host: standing", &one("sprite-host-42"), 128),
                cell("A04", "second guest: waiting", &one("sprite-guest-1d"), 192),
                cell("A05", "a guest of the last room", &one("sprite-guest-1e"), 256),
                a06,
            ],
        }],
    });
    fs::write(
        run.join("sheets/sheets.json"),
        serde_json::to_string_pretty(&sheets).unwrap(),
    )
    .unwrap();
    fs::write(run.join("sheets/sheet-01.png"), b"an empty grid").unwrap();
    for (c, who) in [("A01", "aguest"), ("A04", "bguest")] {
        pose::write(
            &run,
            &pose::Record {
                cell: c.into(),
                approved: true,
                picked: "abc".into(),
                layers: Some(layers::PoseLayers {
                    character: who.into(),
                    ..layers::PoseLayers::default()
                }),
                ..pose::Record::default()
            },
        )
        .unwrap();
    }
    fs::create_dir_all(run.join("poses/A01")).unwrap();
    fs::write(run.join("poses/A01/original.png"), b"aguest's original").unwrap();
    fs::write(run.join("poses/A01/abc.png"), b"aguest's pick").unwrap();
    fs::write(
        run.join("poses/A01.candidates.jsonl"),
        "{\"sha256\":\"abc\",\"round\":1,\"model\":\"m\",\"credits\":1}\n",
    )
    .unwrap();
    fs::create_dir_all(run.join("kept")).unwrap();
    fs::write(run.join("kept/abc.png"), b"aguest's pick").unwrap();
    fs::create_dir_all(run.join("poses/A02")).unwrap();
    fs::write(run.join("poses/A02/original.png"), b"cut in bank 3").unwrap();

    let theme = d.path().join("alook");
    fs::create_dir_all(theme.join("theme/art")).unwrap();
    fs::write(
        theme.join("theme/art.txt"),
        "gp-art 1\nscale 2\n\
         pic sprite-guest-1a@3 art/sprite-guest-1a-bank3.png 32 32 0 0\n\
         pic sprite-guest-2b@3 art/sprite-guest-2b-bank3.png 32 32 0 0\n\
         pic sprite-guest-1d art/sprite-guest-1d.png 32 32 0 0\n",
    )
    .unwrap();
    fs::write(
        theme.join("theme/made-from.txt"),
        "gp-made-from 1\nsheets ~/sheets\n\
         cell sheet-01 A01 sprite-guest-1a@3 sprite-guest-2b@3\n\
         cell sheet-01 A04 sprite-guest-1d\n",
    )
    .unwrap();
    let banks: BTreeMap<String, BTreeSet<u8>> = [
        ("sprite-guest-1a", vec![0, 1, 3]),
        ("sprite-guest-2b", vec![3]),
        ("sprite-guest-1b", vec![0, 3]),
        ("sprite-guest-1d", vec![0, 3]),
        ("sprite-guest-1e", vec![0, 3]),
        ("sprite-guest-1f", vec![0, 3]),
        ("sprite-host-42", vec![0]),
    ]
    .into_iter()
    .map(|(n, k)| (n.to_owned(), k.into_iter().collect()))
    .collect();
    let most = [
        ("sprite-guest-1a".to_owned(), 0),
        ("sprite-guest-1b".to_owned(), 3),
        ("sprite-guest-1e".to_owned(), 0),
        ("sprite-guest-1f".to_owned(), 0),
    ]
    .into();
    let ctx = BankCtx {
        theme,
        banks: Some(banks),
    };
    (d, run, ctx, most)
}

fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn pictures(c: &crate::theme_sheet::SheetCell) -> Vec<&str> {
    c.parts.iter().map(|p| p.picture.as_str()).collect()
}

/// The dry run names every cell and part it would rename and every new
/// cell, and writes nothing in the run folder.
#[test]
fn the_dry_run_lists_the_renames_and_writes_nothing() {
    let (_d, run_dir, ctx, most) = made_up();
    let before = tree(&run_dir);
    let o = run(&run_dir, &ctx, &most, false).unwrap();
    assert_eq!(
        tree(&run_dir),
        before,
        "the dry run wrote in the run folder"
    );
    let t = o.text;
    for line in [
        "4 cells take their colour bank, 5 new cells in 3 new sheets.",
        "  A01 bank 3 (the bank its character or its fit says): sprite-guest-1a is sprite-guest-1a@3, sprite-guest-2b is sprite-guest-2b@3; its kept original shows bank 0 and stays, since the pose has work made from it\n",
        "  A02 bank 3 (the bank the game shows it in most): sprite-guest-1b is sprite-guest-1b@3; its original is cut again when next asked for\n",
        "  A05 bank 0 (the bank the game shows it in most): sprite-guest-1e is sprite-guest-1e@0\n",
        "  A06 bank 3 (the bank of the poses of its name): sprite-guest-1f is sprite-guest-1f@3\n",
        "  sheet-02 (a copy of sheet-01), bank 0: B01 of A01, B02 of A02, B06 of A06\n",
        "  sheet-04 (a copy of sheet-01), bank 3: D05 of A05\n",
        "  sheet-03 (a copy of sheet-01), bank 1: C01 of A01\n",
        "  A04: it was fitted with no bank, so its picture is every bank's: kept as it is\n",
        "Nothing was written. With --write the sheets are.\n",
    ] {
        assert!(t.contains(line), "{line}\nnot in:\n{t}");
    }
    assert!(!t.contains("A03"), "{t}");
}

/// With --write an approved pose keeps its record, its candidates and its
/// pictures under its own name, each cell is one bank's, the other banks
/// have cells of their own with the bank in their name, and a second run
/// finds nothing to do.
#[test]
fn a_run_with_approved_poses_gets_a_cell_for_each_bank_and_keeps_its_work() {
    let (_d, run_dir, ctx, most) = made_up();
    let before = tree(&run_dir);
    let p = plan(&run_dir, &ctx, &most).unwrap();
    write(&run_dir, &p).unwrap();
    let after = tree(&run_dir);
    // What is gone, what is new, and what changed.
    let gone: Vec<&PathBuf> = before.keys().filter(|f| !after.contains_key(*f)).collect();
    assert_eq!(gone, [&run_dir.join("poses/A02/original.png")]);
    let new: Vec<&PathBuf> = after.keys().filter(|f| !before.contains_key(*f)).collect();
    assert_eq!(
        new,
        [
            &run_dir.join("sheets/sheet-02.png"),
            &run_dir.join("sheets/sheet-03.png"),
            &run_dir.join("sheets/sheet-04.png"),
        ]
    );
    let changed: Vec<&PathBuf> = before
        .iter()
        .filter(|(f, b)| after.get(*f).is_some_and(|a| a != *b))
        .map(|(f, _)| f)
        .collect();
    assert_eq!(changed, [&run_dir.join("sheets/sheets.json")]);
    assert!(pose::approved(&run_dir, "A01"));
    assert_eq!(pose::candidates(&run_dir, "A01").len(), 1);

    let man = Manifest::load(&run_dir.join("sheets")).unwrap();
    let cells: BTreeMap<&str, &crate::theme_sheet::SheetCell> = man
        .sheets
        .iter()
        .flat_map(|s| &s.cells)
        .map(|c| (c.cell.as_str(), c))
        .collect();
    assert_eq!(
        pictures(cells["A01"]),
        ["sprite-guest-1a@3", "sprite-guest-2b@3"]
    );
    assert_eq!(cells["A01"].mirrored[0].picture, "sprite-guest-1a@3");
    assert_eq!(cells["A01"].pose, "first guest: waiting");
    assert_eq!(pictures(cells["A02"]), ["sprite-guest-1b@3"]);
    assert_eq!(pictures(cells["A03"]), ["sprite-host-42"]);
    assert_eq!(pictures(cells["A04"]), ["sprite-guest-1d"]);
    // A part the board shows in one bank only keeps its own name in the
    // others.
    assert_eq!(
        pictures(cells["B01"]),
        ["sprite-guest-1a@0", "sprite-guest-2b"]
    );
    assert_eq!(cells["B01"].mirrored[0].picture, "sprite-guest-1a@0");
    assert_eq!(cells["B01"].pose, "first guest, bank 0: waiting");
    assert_eq!(cells["B01"].rect, cells["A01"].rect);
    assert_eq!(pictures(cells["B02"]), ["sprite-guest-1b@0"]);
    assert_eq!(cells["B02"].pose, "first guest, bank 0: drinking");
    assert_eq!(
        pictures(cells["C01"]),
        ["sprite-guest-1a@1", "sprite-guest-2b"]
    );
    assert_eq!(cells["C01"].pose, "first guest, bank 1: waiting");
    // A frame's cell: its picture's name, and its frame's name as it was.
    assert_eq!(cells["A06"].pictures, [["sprite-guest-1f@3"]]);
    assert_eq!(cells["A06"].frame_names, ["1f"]);
    assert!(cells["A06"].parts.is_empty() && cells["A06"].mirrored.is_empty());
    assert_eq!(cells["B06"].pictures, [["sprite-guest-1f@0"]]);
    assert_eq!(cells["B06"].pose, "first guest, bank 0: walking");
    // Words with no name: the bank is in the label.
    assert_eq!(pictures(cells["D05"]), ["sprite-guest-1e@3"]);
    assert_eq!(cells["D05"].label, "guest, bank 3");
    assert_eq!(cells["D05"].pose, cells["A05"].pose);
    let sheet = |id: &str| man.sheets.iter().find(|s| s.id == id).unwrap();
    assert_eq!(sheet("sheet-02").out, "sheet-02.out.png");
    assert_eq!(sheet("sheet-02").image, "sheet-02.png");
    assert_eq!(
        p.added[0],
        Added {
            cell: "B01".into(),
            of: "A01".into(),
            bank: 0,
            sheet: "sheet-02".into(),
            from: "sheet-01".into(),
        }
    );

    // Each cell says its own bank now: it is fitted with none given, and
    // a character of another bank is refused.
    let banks = ctx.banks.as_ref();
    for c in ["A01", "A02", "A06", "B01", "B06", "C01"] {
        assert_eq!(pose_bank(&run_dir, &ctx.theme, c, banks), Ok(None), "{c}");
    }
    assert_eq!(
        pose_bank_for(&run_dir, &ctx.theme, "A01", banks, "aguest", Some(3)),
        Ok(None)
    );
    let no = pose_bank_for(&run_dir, &ctx.theme, "C01", banks, "aguest", Some(3)).unwrap_err();
    assert!(
        no.starts_with("C01 is the figure the game draws with sprite-guest-1a in colour bank 1, and aguest's colour bank is 3"),
        "{no}"
    );

    // A second run finds nothing to do and writes nothing.
    let again = plan(&run_dir, &ctx, &most).unwrap();
    assert!(again.text.is_none() && again.moved.is_empty() && again.added.is_empty());
    assert_eq!(again.plain.len(), 1);
    write(&run_dir, &again).unwrap();
    assert_eq!(tree(&run_dir), after);
    assert!(words(&run_dir, &again, true).contains("nothing to do"));
}

/// Two cells that are there with the same codes (two characters a person
/// already told apart by hand) take a bank each, and no bank gets two.
#[test]
fn two_cells_of_one_code_take_a_bank_each() {
    let d = tempfile::tempdir().unwrap();
    let run_dir = d.path().join("run");
    fs::create_dir_all(run_dir.join("sheets")).unwrap();
    let one = json!([{"picture": "sprite-guest-1a", "at": [0, 0]}]);
    fs::write(
        run_dir.join("sheets/sheets.json"),
        json!({"sheets": [{"id": "sheet-01", "cells": [
            cell("A01", "first guest: waiting", &one, 0),
            cell("A02", "other guest: waiting", &one, 64),
        ]}]})
        .to_string(),
    )
    .unwrap();
    let ctx = BankCtx {
        theme: d.path().join("alook"),
        banks: Some([("sprite-guest-1a".to_owned(), [0, 3].into())].into()),
    };
    let most = [("sprite-guest-1a".to_owned(), 3)].into();
    let p = plan(&run_dir, &ctx, &most).unwrap();
    let got: Vec<(&str, u8)> = p.moved.iter().map(|m| (m.cell.as_str(), m.bank)).collect();
    assert_eq!(got, [("A01", 3), ("A02", 0)]);
    assert_eq!(
        p.moved[1].why,
        "the lowest bank no other cell of these codes has"
    );
    assert!(p.added.is_empty(), "{:?}", p.added);
}
