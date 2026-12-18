//! The sheets' plan with its cells made from the pictures' `[draws]`
//! (GitHub issue 206).
//!
//! `gp theme sheet` writes `sheets.json`: the sheets, each with its cells.
//! Once a theme's pose records are picture records, each cell is held by
//! its picture's `[draws]` in the run's `poses` folder beside the sheets
//! folder, and the file keeps only the sheets (a sheet with no `cells`).
//! [`read`] is how every reader takes the plan: a sheet with its cells in
//! the file keeps them (a plan written before, or one with no run), and a
//! sheet with none gets them from the pictures, in the order of their ids.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde_json::Value;

use gp_theme::record_format::{self, Kind};

use crate::picture::{Draws, Picture};

/// The plan's file name in a sheets folder.
pub const FILE: &str = "sheets.json";

/// The `poses` folder whose pictures hold the cells of the plan at `file`
/// (`RUN/sheets/sheets.json` gives `RUN/poses`).
pub fn poses_dir(file: &Path) -> Option<PathBuf> {
    Some(file.parent()?.parent()?.join("poses"))
}

type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

/// A `poses` folder as it was read: its path, its files then, its cells.
type Read = (PathBuf, Stamp, BTreeMap<String, Vec<(String, Draws)>>);

/// The cells read last from a `poses` folder, with each file's length and
/// time then: read again only when one changed.
static CACHE: Mutex<Option<Read>> = Mutex::new(None);

fn record_files(poses: &Path) -> Stamp {
    let mut out: Stamp = fs::read_dir(poses)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.ends_with(".toml") && !n.starts_with('.')
        })
        .map(|e| {
            let m = e.metadata().ok();
            (
                e.path(),
                m.as_ref().map_or(0, std::fs::Metadata::len),
                m.and_then(|m| m.modified().ok()),
            )
        })
        .collect();
    out.sort();
    out
}

/// Each sheet's cells held by the pictures in `poses`, by sheet id, each
/// with its cell id, in the order of the ids.
pub fn draws_by_sheet(poses: &Path) -> BTreeMap<String, Vec<(String, Draws)>> {
    let stamp = record_files(poses);
    if let Ok(c) = CACHE.lock()
        && let Some((dir, s, cells)) = c.as_ref()
        && dir == poses
        && *s == stamp
    {
        return cells.clone();
    }
    let mut out: BTreeMap<String, Vec<(String, Draws)>> = BTreeMap::new();
    for (f, _, _) in &stamp {
        let Ok(text) = fs::read_to_string(f) else {
            continue;
        };
        let Ok((n, t)) = record_format::toml_table(Kind::Pose, &text) else {
            continue;
        };
        if n < 2 {
            continue;
        }
        let Ok(p) = t.try_into::<Picture>() else {
            continue;
        };
        if let Some(d) = p.draws {
            out.entry(d.sheet.clone()).or_default().push((p.id, d));
        }
    }
    for cells in out.values_mut() {
        cells.sort_by(|a, b| a.0.cmp(&b.0));
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((poses.to_owned(), stamp, out.clone()));
    }
    out
}

/// The plan `v` (sheets.json as read) with each sheet that has no `cells`
/// given its cells from the pictures in `poses`.
pub fn with_cells(mut v: Value, poses: &Path) -> Value {
    let needs = v["sheets"]
        .as_array()
        .is_some_and(|s| s.iter().any(|s| s.get("cells").is_none()));
    if !needs {
        return v;
    }
    let by_sheet = draws_by_sheet(poses);
    for s in v["sheets"].as_array_mut().into_iter().flatten() {
        if s.get("cells").is_some() {
            continue;
        }
        let id = s["id"].as_str().unwrap_or_default().to_owned();
        let cells: Vec<Value> = by_sheet
            .get(&id)
            .into_iter()
            .flatten()
            .map(|(cell, d)| d.cell(cell))
            .collect();
        if let Some(o) = s.as_object_mut() {
            o.insert("cells".to_owned(), Value::Array(cells));
        }
    }
    v
}

