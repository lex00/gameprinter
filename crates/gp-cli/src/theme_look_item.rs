//! `gp theme look item`: one item a large-art theme draws (a mug, a tap)
//! in every board sprite that holds it (row item-in-figure). The board
//! draws a figure holding an item as one sprite with the item's pixels in
//! it, and the same item in several of them: a hand round a handle, a
//! figure drinking from it, a lever in each pose of a pull. The part the
//! sprites named share is the pixels with the same pen at the same place
//! in each (each sprite at its own offset, for an item the board cuts at
//! another place of another cell). With `--item` the theme's approved
//! picture of the item is drawn into each: `#+ recolor` lines leave the
//! shared part's pens out where they are the item's, and keep the
//! sprite's own pixels (a hand, an outline) where they use the same pens;
//! an `also` line draws the item over the sprite, with a hole where the
//! sprite's own pixels lie inside the item's box, so the hand stays in
//! front. `gp theme fit --large --bank` then keeps only the pens these
//! lines keep, as for any part the theme draws partly.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_look::board::SPRITE_SIZE;
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;

#[derive(Args)]
pub struct ItemArgs {
    /// The theme: its folder (holding package.toml and theme/), its
    /// theme/ folder, or its name among the game's themes (GAME/themes/NAME).
    pub theme: PathBuf,
    /// The game: its folder, or its name in the games checkout.
    #[arg(long)]
    pub game: PathBuf,
    /// A board sprite that holds the item, `sprite-ENTITY-CODE[@BANK]`,
    /// with `:DX,DY` where its cell sits that far right and down of the
    /// first sprite's (the item at the same place on the screen in another
    /// cell). Two or more.
    #[arg(long = "sprite", value_name = "NAME[:DX,DY]", required = true)]
    pub sprites: Vec<String>,
    /// The theme's approved picture of the item, its path under theme/:
    /// write each sprite's `#+ recolor` and `also` lines in theme/art.txt
    /// (in place of the lines this wrote before for the same picture), and
    /// beside the picture a copy with a hole for each sprite whose own
    /// pixels lie in front of it. Without it, the shared part is printed
    /// only.
    #[arg(long, value_name = "ART")]
    pub item: Option<String>,
    /// With --item: the item's size in game pixels, `WxH` (default the
    /// shared part's box).
    #[arg(long, value_parser = parse_wxh)]
    pub size: Option<[i64; 2]>,
    /// With --item: the item's place, `DX,DY` game pixels from the shared
    /// part's top left corner (default 0,0).
    #[arg(long, value_parser = parse_xy, allow_hyphen_values = true)]
    pub at: Option<[i32; 2]>,
    /// Your romset of the game (default: one under $GP_ROM_DIR the game
    /// accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Say what would be written, and write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

fn parse_wxh(s: &str) -> std::result::Result<[i64; 2], String> {
    let bad = || "WxH in game pixels, as 12x9".to_owned();
    let (w, h) = s.split_once('x').ok_or_else(bad)?;
    let v = [
        w.trim().parse().map_err(|_| bad())?,
        h.trim().parse().map_err(|_| bad())?,
    ];
    if v[0] <= 0 || v[1] <= 0 {
        return Err(bad());
    }
    Ok(v)
}

fn parse_xy(s: &str) -> std::result::Result<[i32; 2], String> {
    let bad = || "DX,DY in game pixels, as -2,3".to_owned();
    let (x, y) = s.split_once(',').ok_or_else(bad)?;
    Ok([
        x.trim().parse().map_err(|_| bad())?,
        y.trim().parse().map_err(|_| bad())?,
    ])
}

/// A sprite that holds the item: its name, its pens (32 by 32, 0 to 15)
/// and where its cell's top left corner sits in the first sprite's cell.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub name: String,
    pub pens: Vec<u8>,
    pub at: [i32; 2],
}

/// Whether the board draws a pen: its low three bits not all clear.
fn drawn(pen: u8) -> bool {
    pen & 7 != 0
}

