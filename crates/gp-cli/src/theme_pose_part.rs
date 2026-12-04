//! `gp theme pose part`: a cell of a run's sheets for a part of a sprite.
//!
//! A game may draw two things in one sprite: a figure's arm and the lever
//! it holds. A theme that draws the second apart hides its boxes of the
//! sprite with cut rules and lays its own picture there (`also NAME
//! FILE`), so the figure's pose has no lever and no pose has the lever
//! alone. This command gives the run a cell that stands for those boxes
//! of the sprite and nothing else. Its original is the sprite with the
//! rest cleared, cut from the game as any cell's is, through cut rules
//! that hide the rest ([`crate::theme_generate::part_rules`]); the line
//! that keeps what made an original keeps those rules, so `gp theme pose
//! refs` makes it again and proves it by hash. The cell opens in the pose
//! editor and takes `gp theme pose make` as any other.
//!
//! The cell is a copy of `--like`, a cell of one picture of the same
//! size, in a new sheet of its own: it takes that cell's slot and its box
//! in the grid. Its boxes are `--box`, else the boxes of the theme's own
//! `# fit-cut recolor NAME box=...` lines. Without --write it says what
//! it would add and writes nothing; a second run finds nothing to do.
//!
//! APPROVE of such a cell keeps the pick in the pose's record and fits
//! nothing into the theme: a fit would write the part as the whole
//! sprite's picture. An element record takes the pick as `pose:CELL@SHA`
//! and builds the file the theme lays over the sprite.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_sheet::{SHEETS_FILE, sheet_letter};

/// What the command adds to a run's sheets.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// The new cell's name; with `there`, the cell that already is it.
    pub cell: String,
    /// The cell that already stands for these boxes of the sprite.
    pub there: bool,
    pub sprite: String,
    pub boxes: Vec<[u32; 4]>,
    /// Where the boxes came from, in words.
    pub boxes_from: &'static str,
    /// The new sheet, and the sheet it copies.
    pub sheet: String,
    pub from: String,
    /// The sheets' file as it is to be written; None with nothing to do.
    pub text: Option<String>,
    /// The new sheet's empty grid and the grid it is a copy of.
    pub grid: Option<(String, String)>,
}

/// What a plan is asked for.
pub(crate) struct Ask<'a> {
    pub sprite: &'a str,
    /// The cell it is a copy of.
    pub like: &'a str,
    /// `X0,Y0,X1,Y1`, each; empty for the theme's own.
    pub boxes: &'a [String],
    pub label: Option<&'a str>,
    pub pose: Option<&'a str>,
}

const FROM_ARGS: &str = "given with --box";
const FROM_THEME: &str = "the boxes of the theme's cut rules for it";

fn box_of(text: &str) -> Result<[u32; 4]> {
    let n: Vec<u32> = text
        .split(',')
        .map(|p| p.trim().parse::<u32>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("--box {text}: a box is X0,Y0,X1,Y1, four whole numbers"))?;
    let [x0, y0, x1, y1] = n[..] else {
        bail!("--box {text}: a box is X0,Y0,X1,Y1, four whole numbers");
    };
    Ok([x0, y0, x1, y1])
}

/// The boxes of a theme's cut rules for `sprite`: each `box=` of its
/// `# fit-cut recolor NAME ...` lines, in the file's order.
pub(crate) fn theme_boxes(theme: &Path, sprite: &str) -> Vec<[u32; 4]> {
    let art = fs::read_to_string(theme.join("theme").join("art.txt"))
        .or_else(|_| fs::read_to_string(theme.join("art.txt")))
        .unwrap_or_default();
    let mut out: Vec<[u32; 4]> = Vec::new();
    for l in art.lines() {
        let Some(r) = l.trim_start().strip_prefix("# fit-cut recolor ") else {
            continue;
        };
        let mut words = r.split_whitespace();
        if words.next() != Some(sprite) {
            continue;
        }
        if let Some(b) = words
            .find_map(|w| w.strip_prefix("box="))
            .and_then(|b| box_of(b).ok())
            && !out.contains(&b)
        {
            out.push(b);
        }
    }
    out
}

