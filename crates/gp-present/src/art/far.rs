//! Far layers (GitHub issue 338): a picture whose place reads the level's
//! camera at a rate of its own, so it slides slower than the level (hills
//! behind it) or faster (leaves in front of it).
//!
//! `#+ far_layer SCREEN NAME ART W H X Y ALONG ACROSS REPEAT STAND`: the
//! picture `ART`, `W` by `H` game pixels, on the screen picture `SCREEN`
//! (`-`: every screen). `X Y` is where its top left is with the camera at
//! the level's top left. `ALONG` and `ACROSS` are its rates left to right
//! and up and down, in 1024ths of the level's: 1024 moves with the level, 0
//! never moves. `REPEAT` is `none`, `along`, `across` or `both`: the ways
//! copies of it go on from edge to edge of the window. `STAND` is where it
//! is in depth: `behind` the level, `over` the level and behind the bodies,
//! in `front` of the bodies, or `lane LANE DISTANCE`, sorted with what
//! stands on the lanes of the theme's view ([`super::depth`]).
//!
//! With `turn HEADING PITCH` after `STAND` it slides with the theme's camera
//! too (`#+ view camera`; GitHub issue 326): a band of hills at the horizon.
//! The two are rates in 1024ths of the horizon's own, so with 1024 and 1024
//! it stays on the ground's far edge: it goes left as the camera turns right,
//! up and down as the horizon does, and it is turned about the point straight
//! ahead when the camera leans. `X Y` is then its place with the camera level
//! at heading 0. A layer that repeats along comes round with no seam: a whole
//! turn is a whole number of its copies, the nearest to what the rate says.
//! One that does not is once in a turn, as the sun is. Standing `over`, it is
//! over the planes the camera sees too, a sky of clouds and the ground, and
//! behind every thing; `behind`, it is behind them.
//!
//! `#+ sky SCREEN [X Y W H]` says where the level picture `SCREEN` (`-`: every
//! level's) is sky (GitHub issue 359): the box, in game pixels from the
//! level's top left, or with none the whole level. There each pixel of the
//! level's clear colour is clear, so a layer `behind` the level shows
//! ([`super::Art::skies`]). What else a cell holds, a bush or a coin, stays.
//!
//! With `drift ALONG ACROSS` last it moves by itself too (GitHub issue 499):
//! that many 1024ths of a game pixel each game frame, left to right and down
//! (less than 0: the other way), by the painter's own clock. One that repeats
//! comes round with no end. Its place is then a sixteenth of a game pixel,
//! so its copies' seam can fall inside a pixel of the canvas: a picture that
//! drifts and repeats is clear or soft at its sides.
//!
//! Its place is a whole game pixel, rounded towards the level's top left,
//! so both painters put its pixels, and the seams of its copies, on the
//! same pixels of the canvas. Leaning, a copy that repeats is a game pixel
//! wider, so nothing shows between two.

use super::depth::{Depth, DepthRules};
use super::{ART_SUB, ArtDraw, Src};
use crate::place::{Camera, FINE, ONE, Placing, SUB, round};

/// The most a rate is: four times the level's.
pub const MOST_RATE: i64 = 4 * ONE;
/// The least a side that repeats is, in game pixels, so a frame holds no
/// more copies than it can paint.
pub const LEAST_REPEAT: i64 = 8;
/// The most a side, and a place, is.
const MOST_SIDE: i64 = 4096;
const MOST_AT: i64 = 1 << 20;

/// Where a far layer is in depth.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stand {
    /// Behind the level and every body: seen where the level's picture is
    /// clear.
    #[default]
    Behind,
    /// Over the level, behind the bodies that are not behind it.
    Over,
    /// Over the bodies, under the game's words and its HUD's sprites.
    Front,
    /// On a lane of the theme's view, sorted with the bodies and pieces.
    Lane { lane: i64, distance: i64 },
}

/// `#+ far_layer`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FarRule {
    /// The screen picture it is on. None: every screen.
    pub screen: Option<String>,
    pub name: String,
    pub art: String,
    pub size: [i64; 2],
    /// Its top left with the camera at the level's top left.
    pub at: [i64; 2],
    /// Its rates left to right and up and down, in 1024ths of the level's.
    pub rate: [i64; 2],
    /// Whether copies of it go on left to right, and up and down.
    pub repeat: [bool; 2],
    pub stand: Stand,
    /// Its rates against the camera's heading and pitch, in 1024ths of the
    /// horizon's. None: it does not read them.
    pub turn: Option<[i64; 2]>,
    /// How far it moves by itself each game frame, left to right and down,
    /// in 1024ths of a game pixel. None: it does not.
    pub drift: Option<[i64; 2]>,
}

