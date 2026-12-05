//! A room piece's border grown (GitHub issue 142): `gp theme element grow`
//! and the pose editor's EXTEND THE BORDER. A candidate nudged past the
//! edge of its output loses what goes past it; growing the border gives
//! the output more canvas on that side and moves where the rooms place it
//! by as much the other way, so every pixel already drawn stays where the
//! game draws it and the nudged picture keeps what went past the edge.
//!
//! What it changes, in screen pixels (the stage's scale times as many in
//! the output's own pixels):
//!
//! - the record: the `pad` step that makes the output (its `size` larger,
//!   its `at` moved right and down by the left and top growth), the
//!   output's `size`, and each `[[shown_with]]` picture's `at`;
//! - art.txt: the piece's `stage_piece` size, and the `DX DY` of each
//!   `#+ room_at` that places it (moved left and up by the left and top
//!   growth; a mirrored cell mirrors the offset, and the piece with it);
//! - the theme's file of the output, padded the same way, so the game
//!   draws what it drew until a candidate is approved, and the record's
//!   and its approval's sha256 of it;
//! - each candidate's built pictures, built again.
//!
//! A piece some other rule draws (`room_fill`, `room_box`, `room_run`,
//! `room_mask`, `room_react`, `under`, a `|` list) is refused: its size
//! or its place is not one offset that can move with it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_mcp::element::{self, Candidate, Record, Step};
use serde_json::json;

use crate::Outcome;
use crate::theme_element::Folders;
use gp_theme::pix::Rgba;

/// Growth on each side in screen pixels: left, top, right, bottom.
pub(crate) type Sides = [u32; 4];

/// The rules that draw a piece in a way that one offset can't follow.
const OTHER_RULES: [&str; 6] = [
    "room_fill",
    "room_box",
    "room_run",
    "room_mask",
    "room_react",
    "under",
];

/// The stage's scale, from art.txt's `stage` line.
fn stage_scale(art: &str) -> Result<u32> {
    art.lines()
        .find_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            (w.first() == Some(&"stage")).then(|| w.get(1)?.parse::<u32>().ok())?
        })
        .filter(|s| *s > 0)
        .ok_or_else(|| {
            anyhow!("art.txt has no `stage` line with a scale: only a room piece's border can grow")
        })
}

/// The piece's name and its `stage_piece` line's place, for an output file.
fn piece_of(art: &str, file: &str) -> Result<(String, usize, [u32; 2])> {
    let found: Vec<(usize, Vec<&str>)> = art
        .lines()
        .enumerate()
        .map(|(i, l)| (i, l.split_whitespace().collect::<Vec<_>>()))
        .filter(|(_, w)| w.len() >= 5 && w[0] == "stage_piece" && w[2] == file)
        .collect();
    match found.as_slice() {
        [(i, w)] => {
            let n = |s: &str| {
                s.parse::<u32>()
                    .map_err(|_| anyhow!("art.txt line {}: {s:?} is not a size", i + 1))
            };
            Ok((w[1].to_owned(), *i, [n(w[3])?, n(w[4])?]))
        }
        [] => bail!(
            "art.txt has no `stage_piece` line for {file}: only a room piece's border can grow"
        ),
        _ => bail!("art.txt has {} `stage_piece` lines for {file}", found.len()),
    }
}

/// The rule words of a line, after `#+` and any `on SCREEN... x=..` part.
fn rule_words(line: &str) -> Option<Vec<&str>> {
    let w: Vec<&str> = line.split_whitespace().collect();
    if w.first() != Some(&"#+") {
        return None;
    }
    let mut w = &w[1..];
    if w.first() == Some(&"on") {
        let at = w
            .iter()
            .position(|x| x.starts_with("room_") || *x == "under")?;
        w = &w[at..];
    }
    Some(w.to_vec())
}

