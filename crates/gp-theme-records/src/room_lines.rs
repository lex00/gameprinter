//! The art.txt lines a version 2 room's pieces make (GitHub issues 297
//! and 305). The record is structured; the painter reads the lines it has
//! always read, so a room in pieces paints what the same lines written by
//! hand paint.
//!
//! - A piece placed on the room (`at`, a lane and a distance) makes a `#+
//!   piece` line for each screen of its room, drawn by place.
//! - A piece laid by cells (`cells`) makes the lines of a `#+ room` block:
//!   `stage_piece` for each of its pictures, and `#+ room_fill`, `#+
//!   room_mask`, `#+ room_at`, `#+ room_box` or `#+ room_react` with its
//!   behaviour's lines. Its class of cells and its mask's pixel tests are
//!   the board's, so they are in the game's data layer ([`CellClass`],
//!   [`PixelMask`]), never in the room's record. The room's block is made
//!   once for each listing of the room in the data layer: one for each
//!   group of ROM sets, each on every screen the listing names.
//! - A piece laid by cells with a lane makes a `#+ room_place` line after
//!   its own: its cells stand at its place (GitHub issue 307). With no
//!   picture it makes that line alone.
//! - With a view, each version 1 room keeps its cut rules: its screens are
//!   named on `#+ view_cuts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::data::{Data, RoomData};
use crate::room::{Lay, Piece, PieceArt, Room, TextLine};
use crate::shown::note_lines;

/// A class of a screen's cells, as the data layer gives it: the cells for
/// which every test holds (`#+ room_cells`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellClass {
    pub name: String,
    /// Tile codes, each `N` or `LO-HI`, decimal or `0x` hex; any one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<String>,
    /// Colour banks, 0 to 3; any one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub banks: Vec<u8>,
    /// Priorities, 0 to 3; any one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prios: Vec<u8>,
    /// Columns of the grid, each `N` or `LO-HI`; any one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cols: Vec<String>,
    /// Rows of the grid, each `N` or `LO-HI`; any one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    /// Colour tests (`r>g+40`), which hold for a cell when `share`
    /// percent of its pixels pass them all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<String>,
    /// Left out: 50.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<u32>,
    /// Classes before it whose cells it leaves out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not: Vec<String>,
}

impl CellClass {
    /// Its `#+ room_cells` line.
    pub fn line(&self) -> String {
        let mut w = vec!["#+ room_cells".to_owned(), self.name.clone()];
        w.extend(self.tiles.iter().map(|t| format!("tile={t}")));
        w.extend(self.banks.iter().map(|t| format!("bank={t}")));
        w.extend(self.prios.iter().map(|t| format!("prio={t}")));
        w.extend(self.cols.iter().map(|t| format!("col={t}")));
        w.extend(self.rows.iter().map(|t| format!("row={t}")));
        w.extend(self.not.iter().map(|t| format!("!{t}")));
        w.extend(self.colors.iter().cloned());
        if let Some(s) = self.share {
            w.push(format!("share={s}"));
        }
        w.join(" ")
    }
}

/// Tests of a cell's pixels a piece laid as a mask names: it is laid only
/// on the pixels that pass every one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PixelMask {
    pub name: String,
    /// Colour tests (`b>r+150`).
    pub colors: Vec<String>,
}

/// Whether a piece is shown on frames of its own: a cycle, pictures while
/// tests hold, a drift or a stagger (`#+ room_react`).
fn reacts(p: &Piece) -> bool {
    p.hold.is_some()
        || !p.frames.is_empty()
        || !p.when.is_empty()
        || p.drift.is_some()
        || p.stagger > 0
        || p.stagger_rows
}

fn name_ok(n: &str) -> bool {
    gp_present::art::region_name(n)
}

/// A test as a line writes it, `COUNTER CMP VALUE...`, or why it is not
/// one.
fn test_words(t: &str) -> Result<Vec<&str>, String> {
    let w: Vec<&str> = t.split_whitespace().collect();
    let ok = !w.is_empty()
        && w.len().is_multiple_of(3)
        && w.chunks(3).all(|c| {
            !c[0].is_empty()
                && c[0].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && gp_present::art::CMPS.contains(&c[1])
                && c[2].parse::<i64>().is_ok()
        });
    if ok {
        Ok(w)
    } else {
        Err(format!(
            "the test {t:?} is not `COUNTER CMP VALUE`, one after another"
        ))
    }
}

/// What does not go together in a piece of a version 2 room.
pub fn piece_problems(p: &Piece) -> Vec<String> {
    let mut out = Vec::new();
    let mut need_cells = |what: &str, has: bool| {
        if has && !p.by_cells() {
            out.push(format!(
                "{what} is for a piece laid by cells (`cells`); a piece placed on the room takes none"
            ));
        }
    };
    need_cells("`lay`", p.lay.is_some());
    need_cells("`mask`", !p.mask.is_empty());
    need_cells("`edge`", !p.edge.is_empty());
    need_cells("`stage_size`", p.stage_size.is_some());
    need_cells("a behaviour", reacts(p) || p.scroll.is_some());
    need_cells("an alternative", !p.alts.is_empty() || !p.pick.is_empty());
    if !p.by_cells() {
        if p.over_unplaced {
            out.push(
                "`over_unplaced` is for a piece laid by cells (`cells`); a piece placed on the room takes none"
                    .to_owned(),
            );
        }
        if p.art.is_empty() {
            out.push("a piece placed on the room has a picture (`art`)".to_owned());
        }
    }
    if p.by_cells() {
        if p.transform.is_some() {
            out.push("a piece laid by cells takes no transform".to_owned());
        }
        // GitHub issue 307: with a lane its cells stand at its place.
        if p.lane.is_none() && (p.distance != 0 || p.over_actors || p.over_unplaced) {
            out.push(
                "a piece laid by cells with no lane is drawn with the room, behind every lane: `distance`, `over_actors` and `over_unplaced` need a `lane`"
                    .to_owned(),
            );
        }
        if p.art.is_empty() {
            if p.lane.is_none() {
                out.push(
                    "a piece with no picture stands its cells at a place: it takes a `lane`"
                        .to_owned(),
                );
            }
            if p.size != [0, 0]
                || p.at != [0, 0]
                || p.lay.is_some()
                || !p.mask.is_empty()
                || !p.edge.is_empty()
                || p.stage_size.is_some()
                || reacts(p)
                || p.scroll.is_some()
                || !p.alts.is_empty()
                || !p.pick.is_empty()
                || p.picture.is_some()
            {
                out.push(
                    "a piece with no picture lays nothing: it takes no `size`, `at`, `lay`, mask, behaviour, alternative or `picture`"
                        .to_owned(),
                );
            }
        }
        for n in std::iter::once(&p.name).chain(
            p.frames
                .iter()
                .chain(&p.when)
                .chain(&p.alts)
                .map(|a| &a.name),
        ) {
            if !name_ok(n) {
                out.push(format!(
                    "{n:?} can't name a picture of the stage: lower-case letters, digits, `-` and `_`"
                ));
            }
        }
        if !name_ok(&p.cells) {
            out.push(format!("{:?} can't name a class of cells", p.cells));
        }
        if !p.mask.is_empty() && matches!(p.lay, Some(Lay::At | Lay::Box)) {
            out.push(
                "a mask is laid as a fill: leave out `lay` or write `lay = \"fill\"`".to_owned(),
            );
        }
        if !p.edge.is_empty() && (p.edge != "art" || p.mask.is_empty()) {
            out.push("`edge` is `art`, with a mask".to_owned());
        }
        if reacts(p) {
            if p.lay != Some(Lay::At) {
                out.push(
                    "a piece with frames, tests, a drift or a stagger is laid at its cells: `lay = \"at\"`"
                        .to_owned(),
                );
            }
            if !p.alts.is_empty() || !p.pick.is_empty() {
                out.push(
                    "a piece with frames, tests, a drift or a stagger takes no alternatives"
                        .to_owned(),
                );
            }
            if !p.mask.is_empty() {
                out.push(
                    "a piece with frames, tests, a drift or a stagger takes no mask".to_owned(),
                );
            }
        }
        if p.hold == Some(0) || p.frames.iter().any(|f| f.hold == Some(0)) {
            out.push("a frame holds 1 game frame or more".to_owned());
        }
        if p.frames.iter().any(|f| !f.test.is_empty())
            || p.alts
                .iter()
                .any(|f| !f.test.is_empty() || f.hold.is_some())
        {
            out.push("only a `when` picture takes a test, and only a frame a hold".to_owned());
        }
        for w in &p.when {
            if w.hold.is_some() {
                out.push(format!("the `when` picture {} takes no hold", w.name));
            }
            if let Err(e) = test_words(&w.test) {
                out.push(format!("the `when` picture {}: {e}", w.name));
            }
        }
        if let Some([vx, vy, per]) = p.drift
            && (per <= 0 || (vx == 0 && vy == 0) || vx.abs() > 64 || vy.abs() > 64)
        {
            out.push(
                "a drift is `[VX, VY, PER]`: PER 1 or more, VX and VY not both 0, each within 64"
                    .to_owned(),
            );
        }
        if p.stagger_rows && p.stagger == 0 {
            out.push("`stagger_rows` needs a `stagger`".to_owned());
        }
        if let Some([_, every]) = p.scroll {
            if every <= 0 {
                out.push("a scroll is `[DX, EVERY]`, EVERY 1 or more".to_owned());
            }
            if !p.alts.is_empty() {
                out.push("a piece that scrolls takes no alternatives".to_owned());
            }
        }
        if !p.pick.is_empty() && (p.alts.is_empty() || !name_ok(&p.pick)) {
            out.push("`pick` names the key of a piece's alternatives: lower-case letters, digits, `-` and `_`".to_owned());
        }
    }
    if p.sets.iter().any(|s| !name_ok(s)) {
        out.push("a set's name is lower-case letters, digits, `-` and `_`".to_owned());
    }
    out
}

