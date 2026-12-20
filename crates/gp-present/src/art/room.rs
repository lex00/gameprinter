//! A large-art look's rooms: an arcade game's screens (its board's tile
//! layer) built from the look's pieces, laid on the room's own layout as
//! the player's lift gives it, as [`super::stage`] builds an NES stage over
//! its level picture. A look holds no picture of a room and no place in
//! one: the runtime hands over the screen as a grid of cells (each one's
//! tile code, colour bank, priority and the colours it draws, from the
//! player's lift), the look's rules sort the cells into classes by those,
//! and the pieces are laid on the classes' cells.
//!
//! The rules are `#+` lines (an older reader takes them for notes and draws
//! the board's own screen), after the `stage` line, whose scale and
//! backdrop they use, and with their pieces given by `stage_piece` lines:
//!
//! - `#+ room SCREEN...`: the rules after it, up to the next `#+ room`, are
//!   those screens' (each a `board-screen` slot, as a `pic` line names it).
//! - `#+ room_cells CLASS TEST...`: a class of cells, those for which every
//!   test holds: `tile=N` or `tile=LO-HI` (the cell's tile code, decimal or
//!   `0x` hex; several are any one), `bank=N` and `prio=N` (its colour bank
//!   and priority, 0 to 3; several are any one), `col=LO-HI` and
//!   `row=LO-HI` (its place in the grid), `!CLASS` (not in a class
//!   given before), and colour tests as a stage's `floor` takes them
//!   (`r>g+40`), which hold for a cell when at least `share=P` percent
//!   (50 when not given) of its pixels pass all of them.
//! - `#+ room_fill CLASS PIECE`: the piece repeated over the class's cells
//!   at its own size (`stage_piece`'s `W H`, in stage pixels) from the
//!   screen's top left, cut to the cells. A piece one cell square is laid
//!   cell by cell instead, mirrored where the board mirrors the cell's
//!   tile, so a piece for each tile code skins a room tile for tile.
//! - `#+ room_run CLASS LEFT MID RIGHT`: on each group of the class's cells
//!   (cells side by side or one above the other), over its box, `LEFT` at
//!   its left end, `RIGHT` at its right end and `MID` repeated between,
//!   each as tall as the box and as wide as its art's shape gives; `-` for
//!   none. A counter, a bar, a shelf.
//! - `#+ room_box CLASS PIECE`: the piece over each group's box. A door, a
//!   tap, a sign.
//! - `#+ room_at CLASS PIECE DX DY`: the piece at its own size at each of
//!   the class's cells, its top left `DX DY` screen pixels from the cell's
//!   (either may be negative). A class of one tile that each door or cask
//!   has once, as its anchor, places a whole door or cask where the
//!   original draws it, however its cells touch another's. Where the board
//!   mirrors the anchor's tile left to right, the piece is mirrored and
//!   its offset with it, so a room the game draws mirrored needs no rules
//!   of its own.
//!
//! - `#+ room_react CLASS DX DY PIECE:FRAMES...`: a piece placed as
//!   `room_at` places it, mirrored with its cell, whose picture is chosen
//!   on each frame rather than once with the room: each `PIECE` in turn,
//!   held `FRAMES` game frames (1 or more), over and over, counted on the
//!   game's own frame number so a clip replays the same (a trophy's eyes
//!   looking left, ahead, right). Drawn over the room, under the bodies.
//! - `#+ room_react_when PIECE COUNTER CMP VALUE...`, after a
//!   `room_react`: on the frames every test holds (a model counter's name,
//!   one of `<` `<=` `==` `!=` `>=` `>`, a whole number), that piece is
//!   drawn instead of the cycle's; the first such line that holds wins. A
//!   counter the model hasn't got holds no test.
//! - `#+ room_react_drift VX VY PER`, after a `room_react`: the piece moves
//!   `VX, VY` screen pixels (whole numbers, either may be negative or 0,
//!   not both) every `PER` game frames from where it is placed, counted on
//!   the game's frame number as its cycle is; once it has left the screen
//!   by one edge it comes back in by the other. A cloud, a blimp, a bird.
//!   Where its cell is mirrored it drifts the other way.
//! - `#+ room_react_stagger N`, once after a `room_react`: each placement
//!   of the piece shows the cycle `N` game frames (1 or more) further on
//!   than the placement before it, the placements counted in the order of
//!   their anchor cells, row by row and left to right in each row. With
//!   `N` no multiple of the cycle's length, lamps that blink on one cycle
//!   blink out of step. Without the line every placement shows the same
//!   picture on the same frame. Only the cycle is moved on: a
//!   `room_react_when` test holds for every placement alike, and a drift
//!   moves each by the game's own frame.
//! - `#+ room_react_stagger N rows`, the same line with the word `rows`
//!   last: a placement's cycle is `N` game frames further on for each row
//!   of cells its anchor cell is below the screen's top row, whatever its
//!   place among the placements. The placements of one row stay in step
//!   with each other, and each row is `N` frames on from the row above
//!   it: a long counter of many cells in a row changes as one, another
//!   row's at another time.
//!
//! - `#+ room_mask CLASS PIECE TEST...`: the piece laid on the class's
//!   cells, cell by cell as a fill of one cell, but only on the cell's own
//!   pixels whose colour passes every test (as `room_cells` takes them):
//!   the floor's edge through a cell the room shares with a wall, a door
//!   or a cask, where the original draws it.
//!   A piece larger than a cell is not squeezed into each cell: it repeats
//!   from the screen's top left as a fill's does, so one painting (a
//!   field, a sky) carries on under a room's edges.
//!   The cut is at the game's own pixels, so at a large scale its edge
//!   steps a game pixel at a time. With the word `edge=art` among the
//!   tests, the piece's own picture gives the edge: it is laid on those
//!   pixels and on every pixel one game pixel round them (the screen's,
//!   whatever cell or class), and its picture's clear pixels cut it there,
//!   as finely as the art is drawn. For a piece whose picture is clear
//!   outside the shape (a bar painted on a clear ground); an opaque one
//!   would cover a game pixel more than the original draws.
//! - `#+ room_scroll PIECE DX EVERY`: every draw of that piece in the room
//!   (a `room_fill`'s, a `room_mask`'s, a `room_at`'s, a `room_box`'s or a
//!   `room_run`'s) slides sideways as the game plays: `DX` stage pixels
//!   (to the right, or to the left when negative) every `EVERY` game
//!   frames (1 or more), counted on the game's own frame number, so a clip
//!   replays the same. The piece shows only where it was laid (a fill's
//!   cells, a mask's pixels, an `at` piece's own box) and comes round
//!   again at its own width (`stage_piece`'s `W`), a second copy one width
//!   away filling the gap: one layer that slides behind the room's edges.
//!   A fill's or a mask's piece is laid from the screen's top left
//!   whatever its size, so its whole layer moves as one. A piece wider
//!   than the screen leaves the screen wholly before it comes back. The
//!   draws of later lines that lie over it are drawn over it still.
//! - `#+ room_front C0 R0 C1 R1`: the room drawn again over the bodies in
//!   the cells from column C0, row R0 to column C1, row R1: a wall a body
//!   walks or is thrown into hides it there.
//! - `#+ room_place CLASS LANE DISTANCE over|under [unplaced]`: the
//!   class's cells stand at a place (GitHub issue 307). On a screen drawn
//!   by place, the room is drawn again over them in depth order with the
//!   bodies that have a place: on LANE at DISTANCE, in front of a body at
//!   its very place (`over`) or behind it. With the word `unplaced` last,
//!   the bodies with no place are drawn before it, so it hides them too.
//!   On a screen not drawn by place the line draws nothing.
//!
//! The pieces are drawn in the order of their lines, the last on top, over
//! the stage's backdrop.

use super::stage::{Stage, StageDraw, StageRules, Test};

/// A screen's cells as the runtime gives them: `cols` by `rows`, each
/// `size` of the screen's pixels square, row by row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cells {
    pub cols: usize,
    pub rows: usize,
    pub size: i64,
    pub cells: Vec<Cell>,
}

/// One cell of a screen: its tile code, colour bank and priority, and the
/// colours of its pixels (any number of them, the same for every cell).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cell {
    pub tile: u16,
    pub bank: u8,
    pub prio: u8,
    pub colors: Vec<[u8; 3]>,
    /// Whether the board draws the tile mirrored, left to right and top
    /// to bottom.
    pub flip: [bool; 2],
}

/// A class of cells (`#+ room_cells`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellClass {
    pub name: String,
    pub tiles: Vec<[u16; 2]>,
    pub banks: Vec<u8>,
    pub prios: Vec<u8>,
    /// `col=LO-HI` and `row=LO-HI`: the cell's place in the grid, each
    /// range inclusive; several of one are any one.
    pub cols: Vec<[usize; 2]>,
    pub rows: Vec<[usize; 2]>,
    pub colors: Vec<Test>,
    /// Percent of a cell's pixels that pass `colors`.
    pub share: u32,
    pub not: Vec<String>,
}

/// How a rule lays its pieces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lay {
    Fill(String),
    /// Left, middle, right.
    Run([Option<String>; 3]),
    Box(String),
    /// A piece at each cell, offset in screen pixels.
    At(String, [i64; 2]),
    /// A piece on each cell's pixels that pass the tests, and with
    /// `edge=art` (true) on those within one game pixel of them too, its
    /// picture's own clear pixels giving the edge.
    Mask(String, Vec<Test>, bool),
    /// A piece at each cell, offset in screen pixels, its picture chosen
    /// each frame (`#+ room_react`).
    React(React, [i64; 2]),
}

/// A test of a model counter: its name, its comparison (one of
/// [`super::CMPS`]) and the value.
pub type CounterTest = super::Test;

/// A `#+ room_react` piece's pictures: its cycle, and the pictures its
/// `#+ room_react_when` lines draw in its place while their tests hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct React {
    /// Each piece of the cycle and the game frames it holds (1 or more).
    pub cycle: Vec<(String, u64)>,
    /// Each piece drawn instead while every test holds.
    pub when: Vec<(String, Vec<CounterTest>)>,
    /// `#+ room_react_drift VX VY PER`: it moves `VX, VY` screen pixels
    /// every `PER` game frames, wrapping round the screen.
    pub drift: Option<([i64; 2], u64)>,
    /// `#+ room_react_stagger N`: each placement shows the cycle `N` game
    /// frames further on than the one before it; 0, the default, keeps
    /// them all in step.
    pub stagger: u64,
    /// The line's last word `rows`: `N` frames further on for each row of
    /// cells down the screen instead, the placements of a row in step.
    pub stagger_rows: bool,
}

/// A cycle's steps as a line gives them, `PIECE:FRAMES...`: each piece and
/// the game frames it holds (1 or more), at least one step.
pub(crate) fn cycle_steps(steps: &[&str]) -> Result<Vec<(String, u64)>, ()> {
    let mut cycle = Vec::new();
    for s in steps {
        let (p, n) = s.split_once(':').ok_or(())?;
        let n: u64 = n.parse().map_err(|_| ())?;
        if p.is_empty() || p == "-" || n == 0 {
            return Err(());
        }
        cycle.push((p.to_owned(), n));
    }
    if cycle.is_empty() {
        return Err(());
    }
    Ok(cycle)
}

/// The number of the cycle's step shown on game frame `frame`: each step
/// in turn for the frames it holds, over and over.
#[must_use]
pub fn cycle_at(cycle: &[(String, u64)], frame: u64) -> usize {
    let all: u64 = cycle.iter().map(|(_, n)| *n).sum();
    let mut at = frame % all.max(1);
    for (i, (_, n)) in cycle.iter().enumerate() {
        if at < *n {
            return i;
        }
        at -= n;
    }
    0
}

