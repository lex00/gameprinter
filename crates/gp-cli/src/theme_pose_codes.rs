//! `gp theme pose codes`: a cell of a run's sheets for each picture the
//! game's kit has a cell for now and the run has none.
//!
//! A run's sheets are written once, from the sprite codes the game's
//! recorded plays had shown by then. A code first shown by a later play (a
//! guest turned to watch the show) is in the kit's next sheets and not in
//! the run's, and writing the run's sheets again would give every cell a
//! new name. This command takes fresh sheets (`gp theme sheet GAME --style
//! NAME -o DIR`, outside any repo) and adds to the run each of their cells
//! whose pictures no cell of the run stands for, in new sheets after the
//! run's own. Every cell that is there keeps its name, its record and its
//! pictures. Without --write it lists what it would add and writes
//! nothing; a second run finds nothing to do.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_pose_banks::{Key, key_of};
use crate::theme_sheet::{SHEETS_FILE, sheet_letter};

/// A new cell: a copy of the fresh sheets' cell `of`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Added {
    pub cell: String,
    pub of: String,
    /// The new sheet it is in, and the fresh sheet that one copies.
    pub sheet: String,
    pub from: String,
    pub pose: String,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub added: Vec<Added>,
    /// The sheets' file as it is to be written; None with nothing to do.
    pub text: Option<String>,
    /// Each new sheet's empty grid and the fresh grid it is a copy of.
    pub grids: Vec<(String, PathBuf)>,
}

fn read(file: &Path) -> Result<Value> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    serde_json::from_str(&text).with_context(|| format!("reading {}", file.display()))
}

/// The plan for `run` from the fresh sheets in `from`: only cells of
/// `slots` when it names any. It writes nothing.
pub(crate) fn plan(run: &Path, from: &Path, slots: &[String]) -> Result<Plan> {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let mut v = read(&file)?;
    let fresh = read(&from.join(SHEETS_FILE))?;
    let mut have: BTreeSet<Key> = BTreeSet::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for s in v["sheets"].as_array().into_iter().flatten() {
        ids.extend(s["id"].as_str().map(str::to_owned));
        for c in s["cells"].as_array().into_iter().flatten() {
            names.extend(c["cell"].as_str().map(str::to_owned));
            have.insert(key_of(c));
        }
    }
    let number = |cell: &str| {
        cell.trim_start_matches(|ch: char| !ch.is_ascii_digit())
            .to_owned()
    };
    let mut next = v["sheets"].as_array().map_or(0, Vec::len);
    let mut out = Plan::default();
    let mut sheets_new: Vec<Value> = Vec::new();
    for src in fresh["sheets"].as_array().into_iter().flatten() {
        let mut cells: Vec<Value> = Vec::new();
        for c in src["cells"].as_array().into_iter().flatten() {
            let slot = c["slot"].as_str().unwrap_or_default();
            if !slots.is_empty() && !slots.iter().any(|s| s == slot) {
                continue;
            }
            let key = key_of(c);
            // A cell of no picture stands for nothing the run can lack.
            if key.1.is_empty() {
                continue;
            }
            if have.insert(key) {
                cells.push(c.clone());
            }
        }
        if cells.is_empty() {
            continue;
        }
        let from_id = src["id"].as_str().unwrap_or_default().to_owned();
        // The next sheet number and letter no sheet or cell has.
        let (id, letter) = loop {
            let id = format!("sheet-{:02}", next + 1);
            let letter = sheet_letter(next);
            next += 1;
            let clash = ids.contains(&id)
                || cells.iter().any(|c| {
                    let of = c["cell"].as_str().unwrap_or_default();
                    names.contains(&format!("{letter}{}", number(of)))
                });
            if !clash {
                break (id, letter);
            }
        };
        ids.insert(id.clone());
        let mut made = Vec::new();
        for mut c in cells {
            let of = c["cell"].as_str().unwrap_or_default().to_owned();
            let name = format!("{letter}{}", number(&of));
            names.insert(name.clone());
            c["cell"] = json!(name);
            out.added.push(Added {
                cell: name,
                of,
                sheet: id.clone(),
                from: from_id.clone(),
                pose: c["pose"].as_str().unwrap_or_default().to_owned(),
            });
            made.push(c);
        }
        let mut s = src.clone();
        if let Some(image) = s["image"].as_str() {
            out.grids.push((format!("{id}.png"), from.join(image)));
        }
        s["id"] = json!(id);
        s["image"] = json!(format!("{id}.png"));
        s["out"] = json!(format!("{id}.out.png"));
        s["cells"] = json!(made);
        sheets_new.push(s);
    }
    if out.added.is_empty() {
        return Ok(out);
    }
    v["sheets"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("{}: it has no sheets", file.display()))?
        .extend(sheets_new);
    out.text = Some(serde_json::to_string_pretty(&v)?);
    Ok(out)
}