/// The screens a room is in the data layer: each listing's, once, in
/// order.
pub(crate) fn screens_of(entries: &[&RoomData]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        for s in std::iter::once(&e.screen).chain(&e.screens) {
            if !out.contains(s) {
                out.push(s.clone());
            }
        }
    }
    out
}

pub(crate) fn entries<'d>(data: &'d Data, room: &str) -> Vec<&'d RoomData> {
    data.rooms.iter().filter(|r| r.name == room).collect()
}

fn lane_word(l: Option<i64>) -> String {
    l.map_or_else(|| "-".to_owned(), |n| n.to_string())
}

/// art.txt's `#+ piece` lines for a theme's version 2 rooms: each piece
/// placed on its room, once on each screen the data layer gives the room.
pub fn placed_lines(rooms: &[Room], data: &Data) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for r in rooms {
        let placed: Vec<&Piece> = r.pieces.iter().filter(|p| !p.by_cells()).collect();
        if placed.is_empty() {
            continue;
        }
        let screens = screens_of(&entries(data, &r.name));
        if screens.is_empty() {
            problems.push(format!(
                "room {}: the set {} has no room {}",
                r.name, data.set, r.name
            ));
            continue;
        }
        if !notes_in_chunks(r) {
            lines.extend(note_lines(&r.note));
        }
        for (n, screen) in screens.iter().enumerate() {
            for p in &placed {
                if n == 0 {
                    lines.extend(note_lines(&p.note));
                }
                let mut l = format!(
                    "#+ piece {screen} {} {} {} {} {} {} {} {} {}",
                    p.name,
                    p.art,
                    p.size[0],
                    p.size[1],
                    p.at[0],
                    p.at[1],
                    lane_word(p.lane),
                    p.distance,
                    if p.over_actors { "over" } else { "under" }
                );
                if let Some(t) = p.transform.filter(|t| !t.is_identity()) {
                    for n in t.0 {
                        l.push_str(&format!(" {n}"));
                    }
                }
                if !p.sets.is_empty() {
                    l.push_str(&format!(" sets={}", p.sets.join(",")));
                }
                lines.push(l);
                if p.turned {
                    lines.push(format!("#+ piece_turned {screen} {}", p.name));
                }
                if let Some([a, b]) = p.base {
                    lines.push(format!(
                        "#+ piece_base {screen} {} {} {} {} {} {}",
                        p.name, a[0], a[1], b[0], b[1], p.tall
                    ));
                }
            }
        }
    }
    (lines, problems)
}

/// Whether a piece of `sets` is laid in a listing of the room for
/// `listed` (empty: every set), or why that can't be said.
fn covers(sets: &[String], listed: &[String]) -> Result<bool, String> {
    if sets.is_empty() {
        return Ok(true);
    }
    if listed.is_empty() {
        return Err(
            "it is for some ROM sets, and the data layer lists its room for every set: list the room once for each group of sets (`sets`)"
                .to_owned(),
        );
    }
    let n = listed.iter().filter(|s| sets.contains(s)).count();
    match n {
        0 => Ok(false),
        n if n == listed.len() => Ok(true),
        _ => Err(format!(
            "its sets ({}) take some of the sets the data layer lists its room for ({}), not all",
            sets.join(","),
            listed.join(",")
        )),
    }
}

/// The stage's scale and its pieces as the lines before give them: the
/// last `stage` line's, and each `stage_piece` line's name, art and size.
/// The stage's pictures by name: each one's art and size.
type StagePictures = BTreeMap<String, (String, [i64; 2])>;

fn stage_of(before: &[String]) -> (Option<i64>, StagePictures) {
    let mut scale = None;
    let mut pieces = BTreeMap::new();
    for l in before {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            ["stage", s, _, _, _, _, _, _] => scale = s.parse::<i64>().ok().map(|s| s.clamp(1, 16)),
            ["stage_piece", n, a, pw, ph] => {
                if let (Ok(pw), Ok(ph)) = (pw.parse(), ph.parse()) {
                    pieces
                        .entry((*n).to_owned())
                        .or_insert(((*a).to_owned(), [pw, ph]));
                }
            }
            _ => {}
        }
    }
    (scale, pieces)
}

/// Each picture a piece names, as the stage takes it: its name, art and
/// size in the stage's pixels.
fn pictures_of(p: &Piece, scale: i64) -> Vec<(String, String, [i64; 2])> {
    let stage =
        |size: [i64; 2], fine: Option<[i64; 2]>| fine.unwrap_or([size[0] * scale, size[1] * scale]);
    let own = (p.name.clone(), p.art.clone(), stage(p.size, p.stage_size));
    let more = p
        .frames
        .iter()
        .chain(&p.when)
        .chain(&p.alts)
        .map(|a: &PieceArt| {
            let fine = match a.size {
                Some(_) => a.stage_size,
                None => a.stage_size.or(p.stage_size),
            };
            (
                a.name.clone(),
                a.art.clone(),
                stage(a.size.unwrap_or(p.size), fine),
            )
        });
    std::iter::once(own).chain(more).collect()
}

/// The names a piece is laid by, its alternatives joined by `|`, and its
/// `pick=` word.
fn names_word(p: &Piece) -> String {
    let mut w = std::iter::once(p.name.as_str())
        .chain(p.alts.iter().map(|a| a.name.as_str()))
        .collect::<Vec<_>>()
        .join("|");
    if !p.pick.is_empty() {
        w.push_str(&format!(" pick={}", p.pick));
    }
    w
}

/// A piece's `#+ room_place` line, when it has a lane: its cells stand at
/// its place (GitHub issue 307).
fn stand_line(p: &Piece, e: &RoomData) -> Result<Option<String>, String> {
    let Some(lane) = p.lane else {
        return Ok(None);
    };
    if !e.cells.iter().any(|c| c.name == p.cells) {
        return Err(format!(
            "it stands over the class {}, which the data layer's room has not got",
            p.cells
        ));
    }
    Ok(Some(format!(
        "#+ room_place {} {lane} {} {}{}",
        p.cells,
        p.distance,
        if p.over_actors { "over" } else { "under" },
        if p.over_unplaced { " unplaced" } else { "" }
    )))
}

