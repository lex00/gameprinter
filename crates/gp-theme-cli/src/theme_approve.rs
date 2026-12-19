//! A cast member's approved picture, the reference `gp theme generate
//! --enhance` sends with every frame of that member (docs/theme-kit.md,
//! "Approved characters").
//!
//! It lives in the work folder's approved/ (the work folder is the one
//! that holds the run's sheets folder): approved/NAME.png, and beside it
//! approved/NAME.json, its record: where the picture came from (the run,
//! the cell, the prompt, the model, the enhance record), its sha256, and
//! the record of the picture it replaced, which is kept as
//! approved/replaced/NAME-SECONDS.png.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::theme_generate::{Call, Cell, Manifest, Source, safe};

/// The record's format.
pub const APPROVED_FORMAT: &str = "gp-approved 1";

/// The approved folder of a run whose sheets are in `sheets`: approved/
/// in the folder that holds them.
pub fn approved_dir(sheets: &Path) -> PathBuf {
    sheets
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(sheets)
        .join("approved")
}

/// A cast member's tag in a prompt: its name lowercase, `_` for anything
/// else, or `character` where that isn't a tag the API takes.
pub fn character_tag(name: &str) -> String {
    let t: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if crate::theme_runway::valid_tag(&t) {
        t
    } else {
        "character".to_owned()
    }
}

/// The prompt's line for a character reference tagged `tag`: the one
/// `gp theme generate --character` writes.
pub fn character_line(tag: &str) -> String {
    format!(
        "\nIt is the same character as in @{tag}: the same face, hair, headwear, clothes and colors, drawn the same way; only the pose changes.\n"
    )
}

fn read_json(f: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(f).ok()?).ok()
}

/// The approved picture of the cast member a cell shows, by its name: the
/// cell's member's, or, in sheets written before cells named theirs, the
/// approved member whose name starts the cell's pose words (the longest).
pub fn approved_for(sheets: &Path, cell: &Cell) -> Option<(String, PathBuf)> {
    let dir = approved_dir(sheets);
    let pic = |name: &str| {
        let f = dir.join(format!("{}.png", safe(name)));
        f.is_file().then_some(f)
    };
    if let Some(m) = &cell.member {
        return pic(m).map(|f| (m.clone(), f));
    }
    let pose = cell
        .pose
        .split_once(": ")
        .map_or(cell.pose.as_str(), |x| x.1);
    fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| read_json(&p))
        .filter(|v| v["format"] == APPROVED_FORMAT)
        .filter_map(|v| v["name"].as_str().map(str::to_owned))
        .filter(|n| !n.is_empty() && pose.starts_with(n.as_str()))
        .max_by_key(String::len)
        .and_then(|n| pic(&n).map(|f| (n, f)))
}

