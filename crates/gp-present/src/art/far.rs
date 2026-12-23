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
//! Its place is a whole game pixel, rounded towards the level's top left,
//! so both painters put its pixels, and the seams of its copies, on the
//! same pixels of the canvas.

use super::depth::{Depth, DepthRules};
use super::{ART_SUB, ArtDraw, Src};
use crate::place::ONE;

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
        format!(
            "{} {} {} {} {} {} {} {} {} {repeat} {stand}",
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
        out
    }

    /// Its draws in a window `size` game pixels large whose top left is at
    /// `camera` in the level: the copies that show, a row at a time.
    fn draws(&self, file: u32, camera: [i64; 2], size: [i64; 2]) -> Vec<ArtDraw> {
        let u = ART_SUB;
        // Each way: where its copies that show start.
        let [xs, ys] = [0, 1].map(|k| {
            let from = self.at[k] - (camera[k] * self.rate[k]).div_euclid(ONE);
            let side = self.size[k];
            if self.repeat[k] {
                // The one across the window's edge, or at it, is the first.
                let first = from.rem_euclid(side);
                let first = if first == 0 { 0 } else { first - side };
                (first..size[k])
                    .step_by(usize::try_from(side).unwrap_or(1).max(1))
                    .collect()
            } else if from < size[k] && from + side > 0 {
                vec![from]
            } else {
                Vec::new()
            }
        });
        let [w, h] = self.size;
        ys.iter()
            .flat_map(|&y| xs.iter().map(move |&x| (x, y)))
            .map(|(x, y)| ArtDraw::new(Src::Art(file), x * u, y * u, w * u, h * u))
            .collect()
    }
}

impl Depth {
    /// The far layers on the screen `level` whose place in depth `stands`
    /// takes, in the order of their lines, each with its draws: the
    /// window's top left is at `(-ox, -oy)` of the level (`room`), and it
    /// is `size` large.
    pub(super) fn far(
        &self,
        rules: &DepthRules,
        level: Option<u32>,
        room: [i64; 2],
        size: [u32; 2],
        stands: impl Fn(Stand) -> bool,
    ) -> Vec<(Stand, Vec<ArtDraw>)> {
        rules
            .far
            .iter()
            .zip(&self.far)
            .filter(|(r, (_, on))| on.shows(level) && stands(r.stand))
            .map(|(r, &(file, _))| {
                let camera = room.map(|v| -v);
                (r.stand, r.draws(file, camera, size.map(i64::from)))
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