/// A piece's lines in a room's block, or why it can't be laid there. A
/// piece with no picture lays nothing (GitHub issue 307).
fn lay_lines(p: &Piece, e: &RoomData) -> Result<Vec<String>, String> {
    if p.art.is_empty() {
        return Ok(Vec::new());
    }
    if !e.cells.iter().any(|c| c.name == p.cells) {
        return Err(format!(
            "it is laid over the class {}, which the data layer's room has not got{}",
            p.cells,
            if e.sets.is_empty() {
                String::new()
            } else {
                format!(" for the sets {}", e.sets.join(","))
            }
        ));
    }
    let c = &p.cells;
    let [dx, dy] = p.at;
    if reacts(p) {
        let mut steps = vec![format!("{}:{}", p.name, p.hold.unwrap_or(1))];
        steps.extend(
            p.frames
                .iter()
                .map(|f| format!("{}:{}", f.name, f.hold.unwrap_or(1))),
        );
        let mut out = vec![format!("#+ room_react {c} {dx} {dy} {}", steps.join(" "))];
        for w in &p.when {
            let t = test_words(&w.test)?;
            out.push(format!("#+ room_react_when {} {}", w.name, t.join(" ")));
        }
        if let Some([vx, vy, per]) = p.drift {
            out.push(format!("#+ room_react_drift {vx} {vy} {per}"));
        }
        if p.stagger > 0 {
            out.push(format!(
                "#+ room_react_stagger {}{}",
                p.stagger,
                if p.stagger_rows { " rows" } else { "" }
            ));
        }
        return Ok(out);
    }
    let names = names_word(p);
    let line = if !p.mask.is_empty() {
        let m = e.masks.iter().find(|m| m.name == p.mask).ok_or_else(|| {
            format!(
                "its mask {} is not among the data layer room's masks",
                p.mask
            )
        })?;
        if m.colors.is_empty() {
            return Err(format!("the data layer's mask {} has no test", m.name));
        }
        // `pick=` is the line's last word; the tests and `edge=art` go
        // before it.
        let (piece, pick) = names.split_once(' ').unwrap_or((names.as_str(), ""));
        let mut l = format!("#+ room_mask {c} {piece} {}", m.colors.join(" "));
        if p.edge == "art" {
            l.push_str(" edge=art");
        }
        if !pick.is_empty() {
            l.push(' ');
            l.push_str(pick);
        }
        l
    } else {
        match p.lay.unwrap_or(Lay::Fill) {
            Lay::Fill => format!("#+ room_fill {c} {names}"),
            Lay::Box => format!("#+ room_box {c} {names}"),
            Lay::At => {
                let (piece, pick) = names.split_once(' ').unwrap_or((names.as_str(), ""));
                let mut l = format!("#+ room_at {c} {piece} {dx} {dy}");
                if !pick.is_empty() {
                    l.push(' ');
                    l.push_str(pick);
                }
                l
            }
        }
    };
    Ok(vec![line])
}

/// The words a painter passes over in `lines`, as each line is: read with
/// a stage of `scale`, after the `stage_piece` lines `pieces`.
fn passed_over(scale: i64, pieces: &[String], lines: &[String]) -> Result<Vec<String>, String> {
    let text = format!(
        "gp-art 1\nstage {scale} 0 0 0 0 0 0\n{}\n{}\n",
        pieces.join("\n"),
        lines.join("\n")
    );
    let r = gp_present::art::ArtRules::read(&text)?;
    Ok(r.skipped.into_iter().map(|(_, l)| l).collect())
}

/// art.txt's lines for the pieces of a theme's version 2 rooms laid by
/// cells: a `stage_piece` line for each picture the stage has not got
/// (`before`, the lines that come before them, give the stage's scale and
/// pieces), then each room's `#+ room` block for each listing of it in
/// the data layer. The second list is what can't be laid, by name.
pub fn cell_lines(rooms: &[Room], data: &Data, before: &[String]) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let laid: Vec<&Room> = rooms
        .iter()
        .filter(|r| r.pieces.iter().any(Piece::by_cells))
        .collect();
    if laid.is_empty() {
        return (Vec::new(), problems);
    }
    let (scale, have) = stage_of(before);
    let Some(scale) = scale else {
        problems.push(format!(
            "room {}: a piece laid by cells needs the theme's `stage` line, for the stage's scale",
            laid[0].name
        ));
        return (Vec::new(), problems);
    };
    // The stage's pictures the pieces add, by name, in order.
    let mut added: Vec<(String, String, [i64; 2])> = Vec::new();
    let mut blocks: Vec<String> = Vec::new();
    for r in laid {
        let listed = entries(data, &r.name);
        if listed.is_empty() {
            problems.push(format!(
                "room {}: the set {} has no room {}",
                r.name, data.set, r.name
            ));
            continue;
        }
        let pieces: Vec<&Piece> = r.pieces.iter().filter(|p| p.by_cells()).collect();
        for p in pieces.iter().filter(|p| !p.art.is_empty()) {
            for (n, a, size) in pictures_of(p, scale) {
                if size[0] <= 0 || size[1] <= 0 {
                    problems.push(format!(
                        "room {}: piece {}: the picture {n} has no size",
                        r.name, p.name
                    ));
                    continue;
                }
                match (have.get(&n), added.iter().find(|x| x.0 == n)) {
                    (Some((ha, hs)), _) if (ha, hs) != (&a, &size) => problems.push(format!(
                        "room {}: piece {}: the stage has a picture {n} already ({ha} {} {}), not {a} {} {}",
                        r.name, p.name, hs[0], hs[1], size[0], size[1]
                    )),
                    (_, Some(x)) if (&x.1, &x.2) != (&a, &size) => problems.push(format!(
                        "room {}: piece {}: two pictures are named {n}: {} {} {} and {a} {} {}",
                        r.name, p.name, x.1, x.2[0], x.2[1], size[0], size[1]
                    )),
                    (Some(_), _) | (_, Some(_)) => {}
                    (None, None) => added.push((n, a, size)),
                }
            }
        }
        // The room's note above its first block, unless its placed pieces
        // or its own lines have it; a piece's note above its lines in the
        // first block that lays it (GitHub issue 306).
        let mut noted: Vec<usize> = Vec::new();
        let room_note = !notes_in_chunks(r) && r.pieces.iter().all(Piece::by_cells);
        for (k, e) in listed.into_iter().enumerate() {
            let mut head = format!("#+ room {}", screens_of(&[e]).join(" "));
            if !e.sets.is_empty() {
                head.push_str(&format!(" sets={}", e.sets.join(",")));
            }
            let mut block = Vec::new();
            if k == 0 && room_note {
                block.extend(note_lines(&r.note));
            }
            block.push(head);
            block.extend(e.cells.iter().map(CellClass::line));
            let mut scrolls: Vec<(String, [i64; 2])> = Vec::new();
            for (i, p) in pieces.iter().enumerate() {
                match covers(&p.sets, &e.sets) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(why) => {
                        problems.push(format!("room {}: piece {}: {why}", r.name, p.name));
                        continue;
                    }
                }
                match lay_lines(p, e).and_then(|mut l| {
                    l.extend(stand_line(p, e)?);
                    Ok(l)
                }) {
                    Ok(l) => {
                        if !noted.contains(&i) {
                            noted.push(i);
                            block.extend(note_lines(&p.note));
                        }
                        block.extend(l);
                    }
                    Err(why) => {
                        problems.push(format!("room {}: piece {}: {why}", r.name, p.name));
                        continue;
                    }
                }
                if let Some(s) = p.scroll {
                    match scrolls.iter().find(|(n, _)| *n == p.name) {
                        Some((_, had)) if *had != s => problems.push(format!(
                            "room {}: two pieces of the picture {} scroll each its own way; every draw of one picture in a room scrolls as one",
                            r.name, p.name
                        )),
                        Some(_) => {}
                        None => scrolls.push((p.name.clone(), s)),
                    }
                }
            }
            for (n, [dx, every]) in scrolls {
                block.push(format!("#+ room_scroll {n} {dx} {every}"));
            }
            blocks.extend(block);
        }
    }
    let mut out: Vec<String> = added
        .iter()
        .map(|(n, a, s)| format!("stage_piece {n} {a} {} {}", s[0], s[1]))
        .collect();
    // Every line is one the painter reads: one it would pass over is
    // named here, not drawn as nothing.
    let known: Vec<String> = have
        .iter()
        .map(|(n, (a, s))| format!("stage_piece {n} {a} {} {}", s[0], s[1]))
        .chain(out.iter().cloned())
        .collect();
    match passed_over(scale, &known, &blocks) {
        Ok(skipped) => problems.extend(
            skipped
                .into_iter()
                .map(|l| format!("a line the painter can't read: `{l}`; the data layer's cells or masks hold a test it does not take")),
        ),
        Err(e) => problems.push(e),
    }
    out.extend(blocks);
    (out, problems)
}

/// Whether a version 2 room's note is written in its own lines (the
/// stage's or the text's) rather than above its pieces.
fn notes_in_chunks(r: &Room) -> bool {
    !r.parts.is_empty() || r.stage.is_some() || !r.stage_pieces.is_empty()
}

/// The stage's lines of the room `stage` at version 2 (GitHub issue 306):
/// its `stage` line, then a `stage_piece` line for each picture, each with
/// its note above it.
fn stage_lines(r: &Room) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    if let Some(st) = &r.stage {
        if !(1..=16).contains(&st.scale) {
            return Err(format!("the stage's scale is 1 to 16, not {}", st.scale));
        }
        out.extend(note_lines(&st.note));
        let [a, b] = st.backdrop;
        out.push(format!(
            "stage {} {} {} {} {} {} {}",
            st.scale, a[0], a[1], a[2], b[0], b[1], b[2]
        ));
    }
    for p in &r.stage_pieces {
        if !name_ok(&p.name) {
            return Err(format!(
                "{:?} can't name a picture of the stage: lower-case letters, digits, `-` and `_`",
                p.name
            ));
        }
        if p.size[0] <= 0 || p.size[1] <= 0 {
            return Err(format!("the stage's picture {} has no size", p.name));
        }
        out.extend(note_lines(&p.note));
        out.push(format!(
            "stage_piece {} {} {} {}",
            p.name, p.art, p.size[0], p.size[1]
        ));
    }
    Ok(out)
}

