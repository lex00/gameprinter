//! `gp theme pose banks`: a cell of a run's sheets for each colour bank
//! the board draws a figure's sprite codes in.
//!
//! The game draws one set of sprite codes as two or three characters, each
//! in its own colour bank. A run's sheets made from a kit that knew no
//! banks have one cell for the codes, so only one of those characters can
//! be worked on. This command brings such a run over. A cell that is
//! there keeps its name, its record, its candidates and its pictures, and
//! its pictures take the bank it is made in (`sprite-NAME` is
//! `sprite-NAME@K`). Each other bank gets a new cell in a new sheet, a
//! copy of the first with its pictures in that bank and the bank in its
//! name. It is the form the kit gives new sheets (theme_board_kit's
//! banked frames and `figures_by_bank`), so `gp theme fit --large` writes
//! each cell's picture under its own `pic NAME@K` line. Without --write it
//! lists what it would do and writes nothing; a second run finds nothing
//! to do.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use gp_look::board::split_banked;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_pose_editor::{BankCtx, pose_bank};
use crate::theme_sheet::{SHEETS_FILE, bank_named, sheet_letter};

/// A cell that is there and takes its bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    pub cell: String,
    pub bank: u8,
    /// What said the bank.
    pub why: &'static str,
    /// Each picture's name as it was and as it is now.
    pub renames: Vec<(String, String)>,
    /// Its kept original is cut again when it is next asked for: it has
    /// no candidate and is not approved.
    pub recut: bool,
    /// The bank its kept original shows, when that is another bank and
    /// the original stays (the pose has candidates or is approved).
    pub shows: Option<u8>,
}

/// A new cell: a copy of `of` in another bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Added {
    pub cell: String,
    pub of: String,
    pub bank: u8,
    /// The new sheet it is in, and the sheet that one copies.
    pub sheet: String,
    pub from: String,
}

/// What the command does to a run's sheets.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub moved: Vec<Moved>,
    pub added: Vec<Added>,
    /// Cells of a code in several banks left as they are, with why.
    pub plain: Vec<(String, String)>,
    /// The sheets' file as it is to be written; None with nothing to do.
    pub text: Option<String>,
    /// Each new sheet's empty grid and the grid it is a copy of.
    pub grids: Vec<(String, String)>,
}

const BY_FIT: &str = "the bank its character or its fit says";
const BY_NAME: &str = "the bank of the poses of its name";
const BY_MOST: &str = "the bank the game shows it in most";
const BY_FREE: &str = "the lowest bank no other cell of these codes has";

/// A pose among the cells: its slot, and its pictures and their places,
/// sorted.
pub(crate) type Key = (String, Vec<(String, String)>);

/// A cell's pictures, a figure's parts first: each with its place, none
/// for a picture that is a whole frame.
pub(crate) fn pictures_of(cell: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for p in cell["parts"].as_array().into_iter().flatten() {
        if let Some(n) = p["picture"].as_str() {
            out.push((n.to_owned(), p["at"].to_string()));
        }
    }
    for row in cell["pictures"].as_array().into_iter().flatten() {
        for n in row.as_array().into_iter().flatten() {
            if let Some(n) = n.as_str() {
                out.push((n.to_owned(), String::new()));
            }
        }
    }
    out
}

pub(crate) fn key_of(cell: &Value) -> Key {
    let mut k = pictures_of(cell);
    k.sort();
    (cell["slot"].as_str().unwrap_or_default().to_owned(), k)
}

/// The picture that says whose cell it is: a figure's first part (its
/// body), else its first frame's first picture.
fn first_picture(cell: &Value) -> Option<String> {
    pictures_of(cell).into_iter().next().map(|(n, _)| n)
}

/// A pose's name, the words before its first colon, with no bank in it;
/// and the rest.
fn name_of(pose: &str) -> Option<(&str, &str)> {
    let i = pose.find(':').filter(|i| (1..90).contains(i))?;
    let name = &pose[..i];
    let name = match name.rsplit_once(", bank ") {
        Some((head, "0" | "1" | "2" | "3")) => head,
        _ => name,
    };
    Some((name, &pose[i..]))
}