/// `#+ sky`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkyRule {
    /// The level picture it is of. None: every level's.
    pub screen: Option<String>,
    /// The box that is sky, `[x, y, w, h]` in game pixels. None: all of it.
    pub bounds: Option<[i64; 4]>,
}

impl SkyRule {
    /// Reads the words after `sky`.
    pub(super) fn read(w: &[&str]) -> Result<Self, ()> {
        let [screen, bounds @ ..] = w else {
            return Err(());
        };
        let bounds = match bounds {
            [] => None,
            [x, y, w, h] => {
                let mut b = [0; 4];
                for (to, w) in b.iter_mut().zip([x, y, w, h]) {
                    *to = w.parse().map_err(|_| ())?;
                }
                Some(b)
            }
            _ => return Err(()),
        };
        let r = SkyRule {
            screen: (*screen != "-").then(|| (*screen).to_owned()),
            bounds,
        };
        r.problem().map_or(Ok(r), |_| Err(()))
    }

    /// The words of its line after `sky`.
    #[must_use]
    pub fn words(&self) -> String {
        let bounds = self
            .bounds
            .map_or_else(String::new, |[x, y, w, h]| format!(" {x} {y} {w} {h}"));
        format!("{}{bounds}", self.screen.as_deref().unwrap_or("-"))
    }

    /// What is wrong with its box.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        let [x, y, w, h] = self.bounds?;
        ([x, y].iter().any(|n| !(0..=MOST_AT).contains(n))
            || [w, h].iter().any(|n| !(1..=MOST_AT).contains(n)))
        .then(|| {
            format!(
                "the box {x} {y} {w} {h} is not in a level: X and Y are 0 or more, and W and H 1 or more, to {MOST_AT}"
            )
        })
    }
}

/// Where a level's picture is sky: what [`super::Art::skies`] gives a
/// painter, which clears the picture once ([`Sky::clear`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sky {
    /// The level's picture, by the presentation's number.
    pub pic: u32,
    /// The colour the level has where nothing is drawn.
    pub color: [u8; 3],
    /// The boxes that are sky, in the picture's pixels, each inside it.
    pub boxes: Vec<[usize; 4]>,
}

impl Sky {
    /// Makes the sky's pixels clear in the level's picture, `wide` pixels a
    /// row, and says how many. The page has the same (`clearSky`,
    /// scripts/web/page/art-depth.js).
    pub fn clear(&self, px: &mut [[u8; 4]], wide: usize) -> usize {
        let mut n = 0;
        for &[x, y, w, h] in &self.boxes {
            for row in px.chunks_mut(wide.max(1)).skip(y).take(h) {
                for p in row.iter_mut().skip(x).take(w) {
                    if p[3] != 0 && p[..3] == self.color {
                        *p = [0; 4];
                        n += 1;
                    }
                }
            }
        }
        n
    }
}

impl super::Art {
    /// Where the levels' own pictures are sky, each level's once. A level
    /// the look draws itself (a `pic` line, a stage) has none: its picture
    /// is not the build's.
    #[must_use]
    pub fn skies(&self, p: &crate::Present) -> Vec<Sky> {
        let mut out: Vec<Sky> = Vec::new();
        for l in &p.levels {
            let Some((pic, x)) = l
                .picture
                .and_then(|n| Some((n, p.pictures.get(n as usize)?)))
            else {
                continue;
            };
            let staged =
                (self.rules.stage.iter()).any(|s| s.levels.iter().any(|s| s.level == x.file));
            if staged || self.draws(pic) || out.iter().any(|s| s.pic == pic) {
                continue;
            }
            let size = x.size.map(i64::from);
            let boxes: Vec<[usize; 4]> = (self.rules.depth.skies.iter())
                .filter(|r| r.screen.as_ref().is_none_or(|s| *s == x.file))
                .filter_map(|r| {
                    let [x, y, w, h] = r.bounds.unwrap_or([0, 0, size[0], size[1]]);
                    let (w, h) = (w.min(size[0] - x), h.min(size[1] - y));
                    (w > 0 && h > 0).then_some([x, y, w, h].map(|n| n as usize))
                })
                .collect();
            if !boxes.is_empty() {
                out.push(Sky {
                    pic,
                    color: l.clear,
                    boxes,
                });
            }
        }
        out
    }
}

