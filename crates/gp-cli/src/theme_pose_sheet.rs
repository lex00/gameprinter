//! `gp theme pose sheet`: one picture for a person's picks
//! (docs/theme-kit.md, "A new character's poses"). For each pose named it
//! draws the original over a candidate, both large, and under them the
//! candidate at the game's size, on the flat magenta the pictures use.
//! It reads the run folder and writes the one file named, and for a
//! pose never made the original it lacks ([`editor::pose_original`]).

use std::path::Path;

use anyhow::{Result, anyhow, bail};
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;
use crate::mechanic::server as editor;

/// The side of a large picture's square.
pub(crate) const SIDE: u32 = 260;
/// The space between pictures and at the sheet's edges.
pub(crate) const PAD: u32 = 10;
/// The height of a line of text.
pub(crate) const LINE: u32 = 24;
/// The original the editor keeps is this many pixels a game pixel.
const ORIGINAL_SCALE: u32 = 4;
/// The candidate at the game's size is drawn this many times as large.
const GAME_ZOOM: u32 = 3;

const KEY: [u8; 4] = [255, 0, 255, 255];
const GROUND: [u8; 4] = [40, 40, 46, 255];
const INK: [u8; 4] = [255, 255, 255, 255];

/// One column of the sheet: a pose's original over one candidate.
struct Column {
    cell: String,
    original: Rgba,
    /// The candidate with its line; none for a pose with no candidate.
    candidate: Option<(pose::Candidate, Rgba)>,
    /// With `--banks`: the colour bank the original is drawn in, and
    /// whether it is the pose's own.
    bank: Option<(u8, bool)>,
    /// What the paste clears of the candidate, as an approval would.
    cut: Option<Cut>,
    /// The colour the pose is sent on and its pictures are padded with:
    /// its character's ground, else the key (GitHub issue 229).
    ground: [u8; 4],
}

/// The ground `cell` is sent on, as a pixel: its character's ground, else
/// the key.
fn ground_of(run: &Path, cell: &str) -> [u8; 4] {
    gp_mcp::layers::ground_of(run, cell).map_or(KEY, |[r, g, b]| [r, g, b, 255])
}

/// What the paste makes of a candidate (`theme_fit::clear_ground`, on the
/// ground its character is sent on): the counts a person reads before
/// approving, since the sheet shows the candidate whole on its ground and
/// an approval fits it with the ground cut away.
#[derive(Clone, Copy)]
pub(crate) struct Cut {
    pub(crate) ground: Option<[u8; 3]>,
    /// The figure's pixels after the cut.
    pub(crate) figure: usize,
    /// Pixels inside the figure cleared as ground it shuts in: holes in
    /// the fitted picture when they were the figure's own colour.
    pub(crate) pockets: usize,
    /// Pixels near the ground's colour kept as the figure's own: the
    /// ground's colour in the fitted picture when they were ground.
    pub(crate) left: usize,
}

/// The least count of pixels a cut takes or leaves inside the figure that
/// the pending page shows a picture of ([`Cut::large`]).
const LARGE_LEAST: usize = 64;

impl Cut {
    pub(crate) fn of(run: &Path, cell: &str, candidate: &Rgba) -> Self {
        let sent = gp_mcp::layers::ground_of(run, cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1);
        let own = crate::theme_fit::own_colours(run, cell);
        let g = crate::theme_fit::clear_ground(candidate, Some(sent), &own);
        Cut {
            ground: g.ground,
            figure: g.figure,
            pockets: g.pockets,
            left: g.left,
        }
    }

    /// The share of the figure and its pockets that the pockets are, in
    /// hundredths of a percent.
    pub(crate) fn pocket_share(self) -> u64 {
        (self.pockets as u64 * 10_000) / (self.figure + self.pockets).max(1) as u64
    }

    /// Whether what the cut takes from inside the figure and the ground it
    /// leaves are large enough to show (the pending page's picture of the
    /// cut): 64 pixels together and a two-hundredth of the figure. A few
    /// pixels at an edge are the rim the fit smooths anyway.
    pub(crate) fn large(self) -> bool {
        let n = self.pockets + self.left;
        n >= LARGE_LEAST && n * 200 >= self.figure + self.pockets
    }