impl Held {
    /// The pen at a place of the first sprite's cell, if this sprite's cell
    /// covers it.
    fn pen(&self, x: i32, y: i32) -> Option<u8> {
        let side = SPRITE_SIZE[0] as i32;
        let (sx, sy) = (x - self.at[0], y - self.at[1]);
        ((0..side).contains(&sx) && (0..side).contains(&sy))
            .then(|| self.pens[(sy * side + sx) as usize])
    }
}

/// The part the sprites share: each place (in the first sprite's cell) at
/// which every sprite draws the same pen, with that pen, and their box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shared {
    pub cells: BTreeMap<(i32, i32), u8>,
    /// x0, y0, x1, y1, both ends in.
    pub area: [i32; 4],
}

impl Shared {
    /// The item's pens, in order.
    pub fn pens(&self) -> BTreeSet<u8> {
        self.cells.values().copied().collect()
    }
}

/// The part every sprite draws with the same pen at the same place, None
/// when they share none.
pub(crate) fn shared(held: &[Held]) -> Option<Shared> {
    let first = held.first()?;
    let side = SPRITE_SIZE[0] as i32;
    let mut cells = BTreeMap::new();
    for y in 0..side {
        for x in 0..side {
            let Some(p) = first.pen(x, y).filter(|p| drawn(*p)) else {
                continue;
            };
            if held[1..].iter().all(|h| h.pen(x, y) == Some(p)) {
                cells.insert((x, y), p);
            }
        }
    }
    let xs = cells.keys().map(|k| k.0);
    let ys = cells.keys().map(|k| k.1);
    let area = [xs.clone().min()?, ys.clone().min()?, xs.max()?, ys.max()?];
    Some(Shared { cells, area })
}

/// A sprite's own pixels inside the shared part's box: drawn there and not
/// the item's, in the sprite's own cell, with their pens. They stand in
/// front of the item.
pub(crate) fn own_in_box(h: &Held, s: &Shared) -> BTreeMap<(i32, i32), u8> {
    let [x0, y0, x1, y1] = s.area;
    let mut out = BTreeMap::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if s.cells.contains_key(&(x, y)) {
                continue;
            }
            if let Some(p) = h.pen(x, y).filter(|p| drawn(*p)) {
                out.insert((x - h.at[0], y - h.at[1]), p);
            }
        }
    }
    out
}

/// The boxes (in the sprite's own cell, x0, y0, x1, y1) and the pens a
/// `#+ recolor` line leaves out in each, so that every pixel of the item is
/// left out and none of the sprite's own: one box, the item's, for the pens
/// the sprite's own pixels there don't use; for a pen they do, a box a run
/// of the item's pixels of that pen along a row, rows of the same run made
/// one box.
pub(crate) fn recolor_boxes(h: &Held, s: &Shared) -> Vec<([i32; 4], Vec<u8>)> {
    let side = SPRITE_SIZE[0] as i32;
    let own = own_in_box(h, s);
    let [ax0, ay0, ax1, ay1] = s.area;
    let clip = |v: i32| v.clamp(0, side - 1);
    let whole = [
        clip(ax0 - h.at[0]),
        clip(ay0 - h.at[1]),
        clip(ax1 - h.at[0]),
        clip(ay1 - h.at[1]),
    ];
    let mut by_box: BTreeMap<[i32; 4], BTreeSet<u8>> = BTreeMap::new();
    for pen in s.pens() {
        if !own.values().any(|p| *p == pen) {
            by_box.entry(whole).or_default().insert(pen);
            continue;
        }
        let item = |x: i32, y: i32| s.cells.get(&(x + h.at[0], y + h.at[1])) == Some(&pen);
        let forbidden = |x: i32, y: i32| own.get(&(x, y)) == Some(&pen);
        // Each row's runs: from an item pixel of the pen to the last before
        // one of the sprite's own of the same pen.
        let mut runs: Vec<(i32, i32, i32)> = Vec::new();
        for y in whole[1]..=whole[3] {
            let mut x = whole[0];
            while x <= whole[2] {
                if !item(x, y) {
                    x += 1;
                    continue;
                }
                let start = x;
                let mut end = x;
                let mut e = x + 1;
                while e <= whole[2] && !forbidden(e, y) {
                    if item(e, y) {
                        end = e;
                    }
                    e += 1;
                }
                runs.push((y, start, end));
                x = e;
            }
        }
        // Rows after rows with the same run make one box.
        let mut boxes: Vec<[i32; 4]> = Vec::new();
        for (y, a, b) in runs {
            if let Some(bx) = boxes
                .iter_mut()
                .find(|bx| bx[0] == a && bx[2] == b && bx[3] + 1 == y)
            {
                bx[3] = y;
            } else {
                boxes.push([a, y, b, y]);
            }
        }
        for bx in boxes {
            by_box.entry(bx).or_default().insert(pen);
        }
    }
    by_box
        .into_iter()
        .map(|(b, p)| (b, p.into_iter().collect()))
        .collect()
}