/// The words of a rule that name pieces, by the rule: a fill, a box and
/// a mask name one after the class, a run three, and `room_react` and
/// `under` theirs after the offset.
fn pieces_of<'a>(rule: &str, rest: &'a [&'a str]) -> &'a [&'a str] {
    let from = match rule {
        "room_react" | "under" => 3,
        _ => 1,
    };
    let to = match rule {
        "room_run" => 4,
        "room_react" | "under" => rest.len(),
        _ => 2,
    };
    rest.get(from..to.min(rest.len())).unwrap_or(&[])
}

/// art.txt with the piece's size and every `room_at` of it changed: the
/// new text and how many `room_at` lines moved.
pub(crate) fn grown_art(art: &str, file: &str, g: Sides) -> Result<(String, usize)> {
    let s = stage_scale(art)?;
    let (name, at, size) = piece_of(art, file)?;
    let names = |p: &str| {
        p.split('|')
            .any(|x| x.split(':').next() == Some(name.as_str()))
    };
    let mut moved = 0;
    let mut out = Vec::new();
    for (i, line) in art.lines().enumerate() {
        if i == at {
            let mut w: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            w[3] = (size[0] + (g[0] + g[2]) * s).to_string();
            w[4] = (size[1] + (g[1] + g[3]) * s).to_string();
            out.push(w.join(" "));
            continue;
        }
        let Some(w) = rule_words(line) else {
            out.push(line.to_owned());
            continue;
        };
        match w.as_slice() {
            ["room_at", _, p, dx, dy, ..] if *p == name => {
                let n = |v: &str| {
                    v.parse::<i64>()
                        .map_err(|_| anyhow!("art.txt line {}: {v:?} is not an offset", i + 1))
                };
                let (nx, ny) = (n(dx)? - i64::from(g[0]), n(dy)? - i64::from(g[1]));
                // The two numbers after the piece's name, changed in place.
                let head = line
                    .find(&format!(" {p} "))
                    .map(|k| k + p.len() + 2)
                    .unwrap_or(0);
                let rest = &line[head..];
                let mut parts = rest.splitn(3, ' ');
                let (_, _, tail) = (parts.next(), parts.next(), parts.next());
                out.push(format!(
                    "{}{nx} {ny}{}",
                    &line[..head],
                    tail.map(|t| format!(" {t}")).unwrap_or_default()
                ));
                moved += 1;
            }
            ["room_at", _, p, ..] if names(p) => bail!(
                "art.txt line {}: `{}` draws {name} in a list of pieces, which one offset can't move alone",
                i + 1,
                line.trim()
            ),
            [rule, rest @ ..]
                if OTHER_RULES.contains(rule) && pieces_of(rule, rest).iter().any(|p| names(p)) =>
            {
                bail!(
                    "art.txt line {}: `{}` draws {name} by its size or with other pieces: grow its border by hand",
                    i + 1,
                    line.trim()
                )
            }
            _ => out.push(line.to_owned()),
        }
    }
    if moved == 0 {
        bail!(
            "art.txt has no `#+ room_at` line that places {name}: only a room piece's border can grow"
        );
    }
    let mut text = out.join("\n");
    if art.ends_with('\n') {
        text.push('\n');
    }
    Ok((text, moved))
}

/// The record with the output's pad, size and shown-with pictures grown.
fn grown_record(r: &Record, file: &str, g: Sides, s: u32) -> Result<Record> {
    let mut new = r.clone();
    let o = new
        .outputs
        .iter_mut()
        .find(|o| o.file == file)
        .ok_or_else(|| anyhow!("element {} writes no {file}", r.id))?;
    let from = o.from.clone();
    let (gx, gy) = ((g[0] + g[2]) * s, (g[1] + g[3]) * s);
    o.size = [o.size[0] + gx, o.size[1] + gy];
    let first = r.outputs.first().map(|x| x.file.as_str()) == Some(file);
    let pad = new.steps.iter_mut().rev().find_map(|st| match st {
        Step::Pad { name, size, at, .. } if *name == from => Some((size, at)),
        _ => None,
    });
    let Some((size, at)) = pad else {
        bail!(
            "{file} is from {from:?}, which no `pad` step makes: its canvas is not the record's to grow"
        );
    };
    *size = [size[0] + gx, size[1] + gy];
    *at = [at[0] + (g[0] * s) as i32, at[1] + (g[1] * s) as i32];
    for w in &mut new.shown_with {
        if w.output == file || (w.output.is_empty() && first) {
            w.at = [w.at[0] + (g[0] * s) as i32, w.at[1] + (g[1] * s) as i32];
        }
    }
    Ok(new)
}

/// A theme's file of the output padded by the growth, or None when it has
/// none.
fn grown_file(theme: &Path, file: &str, g: Sides, s: u32) -> Result<Option<Rgba>> {
    let p = theme.join(file);
    if !p.is_file() {
        return Ok(None);
    }
    let img = Rgba::load(&p).map_err(|e| anyhow!("{}: {e}", p.display()))?;
    Ok(Some(crate::theme_ops::pad(
        &img,
        [
            img.width + (g[0] + g[2]) * s,
            img.height + (g[1] + g[3]) * s,
        ],
        [(g[0] * s) as i32, (g[1] * s) as i32],
    )))
}

/// What a candidate's nudge cuts off its output, in screen pixels on each
/// side (left, top, right, bottom), rounded up: the growth that keeps all
/// of it. None when it has no nudge, or nothing is cut.
pub(crate) fn cut_of(f: &Folders, r: &Record, c: &Candidate, file: &str) -> Option<Sides> {
    let n = c.nudge?;
    let art = fs::read_to_string(f.theme.join("art.txt")).ok()?;
    let s = stage_scale(&art).ok()?;
    let img = Rgba::load(&element::kept_path(&f.src, &c.sha256)).ok()?;
    let built = crate::theme_element_item::build_from(r, &img, None).ok()?;
    let pic = &built.iter().find(|(name, _)| name == file)?.1;
    let (w, h) = (pic.width, pic.height);
    // On a canvas wide enough that nothing is cut, where would it go?
    let m = n.by[0].unsigned_abs().max(n.by[1].unsigned_abs()) + w.max(h) * n.scale.div_ceil(100);
    let big = crate::theme_ops::pad(pic, [w + 2 * m, h + 2 * m], [m as i32, m as i32]);
    let moved = crate::theme_ops::nudge(&big, n.by, n.scale);
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..moved.height {
        for x in 0..moved.width {
            if moved.get(x, y)[3] >= 128 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 == 0 {
        return None;
    }
    let side = |past: u32| past.div_ceil(s);
    let cut = [
        side(m.saturating_sub(x0)),
        side(m.saturating_sub(y0)),
        side(x1.saturating_sub(m + w)),
        side(y1.saturating_sub(m + h)),
    ];
    (cut != [0; 4]).then_some(cut)
}

/// What `cut_of` gives for a candidate named by its sha256's start or
/// `rN`, as a refusal when its nudge cuts nothing.
pub(crate) fn fit_sides(f: &Folders, id: &str, want: &str, output: Option<&str>) -> Result<Sides> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let all = element::candidates(&f.src, id);
    let c = crate::theme_element_item::candidate_named(&all, id, want)?;
    let file = match output {
        Some(o) => o.to_owned(),
        None => r
            .outputs
            .first()
            .map(|o| o.file.clone())
            .unwrap_or_default(),
    };
    cut_of(f, &r, c, &file).ok_or_else(|| {
        anyhow!(
            "candidate r{}'s nudge cuts nothing off {file}: there is no border to grow",
            c.round
        )
    })
}

/// Grows the border by what candidate `sha`'s nudge cuts off its first
/// output, when it cuts anything: what a nudge and an approval do first,
/// so a picture nudged past its edge keeps every pixel (the owner,
/// 2026-12-04: "extending the border was the entire point"). None when
/// nothing is cut.
pub(crate) fn grow_to_keep(
    f: &Folders,
    id: &str,
    sha: &str,
    copies: &[PathBuf],
) -> Result<Option<Outcome>> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let all = element::candidates(&f.src, id);
    let c = crate::theme_element_item::candidate_named(&all, id, sha)?;
    let Some(file) = r.outputs.first().map(|o| o.file.clone()) else {
        return Ok(None);
    };
    match cut_of(f, &r, c, &file) {
        Some(g) => grow(f, id, None, g, copies, true).map(Some),
        None => Ok(None),
    }
}

/// Grows the border of a record's output (its first, or `output`) by `g`
/// screen pixels a side, in the games checkout's theme and source, and in
/// each theme folder of `copies` (the page's copy: its art.txt and its
/// file). Without `write` it says what it would change.
pub(crate) fn grow(
    f: &Folders,
    id: &str,
    output: Option<&str>,
    g: Sides,
    copies: &[PathBuf],
    write: bool,
) -> Result<Outcome> {
    if g == [0; 4] {
        bail!("nothing to grow: give --left, --top, --right or --bottom");
    }
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let file = match output {
        Some(o) => o.to_owned(),
        None => r
            .outputs
            .first()
            .map(|o| o.file.clone())
            .ok_or_else(|| anyhow!("element {id} has no output"))?,
    };
    let art_path = f.theme.join("art.txt");
    let art = fs::read_to_string(&art_path).with_context(|| art_path.display().to_string())?;
    let s = stage_scale(&art)?;
    let (_, _, size) = piece_of(&art, &file)?;
    let o = r
        .outputs
        .iter()
        .find(|o| o.file == file)
        .ok_or_else(|| anyhow!("element {id} writes no {file}"))?;
    if size != o.size {
        bail!(
            "art.txt's stage_piece for {file} is {} by {} and the record's output is {} by {}: grow it by hand",
            size[0],
            size[1],
            o.size[0],
            o.size[1]
        );
    }
    let (new_art, moved) = grown_art(&art, &file, g)?;
    let mut new = grown_record(&r, &file, g, s)?;
    let pic = grown_file(&f.theme, &file, g, s)?;
    // The theme's file, padded, is still the approved one's pixels: the
    // record's hashes follow it.
    let png = pic.as_ref().map(Rgba::png);
    if let Some(b) = &png {
        let sha = element::sha_of(b);
        for x in new.outputs.iter_mut().filter(|x| x.file == file) {
            x.sha256.clone_from(&sha);
        }
        if let Some(a) = &mut new.approved {
            for x in a.outputs.iter_mut().filter(|x| x.file == file) {
                x.sha256.clone_from(&sha);
            }
        }
    }
    let wrong = element::problems(&new);
    if !wrong.is_empty() {
        bail!(
            "{id}: the grown record would have something wrong: {}",
            wrong.join("; ")
        );
    }
    let mut copy_arts = Vec::new();
    for c in copies {
        let p = c.join("art.txt");
        let text = fs::read_to_string(&p).with_context(|| p.display().to_string())?;
        let (t, _) =
            grown_art(&text, &file, g).with_context(|| format!("the copy {}", c.display()))?;
        copy_arts.push((c.clone(), t, grown_file(c, &file, g, s)?));
    }
    let o_new = new
        .outputs
        .iter()
        .find(|x| x.file == file)
        .expect("the output");
    let mut text = format!(
        "{id}: {file} grown {} left, {} up, {} right, {} down (screen pixels, {} of the output's each at the stage's scale): {} by {} to {} by {}\n  art.txt: its stage_piece, and {moved} room_at {} moved\n  record: its pad, its output's size{}\n",
        g[0],
        g[1],
        g[2],
        g[3],
        s,
        o.size[0],
        o.size[1],
        o_new.size[0],
        o_new.size[1],
        if moved == 1 { "line" } else { "lines" },
        if new.shown_with.is_empty() {
            ""
        } else {
            " and its shown-with pictures"
        },
    );
    if png.is_some() {
        text.push_str("  the theme's file: padded, its pixels where they were\n");
    }
    for (c, _, _) in &copy_arts {
        text.push_str(&format!(
            "  the copy {}: its art.txt and its file the same\n",
            c.display()
        ));
    }
    if write {
        fs::write(&art_path, &new_art).with_context(|| art_path.display().to_string())?;
        if let Some(b) = &png {
            fs::write(f.theme.join(&file), b).with_context(|| file.clone())?;
        }
        element::write(&f.src, &new).map_err(|e| anyhow!("{e}"))?;
        for (c, t, p) in &copy_arts {
            fs::write(c.join("art.txt"), t).with_context(|| c.display().to_string())?;
            if let Some(p) = p {
                fs::write(c.join(&file), p.png()).with_context(|| c.display().to_string())?;
            }
        }
        let rebuilt = crate::theme_element_item::candidates(f, id, true, true)?;
        let n = rebuilt.json["changed"].as_u64().unwrap_or(0);
        text.push_str(&format!(
            "written; {n} candidates' built pictures made again at the new size\n"
        ));
    } else {
        text.push_str("nothing was written: give --write\n");
    }
    Ok(Outcome::ok(
        json!({
            "element": id,
            "output": file,
            "grow": g,
            "scale": s,
            "size": o_new.size,
            "room_at_moved": moved,
            "written": write,
            "approved_sha256": png.as_ref().map(|b| element::sha_of(b)),
        }),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ART: &str = "stage 2 40 30 60 20 16 30\nstage_piece cask pieces/cask.png 96 128\nstage_piece tap pieces/tap.png 32 32\n#+ room screen_a\n#+ room_cells top tile=0x1d\n#+ room_at top cask 2 0\n#+ room_at top tap 2 0\n#+ on screen_a x=0-255 room_at top cask -1 3\n";

    /// The piece's size grows by the scale times the growth, every
    /// `room_at` of it moves left and up by the left and top growth, and
    /// nothing else of the file changes.
    #[test]
    fn a_grown_piece_is_wider_and_placed_further_left() {
        let (t, moved) = grown_art(ART, "pieces/cask.png", [4, 1, 0, 2]).unwrap();
        assert_eq!(moved, 2);
        assert_eq!(
            t,
            "stage 2 40 30 60 20 16 30\nstage_piece cask pieces/cask.png 104 134\nstage_piece tap pieces/tap.png 32 32\n#+ room screen_a\n#+ room_cells top tile=0x1d\n#+ room_at top cask -2 -1\n#+ room_at top tap 2 0\n#+ on screen_a x=0-255 room_at top cask -5 2\n"
        );
    }

    /// A piece some rule draws by its size, or in a list, is refused.
    #[test]
    fn a_piece_drawn_by_its_size_is_refused() {
        // A class named like the piece is not the piece.
        let class = format!("{ART}#+ room_cells cask tile=1\n#+ room_fill cask wall\n");
        assert!(grown_art(&class, "pieces/cask.png", [1, 0, 0, 0]).is_ok());
        let fill = format!("{ART}#+ room_fill top cask\n");
        let e = grown_art(&fill, "pieces/cask.png", [1, 0, 0, 0]).unwrap_err();
        assert!(e.to_string().contains("by its size"), "{e}");
        let list =
            "stage 2\nstage_piece cask pieces/cask.png 96 128\n#+ room_at top cask|keg 0 0\n";
        let e = grown_art(list, "pieces/cask.png", [1, 0, 0, 0]).unwrap_err();
        assert!(e.to_string().contains("list of pieces"), "{e}");
        let e = grown_art("stage 2\n", "pieces/cask.png", [1, 0, 0, 0]).unwrap_err();
        assert!(e.to_string().contains("no `stage_piece`"), "{e}");
    }
}
