//! What `gp theme room draft` writes: a first `#+ room` block for one
//! arcade screen, made from the screen's cells as the person's lift gives
//! them (`BoardArt::screen_cells`), so a theme's rooms start from rules
//! that cover every cell instead of a class written by hand for each tile
//! (room-rules-draft). It sorts the cells three ways:
//!
//! - the backdrop: the tiles whose every cell the board draws in one
//!   colour, the screen's commonest such colour, filled with one painting
//!   of the whole screen;
//! - items: a group of touching cells the screen draws the same way, tile
//!   for tile, two or more times, whose tiles stand nowhere else, placed
//!   whole by `room_at` on an anchor tile each copy has once (a door, a
//!   cask, a tunnel), with the backdrop under it;
//! - every other tile code: a class of its own and a piece one cell square,
//!   which `room_fill` lays cell by cell and mirrors with the board, each
//!   with the cell to draw it from (its first unmirrored one).
//!
//! The pieces it names are still to be drawn, at the sizes their
//! `stage_piece` lines give. Masks, front boxes, runs and centring are
//! left to the theme maker: the draft is a start that `gp theme look
//! check` reads, not a finished room.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_present::art::ArtRules;
use gp_present::art::room::Cells;
use serde_json::{Value, json};

use crate::Outcome;

/// Stage pixels to a board pixel when the theme has no `stage` line yet,
/// as `gp theme fit --large` takes it for a board's picture.
const SCALE: i64 = 2;

/// A group of cells the screen draws the same way two or more times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub name: String,
    /// The tile each copy has once, unmirrored, that places it.
    pub anchor: u16,
    /// Every tile code of it, the anchor's among them.
    pub tiles: Vec<u16>,
    /// Its box, in cells: columns, rows.
    pub size: [usize; 2],
    /// The anchor's cell in the box: column, row.
    pub at: [usize; 2],
    /// Each copy's box's top left cell: row, column.
    pub places: Vec<[usize; 2]>,
}

/// A tile code given a class and a piece one cell square of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tile {
    pub code: u16,
    pub cells: usize,
    /// The cell to draw it from, row and column: its first unmirrored
    /// one, else its first.
    pub from: [usize; 2],
    /// The board draws every cell of it mirrored left to right: the piece
    /// is still the tile's own way round.
    pub mirrored: bool,
}

/// A first room for one screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    pub screen: String,
    pub set: Option<String>,
    /// Stage pixels to a board pixel.
    pub scale: i64,
    /// A cell's side in board pixels.
    pub side: i64,
    /// The screen in cells: columns, rows.
    pub cells: [usize; 2],
    /// A `stage` line, when the theme has none: a room needs one before it.
    pub stage: Option<String>,
    pub backdrop: Vec<u16>,
    pub items: Vec<Item>,
    pub tiles: Vec<Tile>,
}

/// One cell's tile and mirroring, as a copy of an item is compared.
type Mark = Option<(u16, [bool; 2])>;