/// Writes a plan: the sheets' file and each new sheet's empty grid.
/// Records, candidates and kept pictures are not touched.
pub(crate) fn write(run: &Path, plan: &Plan) -> Result<()> {
    let Some(text) = &plan.text else {
        return Ok(());
    };
    let sheets = run.join("sheets");
    for (to, from) in &plan.grids {
        let to = sheets.join(to);
        if from.is_file() && !to.is_file() {
            fs::copy(from, &to).with_context(|| format!("writing {}", to.display()))?;
        }
    }
    let f = gp_mcp::pose::real(&sheets.join(SHEETS_FILE));
    fs::write(&f, text).with_context(|| format!("writing {}", f.display()))?;
    Ok(())
}

/// The plan in words, as the command prints it.
pub(crate) fn words(run: &Path, plan: &Plan, wrote: bool) -> String {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let mut t = String::new();
    if plan.text.is_none() {
        let _ = writeln!(
            t,
            "{}: nothing to do. The run has a cell for every picture the fresh sheets have one for.",
            file.display()
        );
        return t;
    }
    let sheets: BTreeSet<&str> = plan.added.iter().map(|a| a.sheet.as_str()).collect();
    let _ = writeln!(
        t,
        "{}: {} new cells in {} new sheets, each a copy of a cell of the fresh sheets. Every cell that was there keeps its name.",
        file.display(),
        plan.added.len(),
        sheets.len()
    );
    for a in &plan.added {
        let _ = writeln!(
            t,
            "  {} ({}, of {} in {}): {}",
            a.cell, a.sheet, a.of, a.from, a.pose
        );
    }
    let _ = writeln!(
        t,
        "{}",
        if wrote {
            "Written. Each new cell opens in the pose editor and takes gp theme pose make as any cell."
        } else {
            "Nothing was written. With --write the sheets are."
        }
    );
    t
}

