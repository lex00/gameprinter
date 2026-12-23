//! Things sorted by the foot's row on the screen, and a piece that spans
//! many rows split between them (GitHub issue 342): what a radial view
//! ([`crate::place::Radial`]) draws by.
//!
//! A body stands on one row. A counter that runs along a lane, or from one
//! lane to the next, stands on a line of them: a body can be behind its near
//! end and in front of its far end at once, and then no one place in the
//! order is right. Such a piece says the line it stands on (`#+ piece_base`),
//! and is cut where that line crosses the row of a thing it overlaps. Each
//! part is then wholly in front of that thing or behind it.
//!
//! - A line that runs more across the window than down it is cut by columns.
//!   One that runs more down it is cut by rows, as far up as the piece is
//!   tall: what of it shows there stands that much lower.
//! - The parts are one draw with a clip each, at whole game pixels, so both
//!   painters put down the piece's own pixels, each once.
//! - Only what overlaps on the screen is put in an order, by pairs. Where
//!   three are each in front of the next, all round, the one whose foot is
//!   highest is drawn first.

use super::{ART_SUB, ArtDraw};
use crate::place::{ONE, Radial, Thing, round, tie};

/// The line a piece stands on, on the window in sixteenths, and how tall the
/// piece is over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Line {
    pub ends: [Point2; 2],
    pub tall: i64,
}

/// A thing of a frame, with its draws and the line it stands on when that is
/// not one point.
pub(super) struct Stood {
    pub thing: Thing,
    pub draws: Vec<ArtDraw>,
    pub line: Option<Line>,
}

/// A row in the unit things are sorted in: [`ONE`]ths of a game pixel.
const ROW: i64 = ONE / ART_SUB;

type Box4 = [i64; 4];
pub(super) type Point2 = [i64; 2];

/// Over every tie at one row: a part of a line that slants stands past the
/// row it starts on, so it is in front of what stands on that one.
const PAST: u8 = 3;

/// A thing, or a part of a piece, as it is sorted.
struct Part {
    of: usize,
    /// The rows it stands on.
    rows: [i64; 2],
    tie: u8,
    /// The part of its line, the lower row first.
    line: Option<[Point2; 2]>,
    clip: Option<Box4>,
    /// What it covers.
    covers: Box4,
}