/// The draft for `screen` from its cells, at the scale of the theme's
/// `stage` line (2 without one).
pub(crate) fn draft(cells: &Cells, screen: &str, set: Option<&str>, rules: &ArtRules) -> Draft {
    let (cols, rows) = (cells.cols, cells.rows);
    let n = (cols * rows).min(cells.cells.len());
    let one = |i: usize| -> Option<[u8; 3]> {
        let c = &cells.cells[i].colors;
        let f = *c.first()?;
        c.iter().all(|x| *x == f).then_some(f)
    };
    let mut colours: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    let mut by_tile: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        if let Some(c) = one(i) {
            *colours.entry(c).or_default() += 1;
        }
        by_tile.entry(cells.cells[i].tile).or_default().push(i);
    }
    // The commonest one colour; of two as common, the darker.
    let back = colours
        .iter()
        .max_by_key(|(c, k)| (**k, std::cmp::Reverse(**c)))
        .map(|(c, _)| *c);
    let backdrop: BTreeSet<u16> = by_tile
        .iter()
        .filter(|(_, is)| back.is_some() && is.iter().all(|&i| one(i) == back))
        .map(|(t, _)| *t)
        .collect();
    let bg = |i: usize| backdrop.contains(&cells.cells[i].tile);

    // The groups of touching cells off the backdrop.
    let mut comp = vec![usize::MAX; n];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for s in 0..n {
        if bg(s) || comp[s] != usize::MAX {
            continue;
        }
        let k = comps.len();
        let mut group = Vec::new();
        let mut todo = VecDeque::from([s]);
        comp[s] = k;
        while let Some(i) = todo.pop_front() {
            group.push(i);
            let (r, c) = (i / cols, i % cols);
            let near = [
                (r > 0).then(|| i - cols),
                (r + 1 < rows).then(|| i + cols),
                (c > 0).then(|| i - 1),
                (c + 1 < cols).then(|| i + 1),
            ];
            for j in near.into_iter().flatten() {
                if j < n && !bg(j) && comp[j] == usize::MAX {
                    comp[j] = k;
                    todo.push_back(j);
                }
            }
        }
        group.sort_unstable();
        comps.push(group);
    }
    // Each group's picture in tiles: its box and each cell's tile.
    let shape = |g: &[usize]| -> ([usize; 2], [usize; 2], Vec<Mark>) {
        let r0 = g.iter().map(|i| i / cols).min().unwrap_or(0);
        let r1 = g.iter().map(|i| i / cols).max().unwrap_or(0);
        let c0 = g.iter().map(|i| i % cols).min().unwrap_or(0);
        let c1 = g.iter().map(|i| i % cols).max().unwrap_or(0);
        let (w, h) = (c1 - c0 + 1, r1 - r0 + 1);
        let mut marks = vec![None; w * h];
        for &i in g {
            let c = &cells.cells[i];
            marks[(i / cols - r0) * w + (i % cols - c0)] = Some((c.tile, c.flip));
        }
        ([r0, c0], [w, h], marks)
    };
    #[allow(clippy::type_complexity)]
    let mut alike: BTreeMap<([usize; 2], Vec<Mark>), Vec<[usize; 2]>> = BTreeMap::new();
    let mut tiles_of: Vec<BTreeSet<u16>> = Vec::new();
    for g in &comps {
        let (top, size, marks) = shape(g);
        alike.entry((size, marks)).or_default().push(top);
        tiles_of.push(g.iter().map(|&i| cells.cells[i].tile).collect());
    }
    let mut items: Vec<Item> = Vec::new();
    for ((size, marks), places) in &alike {
        let filled = marks.iter().flatten().count();
        if places.len() < 2 || filled < 2 {
            continue;
        }
        let tiles: BTreeSet<u16> = marks.iter().flatten().map(|m| m.0).collect();
        // Its tiles in no group drawn otherwise.
        let mine = places.len();
        let elsewhere = tiles_of.iter().filter(|t| !t.is_disjoint(&tiles)).count();
        if elsewhere != mine {
            continue;
        }
        let anchor = marks.iter().enumerate().find_map(|(k, m)| {
            let (t, flip) = (*m)?;
            let once = marks.iter().flatten().filter(|x| x.0 == t).count() == 1;
            (once && flip == [false, false]).then_some((k, t))
        });
        let Some((k, anchor)) = anchor else {
            continue;
        };
        items.push(Item {
            name: String::new(),
            anchor,
            tiles: tiles.into_iter().collect(),
            size: *size,
            at: [k % size[0], k / size[0]],
            places: places.clone(),
        });
    }
    items.sort_by_key(|it| it.places[0]);
    for (k, it) in items.iter_mut().enumerate() {
        it.name = format!("item{}", k + 1);
    }
    let in_item: BTreeSet<u16> = items
        .iter()
        .flat_map(|it| it.tiles.iter().copied())
        .collect();
    let tiles = by_tile
        .iter()
        .filter(|(t, _)| !backdrop.contains(t) && !in_item.contains(t))
        .map(|(t, is)| {
            let flipped = |i: usize| cells.cells[i].flip[0];
            let from = is.iter().copied().find(|&i| !flipped(i)).unwrap_or(is[0]);
            Tile {
                code: *t,
                cells: is.len(),
                from: [from / cols, from % cols],
                mirrored: is.iter().all(|&i| flipped(i)),
            }
        })
        .collect();
    Draft {
        screen: screen.to_owned(),
        set: set.map(str::to_owned),
        scale: rules.stage.as_ref().map_or(SCALE, |s| s.scale),
        side: cells.size,
        cells: [cols, rows],
        stage: rules
            .stage
            .is_none()
            .then(|| format!("stage {SCALE} 0 0 0 0 0 0")),
        backdrop: backdrop.into_iter().collect(),
        items,
        tiles,
    }
}

