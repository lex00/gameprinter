//! An element output's original: the game's own pixels for a picture of a
//! theme that is no pose's, as a pose has its original's frame.
//!
//! A room piece (an art.txt `stage_piece NAME FILE W H` line) is laid on
//! the cells of a screen by the room rules that name it. The game's own
//! picture of it is the screen's pixels where the first of those rules
//! first draws it: [`cut`] reads the theme's rules as the page does
//! ([`gp_present::art::ArtRules`]), builds the room over the screen's
//! cells from the player's own lift ([`gp_present::art::room::build`]),
//! takes the first draw of the piece and paints the cells' own pixels in
//! its box. The cells are what the page sorts into the rules' classes, so
//! the pixels cut are the ones the piece is drawn over.
//!
//! The picture is the original game's art. It is kept in the theme's run
//! folder alone ([`kept_path`]), never in a repository and never in the
//! theme's source folder, and a record names it by its hash, the rule a
//! pose's original goes by ([`gp_mcp::pose::SentRef::of_the_original`]).
//! [`find`] gives the kept one while the rules that placed it are the
//! same, and cuts it again when they changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gp_evidence::Paths;
use gp_mcp::element;
use gp_present::art::ArtRules;
use gp_present::art::room::{self, Cells, Lay, Place, RoomRules};
use gp_present::art::stage::{StageDraw, StageSrc};
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};

use crate::theme_element::{Folders, inside};

/// The first line's word of what is kept beside an original.
pub(crate) const FORMAT: &str = "gp-element-original 2";

/// What a reference's `from` begins with when the picture is the game's
/// own for a file of the theme (`orig:FILE`).
pub const ORIG_FROM: &str = "orig:";

/// The cells of the screens asked for, by screen, and the lift's romset:
/// what [`cut`] reads the game through. A screen the game does not show is
/// left out.
pub(crate) type CellsOf<'a> = dyn FnMut(&[String]) -> Lifted + 'a;

/// What a reader of screens gives: each screen's cells, and
/// the romset of the lift when it names one.
pub(crate) type Lifted = Result<(BTreeMap<String, Cells>, Option<String>), String>;

/// The game's own picture of a room piece, as [`cut`] made it.
pub(crate) struct Cut {
    /// The pixels, at the screen's own size and the piece's own way round.
    pub img: Rgba,
    pub screen: String,
    /// Its box in the screen's pixels, `[x, y, w, h]`.
    pub at: [u32; 4],
    /// Whether the board draws it there mirrored left to right. The
    /// picture is turned back.
    pub mirrored: bool,
    /// The rule that places it, as art.txt writes it.
    pub rule: String,
    /// How many times that rule draws the piece on the screen.
    pub places: usize,
    pub piece: String,
    /// The room's ground on that screen ([`ground_of`]), as `rrggbb`, or
    /// empty: what a silhouette of the picture leaves out.
    pub ground: String,
}

impl Cut {
    /// Where it was cut, in words.
    pub(crate) fn says(&self) -> String {
        let [x, y, w, h] = self.at;
        format!(
            "{w} by {h} pixels of {} at {x},{y}, where `{}` first draws the piece {}{}{}",
            self.screen,
            self.rule,
            self.piece,
            if self.places > 1 {
                format!(" (the first of {} places)", self.places)
            } else {
                String::new()
            },
            if self.mirrored {
                ", mirrored there and turned back"
            } else {
                ""
            }
        )
    }
}

/// The lines of art.txt a cut depends on, hashed: the stage and its
/// pieces, the scale and every room rule. An original is kept while they
/// are the same.
pub(crate) fn rules_key(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("stage") || l.starts_with("scale") || l.starts_with("#+ room"))
        .collect();
    element::sha_of(lines.join("\n").as_bytes())
}