/// One line of the room `text`, or why it is not one.
fn text_line(t: &TextLine) -> Result<String, String> {
    let picture = !t.letter.is_empty() || !t.counter.is_empty();
    let kinds = [
        !t.letter.is_empty(),
        !t.counter.is_empty(),
        t.center.is_some(),
        !t.say.is_empty(),
        !t.off.is_empty(),
    ];
    if kinds.iter().filter(|k| **k).count() != 1 {
        return Err(
            "a text line is one of a `letter`, a `counter` (with a `digit` or none), a `center`, a `say` or an `off`"
                .to_owned(),
        );
    }
    if !picture && (!t.art.is_empty() || t.size != [0, 0] || t.at != [0, 0] || t.placed) {
        return Err(
            "`art`, `size`, `at` and `placed` are for a letter's or a digit's picture".to_owned(),
        );
    }
    if t.digit.is_some() && t.counter.is_empty() {
        return Err("a `digit` is for a `counter`".to_owned());
    }
    if (!t.words.is_empty()) != (!t.say.is_empty()) {
        return Err("a `say` takes its `words`, and only it".to_owned());
    }
    if !t.when.is_empty() && t.off.is_empty() {
        return Err("only an `off` takes a `when`".to_owned());
    }
    let draw = |name: String| -> Result<String, String> {
        if t.art.is_empty() || t.size[0] <= 0 || t.size[1] <= 0 {
            return Err(format!("the picture {name} has no `art` and `size`"));
        }
        Ok(format!(
            "pic {name} {} {} {} {} {}",
            t.art, t.size[0], t.size[1], t.at[0], t.at[1]
        ))
    };
    if !t.letter.is_empty() {
        return draw(format!("letter-{}", t.letter));
    }
    // A counter's digit, or its tile with no digit (GitHub issue 307).
    if !t.counter.is_empty() {
        return draw(match t.digit {
            Some(d) => format!("counter-{}-{d}", t.counter),
            None => format!("counter-{}", t.counter),
        });
    }
    if let Some(c) = &t.center {
        let w: Vec<String> = c.iter().map(i64::to_string).collect();
        if c.len() != 2 && c.len() != 4 {
            return Err("a `center` is `[X0, X1]` or `[X0, X1, Y0, Y1]`".to_owned());
        }
        return Ok(format!("#+ text_center {}", w.join(" ")));
    }
    if !t.say.is_empty() {
        return Ok(format!("#+ text_say {} {}", t.say, t.words));
    }
    if t.when.is_empty() {
        Ok(format!("#+ counter_off {}", t.off))
    } else {
        Ok(format!(
            "#+ counter_off {} when {}",
            t.off,
            test_words(&t.when)?.join(" ")
        ))
    }
}

/// The name of a text line's picture, for its `placed` fact.
fn text_picture(t: &TextLine) -> Option<String> {
    if !t.letter.is_empty() {
        Some(format!("letter-{}", t.letter))
    } else if t.counter.is_empty() {
        None
    } else {
        Some(match t.digit {
            Some(d) => format!("counter-{}-{d}", t.counter),
            None => format!("counter-{}", t.counter),
        })
    }
}

/// A version 2 room's own lines of art.txt (GitHub issue 306), each a
/// chunk the build plan's `room NAME` entries place in turn: each part of
/// the room `text`, or the stage's lines of the room `stage` as one. The
/// room's note is above the first. Empty for a room of pieces alone, whose
/// lines come after every entry's.
pub fn art_chunks(r: &Room) -> Result<Vec<Vec<String>>, Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut problems = Vec::new();
    if r.stage.is_some() || !r.stage_pieces.is_empty() {
        match stage_lines(r) {
            Ok(l) => out.push(l),
            Err(e) => problems.push(format!("room {}: {e}", r.name)),
        }
    }
    for (i, part) in r.parts.iter().enumerate() {
        let mut lines = note_lines(&part.note);
        for t in &part.lines {
            match text_line(t) {
                Ok(l) => {
                    lines.extend(note_lines(&t.note));
                    lines.push(l);
                }
                Err(e) => problems.push(format!("room {}: part {}: {e}", r.name, i + 1)),
            }
        }
        out.push(lines);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    if let Some(first) = out.first_mut() {
        let mut l = note_lines(&r.note);
        l.append(first);
        *first = l;
    }
    Ok(out)
}

/// A version 2 room's made-from facts (GitHub issue 306): for each picture
/// record its pieces name, in the order first named, `cell SHEET ID
/// PIECE...` (a pose's record) or `placed PIECE...` (an element's), each
/// piece once; with `placed`, `placed SCREEN...` for each listing of the
/// room in the data layer, its screens and then its `placed_screens`, each
/// once; and `placed NAME...` for the
/// letters and digits each part of the room `text` places whole.
pub fn made_from_lines(r: &Room, data: Option<&Data>) -> (Vec<String>, Vec<String>) {
    use crate::actor::PictureFrom;
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    let mut groups: Vec<(&str, Option<&PictureFrom>, Vec<&str>)> = Vec::new();
    for p in &r.pieces {
        let Some(id) = &p.picture else { continue };
        match groups.iter_mut().find(|(g, ..)| g == id) {
            Some((_, _, names)) => {
                if !names.contains(&p.name.as_str()) {
                    names.push(&p.name);
                }
            }
            None => groups.push((id, p.from.as_ref(), vec![&p.name])),
        }
    }
    for (id, from, names) in groups {
        match from {
            Some(PictureFrom::Cell { sheet }) => {
                lines.push(format!("cell {sheet} {id} {}", names.join(" ")));
            }
            Some(PictureFrom::Whole) => lines.push(format!("placed {}", names.join(" "))),
            None => problems.push(format!(
                "room {}: piece {} names the picture record {id}, which the theme has not got",
                r.name, names[0]
            )),
        }
    }
    if r.placed {
        match data {
            Some(d) => {
                let listed = entries(d, &r.name);
                if listed.is_empty() {
                    problems.push(format!(
                        "room {}: it is `placed`, and the set {} has no room {}",
                        r.name, d.set, r.name
                    ));
                }
                let mut said: Vec<String> = Vec::new();
                for e in listed {
                    // The listing's screens, then the pictures it places
                    // whole on screens of their own (GitHub issue 307).
                    let mut new: Vec<String> = Vec::new();
                    for s in screens_of(&[e]).into_iter().chain(e.placed_screens.clone()) {
                        if !said.contains(&s) && !new.contains(&s) {
                            new.push(s);
                        }
                    }
                    if !new.is_empty() {
                        lines.push(format!("placed {}", new.join(" ")));
                        said.extend(new);
                    }
                }
            }
            None => problems.push(format!(
                "room {}: it is `placed`, and the theme's build plan names no data layer",
                r.name
            )),
        }
    }
    for part in &r.parts {
        let names: Vec<String> = part
            .lines
            .iter()
            .filter(|t| t.placed)
            .filter_map(text_picture)
            .collect();
        if !names.is_empty() {
            lines.push(format!("placed {}", names.join(" ")));
        }
    }
    (lines, problems)
}

