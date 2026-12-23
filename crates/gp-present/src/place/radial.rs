//! A radial view (GitHub issue 342): lanes that come out from one centre,
//! each at an angle of its own, as counters round a station. A lane's step
//! is worked out in whole numbers with the core's sines ([`gp_sim::trig`]),
//! so it runs at any angle and every machine puts it at the same pixel.
//!
//! A lane's angle is counted from the one that comes straight down the
//! window, toward the person looking: a quarter turn is to the right, a half
//! straight up and away, three quarters to the left. So it is also the angle
//! a thing that faces out along its lane is seen from, as a picture by angle
//! counts it: its front on the lane that comes nearer, its right side on the
//! one to the right, its back on the one that goes away.
//!
//! What is in front is said by the foot's row alone, whatever the lane: with
//! lanes at all angles no order of the lanes is right, since one lane's near
//! end is in front of the next one's far end.

use gp_sim::{Fx, trig};

use super::{At, FINE, ONE, Point, SUB, held, nearest};

/// A lane of a radial view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ray {
    pub lane: i64,
    /// Which way it runs, in turns: 0 down the window, growing to the right
    /// hand side of it.
    pub angle: Fx,
}

/// A radial view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Radial {
    /// The centre the lanes come out from, in game pixels.
    pub origin: [i64; 2],
    /// How far out from it distance 0 is, in steps.
    pub start: i64,
    /// One step out, in [`ONE`]ths of a game pixel: of a lane that runs
    /// across the window, and of one that runs down it. Both are over 0; the
    /// second is the smaller one when the ground is seen from the side.
    pub along: [i64; 2],
    /// One step of height, likewise.
    pub up: [i64; 2],
    /// How much of a lane's angle is a whole turn, as the view's own lines
    /// say it.
    pub circle: i64,
    pub rays: Vec<Ray>,
}

/// Parts of a game pixel the sums are in: a step's [`ONE`]ths by a sine's
/// [`FINE`]ths.
const UNIT: i128 = (ONE * FINE) as i128;

/// Half a turn, in [`FINE`]ths.
const HALF: i64 = FINE / 2;

type Vector = [i128; 2];

fn dot(a: Vector, b: Vector) -> i128 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Vector, b: Vector) -> i128 {
    a[0] * b[1] - a[1] * b[0]
}

impl Radial {
    /// The angle of lane `n`.
    pub(super) fn angle(&self, n: i64) -> Result<Fx, String> {
        self.rays
            .iter()
            .find(|r| r.lane == n)
            .map(|r| r.angle)
            .ok_or_else(|| format!("the view has no lane {n}"))
    }

    /// One step out along `angle`, in [`UNIT`]ths.
    fn step(&self, angle: Fx) -> Vector {
        [
            i128::from(self.along[0]) * i128::from(trig::sin(angle).raw()),
            i128::from(self.along[1]) * i128::from(trig::cos(angle).raw()),
        ]
    }

    /// One step up, in [`UNIT`]ths.
    fn rise(&self) -> Vector {
        self.up.map(|v| i128::from(v) * i128::from(FINE))
    }

    /// The point of a place from the centre, in [`UNIT`]ths.
    fn exact(&self, angle: Fx, distance: i64, height: i64) -> Vector {
        let (step, rise) = (self.step(angle), self.rise());
        let out = i128::from(self.start) + i128::from(held(distance));
        [0, 1].map(|k| out * step[k] + i128::from(held(height)) * rise[k])
    }

    /// The point of the room the foot of a thing stands on: a whole game
    /// pixel, so a picture that is not turned is never sampled again.
    pub(super) fn point(&self, angle: Fx, distance: i64, height: i64) -> Point {
        let at = self.exact(angle, distance, height);
        let [x, y] = [0, 1].map(|k| (self.origin[k] + nearest(at[k], UNIT) as i64) * SUB);
        Point {
            x,
            y,
            scale: ONE,
            turn: 0,
        }
    }

    /// The row of the room a thing stands on, in [`ONE`]ths of a game pixel:
    /// what is sorted by. It is the ground's under it, so a jump leaves a
    /// thing behind what it was behind.
    pub(super) fn row(&self, angle: Fx, distance: i64) -> i64 {
        let y = self.exact(angle, distance, 0)[1];
        self.origin[1] * ONE + nearest(y, i128::from(FINE)) as i64
    }

    /// [`Radial::row`] of a place.
    pub fn foot_row(&self, at: At) -> Result<i64, String> {
        Ok(self.row(self.angle(at.lane)?, at.distance))
    }

    /// How far to the right a thing drawn for a lane straight down the
    /// window is turned to lie along lane `n`, in [`FINE`]ths of a turn: the
    /// lane's own angle, as the ground's slant shows it.
    pub fn turn(&self, n: i64) -> Result<i64, String> {
        let angle = self.angle(n)?;
        let a = if self.along[0] == self.along[1] {
            angle.raw()
        } else {
            let [x, y] = self.step(angle).map(|v| Fx::from_raw(v as i64));
            trig::atan2(x, y).raw()
        };
        Ok((-a).rem_euclid(FINE))
    }

    /// A point of the room from the centre at `height`, in [`UNIT`]ths.
    fn off_centre(&self, at: Vector, height: i64) -> Vector {
        let rise = self.rise();
        [0, 1]
            .map(|k| at[k] - i128::from(self.origin[k]) * UNIT - i128::from(held(height)) * rise[k])
    }