/// The plan for `run`: `ctx` is the theme its poses are fitted into and
/// the board's banks, `most` each sprite's bank in the frames it showed
/// in most (`theme_board::read_banks`). It writes nothing.
#[allow(clippy::too_many_lines)]
pub(crate) fn plan(run: &Path, ctx: &BankCtx, most: &BTreeMap<String, u8>) -> Result<Plan> {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let text =
        gp_theme_records::sheets::read_text(&file).map_err(|e| anyhow::anyhow!("reading {e}"))?;
    let mut v: Value =
        serde_json::from_str(&text).with_context(|| format!("reading {}", file.display()))?;
    let Some(banks) = ctx.banks.as_ref() else {
        bail!(
            "the game has no board sheet that says which colour banks its sprites show in: run gp theme look sheet for it first"
        );
    };
    let in_bank = |picture: &str, b: u8| -> String {
        let base = split_banked(picture).map_or(picture, |(base, _)| base);
        if base.starts_with("sprite-") && banks.get(base).is_some_and(|k| k.contains(&b)) {
            format!("{base}@{b}")
        } else {
            base.to_owned()
        }
    };
    // A cell with every picture in the bank `b` where the board shows its
    // code there; a part it shows in another bank only keeps its own name.
    let rebank = |cell: &Value, b: u8| -> Value {
        let mut c = cell.clone();
        for list in ["parts", "mirrored"] {
            let parts = c.get_mut(list).and_then(Value::as_array_mut);
            for p in parts.into_iter().flatten() {
                if let Some(n) = p["picture"].as_str() {
                    p["picture"] = json!(in_bank(n, b));
                }
            }
        }
        let rows = c.get_mut("pictures").and_then(Value::as_array_mut);
        for row in rows.into_iter().flatten() {
            for n in row.as_array_mut().into_iter().flatten() {
                if let Some(s) = n.as_str() {
                    *n = json!(in_bank(s, b));
                }
            }
        }
        c
    };
    let count = v["sheets"].as_array().map_or(0, Vec::len);
    let cells_in = |v: &Value, si: usize| v["sheets"][si]["cells"].as_array().map_or(0, Vec::len);

    // The poses a bank's cell already draws.
    let mut have: BTreeSet<Key> = BTreeSet::new();
    for si in 0..count {
        for ci in 0..cells_in(&v, si) {
            let c = &v["sheets"][si]["cells"][ci];
            if first_picture(c).is_some_and(|n| split_banked(&n).is_some()) {
                have.insert(key_of(c));
            }
        }
    }

    let mut out = Plan::default();
    // The cells of a code in several banks that take one, and what their
    // fit or their character says of it. The poses of one name (the words
    // before the colon: one figure of the game's) take one bank together.
    struct Open {
        at: (usize, usize),
        name: String,
        first: String,
        group: String,
        said: Option<u8>,
        /// It has candidates, made from an original in the bank it shows
        /// in most.
        worked: bool,
    }
    let mut open: Vec<Open> = Vec::new();
    for si in 0..count {
        for ci in 0..cells_in(&v, si) {
            let c = &v["sheets"][si]["cells"][ci];
            let (Some(name), Some(first)) = (c["cell"].as_str(), first_picture(c)) else {
                continue;
            };
            if split_banked(&first).is_some() || banks.get(&first).is_none_or(|k| k.len() < 2) {
                continue;
            }
            let said = match pose_bank(run, &ctx.theme, name, Some(banks)) {
                Ok(Some(k)) => Some(k),
                Ok(None) => {
                    out.plain.push((
                        name.to_owned(),
                        "it was fitted with no bank, so its picture is every bank's: kept as it is"
                            .into(),
                    ));
                    continue;
                }
                Err(_) if gp_mcp::pose::approved(run, name) => {
                    out.plain.push((
                        name.to_owned(),
                        "it is approved and nothing says its bank: kept as it is".into(),
                    ));
                    continue;
                }
                Err(_) => None,
            };
            let slot = c["slot"].as_str().unwrap_or_default();
            let group = match name_of(c["pose"].as_str().unwrap_or_default()) {
                Some((n, _)) => format!("{slot}\n{n}"),
                None => format!("{slot}\n\n{name}"),
            };
            open.push(Open {
                at: (si, ci),
                name: name.to_owned(),
                first,
                group,
                said,
                worked: !gp_mcp::pose::candidates(run, name).is_empty(),
            });
        }
    }
    // A name's bank: the one a pose of it is fitted or said under, else
    // the one most of its poses with candidates were made in, else the one
    // most of its poses are shown in most, the lowest of equals.
    let mut of_group: BTreeMap<&str, u8> = BTreeMap::new();
    let mut votes: BTreeMap<&str, BTreeMap<u8, usize>> = BTreeMap::new();
    for o in &open {
        if let Some(k) = o.said {
            of_group.entry(&o.group).or_insert(k);
        } else if let Some(k) = most.get(&o.first) {
            *votes.entry(&o.group).or_default().entry(*k).or_default() +=
                if o.worked { 1000 } else { 1 };
        }
    }
    for (g, v) in votes {
        if let Some((k, _)) = v.iter().max_by_key(|(k, n)| (**n, std::cmp::Reverse(**k))) {
            of_group.entry(g).or_insert(*k);
        }
    }
    for o in &open {
        let (si, ci) = o.at;
        let c = v["sheets"][si]["cells"][ci].clone();
        let shown = &banks[&o.first];
        let free = |b: &u8| shown.contains(b) && !have.contains(&key_of(&rebank(&c, *b)));
        let own = most.get(&o.first).copied();
        let picked = o
            .said
            .map(|k| (k, BY_FIT))
            .filter(|(k, _)| free(k))
            .or_else(|| {
                let k = of_group
                    .get(o.group.as_str())
                    .copied()
                    .filter(|k| free(k))?;
                Some((
                    k,
                    if o.said.is_none() && own == Some(k) {
                        BY_MOST
                    } else {
                        BY_NAME
                    },
                ))
            })
            .or_else(|| own.filter(|k| free(k)).map(|k| (k, BY_MOST)))
            .or_else(|| {
                shown
                    .iter()
                    .copied()
                    .find(|k| free(k))
                    .map(|k| (k, BY_FREE))
            });
        let Some((bank, why)) = picked.filter(|(k, _)| o.said.is_none_or(|s| s == *k)) else {
            out.plain.push((
                o.name.clone(),
                match o.said {
                    Some(k) => format!("bank {k} of its codes has a cell already: kept as it is"),
                    None => "every bank of its codes has a cell already: kept as it is".into(),
                },
            ));
            continue;
        };
        let new = rebank(&c, bank);
        have.insert(key_of(&new));
        let mut renames: Vec<(String, String)> = Vec::new();
        for (a, b) in pictures_of(&c).into_iter().zip(pictures_of(&new)) {
            if a.0 != b.0 && !renames.contains(&(a.0.clone(), b.0.clone())) {
                renames.push((a.0, b.0));
            }
        }
        v["sheets"][si]["cells"][ci] = new;
        let worked = gp_mcp::pose::approved(run, &o.name)
            || !gp_mcp::pose::candidates(run, &o.name).is_empty();
        let kept = gp_mcp::pose::original_path(run, &o.name).is_file();
        out.moved.push(Moved {
            cell: o.name.clone(),
            bank,
            why,
            renames,
            recut: !worked && kept,
            shows: own.filter(|k| *k != bank && worked && kept),
        });
    }

    // Each other bank of a bank's cell gets a cell, in a new sheet for the
    // sheet and the bank: the copies keep the first sheet's boxes, so no
    // two cells of a sheet share one.
    let mut wanted: BTreeMap<(usize, u8), Vec<(usize, Value)>> = BTreeMap::new();
    for si in 0..count {
        for ci in 0..cells_in(&v, si) {
            let c = &v["sheets"][si]["cells"][ci];
            let Some(first) = first_picture(c) else {
                continue;
            };
            let Some((base, own)) = split_banked(&first) else {
                continue;
            };
            for b in banks.get(base).into_iter().flatten().filter(|b| **b != own) {
                let new = rebank(c, *b);
                if have.insert(key_of(&new)) {
                    wanted.entry((si, *b)).or_default().push((ci, new));
                }
            }
        }
    }
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for s in v["sheets"].as_array().into_iter().flatten() {
        ids.extend(s["id"].as_str().map(str::to_owned));
        for c in s["cells"].as_array().into_iter().flatten() {
            names.extend(c["cell"].as_str().map(str::to_owned));
        }
    }
    let number = |cell: &str| {
        cell.trim_start_matches(|ch: char| !ch.is_ascii_digit())
            .to_owned()
    };
    let mut next = count;
    let mut sheets_new: Vec<Value> = Vec::new();
    for ((si, bank), cells) in wanted {
        let src = v["sheets"][si].clone();
        let from = src["id"].as_str().unwrap_or_default().to_owned();
        // The next sheet number and letter no sheet or cell has.
        let (id, letter) = loop {
            let id = format!("sheet-{:02}", next + 1);
            let letter = sheet_letter(next);
            next += 1;
            let clash = ids.contains(&id)
                || cells.iter().any(|(ci, _)| {
                    let of = src["cells"][*ci]["cell"].as_str().unwrap_or_default();
                    names.contains(&format!("{letter}{}", number(of)))
                });
            if !clash {
                break (id, letter);
            }
        };
        ids.insert(id.clone());
        let mut made = Vec::new();
        for (ci, mut c) in cells {
            let of = src["cells"][ci]["cell"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let name = format!("{letter}{}", number(&of));
            names.insert(name.clone());
            c["cell"] = json!(name);
            // The bank in the cell's name, which the pose editor groups a
            // character's poses by; in its label where its words have no
            // name.
            let pose = c["pose"].as_str().unwrap_or_default().to_owned();
            let named =
                name_of(&pose).and_then(|(n, rest)| bank_named(&format!("{n}{rest}"), bank));
            match named {
                Some(p) => c["pose"] = json!(p),
                None => {
                    let label = c["label"].as_str().unwrap_or_default();
                    let label = label
                        .rsplit_once(", bank ")
                        .map_or(label, |(head, _)| head)
                        .to_owned();
                    c["label"] = json!(format!("{label}, bank {bank}"));
                }
            }
            out.added.push(Added {
                cell: name,
                of,
                bank,
                sheet: id.clone(),
                from: from.clone(),
            });
            made.push(c);
        }
        let mut s = src;
        if let Some(image) = s["image"].as_str() {
            out.grids.push((format!("{id}.png"), image.to_owned()));
        }
        s["id"] = json!(id);
        s["image"] = json!(format!("{id}.png"));
        s["out"] = json!(format!("{id}.out.png"));
        s["cells"] = json!(made);
        sheets_new.push(s);
    }
    if out.moved.is_empty() && out.added.is_empty() {
        return Ok(out);
    }
    v["sheets"]
        .as_array_mut()
        .ok_or_else(|| anyhow!("{}: it has no sheets", file.display()))?
        .extend(sheets_new);
    out.text = Some(serde_json::to_string_pretty(&v)?);
    Ok(out)
}

/// Writes a plan: the sheets' file, each new sheet's empty grid where the
/// run has the one it copies, and the kept original and piece of each
/// moved pose that is to be cut again. Records, candidates and kept
/// pictures are not touched.
pub(crate) fn write(run: &Path, plan: &Plan) -> Result<()> {
    let Some(text) = &plan.text else {
        return Ok(());
    };
    let sheets = run.join("sheets");
    for (to, from) in &plan.grids {
        let (to, from) = (sheets.join(to), sheets.join(from));
        if from.is_file() && !to.is_file() {
            fs::copy(&from, &to).with_context(|| format!("writing {}", to.display()))?;
        }
    }
    let f = gp_mcp::pose::real(&sheets.join(SHEETS_FILE));
    gp_theme_records::sheets::write_text(&f, &text).map_err(|e| anyhow::anyhow!(e))?;
    for m in plan.moved.iter().filter(|m| m.recut) {
        let safe = gp_mcp::pose::safe(&m.cell);
        for old in [
            gp_mcp::pose::original_path(run, &m.cell),
            run.join("pieces").join(format!("{safe}.png")),
            run.join("pieces").join(format!("{safe}.outline.png")),
        ] {
            if old.is_file() {
                fs::remove_file(&old).with_context(|| format!("removing {}", old.display()))?;
            }
        }
    }
    Ok(())
}

/// The plan in words, as the command prints it.
pub(crate) fn words(run: &Path, plan: &Plan, wrote: bool) -> String {
    let file = gp_mcp::pose::real(&run.join("sheets").join(SHEETS_FILE));
    let mut t = String::new();
    if plan.text.is_none() {
        let _ = writeln!(
            t,
            "{}: nothing to do. Every cell whose codes the board shows in several colour banks is one bank's, and each bank has its cell.",
            file.display()
        );
    } else {
        let sheets: BTreeSet<&str> = plan.added.iter().map(|a| a.sheet.as_str()).collect();
        let _ = writeln!(
            t,
            "{}: {} cells take their colour bank, {} new cells in {} new sheets.",
            file.display(),
            plan.moved.len(),
            plan.added.len(),
            sheets.len()
        );
    }
    if !plan.moved.is_empty() {
        let _ = writeln!(
            t,
            "Takes its bank. The cell keeps its name, its record, its candidates and its pictures; only its pictures' names change:"
        );
        for m in &plan.moved {
            let renames: Vec<String> = m
                .renames
                .iter()
                .map(|(a, b)| format!("{a} is {b}"))
                .collect();
            let _ = write!(
                t,
                "  {} bank {} ({}): {}",
                m.cell,
                m.bank,
                m.why,
                renames.join(", ")
            );
            if m.recut {
                let _ = write!(t, "; its original is cut again when next asked for");
            }
            if let Some(k) = m.shows {
                let _ = write!(
                    t,
                    "; its kept original shows bank {k} and stays, since the pose has work made from it"
                );
            }
            t.push('\n');
        }
    }
    let mut by_sheet: BTreeMap<(&str, &str, u8), Vec<String>> = BTreeMap::new();
    for a in &plan.added {
        by_sheet
            .entry((&a.sheet, &a.from, a.bank))
            .or_default()
            .push(format!("{} of {}", a.cell, a.of));
    }
    if !by_sheet.is_empty() {
        let _ = writeln!(
            t,
            "New cells, each a copy of a cell in another bank, with the bank in its name:"
        );
        let mut rows: Vec<_> = by_sheet.into_iter().collect();
        rows.sort_by_key(|((sheet, _, _), _)| (sheet.len(), (*sheet).to_owned()));
        for ((sheet, from, bank), cells) in rows {
            let _ = writeln!(
                t,
                "  {sheet} (a copy of {from}), bank {bank}: {}",
                cells.join(", ")
            );
        }
    }
    if !plan.plain.is_empty() {
        let _ = writeln!(t, "Left as they are:");
        for (cell, why) in &plan.plain {
            let _ = writeln!(t, "  {cell}: {why}");
        }
    }
    if plan.text.is_some() {
        if wrote {
            let _ = writeln!(
                t,
                "Written. In a run linked to its source (gp theme pose move) sheets/sheets.json is the games checkout's, and a commit lands it. Look at a new cell before any call: gp theme pose sheet GAME THEME CELL... --banks -o FILE.png."
            );
        } else {
            let _ = writeln!(t, "Nothing was written. With --write the sheets are.");
        }
    }
    t
}

/// `gp theme pose banks`.
pub(crate) fn run(
    run: &Path,
    ctx: &BankCtx,
    most: &BTreeMap<String, u8>,
    write_it: bool,
) -> Result<Outcome> {
    let p = plan(run, ctx, most)?;
    if write_it {
        write(run, &p)?;
    }
    let v = json!({
        "run": run,
        "wrote": write_it && p.text.is_some(),
        "moved": p.moved.iter().map(|m| json!({
            "cell": m.cell, "bank": m.bank, "why": m.why, "renames": m.renames,
            "recut": m.recut, "original_shows": m.shows,
        })).collect::<Vec<_>>(),
        "added": p.added.iter().map(|a| json!({
            "cell": a.cell, "of": a.of, "bank": a.bank, "sheet": a.sheet, "from": a.from,
        })).collect::<Vec<_>>(),
        "plain": p.plain,
    });
    let text = words(run, &p, write_it);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests;
