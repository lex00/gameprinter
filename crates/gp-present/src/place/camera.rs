//! A camera that moves and turns (GitHub issue 326): where it is over the
//! ground, how high, which way it looks, how far up or down, and how far it
//! leans. Everything a frame shows is worked out from this one record: the
//! place of a thing ([`Camera::point`]), the lines of a plane
//! ([`Camera::plane`]), the horizon ([`Camera::horizon`]) and the way back
//! from a point of the screen ([`Camera::meet`]).
//!
//! The world is `across`, `along` and `up`, whole steps. At heading 0 the
//! camera looks toward the larger `along`, with the larger `across` to its
//! right; a heading that grows turns it to the right, so ahead is
//! `(sin, cos)` of it. A pitch over 0 looks up, and a roll over 0 leans it to
//! the right, so what it sees turns to the left. The fixed camera of
//! [`super::Perspective`] is the case with none of the three.
//!
//! Whole numbers and the core's sines ([`gp_sim::trig`]) alone, so every
//! machine has the same frame.

use gp_sim::{Fx, trig};

use super::{
    FAR_STEP, FINE, MOST, NEAREST, ONE, Plane, Point, SUB, Slant, held, near_held, nearest,
};

/// A place in the world, in steps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct World {
    pub across: i64,
    pub along: i64,
    pub up: i64,
}

/// A camera on one frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camera {
    /// The point of the window straight ahead of it, in game pixels.
    pub vanish: [i64; 2],
    /// How far off a thing is drawn at its own size, in steps.
    pub focal: i64,
    /// Where it is, its height as `up`.
    pub at: World,
    /// Its three turns, in turns.
    pub heading: Fx,
    pub pitch: Fx,
    pub roll: Fx,
    /// Lanes, for what stands on one (a room's pieces): each its number and
    /// where it is across the world. It goes on along without end.
    pub tracks: Vec<[i64; 2]>,
}

/// A plane as a camera sees it on one frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// The box its lines are in, in game pixels of the window.
    pub cover: [i64; 4],
    /// How the whole of it is turned when the camera leans, about the box's
    /// middle: a draw's transform.
    pub transform: Option<[i64; 6]>,
    pub lines: Vec<Slant>,
}

/// The sine and cosine of an angle, in [`FINE`]ths.
fn sine(a: Fx) -> [i128; 2] {
    [trig::sin(a), trig::cos(a)].map(|v| i128::from(v.raw()))
}

const F: i128 = FINE as i128;

/// The way from one place to another over the ground, as a heading: 0 along,
/// a quarter turn across to the right.
#[must_use]
pub fn bearing(from: World, to: World) -> Fx {
    let d = |a: i64, b: i64| Fx::from_int(held(a) - held(b));
    let a = trig::atan2(d(to.across, from.across), d(to.along, from.along));
    Fx(a.raw().rem_euclid(FINE))
}

/// Of the angles a thing has a picture for, the one nearest the angle it is
/// seen from, all in turns; of two as near, the first. None with no angle.
#[must_use]
pub fn nearest_angle(angles: &[Fx], seen: Fx) -> Option<usize> {
    let off = |a: &Fx| {
        let d = (a.raw() - seen.raw()).rem_euclid(FINE);
        d.min(FINE - d)
    };
    (0..angles.len()).min_by_key(|&i| off(&angles[i]))
}

impl Camera {
    /// How far a world place is to the camera's right, over its middle and
    /// ahead of it, before it leans: in [`FINE`]ths squared of a step.
    fn seen_by(&self, w: World) -> [i128; 3] {
        let [dx, dy, dz] = [
            (w.across, self.at.across),
            (w.along, self.at.along),
            (w.up, self.at.up),
        ]
        .map(|(a, b)| i128::from(held(a) - held(b)));
        let ([sh, ch], [sp, cp]) = (sine(self.heading), sine(self.pitch));
        let (right, level) = (dx * ch - dy * sh, dx * sh + dy * ch);
        [
            right * F,
            dz * F * cp - level * sp,
            level * cp + dz * F * sp,
        ]
    }

    /// How far ahead of the camera a place is, in [`FINE`]ths of a step, and
    /// where its foot is up and down before the camera leans, in [`SUB`]
    /// parts of a game pixel: what is sorted by. The second is 0 for one
    /// that is not in front.
    #[must_use]
    pub fn depth(&self, w: World) -> [i64; 2] {
        let [_, up, ahead] = self.seen_by(w);
        let far = (ahead / F) as i64;
        if ahead <= 0 {
            return [far, 0];
        }
        let row = nearest(-up * i128::from(SUB * self.focal), ahead);
        [far, row.clamp(-F * F, F * F) as i64]
    }