/// The screens of a theme's version 1 rooms (their `#+ room` lines): with
/// a view, they keep their cut rules, as `#+ view_cuts` says. None when
/// there are none.
pub fn view_cuts(rooms: &[Room]) -> Option<String> {
    let mut screens: Vec<String> = Vec::new();
    for r in rooms.iter().filter(|r| r.version() < 2) {
        for l in r.art_lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            if let ["#+", "room", rest @ ..] = w.as_slice() {
                for s in rest.iter().filter(|s| !s.starts_with("sets=")) {
                    if !screens.iter().any(|x| x == s) {
                        screens.push((*s).to_owned());
                    }
                }
            }
        }
    }
    (!screens.is_empty()).then(|| format!("#+ view_cuts {}", screens.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::art::room::{self, Cell, Cells};
    use gp_present::art::stage::{StageDraw, StageSrc};
    use gp_present::art::{ArtRules, cmp_holds};

    /// A made-up room of Moss Hop's glade, in pieces: every way a piece is
    /// laid by cells, a behaviour, alternatives and a piece of one set.
    const GLADE: &str = r#"format = "gp-room 2"
name = "glade"

[[piece]]
name = "grass"
art = "pieces/glade/grass.png"
size = [8, 8]
cells = "ground"

[[piece]]
name = "sky"
art = "pieces/glade/sky.png"
size = [16, 8]
cells = "air"

[[piece]]
name = "moss"
art = "pieces/glade/moss.png"
size = [8, 8]
cells = "edge"
mask = "green"
edge = "art"

[[piece]]
name = "moss"
art = "pieces/glade/moss.png"
size = [8, 8]
cells = "ground"
mask = "green"

[[piece]]
name = "post"
art = "pieces/glade/post.png"
size = [8, 8]
cells = "top"
lay = "box"

[[piece]]
name = "hut"
art = "pieces/glade/hut.png"
size = [10, 8]
stage_size = [40, 30]
cells = "anchor"
lay = "at"
at = [-2, -4]

[[piece]]
name = "sign0"
art = "pieces/glade/sign0.png"
size = [4, 4]
cells = "anchor"
lay = "at"
at = [3, 0]
pick = "signs"

[[piece.alt]]
name = "sign1"
art = "pieces/glade/sign1.png"

[[piece.alt]]
name = "sign2"
art = "pieces/glade/sign2.png"

[[piece]]
name = "lamp-on"
art = "pieces/glade/lamp-on.png"
size = [4, 4]
cells = "anchor"
lay = "at"
at = [1, -2]
hold = 6
drift = [1, 0, 3]
stagger = 2
stagger_rows = true

[[piece.frame]]
name = "lamp-off"
art = "pieces/glade/lamp-off.png"
hold = 4

[[piece.when]]
name = "lamp-out"
art = "pieces/glade/lamp-out.png"
test = "power < 1"

[[piece]]
name = "cloud"
art = "pieces/glade/cloud.png"
size = [12, 4]
cells = "air"
scroll = [2, 5]

[[piece]]
name = "post"
art = "pieces/glade/post.png"
size = [8, 8]
cells = "anchor"
lay = "at"
at = [5, 5]
sets = ["moss2"]
"#;

    /// The glade's data layer: its cells and masks on two groups of sets
    /// whose tile codes differ.
    fn glade_data() -> Data {
        let listing = |sets: &str, k: u16| {
            format!(
                "[[room]]\nname = \"glade\"\nscreen = \"level-glade.png\"\nscreens = [\"level-glade2.png\"]\nsets = [\"{sets}\"]\n\n\
                 [[room.cells]]\nname = \"ground\"\ntiles = [\"{:#04x}-{:#04x}\"]\n\n\
                 [[room.cells]]\nname = \"air\"\ntiles = [\"{}\"]\nnot = [\"ground\"]\n\n\
                 [[room.cells]]\nname = \"edge\"\nbanks = [1]\ncols = [\"0-2\"]\ncolors = [\"r>g+10\"]\nshare = 40\n\n\
                 [[room.cells]]\nname = \"top\"\nrows = [\"0\"]\nnot = [\"ground\"]\n\n\
                 [[room.cells]]\nname = \"anchor\"\ntiles = [\"{:#04x}\"]\n\n\
                 [[room.mask]]\nname = \"green\"\ncolors = [\"g>r+20\"]\n\n",
                1 + k,
                3 + k,
                k,
                7 + k
            )
        };
        let text = format!(
            "format = \"gp-data 1\"\nset = \"mosshop\"\n\n{}{}",
            listing("moss", 0),
            listing("moss2", 0x10)
        );
        crate::data::from_text(&text).unwrap()
    }

    /// The same glade written by hand as today's lines, one block a group
    /// of sets.
    fn glade_by_hand() -> String {
        let block = |sets: &str, k: u16, more: &str| {
            format!(
                "#+ room level-glade.png level-glade2.png sets={sets}\n\
                 #+ room_cells ground tile={:#04x}-{:#04x}\n\
                 #+ room_fill ground grass\n\
                 #+ room_cells air tile={} !ground\n\
                 #+ room_fill air sky\n\
                 #+ room_cells edge bank=1 col=0-2 r>g+10 share=40\n\
                 #+ room_mask edge moss g>r+20 edge=art\n\
                 #+ room_mask ground moss g>r+20\n\
                 #+ room_cells top row=0 !ground\n\
                 #+ room_box top post\n\
                 #+ room_cells anchor tile={:#04x}\n\
                 #+ room_at anchor hut -2 -4\n\
                 #+ room_at anchor sign0|sign1|sign2 3 0 pick=signs\n\
                 #+ room_react anchor 1 -2 lamp-on:6 lamp-off:4\n\
                 #+ room_react_when lamp-out power < 1\n\
                 #+ room_react_drift 1 0 3\n\
                 #+ room_react_stagger 2 rows\n\
                 #+ room_scroll cloud 2 5\n\
                 #+ room_fill air cloud\n{more}",
                1 + k,
                3 + k,
                k,
                7 + k
            )
        };
        format!(
            "gp-art 1\nstage 4 10 20 30 40 50 60\n\
             stage_piece grass pieces/glade/grass.png 32 32\n\
             stage_piece sky pieces/glade/sky.png 64 32\n\
             stage_piece moss pieces/glade/moss.png 32 32\n\
             stage_piece post pieces/glade/post.png 32 32\n\
             stage_piece hut pieces/glade/hut.png 40 30\n\
             stage_piece sign0 pieces/glade/sign0.png 16 16\n\
             stage_piece sign1 pieces/glade/sign1.png 16 16\n\
             stage_piece sign2 pieces/glade/sign2.png 16 16\n\
             stage_piece lamp-on pieces/glade/lamp-on.png 16 16\n\
             stage_piece lamp-off pieces/glade/lamp-off.png 16 16\n\
             stage_piece lamp-out pieces/glade/lamp-out.png 16 16\n\
             stage_piece cloud pieces/glade/cloud.png 48 16\n{}{}",
            block("moss", 0, ""),
            block("moss2", 0x10, "#+ room_at anchor post 5 5\n")
        )
    }

    /// The glade's lines as `gp theme build` makes them from the record.
    fn glade_built() -> String {
        let r = crate::room::from_text(GLADE).unwrap();
        assert!(r.problems().is_empty(), "{:?}", r.problems());
        let before = vec!["stage 4 10 20 30 40 50 60".to_owned()];
        let (lines, bad) = cell_lines(&[r], &glade_data(), &before);
        assert!(bad.is_empty(), "{bad:?}");
        format!("gp-art 1\n{}\n{}\n", before[0], lines.join("\n"))
    }

    /// A screen of 6 by 4 cells, 2 by 2 pixels each, tile codes `k` on:
    /// ground, air, a bank-1 edge, two anchors (one the board mirrors), and
    /// cells the board mirrors.
    fn cells(k: u16) -> Cells {
        let tiles = [
            [0, 0, 7, 0, 0, 0],
            [0, 1, 2, 3, 0, 7],
            [1, 1, 1, 2, 2, 2],
            [3, 3, 3, 3, 3, 3],
        ];
        let mut out = Vec::new();
        for (row, line) in tiles.iter().enumerate() {
            for (col, &t) in line.iter().enumerate() {
                let green = [10, 200, 10];
                let red = [220, 30, 30];
                let colors = if (row + col) % 2 == 0 {
                    vec![green, red, red, green]
                } else {
                    vec![red, red, green, red]
                };
                out.push(Cell {
                    tile: t + k,
                    bank: u8::from(col < 2 && row == 2),
                    prio: 0,
                    colors,
                    flip: [
                        (row == 1 && col == 5) || (row == 3 && col % 2 == 1),
                        row == 2 && col == 4,
                    ],
                });
            }
        }
        Cells {
            cols: 6,
            rows: 4,
            size: 8,
            cells: out,
        }
    }

    /// Everything a built room paints, its pieces by their art files: the
    /// stage's draws, and on each of 40 game frames its sliding and its
    /// changing pieces' draws, with the counter `power` at 0 and at 1.
    fn painted(text: &str, block: usize, cells: &Cells, seed: u64) -> Vec<String> {
        let rules = ArtRules::read(text).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        let st = rules.stage.clone().unwrap();
        let built = room::build_seeded(&st, &rules.rooms[block], cells, seed);
        let say = |d: &StageDraw| {
            let src = match d.src {
                StageSrc::Piece(i) => st.pieces[i as usize].1.clone(),
                StageSrc::Backdrop => "backdrop".to_owned(),
            };
            format!(
                "{src} {} {} {} {} {} {:?} {:?}",
                d.x, d.y, d.w, d.h, d.flip_x, d.clip, d.part
            )
        };
        let mut out: Vec<String> = built.stage.draws.iter().map(say).collect();
        for frame in 0..40 {
            for m in &built.moving {
                out.extend(
                    m.draws(frame)
                        .iter()
                        .map(|d| format!("{frame} moving {}", say(d))),
                );
            }
            for power in [0, 1] {
                let holds = |c: &str, cmp: &str, v: i64| c == "power" && cmp_holds(cmp, power, v);
                for l in &built.live {
                    if let Some(d) = l.draw(frame, holds) {
                        out.push(format!("{frame} {power} live {}", say(&d)));
                    }
                }
            }
        }
        out
    }

    /// GitHub issue 305, item 14 (and 11, 12, 13): a room laid by cells,
    /// fills, masks, boxes and pieces at cells, written as pieces, paints
    /// what the same room written by hand as lines paints, on each group of
    /// sets, for several seeds, with mirrored cells, the cycle, the test, the
    /// drift and the scroll. No picture is remade: each piece names its
    /// picture and its size as the lines did.
    #[test]
    fn a_room_in_pieces_paints_what_its_lines_paint() {
        let (hand, built) = (glade_by_hand(), glade_built());
        let (a, b) = (
            ArtRules::read(&hand).unwrap(),
            ArtRules::read(&built).unwrap(),
        );
        assert_eq!(a.rooms.len(), 2);
        assert_eq!(b.rooms.len(), 2);
        for k in 0..2 {
            assert_eq!(a.rooms[k].screens, b.rooms[k].screens);
            assert_eq!(a.rooms[k].sets, b.rooms[k].sets);
            assert_eq!(a.rooms[k].classes, b.rooms[k].classes);
        }
        for (block, k) in [(0, 0), (1, 0x10)] {
            for seed in 0..6 {
                let (x, y) = (
                    painted(&hand, block, &cells(k), seed),
                    painted(&built, block, &cells(k), seed),
                );
                assert!(x.len() > 100, "{}", x.len());
                assert_eq!(x, y, "block {block}, seed {seed}");
            }
        }
        // The piece of one set is laid in its set's block alone.
        assert!(
            built.contains("sets=moss2\n") && built.matches("room_at anchor post 5 5").count() == 1
        );
        // The pictures are the ones the lines named, at their sizes.
        assert!(built.contains("stage_piece hut pieces/glade/hut.png 40 30\n"));
        assert!(built.contains("stage_piece sky pieces/glade/sky.png 64 32\n"));
        assert_eq!(built.matches("stage_piece moss ").count(), 1);
    }

    /// The lines the glade's pieces make, word for word.
    #[test]
    fn each_way_of_laying_a_piece_makes_its_line() {
        let built = glade_built();
        for l in [
            "#+ room level-glade.png level-glade2.png sets=moss",
            "#+ room_cells edge bank=1 col=0-2 r>g+10 share=40",
            "#+ room_cells air tile=0 !ground",
            "#+ room_fill ground grass",
            "#+ room_mask edge moss g>r+20 edge=art",
            "#+ room_box top post",
            "#+ room_at anchor hut -2 -4",
            "#+ room_at anchor sign0|sign1|sign2 3 0 pick=signs",
            "#+ room_react anchor 1 -2 lamp-on:6 lamp-off:4",
            "#+ room_react_when lamp-out power < 1",
            "#+ room_react_drift 1 0 3",
            "#+ room_react_stagger 2 rows",
            "#+ room_scroll cloud 2 5",
        ] {
            assert!(built.lines().any(|x| x == l), "{l}\n{built}");
        }
    }

    /// A version 2 room's record reads and writes whole with every field.
    #[test]
    fn a_room_in_pieces_reads_and_writes_whole() {
        let r = crate::room::from_text(GLADE).unwrap();
        assert_eq!(r.version(), 2);
        assert_eq!(r.pieces.len(), 10);
        assert_eq!(r.pieces[6].alts.len(), 2);
        assert_eq!(r.pieces[7].when[0].test, "power < 1");
        let text = crate::room::to_text(&r).unwrap();
        assert!(text.starts_with("format = \"gp-room 2\"\n"), "{text}");
        assert_eq!(crate::room::from_text(&text).unwrap(), r);
        let d = glade_data();
        let t = crate::data::to_text(&d).unwrap();
        assert_eq!(crate::data::from_text(&t).unwrap(), d);
        // The room's pictures, each once.
        assert_eq!(r.pictures().len(), 12);
    }

    /// A placed piece is drawn on each screen of its room, and on its sets
    /// only.
    #[test]
    fn a_placed_piece_is_on_each_screen_of_its_room_and_on_its_sets() {
        let r = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"glade\"\n\n[[piece]]\nname = \"gate\"\nart = \"pieces/gate.png\"\nsize = [8, 16]\nat = [40, 8]\nlane = 0\ndistance = 40\nsets = [\"moss2\"]\n",
        )
        .unwrap();
        let (lines, bad) = placed_lines(&[r], &glade_data());
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            lines,
            [
                "#+ piece level-glade.png gate pieces/gate.png 8 16 40 8 0 40 under sets=moss2",
                "#+ piece level-glade2.png gate pieces/gate.png 8 16 40 8 0 40 under sets=moss2"
            ]
        );
        let rules = ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert!(rules.skipped.is_empty());
        assert_eq!(rules.depth.pieces[0].sets, ["moss2"]);
    }

    /// What can't be laid is named: fields that don't go together, a class
    /// or a mask the data layer has not got, no stage line, a picture the
    /// stage has under another file, sets that split a listing, and a test
    /// the painter can't read.
    #[test]
    fn what_cannot_be_laid_is_named() {
        let piece = |extra: &str| {
            crate::room::from_text(&format!(
                "format = \"gp-room 2\"\nname = \"glade\"\n\n[[piece]]\nname = \"grass\"\nart = \"pieces/glade/grass.png\"\nsize = [8, 8]\n{extra}"
            ))
            .unwrap()
        };
        let problem = |extra: &str| piece(extra).problems().join("; ");
        assert!(problem("hold = 3\n").contains("laid by cells"));
        // GitHub issue 307: a piece laid by cells takes a lane; with none,
        // a distance is refused.
        assert!(problem("cells = \"ground\"\nlane = 0\n").is_empty());
        assert!(problem("cells = \"ground\"\ndistance = 4\n").contains("need a `lane`"));
        assert!(
            problem("cells = \"ground\"\ntransform = [1024, 0, 0, 1024, 0, 0]\n")
                .contains("no transform")
        );
        assert!(problem("over_unplaced = true\n").contains("laid by cells"));
        assert!(problem("cells = \"ground\"\nhold = 3\n").contains("lay = \"at\""));
        assert!(
            problem("cells = \"ground\"\nlay = \"at\"\nmask = \"green\"\n")
                .contains("laid as a fill")
        );
        assert!(problem("cells = \"ground\"\nedge = \"art\"\n").contains("with a mask"));
        assert!(problem("cells = \"ground\"\nlay = \"at\"\n\n[[piece.when]]\nname = \"x\"\nart = \"x.png\"\ntest = \"power <\"\n").contains("COUNTER CMP VALUE"));
        assert!(problem("cells = \"ground\"\npick = \"k\"\n").contains("alternatives"));
        assert!(piece("cells = \"ground\"\n").problems().is_empty());
        assert!(
            crate::room::write(std::path::Path::new("/nonexistent"), &piece("hold = 3\n")).is_err()
        );

        let stage = vec!["stage 4 10 20 30 40 50 60".to_owned()];
        let lay = |extra: &str, before: &[String], d: &Data| {
            let (_, bad) = cell_lines(&[piece(extra)], d, before);
            bad.join("; ")
        };
        let d = glade_data();
        assert!(lay("cells = \"nowhere\"\n", &stage, &d).contains("class nowhere"));
        assert!(lay("cells = \"ground\"\nmask = \"blue\"\n", &stage, &d).contains("mask blue"));
        assert!(lay("cells = \"ground\"\n", &[], &d).contains("`stage` line"));
        let had = vec![
            stage[0].clone(),
            "stage_piece grass pieces/other.png 32 32".to_owned(),
        ];
        assert!(lay("cells = \"ground\"\n", &had, &d).contains("already"));
        // The same picture already on the stage is not given again.
        let same = vec![
            stage[0].clone(),
            "stage_piece grass pieces/glade/grass.png 32 32".to_owned(),
        ];
        let (lines, bad) = cell_lines(&[piece("cells = \"ground\"\n")], &d, &same);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!lines.iter().any(|l| l.starts_with("stage_piece")));
        let mut split = d.clone();
        split.rooms[0].sets = vec!["moss".into(), "moss3".into()];
        assert!(lay("cells = \"ground\"\nsets = [\"moss\"]\n", &stage, &split).contains("not all"));
        let mut every = d.clone();
        every.rooms.truncate(1);
        every.rooms[0].sets.clear();
        assert!(
            lay("cells = \"ground\"\nsets = [\"moss\"]\n", &stage, &every).contains("every set")
        );
        let mut bad_tile = d.clone();
        bad_tile.rooms[0].cells[0].tiles = vec!["0xzz".into()];
        assert!(lay("cells = \"ground\"\n", &stage, &bad_tile).contains("can't read"));
        let none = Data {
            set: "mosshop".into(),
            ..Data::default()
        };
        assert!(lay("cells = \"ground\"\n", &stage, &none).contains("no room glade"));
    }

    /// With a view, a version 1 room keeps its cut rules: its screens are
    /// named on `#+ view_cuts`. A version 2 room's are not.
    #[test]
    fn a_room_not_yet_in_pieces_keeps_its_cut_rules() {
        let old = Room {
            name: "hall".into(),
            art: vec![crate::build::Chunk {
                lines: "#+ room level-hall.png sets=moss\n#+ room_cells c tile=1\n#+ room_front 0 0 1 1\n#+ room level-hall.png level-cave.png sets=moss2".into(),
            }],
            ..Room::default()
        };
        let new = crate::room::from_text(GLADE).unwrap();
        assert_eq!(
            view_cuts(&[old.clone(), new.clone()]).as_deref(),
            Some("#+ view_cuts level-hall.png level-cave.png")
        );
        assert_eq!(view_cuts(&[new]), None);
        let rules =
            ArtRules::read("gp-art 1\n#+ view flat\n#+ view_cuts level-hall.png level-cave.png\n")
                .unwrap();
        assert!(rules.skipped.is_empty());
        assert_eq!(rules.depth.cuts, ["level-hall.png", "level-cave.png"]);
    }

    /// GitHub issue 305, items 9 to 11 through `gp theme build`: a theme
    /// with a view, a room in pieces (placed and laid by cells) and a room
    /// not yet in pieces. The built art.txt holds the view, the room that
    /// keeps its cut rules, the placed piece on both screens, and the
    /// pieces laid by cells after the stage line they take their scale
    /// from. The painter reads every line.
    #[test]
    fn a_theme_builds_its_rooms_in_pieces_beside_a_room_in_lines() {
        use crate::build::{Chunk, Plan, Records, Stream, assemble};
        let plan = Plan {
            art_order: "theme\nroom hall\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1\nscale 4\nstage 4 10 20 30 40 50 60".into(),
            }],
            data: "mosshop".into(),
            view: "flat".into(),
            ..Plan::default()
        };
        let hall = Room {
            name: "hall".into(),
            art: vec![Chunk {
                lines: "#+ room level-hall.png\n#+ room_cells c tile=1\n#+ room_front 0 0 1 1"
                    .into(),
            }],
            ..Room::default()
        };
        let mut glade = crate::room::from_text(GLADE).unwrap();
        glade.pieces.push(Piece {
            name: "gate".into(),
            art: "pieces/gate.png".into(),
            size: [8, 16],
            at: [40, 8],
            lane: Some(0),
            distance: 40,
            ..Piece::default()
        });
        let view = crate::place::from_text(
            "format = \"gp-view 1\"\nname = \"flat\"\nkind = \"flat\"\n\n[[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\nup = [0, 1]\n",
        )
        .unwrap();
        let data = glade_data();
        let rooms = [glade, hall];
        let r = Records {
            plan: &plan,
            actors: &[],
            rooms: &rooms,
            behaviours: &[],
            data: Some(&data),
            view: Some(&view),
            layers: &[],
        };
        let art = assemble(Stream::Art, &r).unwrap().unwrap();
        let lines: Vec<&str> = art.lines().collect();
        let at = |l: &str| {
            lines
                .iter()
                .position(|x| *x == l)
                .unwrap_or_else(|| panic!("{l}\n{art}"))
        };
        assert!(at("#+ room level-hall.png") < at("#+ view flat"));
        at("#+ view_cuts level-hall.png");
        at("#+ piece level-glade.png gate pieces/gate.png 8 16 40 8 0 40 under");
        at("#+ piece level-glade2.png gate pieces/gate.png 8 16 40 8 0 40 under");
        assert!(at("stage 4 10 20 30 40 50 60") < at("stage_piece hut pieces/glade/hut.png 40 30"));
        at("#+ room level-glade.png level-glade2.png sets=moss");
        let rules = ArtRules::read(&art).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.rooms.len(), 3);
        assert_eq!(
            rules.depth.replaced(),
            ["level-glade.png", "level-glade2.png"]
        );
    }
}