/// The plan at `file` (a `sheets.json`), each sheet with its cells: from
/// the file where it has them, else from the pictures' `[draws]`.
pub fn read(file: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(match poses_dir(file) {
        Some(p) => with_cells(v, &p),
        None => v,
    })
}

/// The plan's text as [`read`] gives it, for a reader that parses it
/// itself: the file's own bytes when no sheet's cells come from the
/// pictures.
pub fn read_text(file: &Path) -> Result<String, String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let v: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return Ok(text),
    };
    let needs = v["sheets"]
        .as_array()
        .is_some_and(|s| s.iter().any(|s| s.get("cells").is_none()));
    if !needs {
        return Ok(text);
    }
    let v = match poses_dir(file) {
        Some(p) => with_cells(v, &p),
        None => v,
    };
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Whether the plan's sheets hold no cells of their own: they come from
/// the pictures.
pub fn cells_from_draws(v: &Value) -> bool {
    v["sheets"]
        .as_array()
        .is_some_and(|s| !s.is_empty() && s.iter().all(|s| s.get("cells").is_none()))
}

/// A cell's file name in a `poses` folder: letters, digits, `.`, `-` and
/// `_`, the rest `_` (as gp-mcp's `pose::safe`).
fn safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Writes cell `id`'s draws into its picture in `poses`: a new picture
/// with only its `[draws]` where it has no record, else the record with
/// its `[draws]` replaced and all else kept. `None` takes the draws off,
/// and a picture left with nothing goes.
fn put_draws(poses: &Path, id: &str, draws: Option<Draws>) -> Result<(), String> {
    let f = poses.join(format!("{}.toml", safe(id)));
    let mut p = match fs::read_to_string(&f) {
        Ok(text) => {
            let (n, t) = record_format::toml_table(Kind::Pose, &text)?;
            if n < 2 {
                crate::picture::read_pose_text(&text)?
            } else {
                t.try_into::<Picture>()
                    .map_err(|e| format!("{}: {}", f.display(), e.to_string().trim_end()))?
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if draws.is_none() {
                return Ok(());
            }
            Picture {
                id: id.to_owned(),
                ..Picture::default()
            }
        }
        Err(e) => return Err(format!("{}: {e}", f.display())),
    };
    if p.draws == draws {
        return Ok(());
    }
    p.draws = draws;
    if p == (Picture {
        id: p.id.clone(),
        ..Picture::default()
    }) {
        return fs::remove_file(&f).map_err(|e| format!("removing {}: {e}", f.display()));
    }
    fs::create_dir_all(poses).map_err(|e| format!("{}: {e}", poses.display()))?;
    fs::write(&f, crate::picture::text(Kind::Pose, &p)?)
        .map_err(|e| format!("writing {}: {e}", f.display()))
}

/// Writes `cell` (a cell of the plan at `file`, with its `cell` id) where
/// it is held: into its picture's `[draws]`, in sheet `sheet`. For a plan
/// whose cells come from the pictures.
pub fn set_cell(file: &Path, sheet: &str, cell: &Value) -> Result<(), String> {
    let id = cell["cell"]
        .as_str()
        .ok_or_else(|| "a cell with no id".to_owned())?;
    let poses = poses_dir(file).ok_or_else(|| format!("{} has no run", file.display()))?;
    let d = Draws::from_cell(sheet, cell).ok_or_else(|| format!("cell {id} is not an object"))?;
    put_draws(&poses, id, Some(d))
}

/// Writes the whole plan `text` (sheets.json with every sheet's cells) to
/// `file`: as it is where the file holds its cells, else the sheets to the
/// file and each cell to its picture's `[draws]`, a cell gone from the
/// plan taken off its picture.
pub fn write_text(file: &Path, text: &str) -> Result<(), String> {
    let on_disk: Option<Value> = fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let in_draws = on_disk.as_ref().is_some_and(cells_from_draws);
    if !in_draws {
        return fs::write(file, text).map_err(|e| format!("writing {}: {e}", file.display()));
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{}: {e}", file.display()))?;
    let (bare, cells) = split(&v)?;
    let poses = poses_dir(file).ok_or_else(|| format!("{} has no run", file.display()))?;
    let before = draws_by_sheet(&poses);
    for (cell, _) in before.values().flatten() {
        if !cells.iter().any(|(c, _)| c == cell) {
            put_draws(&poses, cell, None)?;
        }
    }
    for (cell, d) in cells {
        put_draws(&poses, &cell, Some(d))?;
    }
    let out = serde_json::to_string_pretty(&bare).map_err(|e| e.to_string())?;
    fs::write(file, out).map_err(|e| format!("writing {}: {e}", file.display()))
}

/// The plan split for the rewrite: the file with no sheet's cells, and
/// each cell's draws by its id. Refused, naming it, for a cell whose draws
/// don't give it back as it was, or an id two cells have.
pub fn split(v: &Value) -> Result<(Value, Vec<(String, Draws)>), String> {
    let mut plan = v.clone();
    let mut cells: Vec<(String, Draws)> = Vec::new();
    for s in plan["sheets"].as_array_mut().into_iter().flatten() {
        let id = s["id"].as_str().unwrap_or_default().to_owned();
        let Some(list) = s.as_object_mut().and_then(|o| o.remove("cells")) else {
            continue;
        };
        for c in list.as_array().into_iter().flatten() {
            let cell = c["cell"].as_str().unwrap_or_default().to_owned();
            if cell.is_empty() {
                return Err(format!("a cell of sheet {id} has no id"));
            }
            let d = Draws::from_cell(&id, c)
                .ok_or_else(|| format!("cell {cell} of sheet {id} is not an object of a cell"))?;
            if d.cell(&cell) != *c {
                return Err(format!(
                    "cell {cell} of sheet {id} does not come back the same from its draws"
                ));
            }
            if cells.iter().any(|(x, _)| *x == cell) {
                return Err(format!("two cells are {cell}"));
            }
            cells.push((cell, d));
        }
    }
    Ok((plan, cells))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plan() -> Value {
        json!({"format": "gp-sheets 1", "sheets": [
            {"id": "sheet-01", "image": "sheet-01.png", "cells": [
                {"cell": "R01", "slot": "entity.player", "label": "run", "pictures": ["sprite-hop-01"], "size": [16, 16], "frames": []},
                {"cell": "R02", "slot": "entity.player", "label": "jump", "parts": [{"at": [0, 0], "picture": "sprite-hop-02"}], "size": [16, 32], "frames": [1, 2]}
            ]},
            {"id": "sheet-02", "image": "sheet-02.png", "cells": [
                {"cell": "S01", "slot": "entity.fly", "label": "buzz", "pictures": ["sprite-fly-01"], "size": [8, 8], "frames": []}
            ]}
        ]})
    }

    #[test]
    fn the_cells_come_back_from_the_pictures_draws_as_they_were() {
        let d = tempfile::tempdir().unwrap();
        let (sheets, poses) = (d.path().join("sheets"), d.path().join("poses"));
        fs::create_dir_all(&sheets).unwrap();
        fs::create_dir_all(&poses).unwrap();
        let (bare, cells) = split(&plan()).unwrap();
        assert!(cells_from_draws(&bare));
        fs::write(sheets.join(FILE), bare.to_string()).unwrap();
        for (id, draws) in cells {
            let p = crate::picture::draws_only(&id, draws);
            fs::write(
                poses.join(format!("{id}.toml")),
                crate::picture::text(Kind::Pose, &p).unwrap(),
            )
            .unwrap();
        }
        let back = read(&sheets.join(FILE)).unwrap();
        assert_eq!(back, plan());
        let text: Value = serde_json::from_str(&read_text(&sheets.join(FILE)).unwrap()).unwrap();
        assert_eq!(text, plan());
    }

    #[test]
    fn a_plan_with_its_cells_is_read_as_it_is() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("sheets").join(FILE);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, plan().to_string()).unwrap();
        assert_eq!(read(&f).unwrap(), plan());
        assert_eq!(read_text(&f).unwrap(), plan().to_string());
    }
}