/// Gives each enhance call of a cast member's cell that member's approved
/// picture, tagged by its name, with the character line in its prompt.
/// Returns the folders the pictures are in.
pub fn with_approved(calls: &mut [Call], m: &Manifest, sheets: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for c in calls.iter_mut() {
        let Some(id) = c.id.strip_prefix("enhance:") else {
            continue;
        };
        let id = id.split("#s").next().unwrap_or(id);
        let Some((cell, _, _)) = m.cells.get(id) else {
            continue;
        };
        let Some((name, file)) = approved_for(sheets, cell) else {
            continue;
        };
        let tag = character_tag(&name);
        if c.refs.iter().any(|(t, _)| *t == tag) {
            continue;
        }
        if let Some(d) = file.parent()
            && !dirs.iter().any(|x: &PathBuf| x == d)
        {
            dirs.push(d.to_owned());
        }
        c.refs.push((tag.clone(), Source::File(file)));
        c.prompt.push_str(&character_line(&tag));
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_theme::pix::Rgba;
    use serde_json::json;

    /// A sheets folder with one sheet of three cells: two of the cast
    /// member `walker` (A01 named, A03 from older sheets by its pose
    /// words alone) and one of `runner`.
    fn sheets(d: &Path) {
        fs::create_dir_all(d.join("cells")).unwrap();
        fs::write(d.join("sheet-01.png"), Rgba::new(64, 64).png()).unwrap();
        fs::write(d.join("sheet-01.gpt_image_2.txt"), "Fill @grid.").unwrap();
        let cell = |id: &str, member: Option<&str>, pose: &str| {
            json!({"cell": id, "slot": "entity.guest", "label": "guest", "rect": [0, 0, 16, 16],
                   "pose": pose, "size": [16, 16], "member": member})
        };
        fs::write(
            d.join("sheets.json"),
            serde_json::to_string(&json!({
                "format": "gp-sheets 1", "refs": [],
                "sheets": [{"id": "sheet-01", "image": "sheet-01.png", "size": [64, 64], "model": "gpt_image_2",
                    "prompts": {"gpt_image_2": "sheet-01.gpt_image_2.txt"}, "out": "sheet-01.out.png", "refs": [],
                    "cells": [cell("A01", Some("walker"), "guest: walker steps in"),
                              cell("A02", Some("runner"), "guest: runner waves"),
                              cell("A03", None, "guest: walker sits")]}],
            }))
            .unwrap(),
        )
        .unwrap();
    }

    fn picture(f: &Path, shade: u8) {
        let mut img = Rgba::new(8, 8);
        img.pixels.fill([shade, 0, 0, 255]);
        fs::write(f, img.png()).unwrap();
    }

    fn enhance_call(cell: &str) -> Call {
        Call {
            id: format!("enhance:{cell}"),
            kind: "cell".into(),
            model: "seedream5.5".into(),
            ratio: "1024:1024".into(),
            quality: None,
            background: None,
            prompt: "@orig is 8-bit art.".into(),
            seed: None,
            refs: vec![("orig".into(), Source::File(PathBuf::from("piece.png")))],
            out: PathBuf::new(),
            paste: None,
            credits: 2,
            slots: Vec::new(),
            cells: vec![cell.into()],
        }
    }

    /// approve-character-reference: --enhance sends a member's approved
    /// picture with every frame of that member, and with none of
    /// another's.
    #[test]
    fn an_approved_character_goes_with_each_of_its_frames() {
        let t = tempfile::tempdir().unwrap();
        let s = t.path().join("sheets");
        sheets(&s);
        let dir = approved_dir(&s);
        fs::create_dir_all(&dir).unwrap();
        picture(&dir.join("walker.png"), 10);
        fs::write(
            dir.join("walker.json"),
            json!({"format": APPROVED_FORMAT, "name": "walker"}).to_string(),
        )
        .unwrap();

        // --enhance: walker's frames (named, and by its pose words) get it;
        // runner's, with none approved, gets nothing.
        let m = Manifest::read(&s, "high").unwrap();
        let mut calls = vec![
            enhance_call("A01"),
            enhance_call("A02"),
            enhance_call("A03"),
        ];
        calls.push(Call {
            id: "enhance:A01#s1".into(),
            ..enhance_call("A01")
        });
        let dirs = with_approved(&mut calls, &m, &s);
        assert_eq!(dirs, vec![dir.clone()]);
        for c in [&calls[0], &calls[2], &calls[3]] {
            assert_eq!(c.refs.len(), 2, "{}", c.id);
            assert_eq!(c.refs[1].0, "walker");
            assert!(matches!(&c.refs[1].1, Source::File(f) if *f == dir.join("walker.png")));
            assert!(
                c.prompt.contains("the same character as in @walker"),
                "{}",
                c.prompt
            );
        }
        assert_eq!(calls[1].refs.len(), 1);
        assert_eq!(calls[1].prompt, "@orig is 8-bit art.");
        assert_eq!(character_tag("guest 2"), "guest_2");
        assert_eq!(character_tag("A"), "character");
    }
}