    /// The point of the window the foot of a thing stands on, the scale it
    /// is drawn at and how far it is turned. None when it is behind the
    /// camera or at its glass ([`NEAREST`]).
    #[must_use]
    pub fn point(&self, w: World) -> Option<Point> {
        let [right, up, ahead] = self.seen_by(w);
        if ahead <= 0 {
            return None;
        }
        let focal = i128::from(self.focal);
        let scale = nearest(i128::from(ONE) * focal * F * F, ahead);
        if scale > i128::from(NEAREST) {
            return None;
        }
        let [sr, cr] = sine(self.roll);
        let (x, y) = (right * cr - up * sr, -(right * sr + up * cr));
        let on = |v: i128| nearest(i128::from(SUB) * focal * v, ahead * F) as i64;
        Some(Point {
            x: self.vanish[0] * SUB + on(x),
            y: self.vanish[1] * SUB + on(y),
            scale: scale as i64,
            turn: self.turn(),
        })
    }

    /// How far everything it sees is turned to the right on the screen, in
    /// [`FINE`]ths of a turn: against its own lean.
    #[must_use]
    pub fn turn(&self) -> i64 {
        (-self.roll.raw()).rem_euclid(FINE)
    }

    /// Where the horizon crosses the window under or over the point straight
    /// ahead, before the camera leans: in [`SUB`] parts of a game pixel from
    /// the window's top. None when it looks straight up or down, or past.
    #[must_use]
    pub fn horizon(&self) -> Option<i64> {
        let [sin, cos] = sine(self.pitch);
        if cos <= 0 {
            return None;
        }
        let off = nearest(i128::from(SUB * self.focal) * sin, cos);
        let most = i128::from(MOST);
        Some(self.vanish[1] * SUB + off.clamp(-most, most) as i64)
    }