    /// The cut as the sheet's JSON and the pending route say it.
    pub(crate) fn json(self) -> Value {
        json!({
            "ground": self.ground,
            "figure": self.figure,
            "pockets": self.pockets,
            "pocket_share": self.pocket_share() as f64 / 10_000.0,
            "ground_left": self.left,
        })
    }
}

/// A picture over its flat ground (the key, or its character's ground),
/// every pixel opaque.
fn on_key(img: &Rgba, ground: [u8; 4]) -> Rgba {
    let mut out = img.clone();
    for p in &mut out.pixels {
        let a = u32::from(p[3]);
        for (c, k) in p.iter_mut().zip(ground).take(3) {
            *c = ((u32::from(*c) * a + u32::from(k) * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
    out
}

/// A picture fitted into `w` by `h` keeping its shape: a larger one by
/// area averaging, a smaller one by whole pixels.
fn fitted(img: &Rgba, w: u32, h: u32) -> Rgba {
    if img.width == 0 || img.height == 0 {
        return Rgba::new(0, 0);
    }
    let k = (f64::from(w) / f64::from(img.width)).min(f64::from(h) / f64::from(img.height));
    let (tw, th) = (
        ((f64::from(img.width) * k) as u32).clamp(1, w),
        ((f64::from(img.height) * k) as u32).clamp(1, h),
    );
    if tw < img.width {
        crate::theme_fit::area_scale(img, tw, th)
    } else {
        crate::theme_paper::scale_to(img, tw, th)
    }
}

fn paste(sheet: &mut Rgba, img: &Rgba, x: u32, y: u32) {
    for j in 0..img.height {
        for i in 0..img.width {
            sheet.set(x + i, y + j, img.get(i, j));
        }
    }
}

/// A square of the flat `ground` at `x`, `y` with `img` fitted into its
/// middle: a narrow pose is padded with the colour it is drawn on, so a
/// column is one colour (GitHub issue 229).
fn large(sheet: &mut Rgba, img: Option<&Rgba>, x: u32, y: u32, ground: [u8; 4]) {
    for j in y..y + SIDE {
        for i in x..x + SIDE {
            sheet.set(i, j, ground);
        }
    }
    if let Some(img) = img {
        let f = fitted(img, SIDE, SIDE);
        paste(
            sheet,
            &f,
            x + (SIDE - f.width) / 2,
            y + (SIDE - f.height) / 2,
        );
    }
}

/// The candidate at the game's size: as large as the original is in game
/// pixels.
fn at_game_size(original: &Rgba, candidate: &Rgba) -> Rgba {
    let (w, h) = (
        (original.width / ORIGINAL_SCALE).max(1),
        (original.height / ORIGINAL_SCALE).max(1),
    );
    crate::theme_fit::area_scale(candidate, w, h)
}

/// The poses whose record names `character`, in the order of their names.
fn cells_of(run: &Path, character: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_owned))
        .filter(|c| {
            pose::read(run, c).is_some_and(|r| {
                r.layers
                    .as_ref()
                    .map_or(r.character.as_str(), |p| p.character.as_str())
                    == character
            })
        })
        .collect();
    out.sort();
    out
}

/// [`sheet_with`] with no word on colour banks.
#[cfg(test)]
pub(crate) fn sheet(
    run: &Path,
    cells: &[String],
    character: Option<&str>,
    all: bool,
) -> Result<(Rgba, Value)> {
    sheet_with(run, cells, character, all, None, false)
}

/// The columns of `--banks`: each pose's original once for each colour
/// bank the board shows its first picture in, cut now with no call, so
/// the characters the game draws with one set of sprite codes can be
/// told apart before any call is paid for (GitHub issue 137). A pose the
/// board shows in one bank, or says nothing of, has its kept original.
fn bank_columns(run: &Path, cells: &[String], ctx: &editor::BankCtx) -> Result<Vec<Column>> {
    let mut columns = Vec::new();
    for cell in cells {
        let shown = editor::pose_banks_shown(run, ctx, cell);
        let own = editor::piece_bank(run, ctx, cell).ok().flatten();
        if shown.len() < 2 {
            editor::pose_original(run, cell, Some(ctx)).map_err(|e| anyhow!("{e}"))?;
            let b = editor::pose_thumb(run, cell)
                .ok_or_else(|| anyhow!("{cell}: the run folder has no original of it"))?;
            let img = Rgba::from_png(&b).map_err(|e| anyhow!("{cell}: its original: {e}"))?;
            let ground = ground_of(run, cell);
            columns.push(Column {
                cell: cell.clone(),
                original: on_key(&img, ground),
                candidate: None,
                bank: shown.first().map(|k| (*k, true)),
                cut: None,
                ground,
            });
            continue;
        }
        let ground = ground_of(run, cell);
        for k in shown {
            let img = editor::pose_in_bank(run, cell, k).map_err(|e| anyhow!("{e}"))?;
            columns.push(Column {
                cell: cell.clone(),
                original: on_key(&img, ground),
                candidate: None,
                bank: Some((k, own == Some(k))),
                cut: None,
                ground,
            });
        }
    }
    Ok(columns)
}

/// The sheet of `cells` (none: every pose of `character`) from the run
/// folder: the picture and what it holds. `all`: a column for every
/// candidate whose picture is there, else for the newest. `ctx` is what
/// each pose's colour bank is decided from, so an original made now is
/// cut in it. `banks`: the originals alone, one column for each bank
/// ([`bank_columns`]).
pub(crate) fn sheet_with(
    run: &Path,
    cells: &[String],
    character: Option<&str>,
    all: bool,
    ctx: Option<&editor::BankCtx>,
    banks: bool,
) -> Result<(Rgba, Value)> {
    let cells: Vec<String> = match (cells.is_empty(), character) {
        (false, _) => cells.to_vec(),
        (true, Some(c)) => {
            let found = cells_of(run, c);
            if found.is_empty() {
                bail!("no pose of this run has a record that names the character {c}");
            }
            found
        }
        (true, None) => bail!("name the poses (CELL...), or the character with --character NAME"),
    };
    let mut columns = match (banks, ctx) {
        (true, Some(ctx)) => bank_columns(run, &cells, ctx)?,
        (true, None) => bail!("--banks reads the board's colour banks, and none are known here"),
        (false, _) => Vec::new(),
    };
    for cell in cells.iter().filter(|_| !banks) {
        // The original is made now when the run keeps none, as the pose
        // editor makes it (GitHub issue 140).
        let why = editor::pose_original(run, cell, ctx).err();
        let original = editor::pose_thumb(run, cell)
            .ok_or_else(|| {
                anyhow!(
                    "{cell}: the run folder has no original of it{}",
                    why.map_or_else(String::new, |w| format!(" ({w})"))
                )
            })
            .and_then(|b| Rgba::from_png(&b).map_err(|e| anyhow!("{cell}: its original: {e}")))?;
        let ground = ground_of(run, cell);
        let original = on_key(&original, ground);
        let mut with: Vec<(pose::Candidate, Rgba)> = pose::candidates(run, cell)
            .into_iter()
            .filter(|c| !c.pruned)
            .filter_map(|c| {
                let img = Rgba::load(&pose::picture(run, cell, &c.sha256)).ok()?;
                Some((c, img))
            })
            .collect();
        if !all {
            with = with.pop().into_iter().collect();
        }
        if with.is_empty() {
            columns.push(Column {
                cell: cell.clone(),
                original: original.clone(),
                candidate: None,
                bank: None,
                cut: None,
                ground,
            });
        }
        for (c, img) in with {
            columns.push(Column {
                cell: cell.clone(),
                original: original.clone(),
                cut: Some(Cut::of(run, cell, &img)),
                candidate: Some((c, on_key(&img, ground))),
                bank: None,
                ground,
            });
        }
    }
    // The band of pictures at the game's size is as high as its tallest.
    let band = columns
        .iter()
        .map(|c| (c.original.height / ORIGINAL_SCALE).max(1) * GAME_ZOOM)
        .max()
        .unwrap_or(0);
    let head = if character.is_some() { 2 * LINE } else { LINE };
    let n = columns.len() as u32;
    let (w, h) = (n * (SIDE + PAD) + PAD, head + 2 * (SIDE + PAD) + band + PAD);
    let mut out = Rgba::new(w, h);
    out.pixels.fill(GROUND);
    if let Some(c) = character {
        crate::theme_sheet::text(&mut out, PAD, 6, c, 2, INK, w - 2 * PAD);
    }
    let mut said = Vec::new();
    for (i, c) in columns.iter().enumerate() {
        let x = PAD + i as u32 * (SIDE + PAD);
        let (y_original, y_candidate) = (head, head + SIDE + PAD);
        let y_game = y_candidate + SIDE + PAD;
        let words = match &c.candidate {
            Some((k, _)) => format!(
                "{} R{}{}",
                c.cell,
                k.round,
                k.outline
                    .map(|o| format!(" OUTLINE {o:.2}"))
                    .unwrap_or_default()
            ),
            None => match c.bank {
                Some((k, true)) => format!("{} BANK {k} OWN", c.cell),
                Some((k, false)) => format!("{} BANK {k}", c.cell),
                None => format!("{} NO CANDIDATE", c.cell),
            },
        };
        crate::theme_sheet::text(&mut out, x, head - LINE + 6, &words, 2, INK, SIDE);
        large(&mut out, Some(&c.original), x, y_original, c.ground);
        large(
            &mut out,
            c.candidate.as_ref().map(|k| &k.1),
            x,
            y_candidate,
            c.ground,
        );
        let mut col = json!({
            "cell": c.cell,
            "x": x,
            "original": [x, y_original, SIDE, SIDE],
            "candidate": [x, y_candidate, SIDE, SIDE],
        });
        if let Some((k, own)) = c.bank {
            col["bank"] = json!(k);
            col["own"] = json!(own);
        }
        if let Some((k, img)) = &c.candidate {
            let small = at_game_size(&c.original, img);
            let shown = crate::theme_paper::scale_to(
                &small,
                small.width * GAME_ZOOM,
                small.height * GAME_ZOOM,
            );
            paste(&mut out, &shown, x, y_game);
            col["sha256"] = json!(k.sha256);
            col["round"] = json!(k.round);
            col["outline"] = json!(k.outline);
            col["game_size"] = json!([small.width, small.height]);
            col["at_game_size"] = json!([x, y_game, shown.width, shown.height]);
            if let Some(cut) = c.cut {
                col["paste"] = cut.json();
            }
        }
        said.push(col);
    }
    Ok((
        out,
        json!({"size": [w, h], "cells": cells, "columns": said}),
    ))
}

/// What an approval's paste would cut from each candidate, in words: the
/// sheet shows a candidate whole on its ground, so the holes an approval
/// would make and the ground it would leave are said, by cell. Empty when
/// no candidate has either.
fn cuts_said(v: &Value) -> String {
    let mut cuts = String::new();
    for c in v["columns"].as_array().into_iter().flatten() {
        let (pockets, left) = (
            c["paste"]["pockets"].as_u64().unwrap_or(0),
            c["paste"]["ground_left"].as_u64().unwrap_or(0),
        );
        if pockets == 0 && left == 0 {
            continue;
        }
        let mut said = Vec::new();
        if pockets > 0 {
            said.push(format!(
                "{pockets} pixels inside the figure are cleared as ground it shuts in ({:.1}% of it)",
                c["paste"]["pocket_share"].as_f64().unwrap_or(0.0) * 100.0
            ));
        }
        if left > 0 {
            said.push(format!(
                "{left} pixels near the ground's colour stay as the figure's own"
            ));
        }
        cuts.push_str(&format!(
            "  {} R{}: {}\n",
            c["cell"].as_str().unwrap_or(""),
            c["round"].as_u64().unwrap_or(0),
            said.join("; ")
        ));
    }
    if cuts.is_empty() {
        return cuts;
    }
    let mut text = String::from(
        "the cut an approval makes, where it takes or leaves something inside the figure (holes if what is cleared was the figure's colour, ground showing if what stays was ground; a ground of another colour for the character, `ground` in its record, parts them):\n",
    );
    text.push_str(&cuts);
    text
}

/// `gp theme pose sheet`.
pub(crate) fn run(
    run: &Path,
    cells: &[String],
    character: Option<&str>,
    all: bool,
    ctx: &editor::BankCtx,
    banks: bool,
    out: &Path,
) -> Result<Outcome> {
    if !std::fs::exists(run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    let (img, mut v) = sheet_with(run, cells, character, all, Some(ctx), banks)?;
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, img.png())?;
    let columns = v["columns"].as_array().map_or(0, Vec::len);
    let without: Vec<&str> = v["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c.get("sha256").is_none())
        .filter_map(|c| c["cell"].as_str())
        .collect();
    let mut text = format!(
        "{}: {} by {}, {columns} column{} of {} pose{}, the original over the candidate and the candidate at the game's size under them\n",
        out.display(),
        img.width,
        img.height,
        if columns == 1 { "" } else { "s" },
        v["cells"].as_array().map_or(0, Vec::len),
        if v["cells"].as_array().map_or(0, Vec::len) == 1 {
            ""
        } else {
            "s"
        },
    );
    if banks {
        text = format!(
            "{}: {} by {}, {columns} column{}: each pose's original in each colour bank the board shows it in, with BANK K over it and OWN on the pose's own. One character is one bank: pick his, and give it to gp theme pose make as --bank K\n",
            out.display(),
            img.width,
            img.height,
            if columns == 1 { "" } else { "s" },
        );
    } else if !without.is_empty() {
        text.push_str(&format!("no candidate yet: {}\n", without.join(", ")));
    }
    if !banks {
        text.push_str(&cuts_said(&v));
    }
    v["out"] = json!(out);
    v["run"] = json!(run);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(colour: [u8; 4], w: u32, h: u32) -> Rgba {
        let mut p = Rgba::new(w, h);
        p.pixels.fill(colour);
        p
    }

    fn candidate(run: &Path, d: &Path, cell: &str, colour: [u8; 4], outline: f64) -> String {
        let f = d.join("made.png");
        std::fs::write(&f, figure(colour, 128, 128).png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(outline),
            prompt: "Draw the guest.",
            refs: vec!["orig".into()],
        };
        pose::add_candidate(run, cell, &f, &made).unwrap().sha256
    }

    /// The sheet says what an approval's paste would cut from a candidate:
    /// the pixels cleared inside the figure and the ground-coloured ones
    /// kept, by cell (GitHub issue 237).
    #[test]
    fn the_sheet_says_what_the_paste_cuts_from_a_candidate() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        std::fs::create_dir_all(pose::original_path(&run, "Y01").parent().unwrap()).unwrap();
        std::fs::write(
            pose::original_path(&run, "Y01"),
            figure([9, 9, 9, 255], 64, 64).png(),
        )
        .unwrap();
        // A dark figure on magenta with a pocket of the ground in it and a
        // dimmer pink patch of its own.
        let mut img = figure([249, 47, 239, 255], 64, 64);
        for y in 8..56 {
            for x in 8..56 {
                let c = if (16..24).contains(&x) && (16..24).contains(&y) {
                    [247, 66, 208, 255]
                } else if (32..40).contains(&x) && (16..24).contains(&y) {
                    [228, 60, 215, 255]
                } else {
                    [40, 30, 90, 255]
                };
                img.set(x, y, c);
            }
        }
        let f = d.path().join("made.png");
        std::fs::write(&f, img.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw the guest.",
            refs: vec!["orig".into()],
        };
        pose::add_candidate(&run, "Y01", &f, &made).unwrap();
        let (_, v) = sheet_with(&run, &["Y01".to_owned()], None, false, None, false).unwrap();
        let paste = &v["columns"][0]["paste"];
        let said = cuts_said(&v);
        assert_eq!(paste["ground"], json!([249, 47, 239]));
        assert_eq!(paste["figure"], json!(48 * 48 - 64));
        assert_eq!(paste["pockets"], json!(64));
        assert_eq!(paste["ground_left"], json!(64));
        assert!(
            said.contains(
                "Y01 R1: 64 pixels inside the figure are cleared as ground it shuts in (2.8% of it); 64 pixels near the ground's colour stay as the figure's own"
            ),
            "{said}"
        );
    }

    /// GitHub issue 229: a narrow pose of a character with a ground of its
    /// own is padded with that ground, in the original's square and the
    /// candidate's, where it was padded with magenta.
    #[test]
    fn a_narrow_pose_is_padded_with_its_characters_ground() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        std::fs::create_dir_all(run.join("pieces")).unwrap();
        let mut l = gp_mcp::layers::Layers::default();
        l.characters.insert(
            "dancer".into(),
            gp_mcp::layers::Words {
                name: "dancer".into(),
                ..Default::default()
            },
        );
        gp_mcp::layers::write(&run, &l).unwrap();
        gp_mcp::layers::set_ground(&run, "dancer", "green").unwrap();
        crate::theme_pending::tests::record(&run, "GD10", "dancer", None);
        let blue = [10, 10, 200, 255];
        std::fs::write(run.join("pieces/GD10.png"), figure(blue, 64, 128).png()).unwrap();
        let f = d.path().join("made.png");
        std::fs::write(&f, figure(blue, 64, 128).png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw her.",
            refs: vec!["orig".into()],
        };
        pose::add_candidate(&run, "GD10", &f, &made).unwrap();
        let (img, v) = sheet_with(&run, &["GD10".to_owned()], None, false, None, false).unwrap();
        let col = &v["columns"][0];
        let x0 = col["x"].as_u64().unwrap() as u32;
        let green = [0, 255, 0, 255];
        for square in ["original", "candidate"] {
            let y = col[square][1].as_u64().unwrap() as u32;
            assert_eq!(
                img.get(x0 + 2, y + SIDE / 2),
                green,
                "{square}: the padding"
            );
            assert_eq!(
                img.get(x0 + SIDE / 2, y + SIDE / 2),
                blue,
                "{square}: the pose"
            );
        }
    }

    /// The sheet is one column a pose, each with the original over its
    /// newest candidate and the candidate at the game's size under them;
    /// with --all a column for every candidate; a pose with no candidate
    /// keeps its column; and the file named is the only thing written.
    #[test]
    fn the_sheet_holds_each_pose_and_has_the_size_of_its_columns() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        std::fs::create_dir_all(run.join("pieces")).unwrap();
        std::fs::create_dir_all(run.join("poses")).unwrap();
        let (green, blue, red, old) = (
            [10, 200, 10, 255],
            [10, 10, 200, 255],
            [200, 10, 10, 255],
            [90, 90, 90, 255],
        );
        // Originals of 64 by 128: 16 by 32 in the game's pixels.
        for cell in ["Y01", "Y02", "Y03"] {
            std::fs::write(
                run.join("pieces").join(format!("{cell}.png")),
                figure(green, 64, 128).png(),
            )
            .unwrap();
        }
        candidate(&run, d.path(), "Y01", old, 0.5);
        let sha1 = candidate(&run, d.path(), "Y01", blue, 0.91);
        let sha2 = candidate(&run, d.path(), "Y02", red, 0.8);
        let before: Vec<_> = walk(&run);

        let cells: Vec<String> = ["Y01", "Y02", "Y03"].map(str::to_owned).to_vec();
        let out = d.path().join("out/sheet.png");
        let ctx = editor::BankCtx {
            theme: run.clone(),
            banks: None,
        };
        let o = super::run(&run, &cells, None, false, &ctx, false, &out).unwrap();
        assert_eq!(walk(&run), before, "the run folder is only read");
        let img = Rgba::load(&out).unwrap();
        let band = 32 * GAME_ZOOM;
        let size = (3 * (SIDE + PAD) + PAD, LINE + 2 * (SIDE + PAD) + band + PAD);
        assert_eq!((img.width, img.height), size);
        assert_eq!(o.json["size"], json!([size.0, size.1]));
        let cols = o.json["columns"].as_array().unwrap();
        assert_eq!(cols.len(), 3);
        assert_eq!(
            (&cols[0]["sha256"], &cols[1]["sha256"]),
            (&json!(sha1), &json!(sha2))
        );
        assert_eq!(cols[0]["round"], 2);
        assert_eq!(cols[0]["game_size"], json!([16, 32]));
        assert!(cols[2].get("sha256").is_none());
        assert!(o.text.contains("no candidate yet: Y03"), "{}", o.text);
        // Each column holds its pose: the original above, its newest
        // candidate under it, and the candidate again at the game's size.
        let mid = |r: &Value| {
            let r: Vec<u32> = r
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u32)
                .collect();
            img.get(r[0] + r[2] / 2, r[1] + r[3] / 2)
        };
        for (col, colour) in [(&cols[0], blue), (&cols[1], red)] {
            assert_eq!(mid(&col["original"]), green);
            assert_eq!(mid(&col["candidate"]), colour);
            assert_eq!(mid(&col["at_game_size"]), colour);
            assert_eq!(
                col["at_game_size"].as_array().unwrap()[2..],
                [json!(16 * GAME_ZOOM), json!(32 * GAME_ZOOM)]
            );
        }
        assert_eq!(mid(&cols[2]["original"]), green);
        // A pose with no candidate has the flat key colour in its place.
        assert_eq!(mid(&cols[2]["candidate"]), KEY);
        // The original is narrower than its square: magenta beside it.
        let x0 = cols[0]["x"].as_u64().unwrap() as u32;
        assert_eq!(img.get(x0 + SIDE - 2, LINE + SIDE / 2), KEY);
        // The first line of text is drawn.
        assert!((0..LINE).any(|y| (x0..x0 + SIDE).any(|x| img.get(x, y) == INK)));

        // --all: every candidate of Y01, then Y02's, then Y03 alone.
        let (all, v) = sheet(&run, &cells, None, true).unwrap();
        assert_eq!(all.width, 4 * (SIDE + PAD) + PAD);
        let rounds: Vec<_> = v["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["cell"].as_str().unwrap().to_owned(), c["round"].clone()))
            .collect();
        assert_eq!(
            rounds,
            [
                ("Y01".to_owned(), json!(1)),
                ("Y01".to_owned(), json!(2)),
                ("Y02".to_owned(), json!(1)),
                ("Y03".to_owned(), Value::Null),
            ]
        );
    }

    /// GitHub issue 140: a pose never made has no original in the run, and
    /// the sheet makes it by the function the pose editor asks, so it
    /// shows a column for a cell with no candidate yet. When none can be
    /// made the refusal says why.
    #[test]
    fn a_pose_never_made_gets_its_original_for_the_sheet() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        std::fs::create_dir_all(run.join("poses")).unwrap();
        let e = sheet(&run, &["Y08".to_owned()], None, false).unwrap_err();
        let e = format!("{e}");
        assert!(
            e.contains("Y08: the run folder has no original of it"),
            "{e}"
        );
        assert!(e.contains("can't be cut yet"), "{e}");

        let piece = d.path().join("piece.png");
        std::fs::write(&piece, figure([10, 200, 10, 255], 64, 64).png()).unwrap();
        editor::keeper_in_test(
            &run,
            std::sync::Arc::new(move |run: &Path, cell: &str, _bank: Option<u8>| {
                crate::theme_generate::keep_frame(run, cell, &piece, 4, None)
                    .map_err(|e| format!("{e:#}"))
            }),
        );
        let (img, v) = sheet(&run, &["Y07".to_owned()], None, false).unwrap();
        assert!(pose::original_path(&run, "Y07").is_file());
        assert_eq!(v["cells"], json!(["Y07"]));
        assert_eq!(img.width, SIDE + 2 * PAD);
        assert!(pose::read(&run, "Y07").is_none());
    }

    /// GitHub issue 137: with --banks the sheet draws each pose's original
    /// once for each colour bank the board shows its first picture in,
    /// each cut now and labelled, with no candidate and no call. A pose
    /// of one bank has its one original.
    #[test]
    fn the_banks_sheet_shows_a_pose_in_every_bank_the_board_draws_it_in() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        std::fs::create_dir_all(run.join("sheets")).unwrap();
        std::fs::create_dir_all(run.join("poses")).unwrap();
        std::fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [{"id": "sheet-01", "cells": [
                {"cell": "Y01", "parts": [{"picture": "sprite-guest-a"}]},
                {"cell": "H01", "parts": [{"picture": "sprite-host-b"}]},
            ]}]})
            .to_string(),
        )
        .unwrap();
        let ctx = editor::BankCtx {
            theme: run.clone(),
            banks: Some(
                [
                    ("sprite-guest-a".to_owned(), [0, 3].into_iter().collect()),
                    ("sprite-host-b".to_owned(), [1].into_iter().collect()),
                ]
                .into_iter()
                .collect(),
            ),
        };
        let colour = |k: u8| [20 + 70 * k, 60, 200 - 60 * k, 255];
        editor::cutter_in_test(
            &run,
            std::sync::Arc::new(move |_: &Path, _: &str, bank: u8, out: &Path| {
                std::fs::write(out, figure(colour(bank), 64, 64).png()).map_err(|e| e.to_string())
            }),
        );
        let piece = d.path().join("piece.png");
        std::fs::write(&piece, figure([9, 9, 9, 255], 64, 64).png()).unwrap();
        editor::keeper_in_test(
            &run,
            std::sync::Arc::new(move |run: &Path, cell: &str, _bank: Option<u8>| {
                crate::theme_generate::keep_frame(run, cell, &piece, 4, None)
                    .map_err(|e| format!("{e:#}"))
            }),
        );
        let cells = ["Y01".to_owned(), "H01".to_owned()];
        let (img, v) = sheet_with(&run, &cells, None, false, Some(&ctx), true).unwrap();
        let cols = v["columns"].as_array().unwrap();
        let said: Vec<(&str, u64)> = cols
            .iter()
            .map(|c| (c["cell"].as_str().unwrap(), c["bank"].as_u64().unwrap()))
            .collect();
        assert_eq!(said, [("Y01", 0), ("Y01", 3), ("H01", 1)]);
        assert!(cols.iter().all(|c| c.get("sha256").is_none()));
        let mid = |c: &Value| {
            let b: Vec<u32> = c["original"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u32)
                .collect();
            img.get(b[0] + b[2] / 2, b[1] + b[3] / 2)
        };
        assert_eq!(mid(&cols[0]), colour(0));
        assert_eq!(mid(&cols[1]), colour(3));
        assert_eq!(mid(&cols[2]), [9, 9, 9, 255]);
        // No record and no candidate came of it.
        assert!(pose::read(&run, "Y01").is_none());
        assert!(pose::candidates(&run, "Y01").is_empty());
        let e = sheet_with(&run, &cells, None, false, None, true).unwrap_err();
        assert!(
            format!("{e}").contains("--banks reads the board's colour banks"),
            "{e}"
        );
    }

    /// With --character and no cell the sheet is of the poses whose
    /// record names the character, under a line with the name; a pose
    /// with no original and a call with neither are refused.
    #[test]
    fn a_character_names_the_poses_of_a_sheet() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        std::fs::create_dir_all(run.join("pieces")).unwrap();
        std::fs::create_dir_all(run.join("poses")).unwrap();
        for (cell, who) in [("Y01", "aguest"), ("Y02", "aguest"), ("R01", "ahost")] {
            std::fs::write(
                run.join("pieces").join(format!("{cell}.png")),
                figure([10, 200, 10, 255], 64, 64).png(),
            )
            .unwrap();
            pose::write(
                &run,
                &pose::Record {
                    cell: cell.to_owned(),
                    layers: Some(gp_mcp::layers::PoseLayers {
                        character: who.to_owned(),
                        ..Default::default()
                    }),
                    ..pose::Record::default()
                },
            )
            .unwrap();
        }
        let (img, v) = sheet(&run, &[], Some("aguest"), false).unwrap();
        assert_eq!(v["cells"], json!(["Y01", "Y02"]));
        assert_eq!(
            (img.width, img.height),
            (
                2 * (SIDE + PAD) + PAD,
                2 * LINE + 2 * (SIDE + PAD) + 16 * GAME_ZOOM + PAD
            )
        );
        let e = sheet(&run, &[], Some("nobody"), false).unwrap_err();
        assert!(format!("{e}").contains("names the character nobody"), "{e}");
        let e = sheet(&run, &[], None, false).unwrap_err();
        assert!(format!("{e}").contains("name the poses"), "{e}");
        let e = sheet(&run, &["Z09".to_owned()], None, false).unwrap_err();
        assert!(
            format!("{e}").contains("Z09: the run folder has no original"),
            "{e}"
        );
    }

    /// Every file under `d` with its length.
    fn walk(d: &Path) -> Vec<(std::path::PathBuf, u64)> {
        let mut out = Vec::new();
        let mut todo = vec![d.to_owned()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push((p.clone(), std::fs::metadata(&p).map_or(0, |m| m.len())));
                }
            }
        }
        out.sort();
        out
    }
}