/// The plan for `run`: `theme` is the theme folder its pieces are cut
/// through. It writes nothing.
pub(crate) fn plan(run: &Path, theme: &Path, ask: &Ask) -> Result<Plan> {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let mut v: Value =
        serde_json::from_str(&text).with_context(|| format!("reading {}", file.display()))?;
    let sprite = ask.sprite;
    if !sprite.starts_with("sprite-") || gp_look::board::split_banked(sprite).is_some() {
        bail!(
            "--sprite {sprite}: it names a sprite picture of the board with no colour bank, sprite-NAME-CODE"
        );
    }
    let (boxes, boxes_from) = if ask.boxes.is_empty() {
        (theme_boxes(theme, sprite), FROM_THEME)
    } else {
        let mut b = Vec::new();
        for t in ask.boxes {
            b.push(box_of(t)?);
        }
        (b, FROM_ARGS)
    };
    if boxes.is_empty() {
        bail!(
            "{sprite}: the theme in {} has no cut rule for it (`# fit-cut recolor {sprite} box=X0,Y0,X1,Y1 ...`), so say its boxes with --box X0,Y0,X1,Y1",
            theme.display()
        );
    }
    let sheets = v["sheets"]
        .as_array()
        .ok_or_else(|| anyhow!("{}: it has no sheets", file.display()))?;
    // The cell it copies.
    let mut like: Option<(usize, Value)> = None;
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut there: Option<String> = None;
    for (si, s) in sheets.iter().enumerate() {
        ids.extend(s["id"].as_str().map(str::to_owned));
        for c in s["cells"].as_array().into_iter().flatten() {
            let name = c["cell"].as_str().unwrap_or_default();
            names.insert(name.to_owned());
            if name == ask.like {
                like = Some((si, c.clone()));
            }
            if c["pictures"] == json!([[sprite]]) && c["only"] == json!(boxes) {
                there = Some(name.to_owned());
            }
        }
    }
    let mut out = Plan {
        sprite: sprite.to_owned(),
        boxes: boxes.clone(),
        boxes_from,
        ..Plan::default()
    };
    if let Some(cell) = there {
        out.cell = cell;
        out.there = true;
        return Ok(out);
    }
    let Some((si, like)) = like else {
        bail!(
            "--like {}: {} has no cell of that name",
            ask.like,
            file.display()
        );
    };
    let one = like["pictures"]
        .as_array()
        .is_some_and(|rows| rows.len() == 1 && rows[0].as_array().is_some_and(|r| r.len() == 1));
    if !one || like["parts"].as_array().is_some_and(|p| !p.is_empty()) {
        bail!(
            "--like {}: it is a figure of several pictures. The new cell is a copy of a cell of one picture of the sprite's size, which gives it its slot and its box in the grid",
            ask.like
        );
    }
    let size = match (like["size"][0].as_u64(), like["size"][1].as_u64()) {
        (Some(w), Some(h)) if w > 0 && h > 0 => [w as u32, h as u32],
        _ => [32, 32],
    };
    for b in &boxes {
        if b[0] > b[2] || b[1] > b[3] || b[2] >= size[0] || b[3] >= size[1] {
            bail!(
                "box {},{},{},{}: a box is X0,Y0,X1,Y1 with both corners inside the picture, which is {} by {} game pixels",
                b[0],
                b[1],
                b[2],
                b[3],
                size[0],
                size[1]
            );
        }
    }
    // The next sheet number and letter no sheet or cell has.
    let src = sheets[si].clone();
    let from = src["id"].as_str().unwrap_or_default().to_owned();
    let mut next = sheets.len();
    let (id, name) = loop {
        let id = format!("sheet-{:02}", next + 1);
        let name = format!("{}01", sheet_letter(next));
        next += 1;
        if !ids.contains(&id) && !names.contains(&name) {
            break (id, name);
        }
    };
    let code = sprite.rsplit('-').next().unwrap_or_default();
    let said: Vec<String> = boxes
        .iter()
        .map(|b| format!("{},{},{},{}", b[0], b[1], b[2], b[3]))
        .collect();
    let mut c = like;
    {
        let cell = c
            .as_object_mut()
            .ok_or_else(|| anyhow!("--like {}: it is not a cell", ask.like))?;
        for gone in ["parts", "mirrored", "keep", "member", "unworded"] {
            cell.remove(gone);
        }
        cell.insert("cell".into(), json!(name));
        cell.insert("pictures".into(), json!([[sprite]]));
        cell.insert("frame_names".into(), json!([code]));
        // No frame of the slot is this cell's: a fit by frames finds none.
        cell.insert("frames".into(), json!([]));
        cell.insert("only".into(), json!(boxes));
        let label = match ask.label {
            Some(l) => l.to_owned(),
            None => format!(
                "{}, a part of {sprite}",
                cell.get("label").and_then(Value::as_str).unwrap_or("part")
            ),
        };
        cell.insert("label".into(), json!(label));
        let pose = match ask.pose {
            Some(p) => p.to_owned(),
            None => format!(
                "what {sprite} shows in its box{} {}",
                if said.len() == 1 { "" } else { "es" },
                said.join(" and ")
            ),
        };
        cell.insert("pose".into(), json!(pose));
    }
    let mut s = src;
    if let Some(image) = s["image"].as_str() {
        out.grid = Some((format!("{id}.png"), image.to_owned()));
    }
    s["id"] = json!(id);
    s["image"] = json!(format!("{id}.png"));
    s["out"] = json!(format!("{id}.out.png"));
    s["cells"] = json!([c]);
    v["sheets"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("{}: it has no sheets", file.display()))?
        .push(s);
    out.cell = name;
    out.sheet = id;
    out.from = from;
    out.text = Some(serde_json::to_string_pretty(&v)?);
    Ok(out)
}