/// The item's place over a sprite: its offset in the sprite's own cell and
/// its size, in game pixels.
fn place(
    h: &Held,
    s: &Shared,
    size: Option<[i64; 2]>,
    at: Option<[i32; 2]>,
) -> ([i64; 2], [i64; 2]) {
    let [x0, y0, x1, y1] = s.area;
    let at = at.unwrap_or([0, 0]);
    let size = size.unwrap_or([i64::from(x1 - x0 + 1), i64::from(y1 - y0 + 1)]);
    (
        [
            i64::from(x0 + at[0] - h.at[0]),
            i64::from(y0 + at[1] - h.at[1]),
        ],
        size,
    )
}

/// The item's picture with a hole wherever it lies over one of the
/// sprite's own pixels inside the shared part's box, None when it lies over
/// none. `offset` and `size` are the item's place over the sprite.
pub(crate) fn holed(
    pic: &Rgba,
    own: &BTreeMap<(i32, i32), u8>,
    offset: [i64; 2],
    size: [i64; 2],
) -> Option<Rgba> {
    let mut out = pic.clone();
    let mut any = false;
    for py in 0..pic.height {
        for px in 0..pic.width {
            let gx = offset[0] + i64::from(px) * size[0] / i64::from(pic.width);
            let gy = offset[1] + i64::from(py) * size[1] / i64::from(pic.height);
            let (Ok(gx), Ok(gy)) = (i32::try_from(gx), i32::try_from(gy)) else {
                continue;
            };
            if own.contains_key(&(gx, gy)) && pic.get(px, py)[3] > 0 {
                out.set(px, py, [0; 4]);
                any = true;
            }
        }
    }
    any.then_some(out)
}

/// The picture a sprite's `also` line draws: the item's own, or its copy
/// with the sprite's hole beside it (`mug.png` to `mug-sprite-guest-23.png`).
fn holed_name(art: &str, sprite: &str) -> String {
    let (stem, ext) = art.rsplit_once('.').unwrap_or((art, "png"));
    format!("{stem}-{}.{ext}", sprite.replace('@', "-bank"))
}

/// A sprite's lines: its `#+ recolor` lines and its `also` line.
pub(crate) fn lines(
    h: &Held,
    s: &Shared,
    art: &str,
    offset: [i64; 2],
    size: [i64; 2],
) -> Vec<String> {
    let mut out: Vec<String> = recolor_boxes(h, s)
        .into_iter()
        .map(|([x0, y0, x1, y1], pens)| {
            let pens: Vec<String> = pens.iter().map(|p| format!("{p}=-")).collect();
            format!(
                "#+ recolor {} box={x0},{y0},{x1},{y1} {}",
                h.name,
                pens.join(" ")
            )
        })
        .collect();
    out.push(format!(
        "also {} {art} {} {} {} {}",
        h.name, size[0], size[1], offset[0], offset[1]
    ));
    out
}

/// The comment line that starts the lines written for the picture `art`.
fn mark(art: &str) -> String {
    format!("# item {art} (gp theme look item): drawn into the sprites that hold it")
}

/// art.txt with the lines written before for `art` (its mark and the
/// recolor and also lines after it) taken out and `block` put in their
/// place, else at the end.
pub(crate) fn with_block(text: &str, art: &str, block: &[String]) -> String {
    let mark = mark(art);
    let mut out: Vec<&str> = Vec::new();
    let mut at = None;
    let mut skipping = false;
    for l in text.lines() {
        if l.trim() == mark {
            at.get_or_insert(out.len());
            skipping = true;
            continue;
        }
        if skipping && (l.starts_with("#+ recolor ") || l.starts_with("also ")) {
            continue;
        }
        skipping = false;
        out.push(l);
    }
    let at = at.unwrap_or(out.len());
    let mut lines: Vec<String> = out[..at].iter().map(|s| (*s).to_owned()).collect();
    lines.push(mark);
    lines.extend(block.iter().cloned());
    lines.extend(out[at..].iter().map(|s| (*s).to_owned()));
    let mut t = lines.join("\n");
    t.push('\n');
    t
}

