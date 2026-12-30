//! A box of any size from one small picture (GitHub issue 339): its corners
//! kept, its edges and its middle stretched or repeated between them.
//!
//! - `#+ panel NAME ART W H LEFT RIGHT TOP BOTTOM [stretch|repeat]`: a
//!   panel of the theme's by a name of the theme's: its picture, the size
//!   the whole picture has in game pixels, how wide each of its edges is,
//!   and what fills the rest of a larger box (`stretch` when not said).
//! - `#+ panel_on WHAT NAME [pad=LEFT,RIGHT,TOP,BOTTOM] [least=W]`: the
//!   panel drawn under words, as large as they need. WHAT is what a `#+
//!   type` line names ([`What`]), and the one that names it wins, then the
//!   last. `pad` is how far the panel goes past the words on each side, in
//!   game pixels (its edges' widths when not said, so the words lie on its
//!   middle; below 0 it stops short of them), `least` the least width.
//! - `#+ panel_at NAME X Y W H [when COUNTER CMP VALUE...]`: the panel with
//!   no words, at a place and a size of its own (GitHub issue 362): its top
//!   left from the screen's corner and its size, in game pixels, no smaller
//!   than its corners. With `when`, only on the frames every test of the
//!   model's counters holds, as a `#+ when` line tests them.
//! - `#+ bar COUNTER LEAST MOST X Y W H right|left|up|down FULL [EMPTY]
//!   [when COUNTER CMP VALUE...]`: a bar that fills from a counter (GitHub
//!   issue 461): a box at a place of its own as a `panel_at`'s, of which
//!   the part the counter has come from LEAST toward MOST is FULL, from
//!   the left edge on (`right`), the right, the bottom (`up`) or the top,
//!   over EMPTY on the whole box. FULL and EMPTY are each a panel's name
//!   or a colour `RRGGBB`; with no EMPTY the rest is not drawn.
//!
//! [`cuts`] is the one rule a box is laid out by. An arcade room's `#+
//! room_run` is it with a left and a right edge and a middle repeated, each
//! a picture of its own, and its `#+ room_box` is it with no edges
//! ([`super::room`]).
//!
//! Each part is a draw of its own ([`Src::Part`]), nine of them when the
//! middle is stretched, on whole canvas pixels, so no two leave a gap or
//! lie on each other. The words' panel follows the words: under a view that
//! places, it and its corners have the scale the words have.

use super::typeface::{TypeRules, What};
use super::{ART_SUB, Art, ArtDraw, ArtFrame, Holds, Src, Test, tests_of};
use crate::Present;
use crate::font::Font;
use crate::place::{ONE, round};
use crate::words::{Align, Of};

/// A part of a box: which part of the picture it is by column and row (0
/// the left or top edge, 1 the middle, 2 the right or bottom edge), its
/// place, its size, and how much of that is shown (a repeat is cut where
/// the middle ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    pub part: [usize; 2],
    pub at: [i64; 2],
    pub size: [i64; 2],
    pub shown: [i64; 2],
}

/// Two edges in a length: those that don't fit share it by their widths.
#[must_use]
pub fn fit([a, b]: [i64; 2], len: i64) -> [i64; 2] {
    if a + b <= len {
        return [a, b];
    }
    let a = a * len / (a + b);
    [a, len - a]
}

/// One way along a box: `(part, at, size, shown)`, the middle first.
fn along(from: i64, len: i64, edges: [i64; 2], tile: Option<i64>) -> Vec<(usize, i64, i64, i64)> {
    let [a, b] = fit(edges, len);
    let (mut at, end) = (from + a, from + len - b);
    let size = tile.map_or(end - at, |t| t.max(1));
    let mut out = Vec::new();
    while at < end {
        out.push((1, at, size, size.min(end - at)));
        at += size;
    }
    if a > 0 {
        out.push((0, from, a, a));
    }
    if b > 0 {
        out.push((2, end, b, b));
    }
    out
}

/// The parts of the box `[x, y, w, h]` with `edges` (left, right, top,
/// bottom) wide. The middle is stretched over the rest, or repeated every
/// `tile` across and down. A part with no size is left out.
#[must_use]
pub fn cuts([x, y, w, h]: [i64; 4], edges: [i64; 4], tile: [Option<i64>; 2]) -> Vec<Cut> {
    let [l, r, t, b] = edges;
    let across = along(x, w, [l, r], tile[0]);
    let mut out = Vec::new();
    for (row, y, h, sh) in along(y, h, [t, b], tile[1]) {
        for &(col, x, w, sw) in &across {
            out.push(Cut {
                part: [col, row],
                at: [x, y],
                size: [w, h],
                shown: [sw, sh],
            });
        }
    }
    out
}