/// The ways a layer repeats, as its line and its record say them.
pub const REPEATS: [(&str, [bool; 2]); 4] = [
    ("none", [false, false]),
    ("along", [true, false]),
    ("across", [false, true]),
    ("both", [true, true]),
];

impl FarRule {
    /// Reads the words after `far_layer`.
    pub(super) fn read(w: &[&str]) -> Result<Self, ()> {
        let [
            screen,
            name,
            art,
            pw,
            ph,
            x,
            y,
            along,
            across,
            repeat,
            stand @ ..,
        ] = w
        else {
            return Err(());
        };
        let int = |w: &str| w.parse::<i64>().map_err(|_| ());
        let (stand, drift) = match *stand {
            [ref stand @ .., "drift", along, across] => (stand, Some([int(along)?, int(across)?])),
            ref stand => (stand, None),
        };
        let (stand, turn) = match *stand {
            [ref stand @ .., "turn", heading, pitch] => (stand, Some([int(heading)?, int(pitch)?])),
            ref stand => (stand, None),
        };
        let r = FarRule {
            screen: (*screen != "-").then(|| (*screen).to_owned()),
            name: (*name).to_owned(),
            art: (*art).to_owned(),
            size: [int(pw)?, int(ph)?],
            at: [int(x)?, int(y)?],
            rate: [int(along)?, int(across)?],
            repeat: REPEATS.iter().find(|(n, _)| n == repeat).ok_or(())?.1,
            stand: match stand {
                ["behind"] => Stand::Behind,
                ["over"] => Stand::Over,
                ["front"] => Stand::Front,
                ["lane", lane, distance] => Stand::Lane {
                    lane: int(lane)?,
                    distance: int(distance)?,
                },
                _ => return Err(()),
            },
            turn,
            drift,
        };
        if r.problems().is_empty() {
            Ok(r)
        } else {
            Err(())
        }
    }

    /// The words of its line after `far_layer`.
    #[must_use]
    pub fn words(&self) -> String {
        let repeat = REPEATS
            .iter()
            .find(|(_, r)| *r == self.repeat)
            .map_or("none", |x| x.0);
        let stand = match self.stand {
            Stand::Behind => "behind".to_owned(),
            Stand::Over => "over".to_owned(),
            Stand::Front => "front".to_owned(),
            Stand::Lane { lane, distance } => format!("lane {lane} {distance}"),
        };
        let turn = self
            .turn
            .map_or_else(String::new, |[h, p]| format!(" turn {h} {p}"));
        let drift = self
            .drift
            .map_or_else(String::new, |[a, b]| format!(" drift {a} {b}"));
        format!(
            "{} {} {} {} {} {} {} {} {} {repeat} {stand}{turn}{drift}",
            self.screen.as_deref().unwrap_or("-"),
            self.name,
            self.art,
            self.size[0],
            self.size[1],
            self.at[0],
            self.at[1],
            self.rate[0],
            self.rate[1],
        )
    }