/// Writes a plan: the sheets' file and the new sheet's empty grid where
/// the run has the one it copies. No record and no picture of a pose is
/// touched.
pub(crate) fn write(run: &Path, plan: &Plan) -> Result<()> {
    let Some(text) = &plan.text else {
        return Ok(());
    };
    let sheets = run.join("sheets");
    if let Some((to, from)) = &plan.grid {
        let (to, from) = (sheets.join(to), sheets.join(from));
        if from.is_file() && !to.is_file() {
            fs::copy(&from, &to).with_context(|| format!("writing {}", to.display()))?;
        }
    }
    let f = gp_mcp::pose::real(&sheets.join(SHEETS_FILE));
    fs::write(&f, text).with_context(|| format!("writing {}", f.display()))?;
    Ok(())
}

/// The plan in words, as the command prints it.
pub(crate) fn words(run: &Path, plan: &Plan, wrote: bool) -> String {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let boxes: Vec<String> = plan
        .boxes
        .iter()
        .map(|b| format!("{},{},{},{}", b[0], b[1], b[2], b[3]))
        .collect();
    let mut t = String::new();
    if plan.there {
        let _ = writeln!(
            t,
            "{}: nothing to do. {} is the cell of {} in {} ({}).",
            file.display(),
            plan.cell,
            plan.sprite,
            boxes.join(" and "),
            plan.boxes_from
        );
        return t;
    }
    let _ = writeln!(
        t,
        "{}: one new cell, {}, in the new sheet {} (a copy of {}).",
        file.display(),
        plan.cell,
        plan.sheet,
        plan.from
    );
    let _ = writeln!(
        t,
        "It stands for {} in {} ({}): its original is that sprite with all else cleared, cut from the game when the cell is first opened or made.",
        plan.sprite,
        boxes.join(" and "),
        plan.boxes_from
    );
    let _ = writeln!(
        t,
        "APPROVE keeps its pick in its record and fits nothing into the theme. An element record takes the pick as pose:{}@SHA and builds the file the theme lays over the sprite.",
        plan.cell
    );
    if wrote {
        let _ = writeln!(
            t,
            "Written. Look at it before any call (gp theme pose sheet GAME THEME {} -o FILE.png), then gp theme pose make with --look CELL for a part that is to match another pose.",
            plan.cell
        );
    } else {
        let _ = writeln!(t, "Nothing was written. With --write the sheets are.");
    }
    t
}

/// `gp theme pose part`.
pub(crate) fn run(run: &Path, theme: &Path, ask: &Ask, write_it: bool) -> Result<Outcome> {
    let p = plan(run, theme, ask)?;
    if write_it {
        write(run, &p)?;
    }
    let v = json!({
        "run": run,
        "wrote": write_it && p.text.is_some(),
        "cell": p.cell,
        "there": p.there,
        "sprite": p.sprite,
        "boxes": p.boxes,
        "boxes_from": p.boxes_from,
        "sheet": p.sheet,
        "from": p.from,
    });
    let text = words(run, &p, write_it);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests;