/// The pixels of a box of a screen, painted from its cells: each cell's
/// own colours, mirrored as the board draws its tile.
fn paint(cells: &Cells, [x0, y0, w, h]: [u32; 4]) -> Result<Rgba, String> {
    let size = u32::try_from(cells.size).unwrap_or(0);
    if size == 0 {
        return Err("the lift gives the screen's cells no size".to_owned());
    }
    let mut img = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x0 + x, y0 + y);
            let i = (py / size) as usize * cells.cols + (px / size) as usize;
            let c = cells
                .cells
                .get(i)
                .ok_or("the lift gives fewer cells than the screen has")?;
            let k = (c.colors.len() as f64).sqrt() as u32;
            if k == 0 || (k * k) as usize != c.colors.len() {
                return Err("the lift gives a cell's pixels as no square".to_owned());
            }
            let (cx, cy) = ((px % size) * k / size, (py % size) * k / size);
            let sc = if c.flip[0] { k - 1 - cx } else { cx };
            let sr = if c.flip[1] { k - 1 - cy } else { cy };
            let [r, g, b] = c.colors[(sr * k + sc) as usize];
            img.set(x, y, [r, g, b, 255]);
        }
    }
    Ok(img)
}

/// A picture mirrored left to right.
fn mirror(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            out.set(img.width - 1 - x, y, img.get(x, y));
        }
    }
    out
}

/// One rule with its piece names' alternatives (`a|b`) narrowed to
/// `piece`, so the room built from it draws that piece whatever a seed
/// would pick.
fn narrowed(p: &Place, piece: &str) -> Place {
    let one = |n: &String| {
        if n.split('|').any(|x| x == piece) {
            piece.to_owned()
        } else {
            n.clone()
        }
    };
    let lay = match &p.lay {
        Lay::Fill(n) => Lay::Fill(one(n)),
        Lay::Box(n) => Lay::Box(one(n)),
        Lay::At(n, d) => Lay::At(one(n), *d),
        Lay::Mask(n, t, e) => Lay::Mask(one(n), t.clone(), *e),
        Lay::Run(r) => Lay::Run([0, 1, 2].map(|i| r[i].as_ref().map(one))),
        Lay::React(r, d) => Lay::React(r.clone(), *d),
    };
    Place {
        class: p.class.clone(),
        lay,
        line: p.line,
        pick: None,
    }
}