/// `gp theme pose codes`.
pub(crate) fn run(run: &Path, from: &Path, slots: &[String], write_it: bool) -> Result<Outcome> {
    let p = plan(run, from, slots)?;
    if write_it {
        write(run, &p)?;
    }
    let v = json!({
        "run": run,
        "wrote": write_it && p.text.is_some(),
        "added": p.added.iter().map(|a| json!({
            "cell": a.cell, "of": a.of, "sheet": a.sheet, "from": a.from, "pose": a.pose,
        })).collect::<Vec<_>>(),
    });
    let text = words(run, &p, write_it);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheets(dir: &Path, v: &Value) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(SHEETS_FILE), serde_json::to_string(v).unwrap()).unwrap();
    }

    fn cell(name: &str, slot: &str, picture: &str) -> Value {
        json!({"cell": name, "slot": slot, "pictures": [[picture]], "pose": format!("pose of {picture}")})
    }

    #[test]
    fn a_picture_the_run_has_no_cell_for_gets_one_in_a_new_sheet_and_no_cell_is_renamed() {
        let tmp = tempfile::tempdir().unwrap();
        let run = tmp.path().join("run");
        let from = tmp.path().join("fresh");
        sheets(
            &run.join("sheets"),
            &json!({"sheets": [
                {"id": "sheet-01", "image": "sheet-01.png", "cells": [cell("A01", "entity.guest", "sprite-guest-10")]},
                {"id": "sheet-02", "image": "sheet-02.png", "cells": [cell("B01", "entity.guest", "sprite-guest-11")]},
            ]}),
        );
        // The fresh sheets name the same pictures by other cells, and have
        // two more: one of the slot asked for, one of another.
        sheets(
            &from,
            &json!({"sheets": [
                {"id": "sheet-01", "image": "sheet-01.png", "cells": [
                    cell("A01", "entity.guest", "sprite-guest-11"),
                    cell("A02", "entity.guest", "sprite-guest-10"),
                    cell("A03", "entity.guest", "sprite-guest-12"),
                    cell("A04", "letters", "letter-A"),
                ]},
            ]}),
        );
        fs::write(from.join("sheet-01.png"), b"grid").unwrap();
        let slots = vec!["entity.guest".to_owned()];
        let p = plan(&run, &from, &slots).unwrap();
        assert_eq!(p.added.len(), 1);
        assert_eq!(p.added[0].cell, "C03");
        assert_eq!(p.added[0].of, "A03");
        assert_eq!(p.added[0].sheet, "sheet-03");
        write(&run, &p).unwrap();
        assert!(run.join("sheets").join("sheet-03.png").is_file());
        let v = read(&run.join("sheets").join(SHEETS_FILE)).unwrap();
        assert_eq!(v["sheets"][0]["cells"][0]["cell"], "A01");
        assert_eq!(v["sheets"][1]["cells"][0]["cell"], "B01");
        assert_eq!(
            v["sheets"][2]["cells"][0]["pictures"][0][0],
            "sprite-guest-12"
        );
        // A second run finds nothing to do.
        let again = plan(&run, &from, &slots).unwrap();
        assert!(again.text.is_none() && again.added.is_empty());
    }

    /// GitHub issue 261: a figure the plays show from parts of two poses
    /// (its cell's parts each another figure cell's) is a cell the run
    /// lacks, and is added; the poses' own cells are not.
    #[test]
    fn a_figure_of_two_poses_parts_is_added_though_each_picture_has_a_cell() {
        let tmp = tempfile::tempdir().unwrap();
        let run = tmp.path().join("run");
        let from = tmp.path().join("fresh");
        let figure = |name: &str, parts: &[(&str, [u32; 2])]| {
            json!({"cell": name, "slot": "entity.porter", "pose": format!("pose {name}"),
                "parts": parts.iter().map(|(p, at)| json!({"picture": p, "at": at})).collect::<Vec<_>>()})
        };
        let standing = figure(
            "A01",
            &[("sprite-porter-43", [0, 0]), ("sprite-limb-0f", [0, 32])],
        );
        let walking = figure(
            "A02",
            &[
                ("sprite-porter-50", [32, 0]),
                ("sprite-limb-45", [0, 32]),
                ("sprite-limb-46", [32, 32]),
            ],
        );
        sheets(
            &run.join("sheets"),
            &json!({"sheets": [{"id": "sheet-01", "image": "sheet-01.png", "cells": [standing, walking]}]}),
        );
        let kick = figure(
            "A03",
            &[
                ("sprite-porter-43", [22, 0]),
                ("sprite-limb-45", [0, 32]),
                ("sprite-limb-46", [32, 32]),
            ],
        );
        sheets(
            &from,
            &json!({"sheets": [{"id": "sheet-01", "image": "sheet-01.png", "cells": [standing, walking, kick]}]}),
        );
        let p = plan(&run, &from, &[]).unwrap();
        assert_eq!(p.added.len(), 1, "{:?}", p.added);
        assert_eq!(
            (p.added[0].cell.as_str(), p.added[0].of.as_str()),
            ("B03", "A03")
        );
    }
}