    /// What is wrong with its numbers.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.size.iter().any(|n| !(1..=MOST_SIDE).contains(n)) {
            out.push(format!(
                "size is {} by {}; a side is 1 to {MOST_SIDE} game pixels",
                self.size[0], self.size[1]
            ));
        } else if (0..2).any(|k| self.repeat[k] && self.size[k] < LEAST_REPEAT) {
            out.push(format!(
                "size is {} by {}; a side that repeats is {LEAST_REPEAT} game pixels or more",
                self.size[0], self.size[1]
            ));
        }
        if self.at.iter().any(|n| n.abs() > MOST_AT) {
            out.push(format!("at is more than {MOST_AT} game pixels off"));
        }
        if self.rate.iter().any(|n| !(0..=MOST_RATE).contains(n)) {
            out.push(format!(
                "rate is {} and {}; each is 0 (never moves) to {MOST_RATE}, and {ONE} moves with the level",
                self.rate[0], self.rate[1]
            ));
        }
        if let Some([h, p]) = self.turn
            && [h, p].iter().any(|n| !(0..=MOST_RATE).contains(n))
        {
            out.push(format!(
                "turn is {h} and {p}; each is 0 (never moves) to {MOST_RATE}, and {ONE} moves with the horizon"
            ));
        }
        if let Some([a, b]) = self.drift
            && [a, b].iter().any(|n| n.abs() > MOST_RATE)
        {
            out.push(format!(
                "drift is {a} and {b}; each is {MOST_RATE} or less either way, and {ONE} is a game pixel a frame"
            ));
        }
        out
    }

    /// How far it has moved by itself at `clock`, in [`ART_SUB`]ths of a
    /// game pixel: within one copy each way it repeats.
    fn drifted(&self, clock: u64) -> [i64; 2] {
        let Some(d) = self.drift else {
            return [0, 0];
        };
        [0, 1].map(|k| {
            let gone = (i128::from(clock) * i128::from(d[k]) * i128::from(ART_SUB))
                .div_euclid(i128::from(ONE));
            if self.repeat[k] {
                gone.rem_euclid(i128::from(self.size[k] * ART_SUB)) as i64
            } else {
                gone.clamp(
                    -i128::from(MOST_AT * ART_SUB),
                    i128::from(MOST_AT * ART_SUB),
                ) as i64
            }
        })
    }

    /// Whether it is drawn over a camera's planes: a sky of clouds is a plane,
    /// and the hills at its far edge are over it.
    fn on_planes(&self) -> bool {
        self.turn.is_some() && self.stand == Stand::Over
    }

    /// How far the camera's heading and pitch slide it, left to right and
    /// down, in whole game pixels. `wide` is the window's width.
    fn turned(&self, c: &Camera, wide: i64) -> [i64; 2] {
        let Some([heading, pitch]) = self.turn else {
            return [0, 0];
        };
        // A whole turn at the horizon is 2 pi times the focal length.
        const TAU: i128 = 411_775;
        let (one, fine) = (i128::from(ONE), i128::from(FINE));
        let (rate, side) = (i128::from(heading), i128::from(self.size[0]));
        let mut round_all = i128::from(c.focal) * TAU * rate / (one * fine);
        if self.repeat[0] && rate > 0 {
            round_all = ((round_all + side / 2) / side).max(1) * side;
        }
        let gone = (i128::from(c.heading.raw().rem_euclid(FINE)) * round_all + fine / 2)
            .div_euclid(fine) as i64;
        let mut x = -gone;
        if !self.repeat[0] && round_all > 0 {
            // Of its places, one a turn, the one nearest the window's middle.
            let all = round_all as i64;
            let mid = self.at[0] + x + self.size[0] / 2 - wide / 2;
            x -= (mid + all / 2).div_euclid(all) * all;
        }
        // Level with the ground's first row when it is on the horizon.
        let level = c.horizon().map_or(0, |y| round(y, SUB)) - c.vanish[1];
        [x, round(level * pitch, ONE)]
    }

    /// Its draws in a window `size` game pixels large whose top left is at
    /// `camera` in the level: the copies that show, a row at a time.
    fn draws(
        &self,
        file: u32,
        view: Option<&Camera>,
        camera: [i64; 2],
        size: [i64; 2],
        clock: u64,
    ) -> Vec<ArtDraw> {
        let u = ART_SUB;
        let gone = self.drifted(clock);
        let view = view.filter(|_| self.turn.is_some());
        let slid = view.map_or([0, 0], |c| self.turned(c, size[0]));
        // What shows: the window, or what it covers turned back.
        let [left, top, wide, high] = view.map_or([0, 0, size[0], size[1]], |c| c.cover(size));
        let (start, end) = ([left, top], [left + wide, top + high]);
        // Each way: where its copies that show start.
        let [xs, ys] = [0, 1].map(|k| {
            // In parts of a game pixel: a drift alone is not a whole one.
            let from =
                (self.at[k] + slid[k] - (camera[k] * self.rate[k]).div_euclid(ONE)) * u + gone[k];
            let (side, start, end) = (self.size[k] * u, start[k] * u, end[k] * u);
            if self.repeat[k] {
                // The one across the window's edge, or at it, is the first.
                let first = (from - start).rem_euclid(side);
                let first = start + if first == 0 { 0 } else { first - side };
                (first..end)
                    .step_by(usize::try_from(side).unwrap_or(1).max(1))
                    .collect()
            } else if from < end && from + side > start {
                vec![from]
            } else {
                Vec::new()
            }
        });
        let [w, h] = self.size;
        ys.iter()
            .flat_map(|&y| xs.iter().map(move |&x| (x, y)))
            .map(|(x, y)| {
                let mut d = ArtDraw::new(Src::Art(file), x, y, w * u, h * u);
                if let Some(c) = view.filter(|c| c.turn() != 0) {
                    let more = self.repeat.map(|r| if r { u } else { 0 });
                    (d.x, d.w) = (d.x - more[0] / 2, d.w + more[0]);
                    (d.y, d.h) = (d.y - more[1] / 2, d.h + more[1]);
                    d.transform = c.lean([d.x, d.y, d.w, d.h]);
                }
                d
            })
            .collect()
    }
}