    /// The place of a lane nearest a point given from the centre: how many
    /// steps out, 0 at least since a lane starts there, and how far off the
    /// point is, squared, in [`SUB`] parts of a game pixel.
    fn near(&self, angle: Fx, p: Vector) -> (i128, i128) {
        let v = self.step(angle);
        let long = dot(v, v).max(1);
        let out = nearest(dot(p, v), long);
        let off = if out < 0 {
            p
        } else {
            [nearest(cross(p, v), long.isqrt().max(1)), 0]
        };
        (out.max(0), gap(off))
    }

    /// The nearest lane's place at `height` under a point (in [`SUB`] parts
    /// of a game pixel); of two as near, the one in front.
    pub(super) fn back(&self, at: [i64; 2], height: i64) -> Option<At> {
        let p = self.off_centre(at.map(|v| i128::from(held(v)) * UNIT / SUB as i128), height);
        self.rays
            .iter()
            .filter_map(|r| {
                let (out, off) = self.near(r.angle, p);
                let distance = whole(out - i128::from(self.start))?;
                let row = self.row(r.angle, distance);
                Some((
                    (off, -row),
                    At {
                        lane: r.lane,
                        across: None,
                        distance,
                        height,
                    },
                ))
            })
            .min_by_key(|(k, _)| *k)
            .map(|(_, at)| at)
    }

    /// [`super::Placing::meet`] for this view.
    pub(super) fn meet(
        &self,
        at: [i64; 2],
        lane: i64,
        distance: Option<i64>,
        height: Option<i64>,
    ) -> Option<(i128, At)> {
        let angle = self.angle(lane).ok()?;
        // A place is a whole game pixel, and so is the point it is met by.
        let at = at.map(|v| i128::from(held(v).div_euclid(SUB)) * UNIT);
        let p = self.off_centre(at, height.unwrap_or(0));
        let (v, u) = (self.step(angle), self.rise());
        let out = |d: i64| i128::from(self.start) + i128::from(held(d));
        let (d, h, off) = match (distance, height) {
            (Some(d), Some(h)) => {
                let off = [0, 1].map(|k| p[k] - out(d) * v[k]);
                (d, h, gap(off))
            }
            (None, Some(h)) => {
                let (n, off) = self.near(angle, p);
                (whole(n - i128::from(self.start))?, h, off)
            }
            (Some(d), None) => {
                let p = [0, 1].map(|k| p[k] - out(d) * v[k]);
                let long = dot(u, u);
                if long == 0 {
                    return None;
                }
                let off = [nearest(cross(p, u), long.isqrt()), 0];
                (d, whole(nearest(dot(p, u), long))?, gap(off))
            }
            (None, None) => {
                // A lane that runs the way up does is a wall seen edge on.
                let turn = cross(v, u);
                if turn == 0 {
                    return None;
                }
                let n = nearest(cross(p, u), turn);
                if n < 0 {
                    return None;
                }
                (
                    whole(n - i128::from(self.start))?,
                    whole(nearest(cross(v, p), turn))?,
                    0,
                )
            }
        };
        Some((
            off,
            At {
                lane,
                across: None,
                distance: d,
                height: h,
            },
        ))
    }

    /// Whether a point is on the lanes at `height`: a lane goes half way
    /// round to the one beside it. Where two are more than half a turn apart
    /// the ground between them is open, and each goes as far into it as it
    /// goes on its other side. One lane alone has the whole of it.
    pub(super) fn on_lanes(&self, at: [i64; 2], height: i64) -> bool {
        let mut a: Vec<i64> = self.rays.iter().map(|r| r.angle.frac()).collect();
        a.sort_unstable();
        a.dedup();
        if a.len() < 2 {
            return !a.is_empty();
        }
        let p = self.off_centre(at.map(|v| i128::from(held(v)) * UNIT / SUB as i128), height);
        // The ground's own way there, with the window's slant taken out.
        let [x, y] = p.map(|v| (v * i128::from(SUB) / UNIT) as i64);
        if [x, y] == [0, 0] {
            return true;
        }
        let way = trig::atan2(
            Fx::from_raw(x.saturating_mul(self.along[1])),
            Fx::from_raw(y.saturating_mul(self.along[0])),
        )
        .frac();
        let n = a.len();
        let next = a.iter().position(|v| *v > way).unwrap_or(0);
        let last = (next + n - 1) % n;
        let round = |from: usize, to: usize| match (a[to] - a[from]).rem_euclid(FINE) {
            0 => FINE,
            g => g,
        };
        if round(last, next) <= HALF {
            return true;
        }
        let (before, after) = (round((last + n - 1) % n, last), round(next, (next + 1) % n));
        2 * (way - a[last]).rem_euclid(FINE) <= before
            || 2 * (a[next] - way).rem_euclid(FINE) <= after
    }
}

/// A length's square, from [`UNIT`]ths to [`SUB`] parts of a game pixel.
fn gap(v: Vector) -> i128 {
    let part = UNIT / i128::from(SUB);
    let [x, y] = v.map(|v| v.saturating_mul(v));
    x.saturating_add(y) / (part * part)
}

fn whole(v: i128) -> Option<i64> {
    i64::try_from(v).ok().filter(|v| v.abs() <= 1 << 31)
}

#[cfg(test)]
#[path = "radial_tests.rs"]
mod tests;