/// `sprite-ENTITY-CODE[@BANK][:DX,DY]`: the name, its code and the offset.
fn sprite_arg(s: &str) -> Result<(String, u16, [i32; 2])> {
    let (name, at) = match s.split_once(':') {
        Some((n, a)) => (
            n,
            parse_xy(a).map_err(|e| anyhow!("`{s}`: after `:` comes {e}"))?,
        ),
        None => (s, [0, 0]),
    };
    let plain = name.split_once('@').map_or(name, |(n, _)| n);
    let code = plain
        .rsplit_once('-')
        .and_then(|(_, c)| u16::from_str_radix(c, 16).ok())
        .filter(|_| plain.starts_with("sprite-"))
        .ok_or_else(|| {
            anyhow!("`{name}` isn't a board sprite's name (sprite-ENTITY-CODE[@BANK])")
        })?;
    Ok((name.to_owned(), code, at))
}

/// The shared part as rows of text, `#` the item's and `.` not.
fn rows(s: &Shared) -> Vec<String> {
    let [x0, y0, x1, y1] = s.area;
    (y0..=y1)
        .map(|y| {
            (x0..=x1)
                .map(|x| {
                    if s.cells.contains_key(&(x, y)) {
                        '#'
                    } else {
                        '.'
                    }
                })
                .collect()
        })
        .collect()
}