/// The window the far layers are drawn in: its top left is at `-room` of
/// the level, it is `size` large, and `clock` is the painter's.
#[derive(Debug, Clone, Copy)]
pub(super) struct Window {
    pub room: [i64; 2],
    pub size: [u32; 2],
    pub clock: u64,
}

impl Depth {
    /// The far layers on the screen `level` whose place in depth `stands`
    /// takes, in the order of their lines, each with its draws: the
    /// window's top left is at `(-ox, -oy)` of the level (`room`), and it
    /// is `size` large. `view` is the theme's view as it is this frame.
    pub(super) fn far(
        &self,
        rules: &DepthRules,
        view: Option<&Placing>,
        level: Option<u32>,
        win: Window,
        stands: impl Fn(Stand) -> bool,
    ) -> Vec<(Stand, Vec<ArtDraw>)> {
        let turns = self.turning(view, level);
        self.far_of(rules, turns, level, win, |r| {
            stands(r.stand) && !(turns.is_some() && r.on_planes())
        })
    }

    /// Those over the planes a camera that turns sees.
    pub(super) fn far_on_planes(
        &self,
        rules: &DepthRules,
        view: Option<&Placing>,
        level: Option<u32>,
        win: Window,
    ) -> Vec<(Stand, Vec<ArtDraw>)> {
        let turns = self.turning(view, level);
        self.far_of(rules, turns, level, win, |r| {
            turns.is_some() && r.on_planes()
        })
    }

    /// The camera the far layers slide with, on a level the view places.
    fn turning<'a>(&self, view: Option<&'a Placing>, level: Option<u32>) -> Option<&'a Camera> {
        match view {
            Some(Placing::Camera(c)) if self.places(level) => Some(c),
            _ => None,
        }
    }

    fn far_of(
        &self,
        rules: &DepthRules,
        turns: Option<&Camera>,
        level: Option<u32>,
        win: Window,
        keep: impl Fn(&FarRule) -> bool,
    ) -> Vec<(Stand, Vec<ArtDraw>)> {
        rules
            .far
            .iter()
            .zip(&self.far)
            .filter(|(r, (_, on))| on.shows(level) && keep(r))
            .map(|(r, &(file, _))| {
                let camera = win.room.map(|v| -v);
                let size = win.size.map(i64::from);
                (r.stand, r.draws(file, turns, camera, size, win.clock))
            })
            .filter(|(_, d)| !d.is_empty())
            .collect()
    }
}

/// A changed cell's box over the level with far layers behind it: the clear
/// colour and what of `behind` is in the box, so the cell's picture is over
/// what the level's own cells are, and not over the cell as it was built.
pub(super) fn under_cell(behind: &[ArtDraw], clear: [u8; 3], cell: [i64; 4]) -> Vec<ArtDraw> {
    let [x, y, w, h] = cell;
    let mut out = vec![ArtDraw::new(Src::Fill(clear), x, y, w, h)];
    out.extend(
        behind
            .iter()
            .filter(|d| d.x < x + w && d.x + d.w > x && d.y < y + h && d.y + d.h > y)
            .map(|d| ArtDraw {
                clip: Some(cell),
                ..d.clone()
            }),
    );
    out
}

#[cfg(test)]
#[path = "far_tests.rs"]
mod tests;