impl React {
    /// Every piece it names, the cycle's then the `when` lines', by the
    /// number [`React::shown`] gives.
    #[must_use]
    pub fn pieces(&self) -> Vec<&str> {
        self.cycle
            .iter()
            .map(|(p, _)| p.as_str())
            .chain(self.when.iter().map(|(p, _)| p.as_str()))
            .collect()
    }

    /// The number (as [`React::pieces`] has it) of the piece shown on game
    /// frame `frame`: the first `when` line whose tests all hold, `holds`
    /// answering each test (counter, comparison, value), else the cycle's
    /// piece at that frame.
    pub fn shown(&self, frame: u64, holds: impl Fn(&str, &str, i64) -> bool) -> usize {
        if let Some(k) = self
            .when
            .iter()
            .position(|(_, tests)| tests.iter().all(|(c, cmp, v)| holds(c, cmp, *v)))
        {
            return self.cycle.len() + k;
        }
        cycle_at(&self.cycle, frame)
    }
}

/// A `#+ room_react` piece placed at one cell of a built room: the rule's
/// pictures and, for each piece by [`React::pieces`]' number, its draw
/// there (None for a piece the stage has no `stage_piece` for).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Live {
    pub react: React,
    pub draws: Vec<Option<StageDraw>>,
    /// The screen's size in stage pixels and the stage's scale, which a
    /// drift moves in and wraps round.
    pub screen: [i64; 2],
    pub scale: i64,
    /// The game frames its cycle runs ahead of the frame shown (`#+
    /// room_react_stagger`): its place among the rule's placements times
    /// the rule's `N`, or with the line's `rows` its anchor cell's row on
    /// the screen (0 at the top) times `N`.
    pub ahead: u64,
}

impl Live {
    /// Its draw on game frame `frame` ([`React::shown`], its cycle
    /// [`Live::ahead`] frames further on), if any, moved by its drift: `VX, VY` screen pixels each `PER` frames from where it is
    /// placed (`VX` the other way where its cell is mirrored), and once it
    /// has left the screen by one edge, coming back in by the other.
    pub fn draw(&self, frame: u64, holds: impl Fn(&str, &str, i64) -> bool) -> Option<StageDraw> {
        let mut d = self
            .draws
            .get(self.react.shown(frame.saturating_add(self.ahead), holds))
            .and_then(Option::as_ref)?
            .clone();
        let Some(([vx, vy], per)) = self.react.drift else {
            return Some(d);
        };
        let vx = if d.flip_x { -vx } else { vx };
        let f = i64::try_from(frame).unwrap_or(i64::MAX / 2);
        let per = i64::try_from(per.max(1)).unwrap_or(1);
        // Whole frames of the step, at the stage's own pixels, so a piece
        // at scale 2 moves a stage pixel at a time rather than two.
        let go = |v: i64| (v * self.scale).saturating_mul(f).div_euclid(per);
        // From just off one edge to just off the other, then round again.
        let wrap = |at: i64, size: i64, room: i64| (at + size).rem_euclid(room + size) - size;
        if vx != 0 {
            d.x = wrap(d.x + go(vx), d.w, self.screen[0]);
        }
        if vy != 0 {
            d.y = wrap(d.y + go(vy), d.h, self.screen[1]);
        }
        // Half off an edge, it shows only its part on the screen.
        d.clip = Some([0, 0, self.screen[0], self.screen[1]]);
        Some(d)
    }
}

/// A `#+ room_scroll` line: the piece whose draws slide, `dx` stage pixels
/// every `every` game frames, and its line in the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scroll {
    pub piece: String,
    pub dx: i64,
    pub every: u64,
    pub line: usize,
}

/// A draw of a built room that is not in its stage, which is painted once,
/// but drawn frame by frame: a `#+ room_scroll` piece's (`scroll` its `DX`
/// and `EVERY`, the draw's clip the place it shows in), or a later line's
/// that lies over one and so is drawn after it, as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moving {
    pub draw: StageDraw,
    pub scroll: Option<(i64, u64)>,
}

impl Moving {
    /// Its draws on game frame `frame`. A scrolled piece is one layer that
    /// repeats at its own width from its place moved `DX` for each `EVERY`
    /// frames gone: each copy of it that reaches into the draw's clip,
    /// left to right, every one with that clip.
    #[must_use]
    pub fn draws(&self, frame: u64) -> Vec<StageDraw> {
        let d = &self.draw;
        let (Some((dx, every)), Some([cx, _, cw, _])) = (self.scroll, d.clip) else {
            return vec![d.clone()];
        };
        let w = d.w.max(1);
        let steps = ((frame / every.max(1)) % w as u64) as i64;
        let off = (steps * dx.rem_euclid(w)).rem_euclid(w);
        let mut x = cx - (cx - d.x - off).rem_euclid(w);
        let mut out = Vec::with_capacity(2);
        while x < cx + cw {
            let mut c = d.clone();
            c.x = x;
            out.push(c);
            x += w;
        }
        out
    }
}

/// A rule laying pieces on a class's cells, with its line in the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub class: String,
    pub lay: Lay,
    pub line: usize,
    /// `pick=NAME` on the rule: its alternatives are picked by NAME in
    /// place of their own text ([`pick_named`]), so lists of the same
    /// length with the same NAME, in any room, pick the same one.
    pub pick: Option<String>,
}

impl Place {
    /// The pieces it names.
    #[must_use]
    pub fn pieces(&self) -> Vec<&str> {
        match &self.lay {
            Lay::Fill(p) | Lay::Box(p) | Lay::At(p, _) | Lay::Mask(p, ..) => p.split('|').collect(),
            Lay::Run(r) => r.iter().flatten().flat_map(|p| p.split('|')).collect(),
            Lay::React(r, _) => r.pieces(),
        }
    }
}

/// One `#+ room` line's rules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomRules {
    pub screens: Vec<String>,
    /// `sets=A,B` on the `#+ room` line: the romsets whose screens the
    /// rules were drawn on (their tile codes). Empty: every set.
    pub sets: Vec<String>,
    pub classes: Vec<CellClass>,
    pub places: Vec<Place>,
    /// `#+ room_front`: boxes of cells, `[c0, r0, c1, r1]`, the room drawn
    /// over the bodies.
    pub front: Vec<[usize; 4]>,
    /// `#+ room_scroll`: the pieces whose draws slide as the game plays.
    pub scrolls: Vec<Scroll>,
    /// `#+ room_place`: classes of cells that stand at a place (GitHub
    /// issue 307).
    pub stands: Vec<StandRule>,
}

/// `#+ room_place CLASS LANE DISTANCE over|under [unplaced]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StandRule {
    pub class: String,
    pub lane: i64,
    pub distance: i64,
    pub over_actors: bool,
    pub unplaced: bool,
}