/// Tile codes as `room_cells` tests, a run of codes one after another as
/// one `tile=LO-HI`.
fn tile_tests(codes: &[u16]) -> String {
    let mut runs: Vec<[u16; 2]> = Vec::new();
    for &c in codes {
        match runs.last_mut() {
            Some(r) if r[1] + 1 == c => r[1] = c,
            _ => runs.push([c, c]),
        }
    }
    runs.iter()
        .map(|[lo, hi]| {
            if lo == hi {
                format!("tile=0x{lo:03x}")
            } else {
                format!("tile=0x{lo:03x}-0x{hi:03x}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Draft {
    fn piece(&self, what: &str) -> String {
        format!("{}-{what}", self.screen)
    }

    fn cell_px(&self) -> i64 {
        self.side * self.scale
    }

    /// The `stage_piece` lines of the pieces the room names, each at the
    /// size it is laid (stage pixels).
    pub(crate) fn pieces(&self) -> Vec<String> {
        let s = &self.screen;
        let px = self.cell_px();
        let mut out = Vec::new();
        if !self.backdrop.is_empty() {
            out.push(format!(
                "stage_piece {} pieces/{s}/backdrop.png {} {}",
                self.piece("backdrop"),
                self.cells[0] as i64 * px,
                self.cells[1] as i64 * px
            ));
        }
        for it in &self.items {
            out.push(format!(
                "stage_piece {} pieces/{s}/{}.png {} {}",
                self.piece(&it.name),
                it.name,
                it.size[0] as i64 * px,
                it.size[1] as i64 * px
            ));
        }
        for t in &self.tiles {
            let name = format!("t{:03x}", t.code);
            out.push(format!(
                "stage_piece {} pieces/{s}/{name}.png {px} {px}",
                self.piece(&name)
            ));
        }
        out
    }

    /// The `#+ room` block: the room line, then each class with its
    /// lines, the items placed last, over the rest.
    pub(crate) fn room(&self) -> Vec<String> {
        let mut out = vec![
            format!(
                "# {}: drafted by `gp theme room draft` from the screen's {} by {} cells; draw each piece at the size its stage_piece line gives.",
                self.screen, self.cells[0], self.cells[1]
            ),
            match &self.set {
                Some(set) => format!("#+ room {} sets={set}", self.screen),
                None => format!("#+ room {}", self.screen),
            },
        ];
        let back = (!self.backdrop.is_empty()).then(|| self.piece("backdrop"));
        if let Some(b) = &back {
            out.push("# The backdrop: the cells the board draws in one colour, one painting of the whole screen under the rest.".into());
            out.push(format!(
                "#+ room_cells backdrop {}",
                tile_tests(&self.backdrop)
            ));
            out.push(format!("#+ room_fill backdrop {b}"));
        }
        for it in &self.items {
            let places: Vec<String> = it.places.iter().map(|[r, c]| format!("r{r}c{c}")).collect();
            out.push(format!(
                "# {}: {} by {} cells drawn alike at {}, placed by its tile 0x{:03x}.",
                it.name,
                it.size[0],
                it.size[1],
                places.join(" "),
                it.anchor
            ));
            out.push(format!(
                "#+ room_cells {} {}",
                it.name,
                tile_tests(&it.tiles)
            ));
            if let Some(b) = &back {
                out.push(format!("#+ room_fill {} {b}", it.name));
            }
            out.push(format!(
                "#+ room_cells {}_at tile=0x{:03x}",
                it.name, it.anchor
            ));
        }
        for t in &self.tiles {
            let name = format!("t{:03x}", t.code);
            out.push(format!(
                "# 0x{:03x}: {} cell{}, drawn from r{}c{}{}",
                t.code,
                t.cells,
                if t.cells == 1 { "" } else { "s" },
                t.from[0],
                t.from[1],
                if t.mirrored {
                    " (the board mirrors every one; draw the tile its own way round)"
                } else {
                    ""
                }
            ));
            out.push(format!("#+ room_cells {name} tile=0x{:03x}", t.code));
            out.push(format!("#+ room_fill {name} {}", self.piece(&name)));
        }
        for it in &self.items {
            let dx = -(it.at[0] as i64) * self.side;
            let dy = -(it.at[1] as i64) * self.side;
            out.push(format!(
                "#+ room_at {}_at {} {dx} {dy}",
                it.name,
                self.piece(&it.name)
            ));
        }
        out
    }

    /// The draft as lines to read: the stage line it needs, its pieces,
    /// then the room.
    pub(crate) fn text(&self) -> String {
        let mut t = String::new();
        for l in self
            .stage
            .iter()
            .cloned()
            .chain(self.pieces())
            .chain(self.room())
        {
            let _ = writeln!(t, "{l}");
        }
        t
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "screen": self.screen,
            "set": self.set,
            "scale": self.scale,
            "stage": self.stage,
            "backdrop": self.backdrop,
            "items": self.items.iter().map(|it| json!({
                "name": it.name,
                "anchor": it.anchor,
                "tiles": it.tiles,
                "size": it.size,
                "places": it.places,
            })).collect::<Vec<_>>(),
            "tiles": self.tiles.iter().map(|t| json!({
                "tile": t.code,
                "cells": t.cells,
                "from": t.from,
                "mirrored": t.mirrored,
            })).collect::<Vec<_>>(),
            "pieces": self.pieces(),
            "room": self.room(),
        })
    }

    /// `art` with the draft in it: the stage line it needs at the end,
    /// the pieces after the last `stage_piece` line (else after the stage
    /// line), and the room at the end. Refused when a room of the theme
    /// already builds the screen on this set, or a piece's name is taken;
    /// the text it gives is read back as the page reads it.
    pub(crate) fn write_into(&self, art: &str) -> Result<String> {
        let rules = ArtRules::read(art).map_err(|e| anyhow::anyhow!("art.txt: {e}"))?;
        if rules
            .rooms
            .iter()
            .any(|r| r.holds_set(self.set.as_deref()) && r.screens.contains(&self.screen))
        {
            bail!(
                "a `#+ room` of the theme builds {} on this set already; print the draft without --write and take the lines you want by hand",
                self.screen
            );
        }
        let taken: BTreeSet<&str> = rules
            .stage
            .iter()
            .flat_map(|s| s.pieces.iter().map(|p| p.0.as_str()))
            .collect();
        let pieces = self.pieces();
        if let Some(p) = pieces
            .iter()
            .filter_map(|l| l.split_whitespace().nth(1))
            .find(|p| taken.contains(p))
        {
            bail!("the theme has a piece named {p} already, which the draft names too");
        }
        let mut lines: Vec<String> = art.lines().map(str::to_owned).collect();
        fn first(w: &str) -> Option<&str> {
            w.split_whitespace().next()
        }
        if let Some(stage) = &self.stage {
            lines.push(stage.clone());
            lines.extend(pieces);
        } else {
            let after = lines
                .iter()
                .rposition(|l| first(l) == Some("stage_piece"))
                .or_else(|| lines.iter().position(|l| first(l) == Some("stage")))
                .map_or(lines.len(), |k| k + 1);
            lines.splice(after..after, pieces);
        }
        lines.extend(self.room());
        let mut out = lines.join("\n");
        out.push('\n');
        ArtRules::read(&out).map_err(|e| anyhow::anyhow!("the draft doesn't read back ({e})"))?;
        Ok(out)
    }
}

/// `gp theme room`: an arcade theme's rooms (`#+ room`) from the screens'
/// cells.
#[derive(Subcommand)]
pub enum RoomCmd {
    /// A first `#+ room` block for one arcade screen, from its 32 by 30
    /// cells on your own romset: a backdrop class for the tiles the board
    /// draws in one colour, filled with one painting of the screen; each
    /// group of cells the screen draws alike two or more times, with tiles
    /// of its own, as an item placed whole by `room_at` on an anchor tile;
    /// and every other tile code a class of its own with a piece one cell
    /// square, laid cell by cell and mirrored with the board, each with the
    /// cell to draw it from. The `stage_piece` lines name the pieces still
    /// to draw, at their sizes, and the room says the lift's set (`sets=`).
    /// It prints the lines; with --write it also puts them into the theme's
    /// art.txt (the pieces after its own, the room at the end), refusing a
    /// screen a room of the theme already builds on that set. Masks, front
    /// boxes, runs and centring are left to you.
    ///
    /// Example: gp theme room draft ~/my-theme --game rooftop --screen
    /// screen_roof
    Draft {
        /// The theme's folder (holding package.toml and theme/), or its
        /// theme/ folder.
        dir: PathBuf,
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// The screen, by its slot (`gp theme look sheet` lists them).
        #[arg(long)]
        screen: String,
        /// Your ROM of the game (default: one under $GP_ROM_DIR the game
        /// accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Put the draft into the theme's art.txt; without it the lines
        /// are printed and nothing is written.
        #[arg(long)]
        write: bool,
    },
}

pub(crate) fn run(cmd: &RoomCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        RoomCmd::Draft {
            dir,
            game,
            screen,
            rom,
            write,
        } => run_draft(dir, game, screen, rom.as_deref(), *write, paths),
    }
}

/// `gp theme room draft`: a screen's first room rules from its cells.
fn run_draft(
    dir: &Path,
    game_arg: &Path,
    screen: &str,
    rom: Option<&Path>,
    write: bool,
    paths: &Paths,
) -> Result<Outcome> {
    let game = super::game_of(game_arg)?;
    let built = super::build(&game, rom, paths).map_err(|e| anyhow!(e))?;
    let a = built.board_art.as_ref().ok_or_else(|| {
        anyhow!(
            "{} isn't drawn by an arcade board's art, so it has no rooms",
            game.title
        )
    })?;
    let cells = a
        .screen_cells(screen)
        .ok_or_else(|| anyhow!("{} shows no screen {screen}", game.title))?;
    let folder = super::Folder::of(dir);
    let path = folder.theme.join(super::ART_FILE_DEFAULT);
    let art = fs::read_to_string(&path).ok();
    let rules = ArtRules::read(art.as_deref().unwrap_or("gp-art 1\n"))
        .map_err(|e| anyhow!("{}: {e}", super::ART_FILE_DEFAULT))?;
    let d = draft(&cells, screen, a.set(), &rules);
    let mut text = d.text();
    let _ = writeln!(
        text,
        "{screen}: {} backdrop tile{}, {} item{}, {} tile{} of their own",
        d.backdrop.len(),
        if d.backdrop.len() == 1 { "" } else { "s" },
        d.items.len(),
        if d.items.len() == 1 { "" } else { "s" },
        d.tiles.len(),
        if d.tiles.len() == 1 { "" } else { "s" },
    );
    let mut out = d.json();
    if write {
        let Some(art) = art else {
            bail!(
                "there is no {}, so --write has nothing to write into: start the theme with `gp theme look new`",
                path.display()
            );
        };
        let new = d.write_into(&art)?;
        fs::write(&path, new).with_context(|| format!("writing {}", path.display()))?;
        let _ = writeln!(text, "written into {}", path.display());
        out["written"] = json!(path.display().to_string());
    } else {
        text.push_str("printed only: --write puts these lines into the theme's art.txt\n");
    }
    Ok(Outcome::ok(out, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::art::room::{Cell, classify};

    const BLACK: [u8; 3] = [0, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 200];

    /// A made-up rooftop screen of 10 by 6 cells, each of 4 pixels: black
    /// sky (tile 0), two chimneys alike (tiles 10 to 13, 2 by 2), a ledge
    /// (tiles 20, 21, 21, 21, 22, and 22 again mirrored at the far end),
    /// and a blue window (tile 30, one colour but not the sky's).
    fn rooftop() -> Cells {
        let mut cells = vec![
            Cell {
                tile: 0,
                colors: vec![BLACK; 4],
                ..Cell::default()
            };
            60
        ];
        let mut put = |r: usize, c: usize, tile: u16, mirrored: bool, color: [u8; 3]| {
            cells[r * 10 + c] = Cell {
                tile,
                colors: vec![color, [200, 100, 0], color, color],
                flip: [mirrored, false],
                ..Cell::default()
            };
        };
        for (r, c) in [(1, 1), (1, 6)] {
            put(r, c, 10, false, BLUE);
            put(r, c + 1, 11, false, BLUE);
            put(r + 1, c, 12, false, BLUE);
            put(r + 1, c + 1, 13, false, BLUE);
        }
        for (c, t) in [(0, 20), (1, 21), (2, 21), (3, 21), (4, 22)] {
            put(4, c, t, false, BLUE);
        }
        put(4, 9, 22, true, BLUE);
        let mut cells = Cells {
            cols: 10,
            rows: 6,
            size: 16,
            cells,
        };
        cells.cells[5 * 10 + 8] = Cell {
            tile: 30,
            colors: vec![BLUE; 4],
            ..Cell::default()
        };
        cells
    }

    /// The draft reads back as the page reads it and puts every cell of
    /// the screen in a class: the sky's in the backdrop, each chimney
    /// placed whole on its anchor, every other tile in a class of its own.
    #[test]
    fn a_room_is_drafted_over_every_cell() {
        let cells = rooftop();
        let none = ArtRules::read("gp-art 1\nscale 2\n").unwrap();
        let d = draft(&cells, "screen_roof", Some("hilltop"), &none);
        assert_eq!(d.backdrop, vec![0]);
        assert_eq!(d.items.len(), 1, "{:?}", d.items);
        let it = &d.items[0];
        assert_eq!(
            (it.anchor, it.size, it.at, it.places.clone()),
            (10, [2, 2], [0, 0], vec![[1, 1], [1, 6]])
        );
        assert_eq!(it.tiles, vec![10, 11, 12, 13]);
        let codes: Vec<u16> = d.tiles.iter().map(|t| t.code).collect();
        assert_eq!(codes, vec![20, 21, 22, 30]);
        let ledge_end = &d.tiles[2];
        assert_eq!(
            (ledge_end.cells, ledge_end.from, ledge_end.mirrored),
            (2, [4, 4], false)
        );

        let text = format!("gp-art 1\nscale 2\n{}", d.text());
        assert!(text.contains("stage 2 0 0 0 0 0 0\n"), "{text}");
        assert!(
            text.contains("#+ room screen_roof sets=hilltop\n"),
            "{text}"
        );
        assert!(
            text.contains("#+ room_cells item1 tile=0x00a-0x00d\n"),
            "{text}"
        );
        assert!(
            text.contains("stage_piece screen_roof-item1 pieces/screen_roof/item1.png 64 64\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "stage_piece screen_roof-backdrop pieces/screen_roof/backdrop.png 320 192\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("#+ room_at item1_at screen_roof-item1 0 0\n"),
            "{text}"
        );
        let rules = ArtRules::read(&text).unwrap();
        assert_eq!(rules.rooms.len(), 1);
        let room = &rules.rooms[0];
        assert!(room.holds_set(Some("hilltop")) && !room.holds_set(Some("rooftop")));
        let classes = classify(room, &cells);
        let name = |k: usize| room.classes[k].name.as_str();
        #[allow(clippy::needless_range_loop)]
        for i in 0..60 {
            let of: Vec<&str> = (0..room.classes.len())
                .filter(|&k| classes[k][i])
                .map(name)
                .collect();
            let want: &[&str] = match cells.cells[i].tile {
                0 => &["backdrop"],
                10 => &["item1", "item1_at"],
                11..=13 => &["item1"],
                t => &[["t014", "t015", "t016", "t01e"]
                    [[20, 21, 22, 30].iter().position(|x| *x == t).unwrap()]],
            };
            assert_eq!(of, want, "cell {i}");
        }
        // Every piece the room lays has its stage_piece line.
        let st = rules.stage.as_ref().unwrap();
        for p in &room.places {
            for name in p.pieces() {
                assert!(st.pieces.iter().any(|x| x.0 == name), "{name}");
            }
        }
    }

    /// An anchor off the box's top left moves the piece back to the box;
    /// a group with a tile drawn elsewhere too is no item.
    #[test]
    fn an_item_is_placed_from_its_anchor_and_only_with_tiles_of_its_own() {
        let mut cells = rooftop();
        // Each chimney's top left cell its own mirrored tile: the anchor
        // is the next, one cell right.
        for c in [1, 6] {
            cells.cells[10 + c].tile = 9;
            cells.cells[10 + c].flip = [true, false];
        }
        let none = ArtRules::read("gp-art 1\nscale 2\n").unwrap();
        let d = draft(&cells, "screen_roof", None, &none);
        assert_eq!((d.items[0].anchor, d.items[0].at), (11, [1, 0]));
        assert!(
            d.text()
                .contains("#+ room_at item1_at screen_roof-item1 -16 0\n")
        );
        assert!(d.text().contains("#+ room screen_roof\n"));
        // Tile 13 on the ledge too: the chimneys go tile by tile.
        cells.cells[4 * 10 + 3].tile = 13;
        let d = draft(&cells, "screen_roof", None, &none);
        assert!(d.items.is_empty(), "{:?}", d.items);
        assert!(d.tiles.iter().any(|t| t.code == 11));
    }

    /// --write puts the pieces after the theme's own and the room at the
    /// end, and refuses a screen the theme builds already.
    #[test]
    fn the_draft_is_written_into_the_rules_once() {
        let cells = rooftop();
        let art = "gp-art 1\nscale 2\nstage 2 10 10 10 0 0 0\nstage_piece sky art/sky.png 64 64\npic sprite-cab-4d art/a.png 32 32 0 0\n";
        let rules = ArtRules::read(art).unwrap();
        let d = draft(&cells, "screen_roof", Some("hilltop"), &rules);
        assert_eq!(d.stage, None);
        let out = d.write_into(art).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[3], "stage_piece sky art/sky.png 64 64");
        assert!(
            lines[4].starts_with("stage_piece screen_roof-backdrop "),
            "{out}"
        );
        let pic = lines.iter().position(|l| l.starts_with("pic ")).unwrap();
        let room = lines
            .iter()
            .position(|l| l.starts_with("#+ room "))
            .unwrap();
        assert!(pic < room);
        let again = draft(
            &cells,
            "screen_roof",
            Some("hilltop"),
            &ArtRules::read(&out).unwrap(),
        );
        let e = again.write_into(&out).unwrap_err().to_string();
        assert!(e.contains("builds screen_roof on this set already"), "{e}");
        // A theme with no stage line gets one, with the pieces after it.
        let bare = "gp-art 1\nscale 2\n";
        let d = draft(&cells, "screen_roof", None, &ArtRules::read(bare).unwrap());
        let out = d.write_into(bare).unwrap();
        assert!(
            out.contains("scale 2\nstage 2 0 0 0 0 0 0\nstage_piece screen_roof-backdrop"),
            "{out}"
        );
    }
}
