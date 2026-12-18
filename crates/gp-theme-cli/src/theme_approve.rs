//! `gp theme approve`: a cast member's approved picture, the reference
//! `gp theme generate --enhance` sends with every frame of that member
//! (docs/theme-kit.md, "Approved characters").
//!
//! It lives in the work folder's approved/ (the work folder is the one
//! that holds the run's sheets folder): approved/NAME.png, and beside it
//! approved/NAME.json, its record: where the picture came from (the run,
//! the cell, the prompt, the model, the enhance record), its sha256, and
//! the record of the picture it replaced, which is kept as
//! approved/replaced/NAME-SECONDS.png.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_generate::{Call, Cell, Manifest, Source, png_size, safe};

/// The record's format.
pub const APPROVED_FORMAT: &str = "gp-approved 1";

/// The options of `gp theme approve`.
#[derive(clap::Args, Debug, Clone)]
pub struct ApproveArgs {
    /// A template directory, or a template id under ./templates.
    pub game: PathBuf,
    /// The cast member the picture is (a name of the words file's
    /// `[[art.cast]]`).
    #[arg(long, value_name = "NAME")]
    pub character: String,
    /// The picture: a cell (its enhanced frame, CELL.enhanced.png in the
    /// sheets folder's cells/, with its record) or a PNG file.
    #[arg(value_name = "CELL|FILE")]
    pub what: String,
    /// The sheets folder of the run (default: RUN/sheets).
    #[arg(long, value_name = "DIR")]
    pub sheets: Option<PathBuf>,
    /// The run folder, as `gp theme generate --run` (default:
    /// $GP_HOME/work/theme-runs/GAME/STYLE).
    #[arg(long, value_name = "DIR")]
    pub run: Option<PathBuf>,
    /// The style, for the default run folder.
    #[arg(long)]
    pub style: Option<String>,
}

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

fn sha256(b: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(b))
}

fn read_json(f: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(f).ok()?).ok()
}