#[cfg(test)]
mod tests_306 {
    use super::*;
    use crate::actor::PictureFrom;
    use crate::build::{self, Chunk, Plan, Records, Stream};

    /// A made-up pond, its pieces laid by cells, each with a note, and a
    /// piece made from a pose's picture record.
    const POND: &str = r#"format = "gp-room 2"
name = "pond"
note = "The pond, under a grey sky."
placed = true

[[piece]]
name = "water"
art = "pieces/pond/water.png"
size = [8, 8]
cells = "wet"
picture = "B01"
note = "Ripples, two pixels deep."

[[piece]]
name = "reed"
art = "pieces/pond/reed.png"
size = [8, 8]
cells = "dry"
picture = "B01"
note = "Reeds where the bank is dry."

[[piece]]
name = "stone"
art = "pieces/pond/stone.png"
size = [8, 8]
cells = "dry"
lay = "at"
at = [1, 0]
picture = "stone"
"#;

    fn pond_data() -> Data {
        crate::data::from_text(
            "format = \"gp-data 1\"\nset = \"mosshop\"\n\n\
             [[room]]\nname = \"pond\"\nscreen = \"level-pond.png\"\nsets = [\"moss\"]\n\n\
             [[room.cells]]\nname = \"wet\"\ntiles = [\"0x01\"]\n\n\
             [[room.cells]]\nname = \"dry\"\ntiles = [\"0x02\"]\n\n\
             [[room]]\nname = \"pond\"\nscreen = \"level-pond.png\"\nscreens = [\"level-pond2.png\"]\nsets = [\"moss2\"]\n\n\
             [[room.cells]]\nname = \"wet\"\ntiles = [\"0x11\"]\n\n\
             [[room.cells]]\nname = \"dry\"\ntiles = [\"0x12\"]\n",
        )
        .unwrap()
    }