    /// The box the window `size` covers when it is turned back about the
    /// point straight ahead, so that what is drawn in it upright and then
    /// turned as the camera leans leaves no corner of the window bare.
    #[must_use]
    pub fn cover(&self, size: [i64; 2]) -> [i64; 4] {
        if self.turn() == 0 {
            return [0, 0, size[0], size[1]];
        }
        let [sin, cos] = sine(self.roll);
        let (mut lo, mut hi) = ([i128::MAX; 2], [i128::MIN; 2]);
        for (cx, cy) in [(0, 0), (size[0], 0), (0, size[1]), (size[0], size[1])] {
            let [x, y] = [cx - self.vanish[0], cy - self.vanish[1]].map(i128::from);
            // `(x cos + y sin, y cos - x sin)` is the turn; this is back.
            for (k, v) in [x * cos - y * sin, x * sin + y * cos]
                .into_iter()
                .enumerate()
            {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
        // A pixel more all round, for the edge the painters smooth.
        let from = [0, 1].map(|k| lo[k].div_euclid(F) as i64 - 1 + self.vanish[k]);
        let to = [0, 1].map(|k| (hi[k] + F - 1).div_euclid(F) as i64 + 1 + self.vanish[k]);
        [from[0], from[1], to[0] - from[0], to[1] - from[1]]
    }

    /// The transform that turns a box of the window (`[x, y, w, h]`, in
    /// [`SUB`] parts of a game pixel) as the camera leans, about the point
    /// straight ahead. None when it doesn't lean.
    #[must_use]
    pub fn lean(&self, [x, y, w, h]: [i64; 4]) -> Option<[i64; 6]> {
        let turn = self.turn();
        (turn != 0).then(|| {
            let arm = [
                2 * self.vanish[0] * SUB - 2 * x - w,
                2 * self.vanish[1] * SUB - 2 * y - h,
            ];
            super::carried(super::IDENTITY, arm, ONE, turn)
        })
    }

    /// The lines of a plane on a window of `size` game pixels, one for each
    /// row that shows it, from the horizon to the window's edge. The
    /// picture's bottom edge is at 0 along, its top farther along, and its
    /// middle at 0 across. None when no row shows it.
    ///
    /// A row is the plane at the row's middle, and says how far it is from the
    /// horizon, so that a painter whose pixels are smaller than a row has the
    /// plane at each of them (GitHub issue 362). When the camera leans the rows
    /// are the ones it would see upright, and the whole is turned
    /// ([`Seen::transform`]): along any other line of the screen the plane is
    /// not at one depth, and no even step across its picture shows it.
    #[must_use]
    pub fn plane(&self, p: &Plane, size: [i64; 2]) -> Option<Seen> {
        let deep = i128::from(near_held(self.at.up) - p.height);
        if deep == 0 || !p.sound() {
            return None;
        }
        let [left, top, wide, high] = self.cover(size);
        let ([sh, ch], [sp, cp]) = (sine(self.heading), sine(self.pitch));
        let [pw, ph] = p.size.map(i128::from);
        let [across, along] = [p.across, p.along].map(i128::from);
        let [cx, cy] = [self.at.across, self.at.along].map(|v| i128::from(held(v)));
        let focal = i128::from(self.focal);
        // Pixels from the point straight ahead to the box's left end.
        let first = i128::from(left - self.vanish[0]);
        let far = |v: i128| v.clamp(-FAR_STEP, FAR_STEP) as i64;
        let mut lines = Vec::new();
        for row in top..top + high {
            // Twice how far the row's middle is over the point straight
            // ahead. A pixel of the row looks along `(px, level, -down) /
            // (2 F)`, and meets the plane `2 F deep / down` times that far.
            let over = i128::from(2 * (self.vanish[1] - row) - 1);
            let level = 2 * focal * cp - over * sp;
            let down = -(2 * focal * sp + over * cp);
            if down == 0 || (down > 0) != (deep > 0) {
                continue;
            }
            // The world where the row's left end meets the plane, times
            // `F down`, and a pixel's step to the right.
            let x = cx * F * down + deep * (2 * F * first * ch + level * sh);
            let y = cy * F * down + deep * (level * ch - 2 * F * first * sh);
            // The step down a row, at the left end.
            let slope = |a: i128, b: i128| {
                // `d/drow` of `deep (a + level b) / (F down)`.
                deep * (2 * sp * b * down - (a + level * b) * 2 * cp)
            };
            let square = F * down * down;
            // The rows to the horizon, where `down` is 0. A camera that looks
            // straight down has none, and its steps are the same all through.
            let off = if cp == 0 {
                0
            } else {
                far(nearest(F * down * cp.signum(), 2 * cp.abs()))
            };
            lines.push([
                row,
                (nearest(pw * x, down * across) + F * pw / 2).rem_euclid(pw * F) as i64,
                nearest(-ph * y, down * along).rem_euclid(ph * F) as i64,
                far(nearest(pw * 2 * F * deep * ch, down * across)),
                far(nearest(ph * 2 * F * deep * sh, down * along)),
                far(nearest(
                    pw * F * slope(2 * F * first * ch, sh),
                    square * across,
                )),
                far(nearest(
                    -ph * F * slope(-2 * F * first * sh, ch),
                    square * along,
                )),
                off,
            ]);
        }
        let (a, b) = (lines.first()?[0], lines.last()?[0]);
        let cover = [left, a, wide, b - a + 1];
        Some(Seen {
            cover,
            transform: self.lean(cover.map(|v| v * SUB)),
            lines,
        })
    }

    /// The way a point of the window (in [`SUB`] parts of a game pixel) is
    /// looked along, across, along and up, all in one unit.
    fn along(&self, [x, y]: [i64; 2]) -> [i128; 3] {
        let ([sh, ch], [sp, cp], [sr, cr]) =
            (sine(self.heading), sine(self.pitch), sine(self.roll));
        let (px, py) = (
            i128::from(held(x) - self.vanish[0] * SUB),
            -i128::from(held(y) - self.vanish[1] * SUB),
        );
        let (right, up) = (px * cr + py * sr, py * cr - px * sr);
        let ahead = i128::from(self.focal * SUB) * F;
        let level = ahead * cp - up * sp;
        [
            right * F * ch + level * sh,
            level * ch - right * F * sh,
            (ahead * sp + up * cp) * F,
        ]
    }

    /// The place in the world a point of the window (in [`SUB`] parts of a
    /// game pixel) shows, of those with the numbers of `known` (across, along
    /// and up) that are given: with `up` it is the spot of that plane, else
    /// the spot of the wall at that `along`, or at that `across`. With it,
    /// how far off the point the place is, squared, in those parts. None when
    /// no such place is in front of the camera, or no number is given.
    #[must_use]
    pub fn meet(&self, at: [i64; 2], known: [Option<i64>; 3]) -> Option<(i128, World)> {
        let way = self.along(at);
        let from = [self.at.across, self.at.along, self.at.up].map(|v| i128::from(held(v)));
        let by = [2, 1, 0].into_iter().find(|&k| known[k].is_some())?;
        let gone = i128::from(held(known[by]?)) - from[by];
        if way[by] == 0 || gone == 0 || (gone > 0) != (way[by] > 0) {
            return None;
        }
        let found = [0, 1, 2].map(|k| {
            known[k].or_else(|| {
                let v = from[k] + nearest(gone * way[k], way[by]);
                i64::try_from(v).ok().filter(|v| v.abs() <= 1 << 31)
            })
        });
        let w = World {
            across: found[0]?,
            along: found[1]?,
            up: found[2]?,
        };
        let to = self.point(w)?;
        let gap = |a: i64, b: i64| i128::from(held(a) - b).pow(2);
        Some((gap(at[0], to.x) + gap(at[1], to.y), w))
    }

    /// The angle a thing at `w` that faces `faces` (a heading) is seen from,
    /// in turns: 0 when the camera is in front of it, a quarter when it is at
    /// the thing's right hand, a half when it is behind it.
    #[must_use]
    pub fn sees(&self, w: World, faces: Fx) -> Fx {
        Fx((bearing(w, self.at).raw() - faces.raw()).rem_euclid(FINE))
    }
}

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;