/// Keeps `what` (a cell of the sheets in `sheets`, or a PNG file) as the
/// approved picture of `name`, and returns its record.
pub fn approve(sheets: &Path, run: Option<&Path>, name: &str, what: &str) -> Result<Value> {
    if name.trim().is_empty() {
        bail!("--character takes the cast member's name");
    }
    let manifest = Manifest::read(sheets, "high").ok();
    // A name no cell shows is a typo, where the sheets name their cells'
    // members at all.
    if let Some(m) = &manifest {
        let members: BTreeSet<&str> = m
            .cells
            .values()
            .filter_map(|(c, _, _)| c.member.as_deref())
            .collect();
        if !members.is_empty() && !members.contains(name) {
            bail!(
                "no cell of {} shows a cast member `{name}`; its cast: {}",
                gp_mcp::pose::real(&sheets.join("sheets.json")).display(),
                members.into_iter().collect::<Vec<_>>().join(", ")
            );
        }
    }
    let cell_out = manifest
        .as_ref()
        .and_then(|m| m.cell_call(what, 0))
        .and_then(|c| c.out.parent().map(Path::to_path_buf));
    let (file, cell) = match cell_out {
        Some(d) => {
            let f = d.join(format!("{}.enhanced.png", safe(what)));
            if !f.is_file() {
                bail!(
                    "{what} has no enhanced frame ({} isn't there): make it with gp theme generate --enhance --only {what}",
                    f.display()
                );
            }
            (f, Some(what.to_owned()))
        }
        None => {
            let f = PathBuf::from(what);
            if !f.is_file() {
                bail!(
                    "`{what}` is no cell of {} and no file",
                    gp_mcp::pose::real(&sheets.join("sheets.json")).display()
                );
            }
            (f, None)
        }
    };
    if png_size(&file).is_none() {
        bail!("{} isn't a PNG", file.display());
    }
    // The enhance record beside the frame (gp theme generate --enhance
    // writes CELL.enhanced.json).
    let made = read_json(&file.with_extension("json")).filter(|v| {
        v["format"]
            .as_str()
            .is_some_and(|f| f.starts_with("gp-enhance"))
    });
    let cell = cell.or_else(|| {
        made.as_ref()
            .and_then(|v| v["cell"].as_str())
            .map(str::to_owned)
    });
    let bytes = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
    let sha = sha256(&bytes);
    let dir = approved_dir(sheets);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let stem = safe(name);
    let dest = dir.join(format!("{stem}.png"));
    let rec_file = dir.join(format!("{stem}.json"));
    let old = read_json(&rec_file);
    if let Ok(b) = fs::read(&dest)
        && sha256(&b) == sha
        && let Some(o) = &old
    {
        return Ok(json!({"unchanged": true, "record": o}));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let replaced = match fs::read(&dest) {
        Ok(b) => {
            let keep = dir.join("replaced");
            fs::create_dir_all(&keep)?;
            let at = old
                .as_ref()
                .and_then(|o| o["approved"].as_u64())
                .unwrap_or(now);
            let kept = keep.join(format!("{stem}-{at}.png"));
            fs::write(&kept, &b)?;
            json!({"file": kept, "sha256": sha256(&b), "record": old})
        }
        Err(_) => Value::Null,
    };
    fs::write(&dest, &bytes).with_context(|| format!("writing {}", dest.display()))?;
    let rec = json!({
        "format": APPROVED_FORMAT,
        "name": name,
        "file": dest,
        "sha256": sha,
        "approved": now,
        "from": {
            "file": file,
            "cell": cell,
            "run": run,
            "sheets": sheets,
            "prompt": made.as_ref().map(|v| v["prompt"].clone()),
            "model": made.as_ref().map(|v| v["model"].clone()),
            "made": made,
        },
        "replaced": replaced,
    });
    fs::write(&rec_file, serde_json::to_string_pretty(&rec)?)?;
    Ok(rec)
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

/// `gp theme approve`.
pub fn run(a: &ApproveArgs, paths: &Paths) -> Result<Outcome> {
    let tdir = crate::theme_kit::template_dir(&a.game)?;
    let (game, _, _) = crate::theme_kit::manifest(&tdir);
    let run = a.run.clone().or_else(|| {
        a.style.as_ref().map(|s| {
            paths
                .home
                .join("work")
                .join("theme-runs")
                .join(&game)
                .join(safe(s))
        })
    });
    let sheets = a
        .sheets
        .clone()
        .or_else(|| run.as_ref().map(|r| r.join("sheets")))
        .ok_or_else(|| {
            anyhow!("where are the run's sheets? Give --sheets DIR, --run DIR or --style NAME")
        })?;
    let rec = approve(&sheets, run.as_deref(), &a.character, &a.what)?;
    let text = if rec["unchanged"] == json!(true) {
        format!("{} is already {}'s approved picture", a.what, a.character)
    } else {
        format!(
            "{} is {}'s approved picture: {}{}. gp theme generate --enhance sends it with each of {}'s frames (--character overrides it).",
            a.what,
            a.character,
            rec["file"].as_str().unwrap_or(""),
            rec["replaced"]["file"]
                .as_str()
                .map(|f| format!(", the one it replaced kept as {f}"))
                .unwrap_or_default(),
            a.character
        )
    };
    Ok(Outcome::ok(rec, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_theme::pix::Rgba;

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

    /// approve-character-reference: a cell's enhanced frame is kept as the
    /// member's approved picture with where it came from, a second one
    /// keeps the first it replaced, and --enhance sends it with every frame
    /// of that member, and with none of another's.
    #[test]
    fn an_approved_character_goes_with_each_of_its_frames() {
        let t = tempfile::tempdir().unwrap();
        let s = t.path().join("sheets");
        sheets(&s);
        let first = s.join("cells/A01.enhanced.png");
        picture(&first, 10);
        fs::write(
            s.join("cells/A01.enhanced.json"),
            serde_json::to_string(&json!({"format": "gp-enhance 1", "cell": "A01",
                "prompt": "walker, calm", "model": "seedream5.5"}))
            .unwrap(),
        )
        .unwrap();

        // Not a member, not a cell, no frame yet.
        assert!(
            approve(&s, None, "nobody", "A01")
                .unwrap_err()
                .to_string()
                .contains("walker")
        );
        assert!(approve(&s, None, "walker", "Z09").is_err());
        assert!(
            approve(&s, None, "runner", "A02")
                .unwrap_err()
                .to_string()
                .contains("no enhanced frame")
        );

        let rec = approve(&s, Some(t.path()), "walker", "A01").unwrap();
        let dir = t.path().join("approved");
        assert_eq!(rec["format"], APPROVED_FORMAT);
        assert_eq!(rec["from"]["cell"], "A01");
        assert_eq!(rec["from"]["prompt"], "walker, calm");
        assert_eq!(rec["from"]["model"], "seedream5.5");
        assert_eq!(rec["from"]["run"], json!(t.path()));
        assert_eq!(rec["sha256"], json!(sha256(&fs::read(&first).unwrap())));
        assert!(rec["replaced"].is_null());
        assert_eq!(
            fs::read(dir.join("walker.png")).unwrap(),
            fs::read(&first).unwrap()
        );
        assert_eq!(read_json(&dir.join("walker.json")).unwrap(), rec);

        // The same picture again changes nothing.
        assert_eq!(
            approve(&s, None, "walker", "A01").unwrap()["unchanged"],
            true
        );

        // A file of the person's own replaces it; the first is kept.
        let mine = t.path().join("mine.png");
        picture(&mine, 200);
        let rec2 = approve(&s, None, "walker", mine.to_str().unwrap()).unwrap();
        assert_eq!(rec2["from"]["file"], json!(mine));
        assert!(rec2["from"]["cell"].is_null());
        assert_eq!(rec2["replaced"]["sha256"], rec["sha256"]);
        assert_eq!(rec2["replaced"]["record"], rec);
        let kept = PathBuf::from(rec2["replaced"]["file"].as_str().unwrap());
        assert_eq!(fs::read(&kept).unwrap(), fs::read(&first).unwrap());
        assert_eq!(
            fs::read(dir.join("walker.png")).unwrap(),
            fs::read(&mine).unwrap()
        );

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