/// `#+ panel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Panel {
    pub name: String,
    pub art: String,
    /// The whole picture's, in game pixels.
    pub size: [i64; 2],
    /// Left, right, top and bottom, in game pixels.
    pub edges: [i64; 4],
    /// The edges and the middle repeat; else they stretch.
    pub repeat: bool,
}

/// The least a repeated middle is each way, in game pixels.
const LEAST_REPEAT: i64 = 4;
/// The most a panel's picture is each way, and a `pad`, a `least` or a box
/// at a place of its own.
const MOST: i64 = 1024;

impl Panel {
    /// What is left of the picture between its edges.
    #[must_use]
    pub fn middle(&self) -> [i64; 2] {
        let [l, r, t, b] = self.edges;
        [self.size[0] - l - r, self.size[1] - t - b]
    }

    /// What is wrong with it.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let [w, h] = self.size;
        if !(1..=MOST).contains(&w) || !(1..=MOST).contains(&h) {
            out.push(format!("size is {w} by {h}: each is 1 to {MOST}"));
        }
        if self.edges.iter().any(|e| *e < 0) {
            out.push("an edge is under 0".into());
        }
        let [mw, mh] = self.middle();
        let least = if self.repeat { LEAST_REPEAT } else { 1 };
        if mw < least || mh < least {
            out.push(format!(
                "its edges leave a middle of {mw} by {mh} pixels: {}",
                if self.repeat {
                    "one that repeats is 4 at least each way; a smaller one stretches"
                } else {
                    "leave 1 at least each way"
                }
            ));
        }
        out
    }

    /// The `#+ panel` line's words after `panel`.
    #[must_use]
    pub fn words(&self) -> String {
        let [w, h] = self.size;
        let [l, r, t, b] = self.edges;
        let fill = if self.repeat { "repeat" } else { "stretch" };
        format!("{} {} {w} {h} {l} {r} {t} {b} {fill}", self.name, self.art)
    }

    /// The panel over the box `[x, y, w, h]`, in canvas pixels, `k` of them
    /// to a game pixel and the picture at `scale` (1024ths) of its size:
    /// the draws of its parts, of the look's file `art`. A box smaller than
    /// the corners squeezes them.
    #[must_use]
    pub fn draws(&self, b: [i64; 4], k: i64, scale: i64, art: u32) -> Vec<ArtDraw> {
        let px = |v: i64| round(v * k * scale, ONE);
        let middle = self.middle();
        let tile = middle.map(|v| self.repeat.then(|| px(v).max(1)));
        // The picture's columns and rows: where each part starts and its
        // length, in the units of a part.
        let [l, r, t, m] = self.edges;
        let (cols, rows) = (
            [(0, l), (l, middle[0]), (self.size[0] - r, r)],
            [(0, t), (t, middle[1]), (self.size[1] - m, m)],
        );
        cuts(b, self.edges.map(px), tile)
            .into_iter()
            .map(|c| {
                let (x, w) = cols[c.part[0]];
                let (y, h) = rows[c.part[1]];
                // A repeat that is cut shows as much of its part.
                let of = |v: i64, k: usize| round(v * PART * c.shown[k], c.size[k]);
                let src = Src::Part {
                    art,
                    part: [x * PART, y * PART, of(w, 0), of(h, 1)],
                    whole: self.size.map(|v| v * PART),
                };
                let sub = |v: i64| sixteenths(v, k);
                ArtDraw::new(
                    src,
                    sub(c.at[0]),
                    sub(c.at[1]),
                    sub(c.shown[0]),
                    sub(c.shown[1]),
                )
            })
            .collect()
    }
}

/// The parts of a game pixel a [`Src::Part`] is measured in.
pub const PART: i64 = 1024;

/// A whole canvas pixel as the least sixteenth of a game pixel in it, `k`
/// canvas pixels to a game pixel: a painter that rounds down has the pixel
/// again.
pub(super) fn sixteenths(c: i64, k: i64) -> i64 {
    -(-c * ART_SUB).div_euclid(k)
}

/// `#+ panel_on`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelOn {
    pub what: What,
    pub panel: String,
    /// Left, right, top and bottom, in game pixels; its edges' when none.
    pub pad: Option<[i64; 4]>,
    pub least: i64,
}