    fn pond() -> Room {
        let mut r = crate::room::from_text(POND).unwrap();
        r.pieces[0].from = Some(PictureFrom::Cell {
            sheet: "sheet-02".into(),
        });
        r.pieces[1].from = r.pieces[0].from.clone();
        r.pieces[2].from = Some(PictureFrom::Whole);
        r
    }

    /// GitHub issue 306, item 5: the room's note is above its first block
    /// of pieces laid by cells, and each laid piece's note above its lines
    /// in the first block that lays it.
    #[test]
    fn notes_of_pieces_laid_by_cells_are_above_their_lines() {
        let before = ["stage 2 0 0 0 0 0 0".to_owned()];
        let (lines, problems) = cell_lines(&[pond()], &pond_data(), &before);
        assert!(problems.is_empty(), "{problems:?}");
        let text = lines.join("\n");
        let want_head = "# The pond, under a grey sky.\n#+ room level-pond.png sets=moss\n";
        // The pieces' stage pictures first, then the first block.
        assert!(text.contains(&format!("16 16\n{want_head}")), "{text}");
        // Each note once, in the first block, right above its piece.
        for (note, line) in [
            ("# Ripples, two pixels deep.", "#+ room_fill wet water"),
            ("# Reeds where the bank is dry.", "#+ room_fill dry reed"),
        ] {
            assert_eq!(text.matches(note).count(), 1, "{text}");
            assert!(text.contains(&format!("{note}\n{line}")), "{text}");
        }
        // The lines the painter reads are as without notes.
        let mut bare = pond();
        bare.note = None;
        bare.pieces.iter_mut().for_each(|p| p.note = None);
        let (plain, _) = cell_lines(&[bare], &pond_data(), &before);
        let rules: Vec<&String> = lines.iter().filter(|l| !l.starts_with("# ")).collect();
        assert_eq!(rules, plain.iter().collect::<Vec<_>>());
    }

    /// GitHub issue 306, item 4: a piece's picture record is its made-from
    /// fact, as a pose's is, and a `placed` room says `placed` for each of
    /// its screens once.
    #[test]
    fn a_piece_s_picture_and_a_placed_room_are_made_from_facts() {
        let (lines, problems) = made_from_lines(&pond(), Some(&pond_data()));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            lines,
            [
                "cell sheet-02 B01 water reed",
                "placed stone",
                "placed level-pond.png",
                "placed level-pond2.png",
            ]
        );
        // A picture record the theme has not got is a problem.
        let mut r = pond();
        r.pieces[2].from = None;
        let (_, problems) = made_from_lines(&r, Some(&pond_data()));
        assert!(problems[0].contains("stone"), "{problems:?}");
        // The record reads back the same.
        let text = crate::room::to_text(&pond()).unwrap();
        let mut back = crate::room::from_text(&text).unwrap();
        back.pieces.iter_mut().for_each(|p| p.from = None);
        let mut want = pond();
        want.pieces.iter_mut().for_each(|p| p.from = None);
        assert_eq!(back, want, "{text}");
    }

    /// The room `stage` and the room `text` at version 2.
    const STAGE: &str = r#"format = "gp-room 2"