fn overlap(a: Box4, b: Box4) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn meet(a: Box4, b: Box4) -> Box4 {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// The box round a thing's draws, each cut to its clip.
fn covers(draws: &[ArtDraw]) -> Box4 {
    let one = |d: &ArtDraw| {
        let b = d.bounds();
        d.clip
            .map_or(b, |[x, y, w, h]| meet(b, [x, y, x + w, y + h]))
    };
    draws
        .iter()
        .map(one)
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .unwrap_or_default()
}

/// A box in whole game pixels round `b`, and one more each way for an edge
/// the painters smooth.
fn outward(b: Box4) -> Box4 {
    let out = |v: i64, by: i64| (v.div_euclid(ART_SUB) + by) * ART_SUB;
    [out(b[0], -1), out(b[1], -1), out(b[2], 2), out(b[3], 2)]
}

/// The row of the line `a` to `b` in the column `x`, its ends' past them.
fn row_at([a, b]: [Point2; 2], x: i64) -> i64 {
    let (l, r) = if a[0] <= b[0] { (a, b) } else { (b, a) };
    if x <= l[0] {
        l[1] * ROW
    } else if x >= r[0] {
        r[1] * ROW
    } else {
        l[1] * ROW + round((r[1] - l[1]) * ROW * (x - l[0]), r[0] - l[0])
    }
}

/// Cuts the piece `of` at the rows `cuts`, each inside its line's and in
/// order.
fn cut(of: usize, line: Line, covers: Box4, cuts: &[i64]) -> Vec<Part> {
    let [mut a, mut b] = line.ends;
    if a[1] > b[1] {
        (a, b) = (b, a);
    }
    let across = (b[0] - a[0]).abs() >= b[1] - a[1];
    let k = usize::from(!across);
    // Which way the box is gone through as the rows go down.
    let back = across && b[0] < a[0];
    // Where the line is at a row, and where the piece is cut for it.
    let at = |row: i64| {
        let y = round(row, ROW);
        [a[0] + round((b[0] - a[0]) * (y - a[1]), b[1] - a[1]), y]
    };
    let edge = |p: Point2| {
        let v = if across { p[0] } else { p[1] - line.tall };
        round(v, ART_SUB) * ART_SUB
    };
    let mut out = Vec::new();
    let (mut from, mut row) = (a, a[1] * ROW);
    let mut done = if back { covers[2] } else { covers[k] };
    for to in cuts.iter().map(|r| Some(*r)).chain([None]) {
        let end = to.map_or(b, at);
        let limit = match (to, back) {
            (Some(_), _) => edge(end).clamp(covers[k], covers[k + 2]),
            (None, true) => covers[k],
            (None, false) => covers[k + 2],
        };
        let mut part = covers;
        (part[k], part[k + 2]) = (done.min(limit), done.max(limit));
        let last = to.unwrap_or(b[1] * ROW);
        if part[k] < part[k + 2] {
            out.push(Part {
                of,
                rows: [row, last],
                tie: PAST,
                line: Some([from, end]),
                clip: (!cuts.is_empty()).then_some(part),
                covers: part,
            });
        }
        (from, row, done) = (end, last, limit);
    }
    out
}

/// Whether `a` is behind `b`, two that overlap.
fn behind(a: &Part, b: &Part) -> bool {
    let key = |p: &Part| (p.rows[0], p.tie, p.of);
    let point = |p: &Part| p.rows[0] == p.rows[1];
    match (point(a), point(b)) {
        (true, true) => key(a) < key(b),
        // A thing on a cut is behind the part past it.
        (true, false) => {
            a.rows[0] < b.rows[0] || a.rows[0] == b.rows[0] && (a.tie, a.of) < (b.tie, b.of)
        }
        (false, true) => !behind(b, a),
        (false, false) => {
            if a.rows[1] <= b.rows[0] || b.rows[1] <= a.rows[0] {
                return a.rows[0] < b.rows[0];
            }
            // Two lines over the same rows: by a column both are in.
            let side = |p: &Part| {
                let [s, t] = p.line.unwrap_or_default();
                (s[0].min(t[0]), s[0].max(t[0]))
            };
            let ((a0, a1), (b0, b1)) = (side(a), side(b));
            let (l, r) = (a0.max(b0), a1.min(b1));
            let row = |p: &Part| match p.line {
                Some(line) if l <= r && line[0][0] != line[1][0] => row_at(line, (l + r) / 2),
                _ => (p.rows[0] + p.rows[1]) / 2,
            };
            (row(a), key(a)) < (row(b), key(b))
        }
    }
}

/// The draws of a frame's things back to front. `room` is the room's top
/// left in the window, in game pixels. A thing on a lane the view has not
/// got is not drawn: it has no place.
pub(super) fn sort(view: &Radial, room: [i64; 2], things: Vec<Stood>) -> Vec<ArtDraw> {
    let mut out = Vec::new();
    let mut stood: Vec<(usize, i64, Box4)> = Vec::new();
    let mut walls = Vec::new();
    for (i, t) in things.iter().enumerate() {
        let Some(lane) = t.thing.lane else {
            walls.push((tie(&t.thing), i));
            continue;
        };
        let row = match &t.line {
            // One that stands on a level line stands on one row.
            Some(l) => l.ends[0][1].min(l.ends[1][1]) * ROW,
            None => match view.foot_row(crate::place::At {
                lane,
                distance: t.thing.distance,
                ..Default::default()
            }) {
                Ok(row) => row + room[1] * ONE,
                Err(_) => continue,
            },
        };
        stood.push((i, row, covers(&t.draws)));
    }
    // What stands behind every lane, first.
    walls.sort_unstable();
    for (_, i) in walls {
        out.extend(things[i].draws.iter().cloned());
    }
    let mut parts: Vec<Part> = Vec::new();
    for &(i, row, all) in &stood {
        let t = &things[i];
        let line = t.line.filter(|l| l.ends[0][1] != l.ends[1][1]);
        let Some(line) = line else {
            parts.push(Part {
                of: i,
                rows: [row, row],
                tie: tie(&t.thing),
                line: None,
                clip: None,
                covers: all,
            });
            continue;
        };
        let all = outward(all);
        let low = line.ends[0][1].max(line.ends[1][1]) * ROW;
        let mut cuts: Vec<i64> = stood
            .iter()
            .filter(|(j, r, b)| *j != i && (row + 1..low).contains(r) && overlap(all, *b))
            .map(|(_, r, _)| *r)
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        parts.extend(cut(i, line, all, &cuts));
    }
    let n = parts.len();
    let mut over: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut under = vec![0usize; n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&parts[i], &parts[j]);
            if a.of == b.of || !overlap(a.covers, b.covers) {
                continue;
            }
            let (far, near) = if behind(a, b) { (i, j) } else { (j, i) };
            over[far].push(near);
            under[near] += 1;
        }
    }
    let mut left: Vec<usize> = (0..n).collect();
    left.sort_by_key(|&i| (parts[i].rows[0], parts[i].tie, parts[i].of, i));
    while !left.is_empty() {
        let k = left.iter().position(|&i| under[i] == 0).unwrap_or(0);
        let i = left.remove(k);
        for &j in &over[i] {
            under[j] = under[j].saturating_sub(1);
        }
        let p = &parts[i];
        for d in &things[p.of].draws {
            let mut d = d.clone();
            if let Some([x0, y0, x1, y1]) = p.clip {
                let had = d
                    .clip
                    .map_or([x0, y0, x1, y1], |[x, y, w, h]| [x, y, x + w, y + h]);
                let c = meet(had, [x0, y0, x1, y1]);
                d.clip = Some([c[0], c[1], (c[2] - c[0]).max(0), (c[3] - c[1]).max(0)]);
            }
            out.push(d);
        }
    }
    out
}

#[cfg(test)]
#[path = "spans_tests.rs"]
mod tests;