impl PanelOn {
    /// Reads the line's words after `panel_on`.
    #[must_use]
    pub fn read(w: &[&str]) -> Option<PanelOn> {
        let [what, panel, rest @ ..] = w else {
            return None;
        };
        let mut out = PanelOn {
            what: What::read(what)?,
            panel: (*panel).to_owned(),
            pad: None,
            least: 0,
        };
        for o in rest {
            match o.split_once('=')? {
                ("pad", v) if out.pad.is_none() => {
                    let v: Option<Vec<i64>> = v.split(',').map(|n| n.parse().ok()).collect();
                    let v: [i64; 4] = v?.try_into().ok()?;
                    if v.iter().any(|p| !(-MOST..=MOST).contains(p)) {
                        return None;
                    }
                    out.pad = Some(v);
                }
                ("least", v) if out.least == 0 => {
                    out.least = v.parse().ok().filter(|n| (1..=MOST).contains(n))?;
                }
                _ => return None,
            }
        }
        Some(out)
    }
}

/// `#+ panel_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelAt {
    pub panel: String,
    /// `[x, y, w, h]` from the screen's corner, in game pixels.
    pub bounds: [i64; 4],
    /// The tests that all hold on a frame it is drawn on; none, every frame.
    pub when: Vec<Test>,
}

impl PanelAt {
    /// Reads the line's words after `panel_at`.
    #[must_use]
    pub fn read(w: &[&str]) -> Option<PanelAt> {
        let [panel, x, y, w, h, rest @ ..] = w else {
            return None;
        };
        let n = |s: &str, least: i64| s.parse().ok().filter(|n| (least..=MOST).contains(n));
        Some(PanelAt {
            panel: (*panel).to_owned(),
            bounds: [n(x, -MOST)?, n(y, -MOST)?, n(w, 1)?, n(h, 1)?],
            when: match rest {
                [] => Vec::new(),
                ["when", t @ ..] => tests_of(t).ok()?,
                _ => return None,
            },
        })
    }

    /// Whether the box has room for the panel's corners.
    #[must_use]
    pub fn fits(&self, p: &Panel) -> bool {
        let ([_, _, w, h], [l, r, t, b]) = (self.bounds, p.edges);
        w >= l + r && h >= t + b
    }
}

/// What a part of a bar is drawn with: a panel, by its name, or a colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BarPart {
    Panel(String),
    Color([u8; 3]),
}

/// The way a bar fills: toward the right from its left edge, and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    Right,
    Left,
    Up,
    Down,
}

/// `#+ bar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub counter: String,
    /// The counter's number at which the bar is empty, and full.
    pub least: i64,
    pub most: i64,
    /// `[x, y, w, h]` from the screen's corner, in game pixels.
    pub bounds: [i64; 4],
    pub toward: Toward,
    pub full: BarPart,
    /// None: the part not full is not drawn.
    pub empty: Option<BarPart>,
    /// The tests that all hold on a frame it is drawn on; none, every frame.
    pub when: Vec<Test>,
}

/// The most a bar's LEAST and MOST are from 0.
const MOST_COUNT: i64 = 1 << 31;

impl Bar {
    /// Reads the line's words after `bar`. `panel` says whether a name is
    /// a panel's.
    pub fn read(w: &[&str], panel: impl Fn(&str) -> bool) -> Option<Bar> {
        let [counter, least, most, x, y, bw, bh, toward, full, rest @ ..] = w else {
            return None;
        };
        let n =
            |s: &str, least: i64, most: i64| s.parse().ok().filter(|n| (least..=most).contains(n));
        let part = |s: &str| {
            if panel(s) {
                Some(BarPart::Panel(s.to_owned()))
            } else {
                super::typeface::color(s).ok().map(BarPart::Color)
            }
        };
        let (empty, rest) = match rest {
            [e, rest @ ..] if *e != "when" => (Some(part(e)?), rest),
            rest => (None, rest),
        };
        let bar = Bar {
            counter: (*counter).to_owned(),
            least: n(least, -MOST_COUNT, MOST_COUNT)?,
            most: n(most, -MOST_COUNT, MOST_COUNT)?,
            bounds: [
                n(x, -MOST, MOST)?,
                n(y, -MOST, MOST)?,
                n(bw, 1, MOST)?,
                n(bh, 1, MOST)?,
            ],
            toward: match *toward {
                "right" => Toward::Right,
                "left" => Toward::Left,
                "up" => Toward::Up,
                "down" => Toward::Down,
                _ => return None,
            },
            full: part(full)?,
            empty,
            when: match rest {
                [] => Vec::new(),
                ["when", t @ ..] => tests_of(t).ok()?,
                _ => return None,
            },
        };
        // The counter's name is read as a test's is.
        tests_of(&[counter, "==", "0"]).ok()?;
        (bar.least < bar.most).then_some(bar)
    }