name = "stage"
stage = { scale = 4, backdrop = [[40, 30, 60], [20, 16, 30]], note = "The stage: four pixels to a game pixel." }

[[stage_piece]]
name = "brick"
art = "stage/brick.png"
size = [32, 32]
note = "A brick of the wall."
"#;

    const TEXT: &str = r#"format = "gp-room 2"
name = "text"
note = "Moss Hop's letters."

[[part]]
note = "The letters, placed whole."

[[part.text]]
letter = "A"
art = "text/a.png"
size = [8, 8]
placed = true

[[part.text]]
counter = "score"
digit = 0
art = "text/score-0.png"
size = [8, 8]
at = [0, -1]
placed = true

[[part]]

[[part.text]]
center = [8, 22, 3, 3]
note = "The title is centred."

[[part.text]]
say = "start"
words = "PRESS START"

[[part.text]]
off = "lives"
when = "stage == 0"
"#;

    /// GitHub issue 306, item 6: the stage's line is a field of the room
    /// `stage`, and the room `text` has a structured form; each `room`
    /// entry of the build plan places its next part, and the letters
    /// placed whole are made-from facts.
    #[test]
    fn the_stage_and_the_text_rooms_build_their_lines() {
        let rooms = vec![
            crate::room::from_text(STAGE).unwrap(),
            crate::room::from_text(TEXT).unwrap(),
        ];
        for r in &rooms {
            assert_eq!(r.version(), 2);
            let text = crate::room::to_text(r).unwrap();
            assert_eq!(&crate::room::from_text(&text).unwrap(), r, "{text}");
        }
        let plan = Plan {
            art_order: "theme\nroom stage\nroom text\npic hero\nroom text\n".into(),
            made_from_order: "room text\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1".into(),
            }],
            ..Plan::default()
        };
        let made = |s| {
            build::assemble(
                s,
                &Records {
                    plan: &plan,
                    actors: &[],
                    rooms: &rooms,
                    behaviours: &[],
                    data: None,
                    view: None,
                    layers: &[],
                },
            )
        };
        // The plan's `pic hero` entry is no record: name the problem, and
        // build with it gone.
        assert!(made(Stream::Art).is_err());
        let plan = Plan {
            art_order: "theme\nroom stage\nroom text\nroom text\n".into(),
            ..plan
        };
        let made = |s| {
            build::assemble(
                s,
                &Records {
                    plan: &plan,
                    actors: &[],
                    rooms: &rooms,
                    behaviours: &[],
                    data: None,
                    view: None,
                    layers: &[],
                },
            )
            .unwrap()
            .unwrap()
        };
        assert_eq!(
            made(Stream::Art),
            "gp-art 1\n\
             # The stage: four pixels to a game pixel.\n\
             stage 4 40 30 60 20 16 30\n\
             # A brick of the wall.\n\
             stage_piece brick stage/brick.png 32 32\n\
             # Moss Hop's letters.\n\
             # The letters, placed whole.\n\
             pic letter-A text/a.png 8 8 0 0\n\
             pic counter-score-0 text/score-0.png 8 8 0 -1\n\
             # The title is centred.\n\
             #+ text_center 8 22 3 3\n\
             #+ text_say start PRESS START\n\
             #+ counter_off lives when stage == 0\n"
        );
        assert_eq!(made(Stream::MadeFrom), "placed letter-A counter-score-0\n");
        // A line of two kinds is refused.
        let mut bad = rooms[1].clone();
        bad.parts[0].lines[0].say = "start".into();
        assert!(art_chunks(&bad).is_err());
    }
}

#[cfg(test)]
mod tests_307 {
    use super::*;

    /// A made-up room of Moss Hop's: a wall laid by cells that stands in
    /// front of the bodies behind it, and a box of cells with no picture
    /// that stands over every body, as a front box did.
    const YARD: &str = r#"format = "gp-room 2"
name = "yard"
placed = true

[[piece]]
name = "wall"
art = "pieces/yard/wall.png"
size = [8, 8]
cells = "wall"
lane = 1
distance = 40

[[piece]]
name = "door-front"
cells = "door"
lane = 1
distance = 9999
over_actors = true
over_unplaced = true
note = "The doorway's post, over every body there."
"#;

    fn yard_data() -> Data {
        crate::data::from_text(
            "format = \"gp-data 1\"\nset = \"mosshop\"\n\n\
             [[room]]\nname = \"yard\"\nscreen = \"level-yard.png\"\n\
             placed_screens = [\"level-yard-1.png\", \"level-yard-2.png\"]\n\n\
             [[room.cells]]\nname = \"wall\"\ntiles = [\"0x01\"]\n\n\
             [[room.cells]]\nname = \"door\"\ncols = [\"0-5\"]\nrows = [\"4-9\"]\n",
        )
        .unwrap()
    }

    /// GitHub issue 307, item 4: a piece laid by cells with a lane makes a
    /// `#+ room_place` line after its own, and a piece with no picture
    /// makes that line alone. The painter reads every line.
    #[test]
    fn a_piece_laid_by_cells_with_a_lane_stands_its_cells_at_a_place() {
        let r = crate::room::from_text(YARD).unwrap();
        assert!(r.problems().is_empty(), "{:?}", r.problems());
        let text = crate::room::to_text(&r).unwrap();
        assert_eq!(crate::room::from_text(&text).unwrap(), r, "{text}");
        assert!(!text.contains("art = \"\""), "{text}");
        let before = ["stage 2 0 0 0 0 0 0".to_owned()];
        let (lines, problems) = cell_lines(std::slice::from_ref(&r), &yard_data(), &before);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            lines,
            [
                "stage_piece wall pieces/yard/wall.png 16 16",
                "#+ room level-yard.png",
                "#+ room_cells wall tile=0x01",
                "#+ room_cells door col=0-5 row=4-9",
                "#+ room_fill wall wall",
                "#+ room_place wall 1 40 under",
                "# The doorway's post, over every body there.",
                "#+ room_place door 1 9999 over unplaced",
            ]
        );
        let rules = gp_present::art::ArtRules::read(&format!(
            "gp-art 1\n{}\n{}\n",
            before[0],
            lines.join("\n")
        ))
        .unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.rooms[0].stands.len(), 2);
        // A piece with no picture lays nothing and needs a lane.
        let mut bad = r.clone();
        bad.pieces[1].lane = None;
        bad.pieces[1].distance = 0;
        bad.pieces[1].over_actors = false;
        bad.pieces[1].over_unplaced = false;
        assert!(bad.problems().join(" ").contains("takes a `lane`"));
        let mut bad = r.clone();
        bad.pieces[1].lay = Some(Lay::Box);
        assert!(bad.problems().join(" ").contains("lays nothing"));
    }

    /// GitHub issue 307, item 3: a `placed` room writes the pictures its
    /// listing places whole on screens of their own after its screens, and
    /// they are not on its `#+ room` line.
    #[test]
    fn a_placed_room_names_its_own_screens_on_its_fact() {
        let r = crate::room::from_text(YARD).unwrap();
        let (lines, problems) = made_from_lines(&r, Some(&yard_data()));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            lines,
            ["placed level-yard.png level-yard-1.png level-yard-2.png"]
        );
        let text = crate::data::to_text(&yard_data()).unwrap();
        assert_eq!(crate::data::from_text(&text).unwrap(), yard_data());
    }

    /// GitHub issue 307, item 2: a counter's tile with no digit is a text
    /// line of its own, and its `placed` fact names it.
    #[test]
    fn a_counter_s_tile_with_no_digit_builds_its_line() {
        let r = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"text\"\n\n[[part]]\n\n[[part.text]]\n\
             counter = \"lives\"\nart = \"text/life.png\"\nsize = [16, 16]\nplaced = true\n\n\
             [[part.text]]\ncounter = \"lives\"\ndigit = 1\nart = \"text/one.png\"\nsize = [8, 8]\n",
        )
        .unwrap();
        assert_eq!(
            art_chunks(&r).unwrap(),
            [vec![
                "pic counter-lives text/life.png 16 16 0 0".to_owned(),
                "pic counter-lives-1 text/one.png 8 8 0 0".to_owned(),
            ]]
        );
        assert_eq!(made_from_lines(&r, None).0, ["placed counter-lives"]);
        // A digit with no counter is refused.
        let mut bad = r.clone();
        bad.parts[0].lines[0].counter.clear();
        bad.parts[0].lines[0].digit = Some(2);
        assert!(art_chunks(&bad).is_err());
    }
}