pub(crate) fn run(a: &ItemArgs, paths: &Paths) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let theme_dir = crate::theme_coverage::theme_folder(&a.theme, &game_dir)?;
    if a.sprites.len() < 2 {
        bail!("name two sprites or more that hold the item (--sprite NAME, repeated)");
    }
    let wanted: Vec<(String, u16, [i32; 2])> = a
        .sprites
        .iter()
        .map(|s| sprite_arg(s))
        .collect::<Result<_>>()?;
    let art = crate::theme_board::board_art(&game_dir, a.rom.as_deref(), paths)?;
    let held: Vec<Held> = wanted
        .iter()
        .map(|(name, code, at)| {
            Ok(Held {
                name: name.clone(),
                pens: art
                    .sprite_pens(*code)
                    .ok_or_else(|| anyhow!("your romset has no sprite {code:02x} ({name})"))?,
                at: *at,
            })
        })
        .collect::<Result<_>>()?;
    let Some(s) = shared(&held) else {
        bail!(
            "the sprites share no pixel: no place has the same pen in each ({}); give each its place with NAME:DX,DY",
            a.sprites.join(", ")
        );
    };
    let [x0, y0, x1, y1] = s.area;
    let pens: Vec<String> = s.pens().iter().map(u8::to_string).collect();
    let mut text = format!(
        "The {} sprites share {} pixels, box x {x0} to {x1}, y {y0} to {y1} (in {}'s cell), in pens {}:\n",
        held.len(),
        s.cells.len(),
        held[0].name,
        pens.join(" ")
    );
    for r in rows(&s) {
        let _ = writeln!(text, "  {r}");
    }
    let mut sprites_json = Vec::new();
    let mut block: Vec<String> = Vec::new();
    let mut pictures: Vec<(PathBuf, Rgba)> = Vec::new();
    let item_pic = match &a.item {
        Some(i) => {
            let f = theme_dir.join(i);
            Some(
                Rgba::load(&f)
                    .map_err(|e| anyhow!("reading the item's picture {}: {e}", f.display()))?,
            )
        }
        None => None,
    };
    for h in &held {
        let own = own_in_box(h, &s);
        let mut own_pens: BTreeMap<u8, usize> = BTreeMap::new();
        for p in own.values() {
            *own_pens.entry(*p).or_default() += 1;
        }
        let _ = writeln!(
            text,
            "  {}: {} pixels of its own in the box{}",
            h.name,
            own.len(),
            if own_pens.is_empty() {
                String::new()
            } else {
                format!(
                    " (pens {})",
                    own_pens
                        .iter()
                        .map(|(p, n)| format!("{p}:{n}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            }
        );
        let mut entry = json!({
            "name": h.name,
            "at": h.at,
            "own": own.len(),
        });
        if let (Some(item), Some(pic)) = (&a.item, &item_pic) {
            let (offset, size) = place(h, &s, a.size, a.at);
            let drawn_art = match holed(pic, &own, offset, size) {
                Some(img) => {
                    let n = holed_name(item, &h.name);
                    pictures.push((theme_dir.join(&n), img));
                    n
                }
                None => item.clone(),
            };
            let l = lines(h, &s, &drawn_art, offset, size);
            entry["lines"] = json!(l);
            entry["art"] = json!(drawn_art);
            block.extend(l);
        }
        sprites_json.push(entry);
    }
    let mut wrote = Vec::new();
    if let Some(item) = &a.item {
        let art_file = theme_dir.join("art.txt");
        let old = fs::read_to_string(&art_file)
            .with_context(|| format!("reading {}", art_file.display()))?;
        let new = with_block(&old, item, &block);
        // The lines are read back as the page reads them before any is written.
        gp_present::art::ArtRules::read(&new)
            .map_err(|e| anyhow!("the lines written would not read: {e}"))?;
        let _ = writeln!(
            text,
            "{} {} lines in {} for {item}:",
            if a.dry_run { "Would write" } else { "Wrote" },
            block.len() + 1,
            art_file.display()
        );
        let _ = writeln!(text, "  {}", mark(item));
        for l in &block {
            let _ = writeln!(text, "  {l}");
        }
        for (p, _) in &pictures {
            let _ = writeln!(
                text,
                "{} {}: the item with a hole where the sprite's own pixels stand in front",
                if a.dry_run { "Would write" } else { "Wrote" },
                p.display()
            );
        }
        if !a.dry_run {
            for (p, img) in &pictures {
                if let Some(d) = p.parent() {
                    fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
                }
                fs::write(p, img.png()).with_context(|| format!("writing {}", p.display()))?;
                wrote.push(p.display().to_string());
            }
            fs::write(&art_file, new).with_context(|| format!("writing {}", art_file.display()))?;
            wrote.push(art_file.display().to_string());
        }
    } else {
        let _ = writeln!(
            text,
            "With --item ART (the approved picture of the item, under theme/) each sprite gets its recolor and also lines."
        );
    }
    Ok(Outcome::ok(
        json!({
            "theme": theme_dir.display().to_string(),
            "area": s.area,
            "shared": s.cells.len(),
            "pens": s.pens(),
            "rows": rows(&s),
            "sprites": sprites_json,
            "dry_run": a.dry_run,
            "wrote": wrote,
        }),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_coverage::{Why, gaps};
    use gp_look::board::{Drawn, sprite_name};

    const SIDE: i32 = 32;

    /// A made-up sprite: the item's pixels with `patch`'s pens at `at`, and
    /// its own pixels.
    fn sprite(name: &str, at: (i32, i32), patch: &[[u8; 3]; 3], own: &[(i32, i32, u8)]) -> Held {
        let mut pens = vec![0u8; (SIDE * SIDE) as usize];
        for (j, row) in patch.iter().enumerate() {
            for (i, p) in row.iter().enumerate() {
                pens[((at.1 + j as i32) * SIDE + at.0 + i as i32) as usize] = *p;
            }
        }
        for (x, y, p) in own {
            pens[(y * SIDE + x) as usize] = *p;
        }
        Held {
            name: name.into(),
            pens,
            at: [0, 0],
        }
    }

    /// The pens a sprite is left with once its recolor lines are applied
    /// as the page applies them.
    fn recolored(h: &Held, rules: &gp_present::art::ArtRules) -> Vec<u8> {
        let mut pens = h.pens.clone();
        for rc in rules.recolor.iter().filter(|r| r.build == h.name) {
            for (i, pen) in h.pens.iter().enumerate() {
                let (x, y) = (i as i32 % SIDE, i as i32 / SIDE);
                if let Some([x0, y0, x1, y1]) = rc.area
                    && !((i32::from(x0)..=i32::from(x1)).contains(&x)
                        && (i32::from(y0)..=i32::from(y1)).contains(&y))
                {
                    continue;
                }
                if rc.colors.iter().any(|(n, to)| n == pen && to.is_none()) {
                    pens[i] = 0;
                }
            }
        }
        pens
    }

    /// Three made-up sprites sharing a 3 by 3 patch of the same pens (one
    /// cut 6 right and 4 down in its cell) give that patch; each gets its
    /// recolor and also lines, which leave out the patch and keep the rest;
    /// and coverage then lists none of them (row item-in-figure).
    #[test]
    fn three_sprites_sharing_a_patch_get_it_drawn_by_the_theme() {
        let patch = [[2, 4, 2], [4, 9, 4], [2, 4, 2]];
        // The third sprite's cell sits 6 left and 4 up of the first's, so
        // its patch is at its own 12, 8.
        let mut c = sprite(
            "sprite-guest-23",
            (12, 8),
            &patch,
            &[(20, 20, 9), (3, 3, 5)],
        );
        c.at = [-6, -4];
        let held = vec![
            sprite(
                "sprite-guest-21",
                (6, 4),
                &patch,
                &[(0, 0, 3), (7, 9, 9), (8, 9, 12)],
            ),
            sprite(
                "sprite-guest-22",
                (6, 4),
                &patch,
                &[(9, 5, 12), (10, 5, 9), (6, 8, 5)],
            ),
            c,
        ];
        let s = shared(&held).expect("they share the patch");
        assert_eq!(s.area, [6, 4, 8, 6]);
        assert_eq!(s.cells.len(), 9);
        assert_eq!(s.pens(), BTreeSet::from([2, 4, 9]));
        assert_eq!(rows(&s), ["###", "###", "###"]);

        let base = "gp-art 1\nscale 2\npic sprite-guest-50 art/guest-50.png 32 32 0 0\n";
        let mut block = Vec::new();
        for h in &held {
            let (offset, size) = place(h, &s, None, None);
            assert_eq!(size, [3, 3]);
            let l = lines(h, &s, "art/obj/mug.png", offset, size);
            assert!(
                l.iter()
                    .any(|l| l.starts_with(&format!("#+ recolor {} box=", h.name))),
                "{l:?}"
            );
            assert_eq!(
                l.last().unwrap(),
                &format!(
                    "also {} art/obj/mug.png 3 3 {} {}",
                    h.name, offset[0], offset[1]
                )
            );
            block.extend(l);
        }
        assert_eq!(
            block.last().unwrap(),
            "also sprite-guest-23 art/obj/mug.png 3 3 12 8"
        );
        let text = with_block(base, "art/obj/mug.png", &block);
        let rules = gp_present::art::ArtRules::read(&text).unwrap();
        assert_eq!(rules.also.len(), 3);

        // The patch is left out of each and every pixel of its own kept.
        for h in &held {
            let after = recolored(h, &rules);
            for (i, (was, now)) in h.pens.iter().zip(&after).enumerate() {
                let (x, y) = (i as i32 % SIDE + h.at[0], i as i32 / SIDE + h.at[1]);
                if s.cells.contains_key(&(x, y)) {
                    assert_eq!(*now, 0, "{} keeps the item's pixel at {x},{y}", h.name);
                } else {
                    assert_eq!(now, was, "{} lost its own pixel at {x},{y}", h.name);
                }
            }
        }

        // Each body: a sprite the theme draws and the sprite with the item,
        // which the board still draws. Coverage listed the second of each
        // as drawn in part; with the item's lines it lists none.
        let kinds = ["guest".to_owned()];
        let frame: Vec<Drawn> = (0..3)
            .flat_map(|b| {
                [(0x50, None), (0x21 + b as u16, Some(0))].map(|(code, extra)| Drawn {
                    body: b,
                    extra,
                    kind: 0,
                    entry: b,
                    rect: [0, 0, 32, 32],
                    code,
                    flags: 0,
                })
            })
            .collect();
        let kept = [false, true, false, true, false, true];
        let before = gp_present::art::ArtRules::read(base).unwrap();
        let count = |r: &gp_present::art::ArtRules| {
            let pics: BTreeSet<String> = r.pics.iter().map(|p| p.build.clone()).collect();
            let recs: BTreeSet<String> = r.recolor.iter().map(|p| p.build.clone()).collect();
            gaps(
                &frame,
                &kept,
                &kinds,
                &|n: &str| pics.contains(n),
                &|n: &str| recs.contains(n),
                &|_: &str| false,
            )
        };
        let was = count(&before);
        assert!(was.iter().all(|(g, _)| g.why == Why::Part));
        let names: Vec<String> = was.iter().map(|(g, _)| g.name.clone()).collect();
        let held_names: Vec<String> = (0..3u16).map(|b| sprite_name("guest", 0x21 + b)).collect();
        assert_eq!(names, held_names);
        assert!(count(&rules).is_empty());

        // Written again, the lines take the old ones' place.
        let again = with_block(&text, "art/obj/mug.png", &block);
        assert_eq!(again, text);
    }

    /// A sprite whose own pixel inside the item's box uses one of the
    /// item's pens (a hand's outline over the mug) keeps it: that pen is
    /// left out round it, the rest in one box, and the item's picture gets
    /// a hole there so the hand shows in front.
    #[test]
    fn a_sprites_own_pixel_in_the_items_box_stays_in_front() {
        // The item is the 3 by 3 patch less its top right corner; the
        // second sprite has its own pen 9 there, the first nothing.
        let patch = [[2, 9, 0], [9, 9, 9], [2, 9, 2]];
        let a = sprite("sprite-guest-31", (4, 4), &patch, &[]);
        let b = sprite("sprite-guest-32", (4, 4), &patch, &[(6, 4, 9)]);
        let s = shared(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(s.area, [4, 4, 6, 6]);
        assert_eq!(rows(&s), ["##.", "###", "###"]);
        assert!(own_in_box(&a, &s).is_empty());
        assert_eq!(own_in_box(&b, &s), BTreeMap::from([((6, 4), 9)]));
        assert_eq!(recolor_boxes(&a, &s), [([4, 4, 6, 6], vec![2, 9])]);
        // Pen 2 in the item's whole box; pen 9 a box a row, none over the
        // hand at 6, 4.
        assert_eq!(
            recolor_boxes(&b, &s),
            [
                ([4, 4, 6, 6], vec![2]),
                ([4, 5, 6, 5], vec![9]),
                ([5, 4, 5, 4], vec![9]),
                ([5, 6, 5, 6], vec![9]),
            ]
        );
        let rules = gp_present::art::ArtRules::read(&format!(
            "gp-art 1\n{}\n",
            lines(&b, &s, "art/mug.png", [4, 4], [3, 3]).join("\n")
        ))
        .unwrap();
        let after = recolored(&b, &rules);
        assert_eq!(
            after[(4 * SIDE + 6) as usize],
            9,
            "the hand's pixel is kept"
        );
        assert!(
            s.cells
                .keys()
                .all(|(x, y)| after[(y * SIDE + x) as usize] == 0)
        );

        // The item's picture, twice the game's size: a hole only at the hand.
        let mut pic = Rgba::new(6, 6);
        for y in 0..6 {
            for x in 0..6 {
                pic.set(x, y, [200, 150, 30, 255]);
            }
        }
        assert!(holed(&pic, &own_in_box(&a, &s), [4, 4], [3, 3]).is_none());
        let h = holed(&pic, &own_in_box(&b, &s), [4, 4], [3, 3]).unwrap();
        for y in 0..6 {
            for x in 0..6 {
                let hole = x >= 4 && y < 2;
                assert_eq!(h.get(x, y)[3] == 0, hole, "{x},{y}");
            }
        }
        assert_eq!(
            holed_name("art/mug.png", "sprite-guest-32@1"),
            "art/mug-sprite-guest-32-bank1.png"
        );
        assert_eq!(
            sprite_arg("sprite-guest-32@1:-6,4").unwrap(),
            ("sprite-guest-32@1".into(), 0x32, [-6, 4])
        );
        assert!(sprite_arg("mug.png").is_err());
    }
}