    /// The panels its parts are drawn with, by name.
    pub fn panels(&self) -> impl Iterator<Item = &str> {
        [Some(&self.full), self.empty.as_ref()]
            .into_iter()
            .filter_map(|p| match p? {
                BarPart::Panel(n) => Some(n.as_str()),
                BarPart::Color(_) => None,
            })
    }

    /// How much of `len` is full at the counter's number `v`: none at
    /// `least` or under, all of it at `most` or over, to the nearest.
    #[must_use]
    pub fn filled(&self, v: i64, len: i64) -> i64 {
        let span = i128::from(self.most - self.least);
        let over = i128::from(v.clamp(self.least, self.most) - self.least);
        ((over * i128::from(len) * 2 + span) / (span * 2)) as i64
    }

    /// The box of the full part in the box `b`, `[x, y, w, h]`, at `v`.
    #[must_use]
    pub fn full_box(&self, [x, y, w, h]: [i64; 4], v: i64) -> [i64; 4] {
        match self.toward {
            Toward::Right => [x, y, self.filled(v, w), h],
            Toward::Left => {
                let n = self.filled(v, w);
                [x + w - n, y, n, h]
            }
            Toward::Down => [x, y, w, self.filled(v, h)],
            Toward::Up => {
                let n = self.filled(v, h);
                [x, y + h - n, w, n]
            }
        }
    }
}

/// A theme's panels, what each is drawn under and where one stands alone,
/// and its bars.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelRules {
    pub panels: Vec<Panel>,
    pub on: Vec<PanelOn>,
    pub at: Vec<PanelAt>,
    pub bars: Vec<Bar>,
}

impl PanelRules {
    /// Reads a line's words; false for another line's.
    pub(super) fn line(&mut self, w: &[&str]) -> Result<bool, ()> {
        let n = |s: &str| s.parse::<i64>().map_err(|_| ());
        match w {
            ["panel", name, art, pw, ph, l, r, t, b, fill @ ..] => {
                let p = Panel {
                    name: (*name).to_owned(),
                    art: (*art).to_owned(),
                    size: [n(pw)?, n(ph)?],
                    edges: [n(l)?, n(r)?, n(t)?, n(b)?],
                    repeat: match fill {
                        [] | ["stretch"] => false,
                        ["repeat"] => true,
                        _ => return Err(()),
                    },
                };
                if !super::typeface::word(name)
                    || !super::inside(art)
                    || self.panel(name).is_some()
                    || !p.problems().is_empty()
                {
                    return Err(());
                }
                self.panels.push(p);
            }
            ["panel_on", rest @ ..] => {
                let on = PanelOn::read(rest).ok_or(())?;
                // A panel is named before it is drawn.
                self.panel(&on.panel).ok_or(())?;
                self.on.push(on);
            }
            ["panel_at", rest @ ..] => {
                let at = PanelAt::read(rest).ok_or(())?;
                let n = self.panel(&at.panel).ok_or(())?;
                if !at.fits(&self.panels[n]) {
                    return Err(());
                }
                self.at.push(at);
            }
            ["bar", rest @ ..] => {
                let bar = Bar::read(rest, |n| self.panel(n).is_some()).ok_or(())?;
                // The whole box has room for the corners of what is under.
                if let Some(BarPart::Panel(e)) = &bar.empty {
                    let ([_, _, w, h], [l, r, t, b]) =
                        (bar.bounds, self.panels[self.panel(e).ok_or(())?].edges);
                    if w < l + r || h < t + b {
                        return Err(());
                    }
                }
                self.bars.push(bar);
            }
            ["panel", ..] => return Err(()),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn panel(&self, name: &str) -> Option<usize> {
        self.panels.iter().position(|p| p.name == name)
    }

    /// The line that puts a panel under words of the model.
    #[must_use]
    pub fn rule(&self, p: &Present, of: Of) -> Option<&PanelOn> {
        TypeRules::pick(&self.on, |r| &r.what, p, of)
    }

    /// The panels' art files.
    pub(super) fn files(&self) -> impl Iterator<Item = &str> {
        self.panels.iter().map(|p| p.art.as_str())
    }
}

/// A line of words as it is set: what a panel is laid round.
pub(super) struct Line<'a> {
    pub font: &'a Font,
    pub words: &'a str,
    /// Its point on the baseline, in sixteenths of a game pixel.
    pub at: [i64; 2],
    /// In quarters of a canvas pixel.
    pub size: u32,
    pub align: Align,
    /// Canvas pixels to a game pixel, and the size it has there in 1024ths.
    pub k: i64,
    pub scale: i64,
    pub by: Option<usize>,
}

impl Art {
    /// Draws the panel the look puts under the words `of`, round the line
    /// they are set in. Words that say nothing have none.
    pub(super) fn panel_under(&self, p: &Present, of: Of, line: &Line, out: &mut ArtFrame) {
        let Some(on) = self.rules.panels.rule(p, of) else {
            return;
        };
        let Some(n) = self.rules.panels.panel(&on.panel) else {
            return;
        };
        if line.words.is_empty() {
            return;
        }
        let panel = &self.rules.panels.panels[n];
        let k = line.k;
        // In 64ths of a canvas pixel until the box is whole: a game pixel at
        // the words' scale is so many.
        let game = |v: i64| round(v * k * 64 * line.scale, ONE);
        let whole = |v: i64| round(v, 64);
        let [left, right, top, bottom] = on.pad.unwrap_or(panel.edges).map(game);
        let wide = line.font.line(line.words, line.size, |_| 0).0;
        let [up, down] = line.font.tall(line.size);
        let [cl, cr, ct, cb] = panel.edges.map(game);
        // Never under its corners, nor under the least width asked for: what
        // is over goes where the words would grow.
        let w = (wide + left + right).max(game(on.least)).max(cl + cr);
        let h = (up + down + top + bottom).max(ct + cb);
        let (more_w, more_h) = (w - (wide + left + right), h - (up + down + top + bottom));
        let x = line.at[0] * k * 4
            - left
            - match line.align {
                Align::Left => 0,
                Align::Center => (wide + more_w) / 2,
                Align::Right => wide + more_w,
            };
        let y = round(line.at[1] * k, ART_SUB) * 64 - up - top - more_h / 2;
        let b = [x, y, w, h].map(whole);
        let window = out.size.map(|v| i64::from(v) * ART_SUB);
        for mut d in panel.draws(b, k, line.scale, self.panel_files[n]) {
            // What is past the window's edge is left out, as letters are.
            if !within(&d, window) {
                continue;
            }
            d.by = line.by;
            out.draws.push(d);
        }
    }