/// The game's own picture of the room piece `file` is (a file of the
/// theme as art.txt names it), or in words why gp finds none. Of several
/// rooms, screens and rules that draw the piece, the first in art.txt's
/// order that draws it on a screen the game shows; of that rule's draws,
/// the first that shows whole, else the first.
pub(crate) fn cut(theme: &Path, file: &str, cells_of: &mut CellsOf) -> Result<Cut, String> {
    let art = theme.join("art.txt");
    let text = fs::read_to_string(&art)
        .map_err(|_| format!("the theme has no art.txt ({})", art.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| format!("art.txt can't be read: {e}"))?;
    let not_a_piece = || {
        format!(
            "{file} is no room piece (no `stage_piece` line of art.txt names it), and gp finds the game's own picture of a room piece alone, by the room rules that place it"
        )
    };
    let st = rules.stage.as_ref().ok_or_else(not_a_piece)?;
    let index = st
        .pieces
        .iter()
        .position(|p| p.1 == file)
        .ok_or_else(not_a_piece)?;
    let piece = st.pieces[index].0.clone();
    let names = |p: &Place| p.pieces().iter().any(|n| *n == piece);
    let rooms: Vec<&RoomRules> = rules
        .rooms
        .iter()
        .filter(|r| r.places.iter().any(names))
        .collect();
    if rooms.is_empty() {
        let skipped: Vec<String> = rules
            .skipped
            .iter()
            .filter(|(_, l)| {
                l.split_whitespace()
                    .any(|w| w.split('|').any(|x| x == piece))
            })
            .map(|(n, l)| format!("line {n}, `{l}`, is not read"))
            .collect();
        return Err(format!(
            "no room rule of art.txt places the piece {piece}, so gp does not know which of the game's cells it covers{}",
            if skipped.is_empty() {
                String::new()
            } else {
                format!(" ({})", skipped.join("; "))
            }
        ));
    }
    let mut screens: Vec<String> = Vec::new();
    for s in rooms.iter().flat_map(|r| &r.screens) {
        if !screens.contains(s) {
            screens.push(s.clone());
        }
    }
    let (cells, set) = cells_of(&screens)?;
    let scale = st.scale.max(1);
    // Why each rule that names the piece drew nothing, for the words when
    // none does.
    let mut none: Vec<String> = Vec::new();
    for r in &rooms {
        if !r.holds_set(set.as_deref()) {
            none.push(format!(
                "the room of {} is for the romsets {}, and the lift is {}",
                r.screens.join(", "),
                r.sets.join(", "),
                set.as_deref().unwrap_or("one that names none")
            ));
            continue;
        }
        for screen in &r.screens {
            let Some(grid) = cells.get(screen) else {
                none.push(format!("the game shows no screen {screen}"));
                continue;
            };
            for p in r.places.iter().filter(|p| names(p)) {
                let rule = text.lines().nth(p.line.saturating_sub(1)).map_or_else(
                    || format!("a rule of the class {}", p.class),
                    |l| l.trim().to_owned(),
                );
                // The room of this one rule: the classes as they are, no
                // scroll, so every draw of the piece is in the stage.
                let one = RoomRules {
                    screens: vec![screen.clone()],
                    sets: Vec::new(),
                    classes: r.classes.clone(),
                    places: vec![narrowed(p, &piece)],
                    front: Vec::new(),
                    scrolls: Vec::new(),
                    stands: Vec::new(),
                };
                let built = room::build(st, &one, grid);
                let draws: Vec<&StageDraw> = built
                    .stage
                    .draws
                    .iter()
                    .chain(built.live.iter().flat_map(|l| l.draws.iter().flatten()))
                    .filter(|d| d.src == StageSrc::Piece(index as u32))
                    .collect();
                if draws.is_empty() {
                    none.push(format!(
                        "`{rule}` draws it nowhere on {screen}: its class {} holds {} there",
                        p.class,
                        match built.cells.first() {
                            Some(0) | None => "no cell".to_owned(),
                            Some(n) => format!("{n} cells and no place for it"),
                        }
                    ));
                    continue;
                }
                let whole = |d: &&&StageDraw| {
                    d.clip.is_none_or(|[cx, cy, cw, ch]| {
                        cx <= d.x && cy <= d.y && d.x + d.w <= cx + cw && d.y + d.h <= cy + ch
                    })
                };
                let d = draws.iter().find(whole).unwrap_or(&draws[0]);
                // Its box in the screen's pixels, cut to the screen.
                let (sw, sh) = (grid.cols as i64 * grid.size, grid.rows as i64 * grid.size);
                let (x0, y0) = (
                    d.x.div_euclid(scale).clamp(0, sw),
                    d.y.div_euclid(scale).clamp(0, sh),
                );
                let (x1, y1) = (
                    (d.x + d.w + scale - 1).div_euclid(scale).clamp(0, sw),
                    (d.y + d.h + scale - 1).div_euclid(scale).clamp(0, sh),
                );
                if x1 <= x0 || y1 <= y0 {
                    none.push(format!("`{rule}` draws it off {screen}"));
                    continue;
                }
                let at = [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32];
                let img = paint(grid, at)?;
                return Ok(Cut {
                    img: if d.flip_x { mirror(&img) } else { img },
                    screen: screen.clone(),
                    at,
                    mirrored: d.flip_x,
                    rule,
                    places: draws.len(),
                    piece: piece.clone(),
                    ground: ground_of(grid).unwrap_or_default(),
                });
            }
        }
    }
    Err(format!(
        "the room rules that name the piece {piece} draw it on no screen of the game: {}",
        none.join("; ")
    ))
}

/// What is kept beside an original: what cut it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    pub format: String,
    /// The theme's file it is the original of.
    pub file: String,
    /// The picture's bytes' sha256.
    pub sha256: String,
    pub size: [u32; 2],
    pub screen: String,
    #[serde(rename = "box")]
    pub at: [u32; 4],
    pub mirrored: bool,
    pub rule: String,
    pub places: usize,
    /// Where it was cut, in words ([`Cut::says`]).
    pub says: String,
    /// The room's ground on that screen, `rrggbb`, or empty with none.
    pub ground: String,
    /// [`rules_key`] of the art.txt it was cut by.
    pub rules_sha256: String,
}

/// An original as the run folder keeps it.
#[derive(Debug, Clone)]
pub struct Kept {
    /// The picture, in the run folder.
    pub file: PathBuf,
    pub made: Made,
    /// Set when the rules changed since it was cut and it could not be
    /// cut again: why not. The picture is the earlier cut.
    pub stale: Option<String>,
}

/// Where the run folder keeps the original of the theme's file `file`:
/// `RUN/element-originals/DIR/orig-NAME.png`, with what cut it beside it
/// as `orig-NAME.json`.
pub fn kept_path(run: &Path, file: &str) -> PathBuf {
    let p = Path::new(file);
    let name = p
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut dir = run.join("element-originals");
    if let Some(d) = p.parent() {
        dir = dir.join(d);
    }
    dir.join(format!("orig-{name}.png"))
}