fn number(s: &str) -> Option<u16> {
    match s.strip_prefix("0x") {
        Some(h) => u16::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn small(s: &str) -> Result<u8, ()> {
    s.parse::<u8>().ok().filter(|v| *v < 4).ok_or(())
}

impl RoomRules {
    /// Whether the room is drawn on a lift of romset `set` (None: a lift
    /// that doesn't say): every set without `sets=`, else those it names.
    #[must_use]
    pub fn holds_set(&self, set: Option<&str>) -> bool {
        self.sets.is_empty() || set.is_some_and(|s| self.sets.iter().any(|x| x == s))
    }

    /// Reads a `#+ room...` line's words into `rooms`; false when they
    /// aren't one. A room needs the stage (its scale and backdrop).
    pub(crate) fn line(
        rooms: &mut Vec<RoomRules>,
        stage: Option<&StageRules>,
        w: &[&str],
        line: usize,
    ) -> Result<bool, ()> {
        let name_ok = |n: &str| super::region_name(n);
        match w {
            ["room", words @ ..] => {
                let mut screens = Vec::new();
                let mut sets = Vec::new();
                for w in words {
                    match w.strip_prefix("sets=") {
                        Some(v) => {
                            for s in v.split(',') {
                                if !name_ok(s) || sets.iter().any(|x| x == s) {
                                    return Err(());
                                }
                                sets.push(s.to_owned());
                            }
                        }
                        None => screens.push((*w).to_owned()),
                    }
                }
                if stage.is_none() || screens.is_empty() {
                    return Err(());
                }
                rooms.push(RoomRules {
                    screens,
                    sets,
                    ..RoomRules::default()
                });
            }
            ["room_cells", name, tests @ ..] => {
                let room = rooms.last_mut().ok_or(())?;
                if !name_ok(name) || room.classes.iter().any(|c| c.name == *name) {
                    return Err(());
                }
                let mut c = CellClass {
                    name: (*name).to_owned(),
                    share: 50,
                    ..CellClass::default()
                };
                for t in tests {
                    if let Some(n) = t.strip_prefix('!') {
                        if !room.classes.iter().any(|c| c.name == n) {
                            return Err(());
                        }
                        c.not.push(n.to_owned());
                        continue;
                    }
                    match t.split_once('=') {
                        Some(("tile", v)) => {
                            let (lo, hi) = v.split_once('-').unwrap_or((v, v));
                            let (lo, hi) = (number(lo).ok_or(())?, number(hi).ok_or(())?);
                            if lo > hi || hi > 0x3ff {
                                return Err(());
                            }
                            c.tiles.push([lo, hi]);
                        }
                        Some(("bank", v)) => c.banks.push(small(v)?),
                        Some(("prio", v)) => c.prios.push(small(v)?),
                        Some((k @ ("col" | "row"), v)) => {
                            let (lo, hi) = v.split_once('-').unwrap_or((v, v));
                            let n =
                                |s: &str| s.parse::<usize>().ok().filter(|n| *n <= 63).ok_or(());
                            let (lo, hi) = (n(lo)?, n(hi)?);
                            if lo > hi {
                                return Err(());
                            }
                            if k == "col" {
                                c.cols.push([lo, hi])
                            } else {
                                c.rows.push([lo, hi])
                            }
                        }
                        Some(("share", v)) => {
                            c.share = v.parse().ok().filter(|p| (1..=100).contains(p)).ok_or(())?;
                        }
                        Some(_) => return Err(()),
                        None => c.colors.push(Test::parse(t).ok_or(())?),
                    }
                }
                room.classes.push(c);
            }
            ["room_place", class, lane, distance, tie, more @ ..] => {
                let room = rooms.last_mut().ok_or(())?;
                if !room.classes.iter().any(|c| c.name == *class) {
                    return Err(());
                }
                let unplaced = match more {
                    [] => false,
                    ["unplaced"] => true,
                    _ => return Err(()),
                };
                room.stands.push(StandRule {
                    class: (*class).to_owned(),
                    lane: lane.parse().map_err(|_| ())?,
                    distance: distance.parse().map_err(|_| ())?,
                    over_actors: match *tie {
                        "over" => true,
                        "under" => false,
                        _ => return Err(()),
                    },
                    unplaced,
                });
            }
            ["room_front", c0, r0, c1, r1] => {
                let room = rooms.last_mut().ok_or(())?;
                let n = |s: &str| s.parse::<usize>().map_err(|_| ());
                let b = [n(c0)?, n(r0)?, n(c1)?, n(r1)?];
                if b[0] > b[2] || b[1] > b[3] || b[2] > 63 || b[3] > 63 {
                    return Err(());
                }
                room.front.push(b);
            }
            ["room_scroll", p, dx, every] => {
                let room = rooms.last_mut().ok_or(())?;
                let every: u64 = every.parse().map_err(|_| ())?;
                if *p == "-"
                    || p.contains('|')
                    || every == 0
                    || room.scrolls.iter().any(|s| s.piece == *p)
                {
                    return Err(());
                }
                room.scrolls.push(Scroll {
                    piece: (*p).to_owned(),
                    dx: dx.parse().map_err(|_| ())?,
                    every,
                    line,
                });
            }
            ["room_react_when", p, tests @ ..]
                if *p != "-" && !tests.is_empty() && tests.len() % 3 == 0 =>
            {
                let room = rooms.last_mut().ok_or(())?;
                let Some(Place {
                    lay: Lay::React(r, _),
                    ..
                }) = room.places.last_mut()
                else {
                    return Err(());
                };
                r.when.push(((*p).to_owned(), super::tests_of(tests)?));
            }
            ["room_react_drift", vx, vy, per] => {
                let room = rooms.last_mut().ok_or(())?;
                let Some(Place {
                    lay: Lay::React(r, _),
                    ..
                }) = room.places.last_mut()
                else {
                    return Err(());
                };
                let v: [i64; 2] = [vx.parse().map_err(|_| ())?, vy.parse().map_err(|_| ())?];
                let per: u64 = per.parse().map_err(|_| ())?;
                if r.drift.is_some() || per == 0 || v == [0, 0] || v.iter().any(|n| n.abs() > 64) {
                    return Err(());
                }
                r.drift = Some((v, per));
            }
            ["room_react_stagger", n, by @ ..] => {
                let rows = match by {
                    [] => false,
                    ["rows"] => true,
                    _ => return Err(()),
                };
                let room = rooms.last_mut().ok_or(())?;
                let Some(Place {
                    lay: Lay::React(r, _),
                    ..
                }) = room.places.last_mut()
                else {
                    return Err(());
                };
                let n: u64 = n.parse().map_err(|_| ())?;
                if r.stagger != 0 || n == 0 {
                    return Err(());
                }
                r.stagger = n;
                r.stagger_rows = rows;
            }
            [
                k
                @ ("room_fill" | "room_run" | "room_box" | "room_at" | "room_mask" | "room_react"),
                class,
                pieces @ ..,
            ] => {
                let room = rooms.last_mut().ok_or(())?;
                let (pieces, pick) = match pieces.split_last() {
                    Some((p, rest)) if p.starts_with("pick=") => {
                        let n = &p["pick=".len()..];
                        if !name_ok(n) {
                            return Err(());
                        }
                        (rest, Some(n.to_owned()))
                    }
                    _ => (pieces, None),
                };
                if !room.classes.iter().any(|c| c.name == *class) {
                    return Err(());
                }
                let piece = |p: &str| (p != "-").then(|| p.to_owned());
                let lay = match (*k, pieces) {
                    ("room_fill", [p]) if *p != "-" => Lay::Fill((*p).to_owned()),
                    ("room_box", [p]) if *p != "-" => Lay::Box((*p).to_owned()),
                    ("room_mask", [p, tests @ ..]) if *p != "-" => {
                        let edge = tests.contains(&"edge=art");
                        let tests: Vec<Test> = tests
                            .iter()
                            .filter(|t| **t != "edge=art")
                            .map(|t| Test::parse(t).ok_or(()))
                            .collect::<Result<_, _>>()?;
                        if tests.is_empty() || tests.len() + usize::from(edge) != pieces.len() - 1 {
                            return Err(());
                        }
                        Lay::Mask((*p).to_owned(), tests, edge)
                    }
                    ("room_at", [p, dx, dy]) if *p != "-" => Lay::At(
                        (*p).to_owned(),
                        [dx.parse().map_err(|_| ())?, dy.parse().map_err(|_| ())?],
                    ),
                    ("room_react", [dx, dy, steps @ ..]) if !steps.is_empty() && pick.is_none() => {
                        Lay::React(
                            React {
                                cycle: cycle_steps(steps)?,
                                ..React::default()
                            },
                            [dx.parse().map_err(|_| ())?, dy.parse().map_err(|_| ())?],
                        )
                    }
                    ("room_run", [l, m, r]) => {
                        let run = [piece(l), piece(m), piece(r)];
                        if run.iter().all(Option::is_none) {
                            return Err(());
                        }
                        Lay::Run(run)
                    }
                    _ => return Err(()),
                };
                room.places.push(Place {
                    class: (*class).to_owned(),
                    lay,
                    line,
                    pick,
                });
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

impl CellClass {
    fn at(&self, col: usize, row: usize) -> bool {
        let any = |rs: &[[usize; 2]], v: usize| {
            rs.is_empty() || rs.iter().any(|[a, b]| (*a..=*b).contains(&v))
        };
        any(&self.cols, col) && any(&self.rows, row)
    }

    fn holds(&self, c: &Cell) -> bool {
        if !self.tiles.is_empty() && !self.tiles.iter().any(|[a, b]| (*a..=*b).contains(&c.tile)) {
            return false;
        }
        if !self.banks.is_empty() && !self.banks.contains(&c.bank) {
            return false;
        }
        if !self.prios.is_empty() && !self.prios.contains(&c.prio) {
            return false;
        }
        if self.colors.is_empty() {
            return true;
        }
        let pass = c
            .colors
            .iter()
            .filter(|px| self.colors.iter().all(|t| t.holds(**px)))
            .count();
        !c.colors.is_empty() && pass * 100 >= self.share as usize * c.colors.len()
    }
}

/// A built room: the stage it draws (pieces by their number in the stage's
/// `pieces`), and for each of the room's rules, by its place in
/// [`RoomRules::places`], the cells its class holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Room {
    pub stage: Stage,
    pub cells: Vec<usize>,
    /// The `#+ room_react` pieces, one for each cell of their class, in
    /// the order of their rules: drawn frame by frame over the stage.
    pub live: Vec<Live>,
    /// The draws left out of the stage and drawn frame by frame over it,
    /// in the order of their lines: the `#+ room_scroll` pieces' and those
    /// of later lines that lie over them.
    pub moving: Vec<Moving>,
}

/// Whether two boxes `[x, y, w, h]` share a pixel.
fn meet(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Takes the scrolled pieces' draws (`scrolls`: a piece's number in the
/// stage's pieces, its `DX` and `EVERY`) out of `draws`, and with them
/// each later draw that lies over one taken, so the order of the lines
/// holds. A scrolled draw is cut to where it stood (its clip, else its own
/// box), and the copies of one layer (a fill's tiles in one rectangle) are
/// kept once, since [`Moving::draws`] repeats it.
fn split(draws: &mut Vec<StageDraw>, scrolls: &[(u32, i64, u64)]) -> Vec<Moving> {
    let mut moving: Vec<Moving> = Vec::new();
    // The boxes the draws taken so far show in.
    let mut taken: Vec<[i64; 4]> = Vec::new();
    let mut stay = Vec::with_capacity(draws.len());
    for mut d in draws.drain(..) {
        let own = [d.x, d.y, d.w, d.h];
        let scroll = scrolls
            .iter()
            .find(|(p, ..)| d.src == super::stage::StageSrc::Piece(*p))
            .map(|&(_, dx, every)| (dx, every));
        if scroll.is_some() {
            let clip = *d.clip.get_or_insert(own);
            let same = moving.last().is_some_and(|m| {
                let l = &m.draw;
                m.scroll.is_some()
                    && (l.src, l.y, l.w, l.h, l.flip_x, l.clip)
                        == (d.src, d.y, d.w, d.h, d.flip_x, d.clip)
                    && (d.x - l.x).rem_euclid(d.w.max(1)) == 0
            });
            if !same {
                taken.push(clip);
                moving.push(Moving { draw: d, scroll });
            }
            continue;
        }
        // What it paints: its box, inside its clip.
        let shows = d.clip.map_or(Some(own), |c| {
            let (x0, y0) = (c[0].max(own[0]), c[1].max(own[1]));
            let (x1, y1) = (
                (c[0] + c[2]).min(own[0] + own[2]),
                (c[1] + c[3]).min(own[1] + own[3]),
            );
            (x0 < x1 && y0 < y1).then_some([x0, y0, x1 - x0, y1 - y0])
        });
        match shows {
            Some(b) if taken.iter().any(|t| meet(*t, b)) => {
                taken.push(b);
                moving.push(Moving {
                    draw: d,
                    scroll: None,
                });
            }
            _ => stay.push(d),
        }
    }
    *draws = stay;
    moving
}

/// Each class's cells, by class, as a grid of `cols` by `rows`.
#[must_use]
pub fn classify(r: &RoomRules, cells: &Cells) -> Vec<Vec<bool>> {
    let mut out: Vec<Vec<bool>> = Vec::with_capacity(r.classes.len());
    for c in &r.classes {
        let not: Vec<usize> = c
            .not
            .iter()
            .filter_map(|n| r.classes.iter().position(|x| x.name == *n))
            .collect();
        let grid = cells
            .cells
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                let cols = cells.cols.max(1);
                c.at(i % cols, i / cols) && c.holds(cell) && !not.iter().any(|&k| out[k][i])
            })
            .collect();
        out.push(grid);
    }
    out
}

/// The boxes `[x, y, w, h]` in screen pixels that the grid's cells make
/// (cells `size` pixels square): each row's runs of cells, a run joined
/// with the same run of the rows below it. Each cell is in one box.
#[must_use]
pub fn cell_boxes(grid: &[bool], cols: usize, rows: usize, size: i64) -> Vec<[i64; 4]> {
    let at = |c: usize, r: usize| grid.get(r * cols + c).copied().unwrap_or(false);
    // Each run as `[c0, c1, r0, r1]`, still open while its last row is the
    // row before.
    let mut done: Vec<[usize; 4]> = Vec::new();
    let mut open: Vec<[usize; 4]> = Vec::new();
    for r in 0..rows {
        let mut runs: Vec<[usize; 2]> = Vec::new();
        let mut c = 0;
        while c < cols {
            if !at(c, r) {
                c += 1;
                continue;
            }
            let c0 = c;
            while c < cols && at(c, r) {
                c += 1;
            }
            runs.push([c0, c - 1]);
        }
        let mut next: Vec<[usize; 4]> = Vec::new();
        for o in open.drain(..) {
            if let Some(k) = runs.iter().position(|x| *x == [o[0], o[1]]) {
                runs.remove(k);
                next.push([o[0], o[1], o[2], r]);
            } else {
                done.push(o);
            }
        }
        next.extend(runs.into_iter().map(|[c0, c1]| [c0, c1, r, r]));
        open = next;
    }
    done.extend(open);
    done.sort_by_key(|b| (b[2], b[0]));
    done.into_iter()
        .map(|[c0, c1, r0, r1]| {
            [
                c0 as i64 * size,
                r0 as i64 * size,
                (c1 - c0 + 1) as i64 * size,
                (r1 - r0 + 1) as i64 * size,
            ]
        })
        .collect()
}

/// The boxes `[c0, r0, c1, r1)` of the grid's groups (cells side by side or
/// one above the other), in the order their first cell is met row by row.
#[must_use]
pub fn groups(grid: &[bool], cols: usize, rows: usize) -> Vec<[usize; 4]> {
    let mut seen = vec![false; grid.len()];
    let mut out = Vec::new();
    for start in 0..grid.len().min(cols * rows) {
        if !grid[start] || seen[start] {
            continue;
        }
        let mut b = [
            start % cols,
            start / cols,
            start % cols + 1,
            start / cols + 1,
        ];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % cols, i / cols);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            let mut near = Vec::with_capacity(4);
            if x > 0 {
                near.push(i - 1);
            }
            if x + 1 < cols {
                near.push(i + 1);
            }
            if y > 0 {
                near.push(i - cols);
            }
            if y + 1 < rows {
                near.push(i + cols);
            }
            for n in near {
                if grid[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        out.push(b);
    }
    out
}

/// The rectangles `[c0, r0, c1, r1)` that cover the grid's cells: each
/// row's runs, a run the same as the one above joined to it.
fn rects(grid: &[bool], cols: usize, rows: usize) -> Vec<[usize; 4]> {
    let mut out: Vec<[usize; 4]> = Vec::new();
    // The rectangles still open at the row above, by their run.
    let mut open: Vec<usize> = Vec::new();
    for y in 0..rows {
        let mut now = Vec::new();
        let mut x = 0;
        while x < cols {
            if !grid[y * cols + x] {
                x += 1;
                continue;
            }
            let x0 = x;
            while x < cols && grid[y * cols + x] {
                x += 1;
            }
            match open.iter().find(|&&k| out[k][0] == x0 && out[k][2] == x) {
                Some(&k) => {
                    out[k][3] = y + 1;
                    now.push(k);
                }
                None => {
                    out.push([x0, y, x, y + 1]);
                    now.push(out.len() - 1);
                }
            }
        }
        open = now;
    }
    out
}

/// A `#+ room_mask ... edge=art` rule's draws: the piece `p` (its number
/// and size in stage pixels) on the pixels of `grid`'s cells that pass
/// `tests` and on every pixel of the screen one game pixel round them
/// (beside or corner to corner), so its picture's own clear pixels make
/// the edge at the art's scale rather than the cut at the game's. Each
/// rectangle of those pixels is a draw cut to it: a `large` piece repeated
/// from the screen's top left over it, as a fill's is, else the piece on
/// each cell it crosses, at the cell, as the game-pixel mask lays it.
/// `side` is a cell's side in stage pixels.
fn mask_by_art(
    cells: &Cells,
    grid: &[bool],
    tests: &[Test],
    (p, [tw, th]): (u32, [i64; 2]),
    large: bool,
    side: i64,
) -> Vec<StageDraw> {
    let (cols, rows) = (cells.cols, cells.rows);
    // The game's pixels on a cell's side, from the first cell laid on.
    let k = grid
        .iter()
        .zip(&cells.cells)
        .find(|(on, _)| **on)
        .map_or(0, |(_, c)| (c.colors.len() as f64).sqrt() as usize);
    if k == 0 {
        return Vec::new();
    }
    let (gw, gh) = (cols * k, rows * k);
    let mut pass = vec![false; gw * gh];
    for (i, c) in cells.cells.iter().enumerate() {
        if !grid.get(i).copied().unwrap_or(false) || c.colors.len() != k * k {
            continue;
        }
        let (x0, y0) = ((i % cols) * k, (i / cols) * k);
        for r in 0..k {
            let sr = if c.flip[1] { k - 1 - r } else { r };
            for col in 0..k {
                let sc = if c.flip[0] { k - 1 - col } else { col };
                if tests.iter().all(|t| t.holds(c.colors[sr * k + sc])) {
                    pass[(y0 + r) * gw + x0 + col] = true;
                }
            }
        }
    }
    // Grown by one game pixel every way.
    let mut grown = vec![false; gw * gh];
    for y in 0..gh {
        for x in 0..gw {
            if !pass[y * gw + x] {
                continue;
            }
            for gy in y.saturating_sub(1)..(y + 2).min(gh) {
                for gx in x.saturating_sub(1)..(x + 2).min(gw) {
                    grown[gy * gw + gx] = true;
                }
            }
        }
    }
    let at = |v: usize| v as i64 * side / k as i64;
    let mut out = Vec::new();
    for [x0, y0, x1, y1] in rects(&grown, gw, gh) {
        let (x0, y0, x1, y1) = (at(x0), at(y0), at(x1), at(y1));
        let clip = [x0, y0, x1 - x0, y1 - y0];
        if large {
            let mut ty = y0.div_euclid(th) * th;
            while ty < y1 {
                let mut tx = x0.div_euclid(tw) * tw;
                while tx < x1 {
                    let mut d = StageDraw::piece(p, tx, ty, tw, th);
                    d.clip = Some(clip);
                    out.push(d);
                    tx += tw;
                }
                ty += th;
            }
            continue;
        }
        // The cells it crosses, each its own draw cut to its part.
        let mut cy = y0.div_euclid(side) * side;
        while cy < y1 {
            let mut cx = x0.div_euclid(side) * side;
            while cx < x1 {
                let (a, b) = (x0.max(cx), y0.max(cy));
                let (c, e) = (x1.min(cx + side), y1.min(cy + side));
                let mut d = StageDraw::piece(p, cx, cy, side, side);
                d.clip = Some([a, b, c - a, e - b]);
                out.push(d);
                cx += side;
            }
            cy += side;
        }
    }
    out
}

/// One of a piece name's alternatives (`a|b|c`), each as likely, by
/// `seed`: the same name and seed pick the same one, so a room drawn on
/// several screens shows the same piece on each.
#[must_use]
pub fn pick(name: &str, seed: u64) -> &str {
    pick_named(name, None, seed)
}

/// [`pick`], hashing `key` (a rule's `pick=NAME`) in place of the name's
/// text when given: two lists of the same length with the same key pick
/// the same place in each for every seed, as a bar's painting and the
/// bonus room's painting of it.
#[must_use]
pub fn pick_named<'a>(name: &'a str, key: Option<&str>, seed: u64) -> &'a str {
    let alts: Vec<&str> = name.split('|').collect();
    if alts.len() < 2 {
        return name;
    }
    let mut h = seed ^ 0x9e37_79b9_7f4a_7c15;
    for b in key.unwrap_or(name).bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    alts[(h % alts.len() as u64) as usize]
}

/// Builds the room `r` over the screen's `cells` with the stage's scale,
/// backdrop and pieces: [`build_seeded`] with seed 0.
#[must_use]
pub fn build(st: &StageRules, r: &RoomRules, cells: &Cells) -> Room {
    build_seeded(st, r, cells, 0)
}

/// The room `r` over `cells`, a piece name with alternatives (`a|b`)
/// taking the one `seed` picks ([`pick`]).
#[must_use]
pub fn build_seeded(st: &StageRules, r: &RoomRules, cells: &Cells, seed: u64) -> Room {
    let s = st.scale;
    let (cols, rows) = (cells.cols, cells.rows);
    let side = cells.size * s;
    let mut out = Stage {
        size: [cols as i64 * cells.size, rows as i64 * cells.size],
        scale: s,
        backdrop: st.backdrop,
        draws: Vec::new(),
        ladders: Vec::new(),
        front: r
            .front
            .iter()
            .map(|&[c0, r0, c1, r1]| {
                let z = cells.size;
                [
                    c0 as i64 * z,
                    r0 as i64 * z,
                    (c1 - c0 + 1) as i64 * z,
                    (r1 - r0 + 1) as i64 * z,
                ]
            })
            .collect(),
        stands: Vec::new(),
    };
    let classes = classify(r, cells);
    // The classes that stand at a place, each as the boxes its cells make
    // (GitHub issue 307).
    for st in &r.stands {
        let Some(k) = r.classes.iter().position(|c| c.name == st.class) else {
            continue;
        };
        out.stands.push(super::stage::Stand {
            boxes: cell_boxes(&classes[k], cols, rows, cells.size),
            lane: st.lane,
            distance: st.distance,
            over_actors: st.over_actors,
            unplaced: st.unplaced,
        });
    }
    // The scrolled pieces by their number in the stage's pieces.
    let scrolls: Vec<(u32, i64, u64)> = r
        .scrolls
        .iter()
        .filter_map(|sc| {
            let i = st.pieces.iter().position(|p| p.0 == sc.piece)?;
            Some((i as u32, sc.dx, sc.every))
        })
        .collect();
    let scrolled = |p: u32| scrolls.iter().any(|(i, ..)| *i == p);
    let mut counts = Vec::with_capacity(r.places.len());
    let mut live = Vec::new();
    // A piece at its own size at cell `i`, its top left `d` screen pixels
    // from the cell's; where the board mirrors the cell's tile, mirrored,
    // its left edge mirrored about the cell's middle.
    let at = |i: usize, (p, [w, h]): (u32, [i64; 2]), [dx, dy]: [i64; 2]| {
        let (x, y) = ((i % cols) as i64 * side, (i / cols) as i64 * side);
        let mirror = cells.cells[i].flip[0];
        let x = if mirror {
            x + side - dx * s - w
        } else {
            x + dx * s
        };
        let mut d = StageDraw::piece(p, x, y + dy * s, w, h);
        d.flip_x = mirror;
        d
    };
    for place in &r.places {
        let piece = |name: &str| {
            let name = pick_named(name, place.pick.as_deref(), seed);
            st.pieces
                .iter()
                .position(|p| p.0 == name)
                .map(|i| (i as u32, st.pieces[i].2))
        };
        let Some(k) = r.classes.iter().position(|c| c.name == place.class) else {
            counts.push(0);
            continue;
        };
        let grid = &classes[k];
        counts.push(grid.iter().filter(|c| **c).count());
        let px = |b: [usize; 4]| {
            [
                b[0] as i64 * side,
                b[1] as i64 * side,
                b[2] as i64 * side,
                b[3] as i64 * side,
            ]
        };
        match &place.lay {
            Lay::Fill(p) => {
                let Some((p, [tw, th])) = piece(p) else {
                    continue;
                };
                if tw == side && th == side && !scrolled(p) {
                    for (i, _) in grid.iter().enumerate().filter(|(_, c)| **c) {
                        let (x, y) = ((i % cols) as i64 * side, (i / cols) as i64 * side);
                        let mut d = StageDraw::piece(p, x, y, side, side);
                        d.flip_x = cells.cells[i].flip[0];
                        out.draws.push(d);
                    }
                    continue;
                }
                for b in rects(grid, cols, rows) {
                    let [x0, y0, x1, y1] = px(b);
                    let clip = [x0, y0, x1 - x0, y1 - y0];
                    let mut ty = y0.div_euclid(th) * th;
                    while ty < y1 {
                        let mut tx = x0.div_euclid(tw) * tw;
                        while tx < x1 {
                            let mut d = StageDraw::piece(p, tx, ty, tw, th);
                            d.clip = Some(clip);
                            out.draws.push(d);
                            tx += tw;
                        }
                        ty += th;
                    }
                }
            }
            Lay::Mask(p, tests, edge) => {
                let Some((p, [tw, th])) = piece(p) else {
                    continue;
                };
                // A piece one cell square is laid cell by cell; a larger
                // one repeats from the screen's top left, as a fill does,
                // so one painting runs unbroken under a room's edges.
                let large = tw != side || th != side || scrolled(p);
                if *edge {
                    out.draws
                        .extend(mask_by_art(cells, grid, tests, (p, [tw, th]), large, side));
                    continue;
                }
                for (i, _) in grid.iter().enumerate().filter(|(_, c)| **c) {
                    let c = &cells.cells[i];
                    // The cell's pixels as a square, row by row, in the
                    // tile's own way round (mirrored as the board draws it).
                    let k = (c.colors.len() as f64).sqrt() as usize;
                    if k == 0 || k * k != c.colors.len() {
                        continue;
                    }
                    let (x, y) = ((i % cols) as i64 * side, (i / cols) as i64 * side);
                    let px = |v: usize| v as i64 * side / k as i64;
                    for r in 0..k {
                        let sr = if c.flip[1] { k - 1 - r } else { r };
                        let on = |col: usize| {
                            let sc = if c.flip[0] { k - 1 - col } else { col };
                            tests.iter().all(|t| t.holds(c.colors[sr * k + sc]))
                        };
                        let mut col = 0;
                        while col < k {
                            if !on(col) {
                                col += 1;
                                continue;
                            }
                            let c0 = col;
                            while col < k && on(col) {
                                col += 1;
                            }
                            let clip = [x + px(c0), y + px(r), px(col) - px(c0), px(r + 1) - px(r)];
                            let mut d = if large {
                                let (tx, ty) =
                                    (clip[0].div_euclid(tw) * tw, clip[1].div_euclid(th) * th);
                                StageDraw::piece(p, tx, ty, tw, th)
                            } else {
                                StageDraw::piece(p, x, y, side, side)
                            };
                            d.clip = Some(clip);
                            out.draws.push(d);
                        }
                    }
                }
            }
            Lay::Box(p) => {
                let Some((p, _)) = piece(p) else { continue };
                for b in groups(grid, cols, rows) {
                    let [x0, y0, x1, y1] = px(b);
                    out.draws
                        .push(StageDraw::piece(p, x0, y0, x1 - x0, y1 - y0));
                }
            }
            Lay::At(p, d) => {
                let Some(p) = piece(p) else {
                    continue;
                };
                for (i, _) in grid.iter().enumerate().filter(|(_, c)| **c) {
                    out.draws.push(at(i, p, *d));
                }
            }
            Lay::React(r, d) => {
                // Not in the stage, which is painted once: each frame
                // draws the piece it shows.
                let cells = grid.iter().enumerate().filter(|(_, c)| **c);
                for (k, (i, _)) in cells.enumerate() {
                    let k = if r.stagger_rows { i / cols } else { k };
                    live.push(Live {
                        react: r.clone(),
                        draws: r
                            .pieces()
                            .iter()
                            .map(|p| Some(at(i, piece(p)?, *d)))
                            .collect(),
                        screen: [cols as i64 * side, rows as i64 * side],
                        scale: s,
                        ahead: (k as u64).saturating_mul(r.stagger),
                    });
                }
            }
            Lay::Run([l, m, rr]) => {
                let get = |n: &Option<String>| n.as_deref().and_then(piece);
                let (l, m, rr) = (get(l), get(m), get(rr));
                for b in groups(grid, cols, rows) {
                    let [x0, y0, x1, y1] = px(b);
                    let h = y1 - y0;
                    // A piece's width at the box's height, by its shape.
                    let wide = |p: Option<(u32, [i64; 2])>| {
                        p.map_or(0, |(_, [pw, ph])| ((pw * h + ph / 2) / ph).max(1))
                    };
                    let (mut lw, mut rw) = (wide(l), wide(rr));
                    let width = x1 - x0;
                    if lw + rw > width {
                        // Ends that don't fit share the box by their widths.
                        let all = lw + rw;
                        lw = lw * width / all;
                        rw = width - lw;
                    }
                    if let Some((p, _)) = m {
                        let (a, z) = (x0 + lw, x1 - rw);
                        let mw = wide(m);
                        let clip = [a, y0, z - a, h];
                        let mut x = a;
                        while x < z {
                            let mut d = StageDraw::piece(p, x, y0, mw, h);
                            d.clip = Some(clip);
                            out.draws.push(d);
                            x += mw;
                        }
                    }
                    if let Some((p, _)) = l
                        && lw > 0
                    {
                        out.draws.push(StageDraw::piece(p, x0, y0, lw, h));
                    }
                    if let Some((p, _)) = rr
                        && rw > 0
                    {
                        out.draws.push(StageDraw::piece(p, x1 - rw, y0, rw, h));
                    }
                }
            }
        }
    }
    let moving = if scrolls.is_empty() {
        Vec::new()
    } else {
        split(&mut out.draws, &scrolls)
    };
    Room {
        stage: out,
        cells: counts,
        live,
        moving,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `#+ room_mask` lays its piece only on a cell's pixels that pass its
    /// tests, a run of them a draw, cut to it.
    #[test]
    fn a_rooms_mask_lays_a_piece_on_the_pixels_that_pass() {
        let mut sc = screen();
        // Cell 9: its top row red, its bottom row grey (2 by 2 pixels).
        sc.cells[9].colors = vec![[200, 40, 30], [200, 40, 30], [90, 90, 90], [90, 90, 90]];
        let (st, r) = rules(&["room s", "room_cells c tile=1", "room_mask c cell r>g+100"]);
        let room = build(&st, &r, &sc);
        let z = sc.size * st.scale;
        // Only cell 9's top row: one draw, cut to it.
        assert_eq!(room.stage.draws.len(), 1);
        let d = &room.stage.draws[0];
        assert_eq!((d.x, d.y), (z, z));
        assert_eq!(d.clip, Some([z, z, z, z / 2]));
        // Mirrored, the same row: a whole row is the same either way.
        sc.cells[9].flip = [true, false];
        assert_eq!(build(&st, &r, &sc).stage.draws.len(), 1);
        // Turned top to bottom, the bottom row.
        sc.cells[9].flip = [false, true];
        let room = build(&st, &r, &sc);
        assert_eq!(room.stage.draws[0].clip, Some([z, z + z / 2, z, z / 2]));
    }

    /// A mask's piece larger than a cell is laid from the screen's top left,
    /// as a fill's is, and only cut to the pixels that pass: one painting
    /// runs on under the room's edges, never squeezed into a cell.
    #[test]
    fn a_rooms_mask_lays_a_large_piece_from_the_screens_corner() {
        let mut sc = screen();
        sc.cells[9].colors = vec![[200, 40, 30], [200, 40, 30], [90, 90, 90], [90, 90, 90]];
        let (st, r) = rules(&["room s", "room_cells c tile=1", "room_mask c wall r>g+100"]);
        let room = build(&st, &r, &sc);
        let z = sc.size * st.scale;
        assert_eq!(room.stage.draws.len(), 1);
        let d = &room.stage.draws[0];
        // The wall is 64 by 64: its tile that holds the cell, at its own size.
        assert_eq!((d.x, d.y), (z.div_euclid(64) * 64, z.div_euclid(64) * 64));
        assert_eq!(d.clip, Some([z, z, z, z / 2]));
    }

    /// With `edge=art` a mask's piece is laid on its pixels and on every
    /// pixel one game pixel round them, so the picture's own clear pixels,
    /// finer than a game pixel at the art's scale, cut its edge (GitHub
    /// issue 246); without it the cut is the game's pixels, stepped.
    #[test]
    fn a_rooms_mask_by_art_leaves_its_edge_to_the_picture() {
        let mut sc = screen();
        // Cell 9 (column 1, row 1), 4 by 4 pixels: red on and below the
        // diagonal, a slope the original draws in steps of a pixel.
        sc.cells[9].tile = 7;
        sc.cells[9].colors = (0..16)
            .map(|i| {
                if i % 4 <= i / 4 {
                    [200, 40, 30]
                } else {
                    [90, 90, 90]
                }
            })
            .collect();
        let z = sc.size * 2;
        // A game pixel of the cell, in stage pixels: 8 at scale 2.
        let g = z / 4;
        // The game pixels (screen-wide) the draws' clips cover, and how
        // many times over.
        let cover = |draws: &[StageDraw]| {
            let mut set = std::collections::BTreeSet::new();
            let mut area = 0;
            for d in draws {
                let [x, y, w, h] = d.clip.unwrap();
                assert!(
                    x % g == 0 && y % g == 0 && w % g == 0 && h % g == 0,
                    "{d:?}"
                );
                for gy in y / g..(y + h) / g {
                    for gx in x / g..(x + w) / g {
                        set.insert((gx, gy));
                        area += 1;
                    }
                }
            }
            (set, area)
        };
        // The slope's pixels, screen-wide (cell 9's top left is 4, 4).
        let slope: std::collections::BTreeSet<(i64, i64)> = (0..4)
            .flat_map(|r| (0..=r).map(move |c| (4 + c, 4 + r)))
            .collect();
        let grown: std::collections::BTreeSet<(i64, i64)> = slope
            .iter()
            .flat_map(|&(x, y)| {
                (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
            })
            .collect();
        // At the game's pixels: just the slope's.
        let (st, r) = rules(&["room s", "room_cells c tile=7", "room_mask c cell r>g+100"]);
        let (set, _) = cover(&build(&st, &r, &sc).stage.draws);
        assert_eq!(set, slope);
        // By the art: a game pixel more each way, into the cells round it,
        // each pixel drawn once, the piece at the cell it lies in.
        for piece in ["cell", "wall"] {
            let line = format!("room_mask c {piece} r>g+100 edge=art");
            let (st, r) = rules(&["room s", "room_cells c tile=7", &line]);
            assert_eq!(
                r.places[0].lay,
                Lay::Mask(piece.into(), vec![Test::parse("r>g+100").unwrap()], true)
            );
            let draws = build(&st, &r, &sc).stage.draws;
            let (set, area) = cover(&draws);
            assert_eq!(set, grown, "{piece}");
            if piece == "cell" {
                assert_eq!(area, grown.len());
                for d in &draws {
                    let [x, y, ..] = d.clip.unwrap();
                    assert_eq!(
                        (d.x, d.y, d.w),
                        (x.div_euclid(z) * z, y.div_euclid(z) * z, z)
                    );
                }
            }
        }
        // The word once, and with a test beside it.
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells c"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        for bad in [
            "room_mask c cell edge=art",
            "room_mask c cell r>g+1 edge=art edge=art",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert!(
                RoomRules::line(&mut rooms, Some(&st), &w, 3).is_err(),
                "{bad}"
            );
        }
    }

    /// `#+ room_front` keeps its boxes of cells, and the built room gives
    /// them in game pixels; a box turned round is refused.
    #[test]
    fn a_rooms_front_boxes_are_its_cells() {
        let (st, r) = rules(&["room s", "room_cells c tile=1", "room_front 0 1 2 3"]);
        assert_eq!(r.front, vec![[0, 1, 2, 3]]);
        let room = build(&st, &r, &screen());
        let z = screen().size;
        assert_eq!(room.stage.front, vec![[0, z, 3 * z, 3 * z]]);
        let mut rooms = Vec::new();
        let w: Vec<&str> = ["room", "s"].to_vec();
        RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        let w: Vec<&str> = "room_front 2 0 1 0".split_whitespace().collect();
        assert!(RoomRules::line(&mut rooms, Some(&st), &w, 2).is_err());
    }

    /// GitHub issue 307: `#+ room_place` stands a class's cells at a
    /// place. A box of cells is one box, as `#+ room_front` gives it; a
    /// class of any shape is boxes that hold each of its cells once. A
    /// class the room has not got, or a word it does not know, is refused.
    #[test]
    fn a_rooms_cells_stand_at_a_place_in_boxes() {
        let (st, r) = rules(&[
            "room s",
            "room_cells box col=0-2 row=1-3",
            "room_cells bar tile=2",
            "room_place box 0 40 over unplaced",
            "room_place bar 1 -3 under",
        ]);
        assert_eq!(
            r.stands[0],
            StandRule {
                class: "box".into(),
                lane: 0,
                distance: 40,
                over_actors: true,
                unplaced: true,
            }
        );
        let room = build(&st, &r, &screen());
        let z = screen().size;
        assert_eq!(room.stage.stands[0].boxes, vec![[0, z, 3 * z, 3 * z]]);
        assert_eq!(
            (room.stage.stands[1].lane, room.stage.stands[1].distance),
            (1, -3)
        );
        // The bar: columns 2 to 6 of row 3, one box.
        assert_eq!(room.stage.stands[1].boxes, vec![[2 * z, 3 * z, 5 * z, z]]);
        // Nothing of the stage is drawn otherwise.
        let (_, plain) = rules(&["room s", "room_cells box col=0-2 row=1-3"]);
        assert_eq!(build(&st, &plain, &screen()).stage.draws, room.stage.draws);
        // An L of cells: each row's run, joined down while it is the same.
        let mut grid = vec![false; 4 * 3];
        for i in [0, 1, 4, 5, 8, 9, 10] {
            grid[i] = true;
        }
        assert_eq!(
            cell_boxes(&grid, 4, 3, 8),
            vec![[0, 0, 16, 16], [0, 16, 24, 8]]
        );
        let mut rooms = Vec::new();
        for (n, l) in ["room s", "room_cells c tile=1"].iter().enumerate() {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, n + 1).unwrap();
        }
        for bad in [
            "room_place d 0 0 over",
            "room_place c 0 0 above",
            "room_place c x 0 over",
            "room_place c 0 0 over all",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert!(
                RoomRules::line(&mut rooms, Some(&st), &w, 3).is_err(),
                "{bad}"
            );
        }
    }

    /// A piece name's alternatives are each picked about as often over
    /// seeds, a seed always picks the same, and the rule names them all.
    #[test]
    fn a_pieces_alternatives_are_each_as_likely() {
        let name = "p0|p1|p2|p3|p4|p5|p6|p7|p8|p9";
        let mut n = [0u32; 10];
        for seed in 0..20_000u64 {
            let k: usize = pick(name, seed)[1..].parse().unwrap();
            n[k] += 1;
        }
        assert!(n.iter().all(|c| (1_700..2_300).contains(c)), "{n:?}");
        assert_eq!(pick(name, 7), pick(name, 7));
        assert_eq!(pick("one", 7), "one");
        let (_, r) = rules(&["room s", "room_cells c", "room_box c wall|door"]);
        assert_eq!(r.places[0].pieces(), ["wall", "door"]);
    }

    /// Two rooms' rules with the same `pick=NAME` and lists of the same
    /// length pick the same place in each for every seed (a bar's
    /// painting and the bonus room's painting of it), where the lists'
    /// own text alone picks them apart; a bad name is refused.
    #[test]
    fn rules_with_the_same_pick_name_pick_in_step() {
        let (_, bar) = rules(&[
            "room bar",
            "room_cells c",
            "room_at c a0|a1|a2|a3 0 0 pick=art",
        ]);
        let (_, bonus) = rules(&[
            "room bonus",
            "room_cells c",
            "room_box c b0|b1|b2|b3 pick=art",
        ]);
        assert_eq!(bar.places[0].pick.as_deref(), Some("art"));
        assert_eq!(bar.places[0].lay, Lay::At("a0|a1|a2|a3".into(), [0, 0]));
        let (a, b) = ("a0|a1|a2|a3", "b0|b1|b2|b3");
        let mut apart = 0;
        for seed in 0..2_000u64 {
            let x = pick_named(a, bar.places[0].pick.as_deref(), seed);
            let y = pick_named(b, bonus.places[0].pick.as_deref(), seed);
            assert_eq!(x[1..], y[1..], "seed {seed}");
            apart += usize::from(pick(a, seed)[1..] != pick(b, seed)[1..]);
        }
        assert!(apart > 0);
        let mut rooms = Vec::new();
        let (st, _) = rules(&["room s", "room_cells c"]);
        for l in ["room s", "room_cells c"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        let w: Vec<&str> = "room_box c a|b pick=A!".split_whitespace().collect();
        assert!(RoomRules::line(&mut rooms, Some(&st), &w, 3).is_err());
    }
    use crate::art::stage::StageSrc;

    /// `#+ room_react` places a piece at each cell as `room_at` does
    /// (mirrored with its cell), outside the stage, which is painted once;
    /// it shows its cycle by the game's frame, the same for the same frame,
    /// and a `#+ room_react_when` piece on the frames its tests hold, the
    /// first that holds winning. Lines it can't read are refused.
    #[test]
    fn a_reacting_piece_cycles_and_shows_what_the_counters_say() {
        let (st, r) = rules(&[
            "room s",
            "room_cells door tile=3",
            "room_react door 2 -4 wall:2 top:3",
            "room_react_when end lives == 0",
            "room_react_when door lost >= 1 lives < 9",
        ]);
        let Lay::React(react, off) = &r.places[0].lay else {
            panic!("{:?}", r.places[0].lay)
        };
        assert_eq!(*off, [2, -4]);
        assert_eq!(react.pieces(), ["wall", "top", "end", "door"]);
        assert_eq!(r.places[0].pieces(), react.pieces());
        let mut sc = screen();
        sc.cells[16].flip[0] = true;
        let room = build(&st, &r, &sc);
        // The stage draws nothing of it; one for each of the class's cells.
        assert!(room.stage.draws.is_empty());
        assert_eq!(room.cells, [2]);
        assert_eq!(room.live.len(), 2);
        let none = |_: &str, _: &str, _: i64| false;
        let cycle: Vec<usize> = (0..12).map(|f| react.shown(f, none)).collect();
        assert_eq!(cycle, [0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0]);
        let lives = |n: i64| {
            move |c: &str, cmp: &str, v: i64| match (c, cmp) {
                ("lives", "==") => n == v,
                ("lives", "<") => n < v,
                ("lost", ">=") => 1 >= v,
                _ => false,
            }
        };
        // No lives: the first `when` line, on every frame.
        assert!((0..12).all(|f| react.shown(f, lives(0)) == 2));
        // Lives, and one lost: the second.
        assert!((0..12).all(|f| react.shown(f, lives(3)) == 3));
        // Each piece at its own size (the stage's 2 to a screen pixel),
        // 2, -4 screen pixels from the door's cell at row 1; the mirrored
        // cell's (row 2) mirrored about its middle.
        let (a, b) = (&room.live[0], &room.live[1]);
        let d = a.draw(2, none).unwrap();
        assert_eq!(
            (d.src, d.x, d.y, d.w, d.h, d.flip_x),
            (StageSrc::Piece(1), 4, 32 - 8, 32, 16, false)
        );
        let d = b.draw(2, none).unwrap();
        assert_eq!((d.x, d.y, d.flip_x), (32 - 4 - 32, 64 - 8, true));
        assert_eq!(a.draw(0, none).unwrap().src, StageSrc::Piece(0));
        assert_eq!(a.draw(0, lives(0)).unwrap().src, StageSrc::Piece(2));
        // Refused: a when line with no react before it, a step of no
        // frames or none at all, a bad comparison, pick=.
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells c", "room_at c wall 0 0"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        for bad in [
            "room_react_when end lives == 0",
            "room_react c 0 0 wall:0",
            "room_react c 0 0 wall",
            "room_react c 0 0",
            "room_react c 0 0 wall:3 pick=x",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_ne!(
                RoomRules::line(&mut rooms, Some(&st), &w, 4),
                Ok(true),
                "{bad}"
            );
        }
        let w: Vec<&str> = "room_react c 0 0 wall:3".split_whitespace().collect();
        RoomRules::line(&mut rooms, Some(&st), &w, 4).unwrap();
        for bad in [
            "room_react_when end lives = 0",
            "room_react_when end lives ==",
            "room_react_when end lives == x",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_ne!(
                RoomRules::line(&mut rooms, Some(&st), &w, 5),
                Ok(true),
                "{bad}"
            );
        }
    }

    /// `#+ room_react_stagger` moves each placement's cycle on from the one
    /// before it, in the order of the anchor cells, so the same frame shows
    /// different pictures; without it they stay in step. A `when` piece
    /// shows on every placement alike, and a drift moves each by the game's
    /// own frame. Lines it can't read are refused.
    #[test]
    fn staggered_placements_show_the_cycle_out_of_step() {
        // Four anchors: cells 8 and 16 (the door's) and two more of tile 3
        // in the last row, given here right to left.
        let mut sc = screen();
        sc.cells[45] = sc.cells[8].clone();
        sc.cells[42] = sc.cells[8].clone();
        let lines = [
            "room s",
            "room_cells door tile=3",
            "room_react door 0 0 wall:2 top:2 end:2",
            "room_react_when door lives == 0",
            "room_react_stagger 1",
        ];
        let (st, r) = rules(&lines);
        let Lay::React(react, _) = &r.places[0].lay else {
            panic!("{:?}", r.places[0].lay)
        };
        assert_eq!(react.stagger, 1);
        let room = build(&st, &r, &sc);
        assert_eq!(room.live.len(), 4);
        let none = |_: &str, _: &str, _: i64| false;
        let shown = |room: &Room, f: u64| -> Vec<(i64, i64, StageSrc)> {
            room.live
                .iter()
                .map(|l| {
                    let d = l.draw(f, none).unwrap();
                    (d.x, d.y, d.src)
                })
                .collect()
        };
        let (wall, top, end) = (StageSrc::Piece(0), StageSrc::Piece(1), StageSrc::Piece(2));
        // Row by row, left to right: cells 8, 16, 42, 45, each a frame on.
        assert_eq!(
            shown(&room, 0),
            [
                (0, 32, wall),
                (0, 64, wall),
                (64, 160, top),
                (160, 160, top)
            ]
        );
        assert_eq!(
            shown(&room, 1).iter().map(|d| d.2).collect::<Vec<_>>(),
            [wall, top, top, end]
        );
        // The first placement is on the game's own frame; the last is three
        // frames on, and the cycle (6 frames) comes round for each.
        for f in 0..20 {
            let s = shown(&room, f);
            assert_eq!(s[3].2, shown(&room, f + 3)[0].2, "frame {f}");
            assert_eq!(s, shown(&room, f + 6), "frame {f}");
        }
        // A `when` piece on every placement, whatever its place.
        let out = |c: &str, cmp: &str, v: i64| (c, cmp, v) == ("lives", "==", 0);
        assert!(
            room.live
                .iter()
                .all(|l| l.draw(1, out).unwrap().src == StageSrc::Piece(3))
        );
        // Without the line, in step on every frame.
        let (st, r) = rules(&lines[..4]);
        let room = build(&st, &r, &sc);
        assert!(room.live.iter().all(|l| l.ahead == 0));
        for f in 0..12 {
            let s = shown(&room, f);
            assert!(s.iter().all(|d| d.2 == s[0].2), "frame {f}");
        }
        // With a drift, each is moved by the game's frame, not its own.
        let (st, r) = rules(&[
            "room s",
            "room_cells door tile=3",
            "room_react door 0 0 wall:2 top:2",
            "room_react_drift 1 0 2",
            "room_react_stagger 2",
        ]);
        let room = build(&st, &r, &sc);
        let s = shown(&room, 4);
        assert_eq!([s[0].0, s[1].0], [4, 4]);
        assert_eq!([s[0].2, s[1].2], [wall, top]);
        // With `rows`, a placement is its row on the screen times N on:
        // cells 8 and 16 are in rows 1 and 2, cells 42 and 45 both in row
        // 5, so those two show one picture on every frame.
        let by_rows = [lines[0], lines[1], lines[2], "room_react_stagger 1 rows"];
        let (st, r) = rules(&by_rows);
        let Lay::React(react, _) = &r.places[0].lay else {
            panic!("{:?}", r.places[0].lay)
        };
        assert!(react.stagger == 1 && react.stagger_rows);
        let room = build(&st, &r, &sc);
        let ahead: Vec<u64> = room.live.iter().map(|l| l.ahead).collect();
        assert_eq!(ahead, [1, 2, 5, 5]);
        assert_eq!(
            shown(&room, 0).iter().map(|d| d.2).collect::<Vec<_>>(),
            [wall, top, end, end]
        );
        let mut apart = false;
        for f in 0..12 {
            let s = shown(&room, f);
            assert_eq!(s[2].2, s[3].2, "frame {f}");
            apart |= s[0].2 != s[2].2;
        }
        assert!(apart);
        // The plain line has no `rows`.
        let (_, r) = rules(&lines);
        let Lay::React(react, _) = &r.places[0].lay else {
            panic!("{:?}", r.places[0].lay)
        };
        assert!(!react.stagger_rows);
        // Refused: no react before it, no frames, a word that isn't a
        // number, a last word that isn't `rows`, a second one.
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells c", "room_at c wall 0 0"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        let w: Vec<&str> = "room_react_stagger 3".split_whitespace().collect();
        assert_eq!(RoomRules::line(&mut rooms, Some(&st), &w, 4), Err(()));
        let w: Vec<&str> = "room_react c 0 0 wall:3".split_whitespace().collect();
        RoomRules::line(&mut rooms, Some(&st), &w, 5).unwrap();
        for bad in [
            "room_react_stagger 0",
            "room_react_stagger x",
            "room_react_stagger",
            "room_react_stagger 1 2",
            "room_react_stagger 1 row",
            "room_react_stagger 1 rows 2",
            "room_react_stagger rows",
            "room_react_stagger 0 rows",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_ne!(
                RoomRules::line(&mut rooms, Some(&st), &w, 6),
                Ok(true),
                "{bad}"
            );
        }
        let w: Vec<&str> = "room_react_stagger 3".split_whitespace().collect();
        assert_eq!(RoomRules::line(&mut rooms, Some(&st), &w, 6), Ok(true));
        assert_eq!(RoomRules::line(&mut rooms, Some(&st), &w, 7), Err(()));
    }

    /// `#+ room_react_drift` moves its piece by the game's frame from where
    /// `room_react` places it, the other way where the cell is mirrored,
    /// out by one edge of the screen and back in by the other, cut to the
    /// screen; it keeps the cycle's pictures. Lines it can't read are
    /// refused.
    #[test]
    fn a_drifting_piece_crosses_the_screen_and_wraps_round() {
        let (st, r) = rules(&[
            "room s",
            "room_cells door tile=3",
            "room_react door 0 0 top:4 end:4",
            "room_react_drift 1 0 2",
        ]);
        let Lay::React(react, _) = &r.places[0].lay else {
            panic!("{:?}", r.places[0].lay)
        };
        assert_eq!(react.drift, Some(([1, 0], 2)));
        let mut sc = screen();
        sc.cells[16].flip[0] = true;
        let room = build(&st, &r, &sc);
        let (a, b) = (&room.live[0], &room.live[1]);
        let none = |_: &str, _: &str, _: i64| false;
        // One screen pixel each 2 frames is one stage pixel a frame at
        // scale 2; the screen is 8 cells of 32 stage pixels, 256 wide; the
        // top is 32 wide.
        let at = |l: &Live, f: u64| {
            let d = l.draw(f, none).unwrap();
            (d.x, d.y)
        };
        assert_eq!(at(a, 0), (0, 32));
        assert_eq!(at(a, 3), (3, 32));
        // Its last pixel on the right edge, then just off the left, then
        // coming in by it.
        assert_eq!(at(a, 255), (255, 32));
        assert_eq!(at(a, 256), (-32, 32));
        assert_eq!(at(a, 257), (-31, 32));
        // Round in 256 + 32 frames, back where it started.
        assert_eq!(at(a, 288), (0, 32));
        assert_eq!(at(a, 290), at(a, 2));
        // The cycle runs as it would standing still: end on frame 4.
        assert_eq!(a.draw(4, none).unwrap().src, StageSrc::Piece(2));
        assert_eq!(a.draw(4, none).unwrap().x, 4);
        // Cut to the screen, in stage pixels.
        assert_eq!(a.draw(257, none).unwrap().clip, Some([0, 0, 256, 192]));
        // The mirrored cell's goes left.
        assert_eq!(at(b, 0), (0, 64));
        assert_eq!(at(b, 10), (-10, 64));
        assert_eq!(at(b, 33), (256 - 1, 64));
        // Up the screen (192 high), the top 16 high: off the top, in at
        // the bottom.
        let (st, r) = rules(&[
            "room s",
            "room_cells door tile=3",
            "room_react door 0 0 top:1",
            "room_react_drift 0 -2 1",
        ]);
        let room = build(&st, &r, &screen());
        let l = &room.live[0];
        assert_eq!(at(l, 4), (0, 32 - 16));
        assert_eq!(at(l, 12), (0, 32 - 48));
        // At -20 it would be 4 past just off the top (-16), so it stands 4
        // above just off the bottom (192).
        assert_eq!(at(l, 13), (0, 192 - 4));
        // Without a drift, where room_react places it, and not cut.
        let (st, r) = rules(&[
            "room s",
            "room_cells door tile=3",
            "room_react door 0 0 top:1",
        ]);
        let room = build(&st, &r, &screen());
        let d = room.live[0].draw(500, none).unwrap();
        assert_eq!((d.x, d.y, d.clip), (0, 32, None));
        // Refused: no react before it, a second drift, no frames, no
        // motion, a word that isn't a number, too fast.
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells c", "room_at c wall 0 0"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        let w: Vec<&str> = "room_react_drift 1 0 1".split_whitespace().collect();
        assert_eq!(RoomRules::line(&mut rooms, Some(&st), &w, 4), Err(()));
        for l in ["room_react c 0 0 wall:3", "room_react_drift 1 0 1"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 5).unwrap();
        }
        for bad in [
            "room_react_drift 1 0 1",
            "room_react_drift 1 0 0",
            "room_react_drift 0 0 3",
            "room_react_drift x 0 3",
            "room_react_drift 99 0 3",
            "room_react_drift 1 0",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_ne!(
                RoomRules::line(&mut rooms, Some(&st), &w, 6),
                Ok(true),
                "{bad}"
            );
        }
    }

    /// `#+ room_scroll` takes its piece's draws out of the stage: a fill's
    /// tiles in a rectangle become one layer, laid from the screen's top
    /// left and moved `DX` after each `EVERY` frames, each copy that
    /// reaches into the rectangle drawn with the rectangle's clip (so one
    /// more, a width away, once it has moved). The same frame gives the
    /// same draws, and a piece that isn't scrolled stays in the stage.
    #[test]
    fn a_scrolled_fill_slides_as_one_layer_and_wraps_at_its_width() {
        let lines = [
            "room rooftop",
            "room_cells bar tile=2",
            "room_cells door tile=3",
            "room_cells sky !bar !door",
            "room_fill sky wall",
            "room_box bar top",
            "room_scroll wall 3 4",
        ];
        let (st, r) = rules(&lines);
        assert_eq!(r.scrolls[0].piece, "wall");
        assert_eq!((r.scrolls[0].dx, r.scrolls[0].every), (3, 4));
        let (_, still) = rules(&lines[..6]);
        let (room, plain) = (build(&st, &r, &screen()), build(&st, &still, &screen()));
        assert_eq!(room.cells, plain.cells);
        // The bar's box lies on no sky cell: it stays in the stage, alone.
        let top: Vec<&StageDraw> = room.stage.draws.iter().collect();
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].src, StageSrc::Piece(1));
        assert!(room.moving.iter().all(|m| m.scroll == Some((3, 4))));
        let at =
            |f: u64| -> Vec<StageDraw> { room.moving.iter().flat_map(|m| m.draws(f)).collect() };
        // Until the first slide, the fill's own draws, each tile once.
        let fill: Vec<StageDraw> = plain
            .stage
            .draws
            .iter()
            .filter(|d| d.src == StageSrc::Piece(0))
            .cloned()
            .collect();
        let sorted = |mut v: Vec<StageDraw>| {
            v.sort_by_key(|d| (d.clip, d.y, d.x));
            v
        };
        assert_eq!(sorted(at(0)), sorted(fill.clone()));
        assert_eq!(at(3), at(0));
        // After 4 frames each tile is 3 to the right with its clip as it
        // was, and each row of a rectangle has one more a width (64) to
        // the left of its first, so the layer has no gap at the wrap.
        let moved = at(4);
        for d in &fill {
            let mut m = d.clone();
            m.x += 3;
            // A tile slid wholly out of its rectangle is not drawn.
            let [cx, _, cw, _] = d.clip.unwrap();
            assert_eq!(moved.contains(&m), m.x < cx + cw, "{d:?}");
        }
        for m in &moved {
            let [cx, _, cw, _] = m.clip.unwrap();
            assert_eq!((m.x - 3).rem_euclid(64), 0, "{m:?}");
            assert!(m.x < cx + cw && m.x + 64 > cx, "{m:?}");
            assert!(fill.iter().any(|d| d.clip == m.clip && d.y == m.y));
        }
        // One layer: wherever two draws show the same place, they show
        // the same pixel of the piece, and each clip's row is covered
        // from side to side.
        for f in [0, 4, 40, 85, 1000] {
            let now = at(f);
            let off = (f / 4 * 3 % 64) as i64;
            for m in &now {
                assert_eq!((m.x - off).rem_euclid(64), 0, "frame {f} {m:?}");
                assert_eq!(m.y % 64, 0);
            }
            for m in &room.moving {
                let [cx, _, cw, _] = m.draw.clip.unwrap();
                let row = m.draws(f);
                assert!(row[0].x <= cx && row.last().unwrap().x + 64 >= cx + cw);
                assert!(row.windows(2).all(|p| p[1].x - p[0].x == 64));
            }
        }
        // A whole width on (64 slides of 3 are 3 widths): as at the start.
        assert_eq!(at(64 * 4), at(0));
        assert_eq!(at(85), at(85));
        // To the left: the layer a width less 3 on, the same thing.
        let mut left = lines;
        left[6] = "room_scroll wall -3 4";
        let (st, r) = rules(&left);
        let room = build(&st, &r, &screen());
        let first = room.moving[0].draws(4);
        assert_eq!((first[0].x + 3).rem_euclid(64), 0);
    }

    /// A scrolled mask's piece slides under the pixels that pass, each
    /// run's clip as it was; a scrolled `room_at` piece slides inside its
    /// own box, a second copy a width away once it has moved; and a later
    /// line's draw that lies over a scrolled one leaves the stage too, to
    /// be drawn over it in its line's order, as it stands.
    #[test]
    fn a_scrolled_mask_and_piece_keep_their_place_and_what_lies_over_them() {
        let mut sc = screen();
        sc.cells[9].colors = vec![[200, 40, 30], [200, 40, 30], [90, 90, 90], [90, 90, 90]];
        let (st, r) = rules(&[
            "room hilltop",
            "room_cells c tile=1",
            "room_cells door tile=3",
            "room_cells bar tile=2",
            "room_mask c wall r>g+100",
            "room_at door door 0 0",
            "room_box bar end",
            "room_scroll wall -2 1",
            "room_scroll door 5 2",
        ]);
        let room = build(&st, &r, &sc);
        let z = sc.size * st.scale;
        // The bar's box is far from both: the stage keeps it.
        assert_eq!(room.stage.draws.len(), 1);
        assert_eq!(room.stage.draws[0].src, StageSrc::Piece(2));
        // The mask's one run, then the two doors (cells 8 and 16).
        assert_eq!(room.moving.len(), 3);
        let run = &room.moving[0];
        assert_eq!(run.draw.clip, Some([z, z, z, z / 2]));
        for f in 0..70 {
            let d = run.draws(f);
            // 64 wide over a 32-wide run: one copy, two where it wraps.
            let x = (-2 * f as i64).rem_euclid(64);
            let want: Vec<i64> = if x > z && x < 2 * z {
                vec![x - 64, x]
            } else if x <= z {
                vec![x]
            } else {
                vec![x - 64]
            };
            assert_eq!(d.iter().map(|d| d.x).collect::<Vec<_>>(), want, "{f}");
            assert!(d.iter().all(|d| d.clip == run.draw.clip && d.y == 0));
        }
        // The door, 40 by 80 at cell 8: cut to its own box.
        let door = &room.moving[1];
        assert_eq!(door.draw.clip, Some([0, 32, 40, 80]));
        assert_eq!(door.draws(1).len(), 1);
        let d = door.draws(2);
        assert_eq!(d.iter().map(|d| d.x).collect::<Vec<_>>(), [5 - 40, 5]);
        assert!(d.iter().all(|d| d.clip == door.draw.clip && d.y == 32));
        // The second door (cell 16, at y 64) lies over the first's box,
        // and slides itself.
        assert_eq!(room.moving[2].scroll, Some((5, 2)));
        // A box laid after over a scrolled piece is drawn after it, still.
        let (st, r) = rules(&[
            "room hilltop",
            "room_cells door tile=3",
            "room_cells bar tile=2",
            "room_at door door 0 0",
            "room_box door end",
            "room_box bar end",
            "room_scroll door 1 1",
        ]);
        let room = build(&st, &r, &screen());
        assert_eq!(room.stage.draws.len(), 1);
        let over = room.moving.last().unwrap();
        assert_eq!(over.scroll, None);
        assert_eq!(over.draw.src, StageSrc::Piece(2));
        assert_eq!(over.draws(0), over.draws(99));
        assert_eq!(over.draws(7), vec![over.draw.clone()]);
        // Refused: no frames, a list of pieces, the same piece twice.
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells c", "room_scroll wall 1 1"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        for bad in [
            "room_scroll top 1 0",
            "room_scroll top|end 1 1",
            "room_scroll wall 2 2",
            "room_scroll top x 1",
            "room_scroll top 1",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_ne!(
                RoomRules::line(&mut rooms, Some(&st), &w, 4),
                Ok(true),
                "{bad}"
            );
        }
    }

    /// Reads `#+` room lines (without the `#+`) after a stage.
    fn rules(lines: &[&str]) -> (StageRules, RoomRules) {
        let mut st = None;
        for l in [
            "stage 2 10 10 10 20 20 20",
            "stage_piece wall pieces/wall.png 64 64",
            "stage_piece top pieces/top.png 32 16",
            "stage_piece end pieces/end.png 16 32",
            "stage_piece door pieces/door.png 40 80",
            "stage_piece cell pieces/cell.png 32 32",
        ] {
            let w: Vec<&str> = l.split_whitespace().collect();
            assert!(StageRules::line(&mut st, &w).unwrap(), "{l}");
        }
        let mut rooms = Vec::new();
        for (n, l) in lines.iter().enumerate() {
            let w: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(
                RoomRules::line(&mut rooms, st.as_ref(), &w, n + 1),
                Ok(true),
                "{l}"
            );
        }
        (st.unwrap(), rooms.pop().unwrap())
    }

    /// An 8 by 6 made-up screen of 16-pixel cells, all tile 1 in bank 0,
    /// grey; a counter of tile 2 in bank 1 (red) across cells 2 to 6 of row
    /// 3; a door of tile 3 (green) at cell 0 of rows 1 and 2.
    fn screen() -> Cells {
        let cell = |tile: u16, bank: u8, c: [u8; 3]| Cell {
            tile,
            bank,
            prio: 0,
            colors: vec![c; 4],
            flip: [false; 2],
        };
        let mut cells = vec![cell(1, 0, [90, 90, 90]); 8 * 6];
        for x in 2..7 {
            cells[3 * 8 + x] = cell(2, 1, [200, 40, 30]);
        }
        cells[8] = cell(3, 0, [30, 200, 40]);
        cells[16] = cell(3, 0, [30, 200, 40]);
        Cells {
            cols: 8,
            rows: 6,
            size: 16,
            cells,
        }
    }

    #[test]
    fn lines_read_and_refuse_what_they_cant() {
        let (_, r) = rules(&[
            "room screen_a screen_b",
            "room_cells bar tile=2 bank=1 r>g+50 share=30",
            "room_cells floor tile=0x1-0x3 !bar",
            "room_run bar end top -",
            "room_fill floor wall",
        ]);
        assert_eq!(r.screens, ["screen_a", "screen_b"]);
        assert!(r.sets.is_empty() && r.holds_set(None) && r.holds_set(Some("any")));
        assert_eq!(r.classes[0].tiles, [[2, 2]]);
        assert_eq!(r.classes[0].share, 30);
        assert_eq!(r.classes[1].tiles, [[1, 3]]);
        assert_eq!(r.classes[1].not, ["bar"]);
        assert_eq!(
            r.places[0].lay,
            Lay::Run([Some("end".into()), Some("top".into()), None])
        );
        assert_eq!(r.places[1].line, 5);
        let mut rooms = vec![r];
        let st = StageRules::default();
        for bad in [
            "room_cells x tile=5-2",
            "room_cells x bank=4",
            "room_cells x !nothing",
            "room_cells x what=1",
            "room_fill nothing wall",
            "room_run bar - - -",
            "room_box bar",
            "room_at bar door 1",
            "room_at bar door x 0",
        ] {
            let w: Vec<&str> = bad.split_whitespace().collect();
            assert_eq!(
                RoomRules::line(&mut rooms, Some(&st), &w, 1),
                Err(()),
                "{bad}"
            );
        }
        // A room needs the stage line before it.
        assert_eq!(
            RoomRules::line(&mut Vec::new(), None, &["room", "s"], 1),
            Err(())
        );
        // `sets=`: the romsets the room was drawn on, in any place on the
        // line; it holds on those alone, and not where the set is unknown.
        let mut set_rooms = Vec::new();
        assert_eq!(
            RoomRules::line(
                &mut set_rooms,
                Some(&st),
                &["room", "sets=hilltop,hilltop2", "s"],
                1
            ),
            Ok(true)
        );
        let r = &set_rooms[0];
        assert_eq!(
            (&r.screens[..], &r.sets[..]),
            (
                &["s".to_owned()][..],
                &["hilltop".to_owned(), "hilltop2".to_owned()][..]
            )
        );
        assert!(
            r.holds_set(Some("hilltop2")) && !r.holds_set(Some("rooftop")) && !r.holds_set(None)
        );
        for bad in [
            &["room", "sets=", "s"][..],
            &["room", "sets=a,a", "s"],
            &["room", "sets=A", "s"],
            &["room", "sets=a"],
        ] {
            assert_eq!(
                RoomRules::line(&mut set_rooms, Some(&st), bad, 1),
                Err(()),
                "{bad:?}"
            );
        }
        assert_eq!(
            RoomRules::line(&mut rooms, None, &["stage_piece"], 1),
            Ok(false)
        );
    }

    #[test]
    fn a_counter_is_a_run_on_its_own_cells() {
        let (st, r) = rules(&[
            "room s",
            "room_cells bar bank=1 r>g+50",
            "room_run bar end top end",
        ]);
        let room = build(&st, &r, &screen());
        assert_eq!(room.cells, [5]);
        // The counter's box in stage pixels: x 64 to 224, y 96 to 128.
        let d = &room.stage.draws;
        let ends: Vec<&StageDraw> = d.iter().filter(|d| d.src == StageSrc::Piece(2)).collect();
        assert_eq!(ends.len(), 2);
        // The box is one cell high, 32 stage pixels at scale 2, so an end
        // (16 by 32) is 16 wide.
        assert_eq!(
            [ends[0].x, ends[0].y, ends[0].w, ends[0].h],
            [64, 96, 16, 32]
        );
        assert_eq!([ends[1].x, ends[1].w], [224 - 16, 16]);
        let tops: Vec<&StageDraw> = d.iter().filter(|d| d.src == StageSrc::Piece(1)).collect();
        // The top (32 by 16) is 64 wide at 32 high, from 80 to 208, cut there.
        assert_eq!(tops[0].x, 80);
        assert_eq!(tops[0].w, 64);
        assert!(tops.iter().all(|t| t.clip == Some([80, 96, 128, 32])));
        assert_eq!(tops.len(), 2);
        assert_eq!(room.stage.size, [128, 96]);
    }

    #[test]
    fn a_fill_covers_its_cells_and_a_box_each_group() {
        let (st, r) = rules(&[
            "room s",
            "room_cells bar tile=2",
            "room_cells door g>r+100",
            "room_cells back !bar !door",
            "room_fill back wall",
            "room_box door door",
            "room_box bar door",
        ]);
        let room = build(&st, &r, &screen());
        assert_eq!(room.cells, [48 - 5 - 2, 2, 5]);
        let fills: Vec<&StageDraw> = room
            .stage
            .draws
            .iter()
            .filter(|d| d.src == StageSrc::Piece(0))
            .collect();
        // Every fill is a whole 64-pixel tile on the tiles' grid, cut to
        // cells of the class.
        for f in &fills {
            assert_eq!((f.x % 64, f.y % 64, f.w, f.h), (0, 0, 64, 64), "{f:?}");
            let [cx, cy, cw, ch] = f.clip.unwrap();
            for y in (cy..cy + ch).step_by(32) {
                for x in (cx..cx + cw).step_by(32) {
                    let i = (y / 32 * 8 + x / 32) as usize;
                    assert!(i != 8 && i != 16 && !(26..31).contains(&i), "{f:?}");
                }
            }
        }
        let boxes: Vec<[i64; 4]> = room
            .stage
            .draws
            .iter()
            .filter(|d| d.src == StageSrc::Piece(3))
            .map(|d| [d.x, d.y, d.w, d.h])
            .collect();
        assert_eq!(boxes, [[0, 32, 32, 64], [64, 96, 160, 32]]);
    }

    #[test]
    fn a_piece_at_each_anchor_cell_keeps_its_size_and_offset() {
        let (st, r) = rules(&["room s", "room_cells door tile=3", "room_at door door -4 2"]);
        assert_eq!(r.places[0].lay, Lay::At("door".into(), [-4, 2]));
        let room = build(&st, &r, &screen());
        assert_eq!(room.cells, [2]);
        let at: Vec<[i64; 4]> = room
            .stage
            .draws
            .iter()
            .map(|d| [d.x, d.y, d.w, d.h])
            .collect();
        // Cells (0, 1) and (0, 2) at scale 2, moved -8, 4 stage pixels;
        // the door's own 40 by 80 each time, though the cells touch.
        assert_eq!(at, [[-8, 36, 40, 80], [-8, 68, 40, 80]]);
        // The same door mirrored: its right edge 8 past the cell's right.
        let mut cells = screen();
        cells.cells[8].flip[0] = true;
        let room = build(&st, &r, &cells);
        let d = &room.stage.draws[0];
        assert_eq!([d.x, d.y, d.w, d.h], [32 + 8 - 40, 36, 40, 80]);
        assert!(d.flip_x && !room.stage.draws[1].flip_x);
    }

    #[test]
    fn a_tile_sized_fill_goes_cell_by_cell_and_mirrors_with_the_board() {
        let mut st = None;
        for l in [
            "stage 2 10 10 10 20 20 20",
            "stage_piece t pieces/t.png 32 32",
        ] {
            let w: Vec<&str> = l.split_whitespace().collect();
            StageRules::line(&mut st, &w).unwrap();
        }
        let st = st.unwrap();
        let mut rooms = Vec::new();
        for l in ["room s", "room_cells bar tile=2", "room_fill bar t"] {
            let w: Vec<&str> = l.split_whitespace().collect();
            RoomRules::line(&mut rooms, Some(&st), &w, 1).unwrap();
        }
        let mut cells = screen();
        cells.cells[3 * 8 + 4].flip[0] = true;
        let room = build(&st, &rooms[0], &cells);
        let d = &room.stage.draws;
        assert_eq!(d.len(), 5);
        assert!(
            d.iter()
                .all(|d| d.w == 32 && d.h == 32 && d.y == 96 && d.clip.is_none())
        );
        assert_eq!(
            d.iter().map(|d| d.x).collect::<Vec<_>>(),
            [64, 96, 128, 160, 192]
        );
        assert_eq!(
            d.iter().map(|d| d.flip_x).collect::<Vec<_>>(),
            [false, false, true, false, false]
        );
    }

    #[test]
    fn a_class_that_matches_nothing_counts_none() {
        let (st, r) = rules(&["room s", "room_cells sky b>r+100", "room_fill sky wall"]);
        let room = build(&st, &r, &screen());
        assert_eq!(room.cells, [0]);
        assert!(room.stage.draws.is_empty());
    }
}