    /// Draws the panels at places of their own, in the order of their
    /// lines, then the bars in theirs. `corner` is the screen's in the window, in game pixels.
    pub(super) fn panels_at(&self, corner: [i64; 2], holds: Holds, out: &mut ArtFrame) {
        let k = self.canvas_scale();
        let window = out.size.map(|v| i64::from(v) * ART_SUB);
        for at in &self.rules.panels.at {
            let Some(n) = self.rules.panels.panel(&at.panel) else {
                continue;
            };
            if !at.when.iter().all(|(c, cmp, v)| holds(c, cmp, *v)) {
                continue;
            }
            let [x, y, w, h] = at.bounds;
            let b = [x + corner[0], y + corner[1], w, h].map(|v| v * k);
            let draws = self.rules.panels.panels[n].draws(b, k, ONE, self.panel_files[n]);
            out.draws
                .extend(draws.into_iter().filter(|d| within(d, window)));
        }
        for bar in &self.rules.panels.bars {
            if !bar.when.iter().all(|(c, cmp, v)| holds(c, cmp, *v)) {
                continue;
            }
            let [x, y, w, h] = bar.bounds;
            let b = [x + corner[0], y + corner[1], w, h].map(|v| v * k);
            // A counter the model hasn't got leaves it empty.
            let v = super::depth::counter(&bar.counter, holds).unwrap_or(bar.least);
            let parts = [
                (bar.empty.as_ref(), b),
                (Some(&bar.full), bar.full_box(b, v)),
            ];
            for (part, b) in parts {
                if b[2] <= 0 || b[3] <= 0 {
                    continue;
                }
                let draws = match part {
                    None => continue,
                    Some(BarPart::Color(c)) => {
                        let [x, y, w, h] = b.map(|v| sixteenths(v, k));
                        vec![ArtDraw::new(Src::Fill(*c), x, y, w, h)]
                    }
                    Some(BarPart::Panel(name)) => {
                        let Some(n) = self.rules.panels.panel(name) else {
                            continue;
                        };
                        self.rules.panels.panels[n].draws(b, k, ONE, self.panel_files[n])
                    }
                };
                out.draws
                    .extend(draws.into_iter().filter(|d| within(d, window)));
            }
        }
    }
}

/// Whether any of a draw is in the window, `[w, h]` in its units.
fn within(d: &ArtDraw, window: [i64; 2]) -> bool {
    d.x + d.w > 0 && d.y + d.h > 0 && d.x < window[0] && d.y < window[1]
}

#[cfg(test)]
mod tests;