/// The kept original of `file` and what cut it, when both are there and
/// the picture is the bytes its line says.
fn read_kept(run: &Path, file: &str) -> Option<(PathBuf, Made)> {
    let png = kept_path(run, file);
    let made: Made =
        serde_json::from_str(&fs::read_to_string(png.with_extension("json")).ok()?).ok()?;
    let bytes = fs::read(&png).ok()?;
    (made.format == FORMAT && made.file == file && element::sha_of(&bytes) == made.sha256)
        .then_some((png, made))
}

/// The original of the theme's file `file`, from the run folder when it
/// keeps one cut by the room rules as they are, else cut now through
/// `cells_of` and kept. One kept by other rules that can't be cut again
/// is given as it is, with why in `stale`. The run folder must be outside
/// every repository: the picture is the original game's art.
pub fn find(run: &Path, theme: &Path, file: &str, cells_of: &mut CellsOf) -> Result<Kept, String> {
    if !inside(file) {
        return Err(format!("{file:?} is no file of the theme's folder"));
    }
    let key = fs::read_to_string(theme.join("art.txt"))
        .map(|t| rules_key(&t))
        .unwrap_or_default();
    let had = read_kept(run, file);
    if let Some((png, made)) = &had
        && made.rules_sha256 == key
    {
        return Ok(Kept {
            file: png.clone(),
            made: made.clone(),
            stale: None,
        });
    }
    let c = match cut(theme, file, cells_of) {
        Ok(c) => c,
        Err(why) => {
            return match had {
                Some((png, made)) => Ok(Kept {
                    file: png,
                    made,
                    stale: Some(format!(
                        "art.txt's room rules changed since this was cut, and it could not be cut again: {why}"
                    )),
                }),
                None => Err(why),
            };
        }
    };
    let png = kept_path(run, file);
    let dir = png.parent().unwrap_or(run);
    if let Some(repo) = crate::theme_board::in_repo(&crate::theme_board::existing(dir)) {
        return Err(format!(
            "the run folder {} is inside the repository {}: the original is the game's own art, which is kept outside every repository",
            run.display(),
            repo.display()
        ));
    }
    let bytes = c.img.png();
    let made = Made {
        format: FORMAT.to_owned(),
        file: file.to_owned(),
        sha256: element::sha_of(&bytes),
        size: [c.img.width, c.img.height],
        screen: c.screen.clone(),
        at: c.at,
        mirrored: c.mirrored,
        rule: c.rule.clone(),
        places: c.places,
        says: c.says(),
        ground: c.ground.clone(),
        rules_sha256: key,
    };
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    fs::write(&png, &bytes).map_err(|e| format!("{}: {e}", png.display()))?;
    let json = png.with_extension("json");
    fs::write(
        &json,
        serde_json::to_string_pretty(&made).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", json.display()))?;
    Ok(Kept {
        file: png,
        made,
        stale: None,
    })
}

/// [`find`] reading the game through the player's own lift of `game`
/// ([`crate::theme_look::screens_cells`]): the romset `rom`, else the one
/// in `$GP_ROM_DIR` the game accepts. A file that is no room piece is
/// answered without a lift.
pub fn find_for(
    paths: &Paths,
    f: &Folders,
    game: &str,
    run: &Path,
    file: &str,
    rom: Option<&Path>,
) -> Result<Kept, String> {
    let mut cells = |screens: &[String]| {
        crate::theme_look::screens_cells(Path::new(game), screens, rom, paths).map_err(|e| {
            format!(
                "the game's screens can't be read from a lift of {game}: {e:#}. With the romset on this machine, `gp theme element original` cuts it and keeps it in the run folder"
            )
        })
    };
    find(run, &f.theme, file, &mut cells)
}

/// The room's ground on a screen: the colours of the cells whose tile
/// draws one colour only, which is how the kit tells a room's ground from
/// its pieces ([`crate::theme_board_kit::pieces_in`]). A room has a wall
/// and a floor, so every such colour with at least a tenth of the
/// commonest one's cells is ground, the commonest first; a colour of a
/// few flat cells inside a piece is not. Joined with `+` as `rrggbb`s.
/// None for a screen with no such cell.
fn ground_of(cells: &Cells) -> Option<String> {
    let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    for c in &cells.cells {
        if let Some(first) = c.colors.first()
            && c.colors.iter().all(|x| x == first)
        {
            *count.entry(*first).or_default() += 1;
        }
    }
    let mut by: Vec<([u8; 3], usize)> = count.into_iter().collect();
    by.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let most = by.first()?.1;
    Some(
        by.iter()
            .filter(|(_, n)| n * 10 >= most)
            .map(|(c, _)| hex(*c))
            .collect::<Vec<_>>()
            .join("+"),
    )
}

/// A colour as `rrggbb`.
fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// An original with the room's ground cleared, for its silhouette: the
/// pixels of the ground's colour (`ground`, `rrggbb`, as the original was
/// kept with) that a flood from the picture's edge reaches are clear, and
/// the rest solid, so ground the object encloses stays. With it, words
/// when the silhouette is not the object's: the screen has no flat
/// ground, so it is the whole box, or the box holds ground alone.
pub fn keyed(img: &Rgba, ground: &str) -> (Rgba, Option<String>) {
    let mut out = img.clone();
    let grounds: Vec<[u8; 3]> = ground
        .split('+')
        .filter_map(|c| crate::theme_ops::color(c).ok())
        .map(|[r, g, b, _]| [r, g, b])
        .collect();
    if grounds.is_empty() {
        return (
            out,
            Some(
                "the screen has no cell of one flat colour, so gp knows no ground to clear and the silhouette is its whole box"
                    .to_owned(),
            ),
        );
    }
    let (w, h) = (img.width, img.height);
    // A piece's own flat colour may be among the screen's (a counter's
    // top and a barrel's end are one brown), so only the ground colours
    // at a corner of the box are cleared; with none there, the commonest.
    let corners = [
        (0, 0),
        (w.saturating_sub(1), 0),
        (0, h.saturating_sub(1)),
        (w.saturating_sub(1), h.saturating_sub(1)),
    ];
    let at_corner: Vec<[u8; 3]> = grounds
        .iter()
        .copied()
        .filter(|g| {
            corners
                .iter()
                .any(|&(x, y)| w > 0 && h > 0 && img.get(x, y)[..3] == *g)
        })
        .collect();
    let grounds = if at_corner.is_empty() {
        grounds[..1].to_vec()
    } else {
        at_corner
    };
    let is_ground = |x: u32, y: u32| {
        let p = img.get(x, y);
        p[3] >= 128 && grounds.iter().any(|g| p[..3] == *g)
    };
    let mut todo: Vec<(u32, u32)> = Vec::new();
    let mut seen = vec![false; (w * h) as usize];
    let mut reach = |x: u32, y: u32, todo: &mut Vec<(u32, u32)>| {
        let i = (y * w + x) as usize;
        if !seen[i] && is_ground(x, y) {
            seen[i] = true;
            todo.push((x, y));
        }
    };
    for x in 0..w {
        reach(x, 0, &mut todo);
        reach(x, h.saturating_sub(1), &mut todo);
    }
    for y in 0..h {
        reach(0, y, &mut todo);
        reach(w.saturating_sub(1), y, &mut todo);
    }
    while let Some((x, y)) = todo.pop() {
        out.set(x, y, [0; 4]);
        if x > 0 {
            reach(x - 1, y, &mut todo);
        }
        if x + 1 < w {
            reach(x + 1, y, &mut todo);
        }
        if y > 0 {
            reach(x, y - 1, &mut todo);
        }
        if y + 1 < h {
            reach(x, y + 1, &mut todo);
        }
    }
    let solid = out.pixels.iter().filter(|p| p[3] >= 128).count();
    let says = (solid == 0).then(|| {
        "the game draws the room's flat ground there and nothing on it, so it has no silhouette"
            .to_owned()
    });
    (out, says)
}

/// The silhouette of an original at its own size, black on white: what
/// the page shows beside it, drawn by the code a pose's `@outline` is
/// ([`crate::theme_generate::outline_of`]).
pub fn silhouette(img: &Rgba, ground: &str) -> (Rgba, Option<String>) {
    let (k, says) = keyed(img, ground);
    let mut flat = Rgba::new(k.width, k.height);
    for (to, from) in flat.pixels.iter_mut().zip(&k.pixels) {
        *to = if from[3] >= 128 {
            [0, 0, 0, 255]
        } else {
            [255, 0, 255, 255]
        };
    }
    (crate::theme_generate::outline_of(&flat, false), says)
}

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use super::*;
    use gp_present::art::room::Cell;

    pub(crate) const WALL: [u8; 3] = [20, 20, 40];
    pub(crate) const WOOD: [u8; 3] = [150, 90, 40];
    const HOOP: [u8; 3] = [200, 200, 60];

    /// A made-up screen of 4 by 3 cells, 16 pixels each, every cell a
    /// tile of 2 by 2 pixels. Tile 0 is the wall. A barrel is two cells
    /// side by side, tile 3 then tile 4, at column 1 of row 1: wood, with
    /// a hoop at the top left pixel of tile 3. `mirrored` draws it the
    /// other way round, as a board that mirrors a tile does.
    pub fn screen(mirrored: bool) -> Cells {
        let cell = |tile: u16, colors: [[u8; 3]; 4], flip: bool| Cell {
            tile,
            bank: 0,
            prio: 0,
            colors: colors.to_vec(),
            flip: [flip, false],
        };
        let mut cells = vec![cell(0, [WALL; 4], false); 12];
        let (left, right) = (
            cell(3, [HOOP, WOOD, WOOD, WOOD], mirrored),
            cell(4, [WOOD, WOOD, WOOD, WALL], mirrored),
        );
        (cells[5], cells[6]) = if mirrored {
            (right, left)
        } else {
            (left, right)
        };
        Cells {
            cols: 4,
            rows: 3,
            size: 16,
            cells,
        }
    }

    /// The rules of a made-up room on `room`: a barrel 32 by 16 screen
    /// pixels (64 by 32 of the stage's, at scale 2) placed at each cell of
    /// tile 3, and a plank no rule places.
    pub(crate) const ART: &str = "gp-art 1\nscale 2\nstage 2 40 30 60 20 16 30\nstage_piece barrel pieces/barrel.png 64 32\nstage_piece plank pieces/plank.png 16 16\n#+ room room\n#+ room_cells tap tile=3\n#+ room_at tap barrel 0 0\n";

    pub(crate) fn theme(d: &Path, art: &str) -> PathBuf {
        let theme = d.join("theme");
        fs::create_dir_all(&theme).unwrap();
        fs::write(theme.join("art.txt"), art).unwrap();
        theme
    }

    /// The made-up game's cells for the screen `room`, and how often they
    /// were asked for.
    pub(crate) fn game(
        cells: Cells,
        asked: &std::cell::Cell<u32>,
    ) -> impl FnMut(&[String]) -> Lifted + '_ {
        move |screens: &[String]| {
            asked.set(asked.get() + 1);
            assert_eq!(screens, ["room"]);
            Ok(([("room".to_owned(), cells.clone())].into(), None))
        }
    }

    /// A room piece's original is the screen's own pixels where its rule
    /// first draws it, at the screen's size, and the words say where.
    #[test]
    fn a_room_pieces_original_is_the_screens_pixels_where_its_rule_first_draws_it() {
        let d = tempfile::tempdir().unwrap();
        let theme = theme(d.path(), ART);
        let asked = std::cell::Cell::new(0);
        let c = cut(
            &theme,
            "pieces/barrel.png",
            &mut game(screen(false), &asked),
        )
        .unwrap();
        assert_eq!((c.screen.as_str(), c.at), ("room", [16, 16, 32, 16]));
        assert_eq!([c.img.width, c.img.height], [32, 16]);
        assert!(!c.mirrored);
        assert_eq!(c.places, 1);
        // The hoop's quarter of tile 3, the wood, and the wall's quarter
        // of tile 4.
        let px = |x, y| {
            let p = c.img.get(x, y);
            [p[0], p[1], p[2]]
        };
        assert_eq!(px(0, 0), HOOP);
        assert_eq!(px(7, 7), HOOP);
        assert_eq!(px(8, 0), WOOD);
        assert_eq!(px(16, 0), WOOD);
        assert_eq!(px(31, 15), WALL);
        assert!(c.img.pixels.iter().all(|p| p[3] == 255));
        assert_eq!(
            c.says(),
            "32 by 16 pixels of room at 16,16, where `#+ room_at tap barrel 0 0` first draws the piece barrel"
        );
        // Drawn mirrored by the board, it is turned back: the same pixels.
        let m = cut(&theme, "pieces/barrel.png", &mut game(screen(true), &asked)).unwrap();
        assert!(m.mirrored);
        assert_eq!(m.img.pixels, c.img.pixels);
        assert!(m.says().ends_with(", mirrored there and turned back"));
        // Placed twice, the first place is the one cut.
        let mut twice = screen(false);
        twice.cells[8] = twice.cells[5].clone();
        let t = cut(&theme, "pieces/barrel.png", &mut game(twice, &asked)).unwrap();
        assert_eq!((t.at, t.places), ([16, 16, 32, 16], 2));
        assert!(
            t.says().ends_with("(the first of 2 places)"),
            "{}",
            t.says()
        );
    }

    /// Where gp finds no original it says why, and reads no lift for a
    /// file that is no room piece or that no rule places.
    #[test]
    fn a_picture_with_no_original_says_why() {
        let d = tempfile::tempdir().unwrap();
        let theme = theme(d.path(), ART);
        let asked = std::cell::Cell::new(0);
        let why = |file: &str, cells: Cells| {
            cut(&theme, file, &mut game(cells, &asked))
                .err()
                .unwrap_or_else(|| panic!("{file} has an original"))
        };
        assert_eq!(
            why("art/sign.png", screen(false)),
            "art/sign.png is no room piece (no `stage_piece` line of art.txt names it), and gp finds the game's own picture of a room piece alone, by the room rules that place it"
        );
        assert_eq!(
            why("pieces/plank.png", screen(false)),
            "no room rule of art.txt places the piece plank, so gp does not know which of the game's cells it covers"
        );
        assert_eq!(asked.get(), 0, "no lift is read for those");
        // A screen with no cell of the rule's class.
        let mut bare = screen(false);
        bare.cells[5].tile = 9;
        assert_eq!(
            why("pieces/barrel.png", bare),
            "the room rules that name the piece barrel draw it on no screen of the game: `#+ room_at tap barrel 0 0` draws it nowhere on room: its class tap holds no cell there"
        );
        // A lift that can't be read: the reader's own words.
        let e = cut(&theme, "pieces/barrel.png", &mut |_: &[String]| {
            Err("no romset here".to_owned())
        })
        .err()
        .unwrap();
        assert_eq!(e, "no romset here");
        // A theme with no art.txt.
        let none = d.path().join("none");
        assert!(
            cut(&none, "pieces/barrel.png", &mut game(screen(false), &asked))
                .err()
                .unwrap()
                .starts_with("the theme has no art.txt")
        );
    }

    /// The original is kept in the run folder with what cut it, read from
    /// there while the room rules are the same, cut again when they
    /// change, and given as it was, with why, when it can't be cut again.
    #[test]
    fn an_original_is_kept_in_the_run_folder_and_cut_again_when_the_rules_change() {
        let d = tempfile::tempdir().unwrap();
        let theme = theme(d.path(), ART);
        let run = d.path().join("run");
        let asked = std::cell::Cell::new(0);
        let file = "pieces/barrel.png";
        let k = find(&run, &theme, file, &mut game(screen(false), &asked)).unwrap();
        assert_eq!(asked.get(), 1);
        assert_eq!(k.file, run.join("element-originals/pieces/orig-barrel.png"));
        assert_eq!(k.file, kept_path(&run, file));
        assert_eq!(element::sha_of(&fs::read(&k.file).unwrap()), k.made.sha256);
        assert_eq!(k.made.size, [32, 16]);
        assert_eq!(k.made.at, [16, 16, 32, 16]);
        assert!(k.stale.is_none());
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(k.file.with_extension("json")).unwrap())
                .unwrap();
        assert_eq!(json["format"], FORMAT);
        assert_eq!(json["box"], serde_json::json!([16, 16, 32, 16]));
        // Nothing but those two files, and none in the theme.
        assert_eq!(
            crate::theme_look::files_under(d.path()),
            [
                "run/element-originals/pieces/orig-barrel.json",
                "run/element-originals/pieces/orig-barrel.png",
                "theme/art.txt"
            ]
        );
        // Asked again, it is read: no lift.
        let again = find(&run, &theme, file, &mut game(screen(false), &asked)).unwrap();
        assert_eq!((asked.get(), &again.made), (1, &k.made));
        // A line of art.txt that is no room rule changes nothing.
        fs::write(
            theme.join("art.txt"),
            format!("{ART}pic frame-0-0.png art/a.png 8 8 0 0\n"),
        )
        .unwrap();
        find(&run, &theme, file, &mut game(screen(false), &asked)).unwrap();
        assert_eq!(asked.get(), 1);
        // The rule moved a cell right: cut again.
        let moved = ART.replace("barrel 0 0", "barrel 16 0");
        fs::write(theme.join("art.txt"), &moved).unwrap();
        let k2 = find(&run, &theme, file, &mut game(screen(false), &asked)).unwrap();
        assert_eq!(asked.get(), 2);
        assert_eq!(k2.made.at, [32, 16, 32, 16]);
        assert_ne!(k2.made.sha256, k.made.sha256);
        // Changed again with no lift to read: the kept one, and why.
        fs::write(theme.join("art.txt"), ART).unwrap();
        let k3 = find(&run, &theme, file, &mut |_: &[String]| {
            Err("no romset here".to_owned())
        })
        .unwrap();
        assert_eq!(k3.made.sha256, k2.made.sha256);
        assert_eq!(
            k3.stale.as_deref(),
            Some(
                "art.txt's room rules changed since this was cut, and it could not be cut again: no romset here"
            )
        );
        // A run folder inside a repository keeps none.
        let repo = d.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let e = find(
            &repo.join("run"),
            &theme,
            file,
            &mut game(screen(false), &asked),
        )
        .err()
        .unwrap();
        assert!(
            e.contains("is inside the repository") && e.contains("outside every repository"),
            "{e}"
        );
        assert!(!repo.join("run").exists());
    }

    /// The silhouette is the original less the room's ground that a flood
    /// from its edge reaches, black on white at the original's size:
    /// ground the object encloses stays, and an object that fills its box
    /// keeps all of it. With no ground known it is the whole box, and
    /// with ground alone there is none; words say which.
    #[test]
    fn an_originals_silhouette_leaves_out_the_rooms_ground_round_it() {
        let wall = [WALL[0], WALL[1], WALL[2], 255];
        let wood = [WOOD[0], WOOD[1], WOOD[2], 255];
        let mut img = Rgba::new(8, 6);
        img.pixels.fill(wall);
        for y in 1..5 {
            for x in 2..6 {
                img.set(x, y, wood);
            }
        }
        // A hole of the wall's colour inside the object.
        img.set(3, 2, wall);
        let (sil, says) = silhouette(&img, &hex(WALL));
        assert_eq!(says, None);
        assert_eq!([sil.width, sil.height], [8, 6]);
        for y in 0..6 {
            for x in 0..8 {
                let solid = (2..6).contains(&x) && (1..5).contains(&y);
                assert_eq!(
                    sil.get(x, y),
                    if solid {
                        [0, 0, 0, 255]
                    } else {
                        [255, 255, 255, 255]
                    },
                    "{x},{y}"
                );
            }
        }
        // The cut of the made-up barrel fills its box but for the wall's
        // quarter of its last tile: the wood at its edge is kept.
        let d = tempfile::tempdir().unwrap();
        let theme = theme(d.path(), ART);
        let asked = std::cell::Cell::new(0);
        let c = cut(
            &theme,
            "pieces/barrel.png",
            &mut game(screen(false), &asked),
        )
        .unwrap();
        assert_eq!(c.ground, "141428");
        let (k, says) = keyed(&c.img, &c.ground);
        assert_eq!(says, None);
        assert_eq!(k.pixels.iter().filter(|p| p[3] < 128).count(), 8 * 8);
        assert_eq!(k.get(0, 15)[3], 255);
        assert_eq!(k.get(31, 15)[3], 0);
        // No ground known: the whole box, and words.
        let (k, says) = keyed(&img, "");
        assert!(k.pixels.iter().all(|p| p[3] == 255));
        assert!(says.unwrap().ends_with("the silhouette is its whole box"));
        // Ground alone: no silhouette, and words.
        let mut flat = Rgba::new(4, 4);
        flat.pixels.fill(wall);
        let (k, says) = keyed(&flat, &hex(WALL));
        assert!(k.pixels.iter().all(|p| p[3] < 128));
        assert_eq!(
            says.as_deref(),
            Some(
                "the game draws the room's flat ground there and nothing on it, so it has no silhouette"
            )
        );
    }
}
