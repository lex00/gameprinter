//! A pad's sticks and triggers and a pointer, as whole numbers each game
//! frame reads at its own time (docs/controls.md; GitHub issues 322 and
//! 330). This is where a reading is quantised, once: the number that comes
//! out is what the game sees and what a recording keeps, and a replay
//! never reads a device.

use std::collections::BTreeMap;

use crate::{AXIS_RESTED, Layout, RawPad};

/// The axes, in the order a frame holds them (`gp_runtime::AXES`): left
/// stick across and down, right stick across and down, left trigger, right
/// trigger.
pub const AXES: usize = 6;

/// An axis at its end.
pub const AXIS_MAX: i8 = 127;

/// A stick this near the middle is at rest, whichever way it leans. Past
/// it the rest of the reach is spread over the whole range, so a stick
/// leaves the zone at a crawl and not at a jump.
pub const STICK_DEAD: f32 = 0.15;

/// A trigger pressed less than this is at rest.
pub const TRIGGER_DEAD: f32 = 0.05;

/// The parts a place on the picture is given in: a fraction of its width
/// or height in this many.
pub const PLACE_ONE: u32 = 1 << 24;

/// The keys that stand in for a control with no key of its own in the
/// layout, each a bit: the axis goes to its end while one is held.
pub mod stand_in {
    pub const RIGHT_LEFT: u32 = 1;
    pub const RIGHT_RIGHT: u32 = 1 << 1;
    pub const RIGHT_UP: u32 = 1 << 2;
    pub const RIGHT_DOWN: u32 = 1 << 3;
    pub const LEFT_TRIGGER: u32 = 1 << 4;
    pub const RIGHT_TRIGGER: u32 = 1 << 5;
}

/// Where the pointer is on the picture, in [`PLACE_ONE`]ths of its width
/// and height from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spot {
    pub x: u32,
    pub y: u32,
    pub down: bool,
}

/// The sticks, triggers and pointer at one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reading {
    pub axes: [i8; AXES],
    pub spot: Option<Spot>,
}

/// A number from -1 to 1 as a whole one.
fn whole(v: f32) -> i8 {
    (v.clamp(-1.0, 1.0) * f32::from(AXIS_MAX)).round() as i8
}

/// A stick's two axes with the dead zone taken out.
#[must_use]
pub fn stick(x: f32, y: f32) -> [i8; 2] {
    let (x, y) = (
        if x.is_finite() { x } else { 0.0 },
        if y.is_finite() { y } else { 0.0 },
    );
    let m = x.hypot(y);
    if m < STICK_DEAD {
        return [0, 0];
    }
    let k = ((m - STICK_DEAD) / (1.0 - STICK_DEAD)).min(1.0) / m;
    [whole(x * k), whole(y * k)]
}

/// A trigger with its dead zone taken out.
#[must_use]
pub fn trigger(v: f32) -> i8 {
    if v.is_nan() || v < TRIGGER_DEAD {
        return 0;
    }
    whole((v - TRIGGER_DEAD) / (1.0 - TRIGGER_DEAD))
}

/// Where a pointer at `at` of a picture `size` across is, in
/// [`PLACE_ONE`]ths. The same spot of the picture gives the same number
/// at any size: a spot on the line between two game pixels, which a
/// scale of no whole number gives a hair under it, counts as past it.
fn fraction(at: f64, size: f64) -> u32 {
    let f = at / size * f64::from(PLACE_ONE);
    if f.is_nan() {
        return 0;
    }
    (f - 1e-3).ceil().clamp(0.0, f64::from(PLACE_ONE - 1)) as u32
}

/// A pointer at `x`, `y` from the corner of a picture `w` by `h`, in the
/// page's own pixels. Off the picture there is none, unless it was pressed
/// on it and dragged off: then it is at the picture's edge.
#[must_use]
pub fn spot(x: f64, y: f64, w: f64, h: f64, down: bool) -> Option<Spot> {
    let on = (0.0..w).contains(&x) && (0.0..h).contains(&y);
    if !(w > 0.0 && h > 0.0) || !(on || down) {
        return None;
    }
    Some(Spot {
        x: fraction(x, w),
        y: fraction(y, h),
        down,
    })
}

/// The axes as the first pad and the keys give them. It keeps which axes
/// of each pad's second stick have been near the middle: one never there
/// is a trigger some pads report as an axis, not a stick.
#[derive(Debug, Clone, Default)]
pub struct Axes {
    rested: BTreeMap<u32, [bool; 2]>,
}

impl Axes {
    /// The axes at one time: `pads` the connected ones, `keys` the
    /// keyboard's buttons in `layout`'s bits and `stand` the
    /// [`stand_in`] keys held. A direction of the d-pad or of the keys is
    /// the left stick at its end while the stick is at rest.
    pub fn read(&mut self, layout: Layout, pads: &[RawPad], keys: u32, stand: u32) -> [i8; AXES] {
        let mut out = [0i8; AXES];
        let mut ways = keys;
        if let Some(p) = pads.first() {
            let rested = self.rested.entry(p.index).or_default();
            let mut right = [p.axes[2], p.axes[3]];
            for (r, v) in rested.iter_mut().zip(&mut right) {
                *r |= v.abs() < AXIS_RESTED;
                if !*r {
                    *v = 0.0;
                }
            }
            [out[0], out[1]] = stick(p.axes[0], p.axes[1]);
            [out[2], out[3]] = stick(right[0], right[1]);
            [out[4], out[5]] = p.triggers.map(trigger);
            // The d-pad, in the standard layout's order: up, down, left,
            // right.
            for (k, bit) in ways_of(layout).into_iter().enumerate() {
                if p.buttons & (1 << (12 + k)) != 0 {
                    ways |= bit;
                }
            }
        }
        let [up, down, left, right] = ways_of(layout).map(|b| ways & b != 0);
        fill(&mut out[..2], [left, right], [up, down]);
        let held = |b: u32| stand & b != 0;
        fill(
            &mut out[2..4],
            [held(stand_in::RIGHT_LEFT), held(stand_in::RIGHT_RIGHT)],
            [held(stand_in::RIGHT_UP), held(stand_in::RIGHT_DOWN)],
        );
        for (k, b) in [(4, stand_in::LEFT_TRIGGER), (5, stand_in::RIGHT_TRIGGER)] {
            if held(b) {
                out[k] = AXIS_MAX;
            }
        }
        out
    }
}

/// The bits of up, down, left and right in a layout, controller 1's.
fn ways_of(layout: Layout) -> [u32; 4] {
    match layout {
        Layout::Nes => [1 << 4, 1 << 5, 1 << 6, 1 << 7],
        Layout::Arcade => [1 << 5, 1 << 4, 1 << 3, 1 << 2],
        // A lane's key is no way of a stick.
        Layout::Lanes => [0; 4],
    }
}

/// Puts a stick at rest to the ends its keys hold it at: opposite ways
/// together are none.
fn fill(stick: &mut [i8], across: [bool; 2], down: [bool; 2]) {
    if stick != [0, 0] {
        return;
    }
    for (v, [less, more]) in stick.iter_mut().zip([across, down]) {
        *v = AXIS_MAX * (i8::from(more) - i8::from(less));
    }
}

/// The most changes kept for frames to come: at a poll each 4 ms, seconds
/// more than a page catches up by.
const MOST_KEPT: usize = 1024;

/// Every change of the sticks, triggers and pointer with its time, and
/// what each game frame reads: the newest at or before the time it reads
/// its buttons at.
#[derive(Debug, Clone, Default)]
pub struct Readings {
    changes: Vec<(f64, Reading)>,
    /// What the last frame read.
    prev: Reading,
}

impl Readings {
    fn newest(&self) -> Reading {
        self.changes.last().map_or(self.prev, |c| c.1)
    }

    fn push(&mut self, r: Reading, t: f64) {
        if self.newest() != r {
            // Times from two clocks never reorder what happened.
            let t = self.changes.last().map_or(t, |c| c.0.max(t));
            self.changes.push((t, r));
            // A noisy stick while no frame is taken (the game held) keeps
            // only its newest readings.
            if self.changes.len() > MOST_KEPT {
                self.changes.drain(..MOST_KEPT / 2);
            }
        }
    }

    pub fn axes(&mut self, axes: [i8; AXES], t: f64) {
        let r = Reading {
            axes,
            ..self.newest()
        };
        self.push(r, t);
    }

    pub fn spot(&mut self, spot: Option<Spot>, t: f64) {
        let r = Reading {
            spot,
            ..self.newest()
        };
        self.push(r, t);
    }

    /// What the frame that reads its buttons at `read` reads. A press that
    /// came and went since the last frame is read once, where it was.
    pub fn take(&mut self, read: f64) -> Reading {
        let mut now = self.prev;
        let was_down = self.prev.spot.is_some_and(|s| s.down);
        let mut tap = None;
        let n = self.changes.iter().take_while(|c| c.0 <= read).count();
        for (_, r) in self.changes.drain(..n) {
            now = r;
            if r.spot.is_some_and(|s| s.down) {
                tap = r.spot;
            }
        }
        let mut out = now;
        if !was_down && !now.spot.is_some_and(|s| s.down) && tap.is_some() {
            out.spot = tap;
            // The next frame reads it let go.
            self.changes.insert(0, (read, now));
        }
        self.prev = out;
        out
    }

    /// What the last frame taken read.
    pub fn last(&self) -> Reading {
        self.prev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(axes: [f32; 4]) -> RawPad {
        RawPad {
            axes,
            ..RawPad::default()
        }
    }

    /// The dead zone is round and is taken out once: nothing inside it, a
    /// crawl just past it, the ends still the ends, and the same distance
    /// leant any way.
    #[test]
    fn a_stick_leaves_its_dead_zone_at_a_crawl() {
        assert_eq!(stick(0.14, 0.0), [0, 0]);
        assert_eq!(stick(0.1, 0.1), [0, 0], "leaning, and still inside");
        assert_eq!(stick(0.16, 0.0), [1, 0]);
        assert_eq!(stick(1.0, 0.0), [127, 0]);
        assert_eq!(stick(0.0, -1.0), [0, -127]);
        assert_eq!(stick(0.58, 0.0), [64, 0], "half of what is left");
        // A pad whose corners reach past the circle stays in range.
        assert_eq!(stick(1.0, 1.0), [90, 90]);
        assert_eq!(stick(f32::NAN, 0.5), [0, 52]);
        assert_eq!(trigger(0.04), 0);
        assert_eq!(trigger(1.0), 127);
        assert_eq!(trigger(f32::NAN), 0);
    }

    #[test]
    fn a_key_is_its_axis_at_the_end_and_a_stick_wins_over_it() {
        let mut a = Axes::default();
        let left = 1 << 6;
        assert_eq!(a.read(Layout::Nes, &[], left, 0), [-127, 0, 0, 0, 0, 0]);
        assert_eq!(a.read(Layout::Nes, &[], left | 1 << 7, 0), [0; 6]);
        assert_eq!(a.read(Layout::Arcade, &[], 1 << 5, 0)[1], -127, "up");
        let half = pad([0.58, 0.0, 0.0, 0.0]);
        assert_eq!(a.read(Layout::Nes, &[half], left, 0)[0], 64);
        // The d-pad stands in as the keys do.
        let dpad = RawPad {
            buttons: 1 << 13,
            ..pad([0.0; 4])
        };
        assert_eq!(a.read(Layout::Nes, &[dpad], 0, 0)[1], 127);
        let s = stand_in::RIGHT_UP | stand_in::RIGHT_RIGHT | stand_in::LEFT_TRIGGER;
        assert_eq!(a.read(Layout::Nes, &[], 0, s), [0, 0, 127, -127, 127, 0]);
        // No pad and no key: at rest.
        assert_eq!(a.read(Layout::Nes, &[], 0, 0), [0; 6]);
    }

    #[test]
    fn a_trigger_reported_as_an_axis_is_no_stick() {
        let mut a = Axes::default();
        let p = pad([0.0, 0.0, -1.0, 0.0]);
        assert_eq!(a.read(Layout::Nes, &[p], 0, 0), [0; 6]);
        let p = pad([0.0, 0.0, 0.0, 0.0]);
        a.read(Layout::Nes, &[p], 0, 0);
        let p = pad([0.0, 0.0, -1.0, 0.0]);
        assert_eq!(a.read(Layout::Nes, &[p], 0, 0)[2], -127);
    }

    /// The same spot of the picture is the same place at any size of it.
    #[test]
    fn a_spot_is_the_same_at_any_scale() {
        for px in 0..256u32 {
            let at = |scale: f64| {
                let s = spot(
                    f64::from(px) * scale,
                    20.0 * scale,
                    256.0 * scale,
                    240.0 * scale,
                    true,
                )
                .unwrap();
                ((u64::from(s.x) * 256) >> 24, (u64::from(s.y) * 240) >> 24)
            };
            for scale in [1.0, 1.7, 2.0, 3.25, 4.0, 5.33] {
                assert_eq!(at(scale), (px.into(), 20), "{scale}");
            }
        }
        assert_eq!(spot(-1.0, 5.0, 10.0, 10.0, false), None);
        let off = spot(-1.0, 5.0, 10.0, 10.0, true).unwrap();
        assert_eq!((off.x, off.down), (0, true), "dragged off the picture");
        let off = spot(11.0, 5.0, 10.0, 10.0, true).unwrap();
        assert_eq!(off.x, PLACE_ONE - 1);
        assert_eq!(spot(0.0, 0.0, 0.0, 0.0, true), None);
    }

    #[test]
    fn a_frame_reads_the_newest_at_its_own_time_and_a_tap_once() {
        let mut r = Readings::default();
        r.axes([10, 0, 0, 0, 0, 0], 5.0);
        r.axes([20, 0, 0, 0, 0, 0], 15.0);
        assert_eq!(r.take(4.0).axes[0], 0);
        assert_eq!(r.take(10.0).axes[0], 10);
        assert_eq!(r.take(30.0).axes[0], 20);
        assert_eq!(r.take(40.0).axes[0], 20, "held until it changes");
        let press = |x| {
            Some(Spot {
                x,
                y: 0,
                down: true,
            })
        };
        r.spot(press(7), 41.0);
        r.spot(None, 42.0);
        assert_eq!(r.take(50.0).spot, press(7), "a tap between two frames");
        assert_eq!(r.last().spot, press(7));
        assert_eq!(r.take(60.0).spot, None);
        // A press held is held, and one let go is let go.
        r.spot(press(8), 61.0);
        assert_eq!(r.take(70.0).spot, press(8));
        r.spot(press(9), 71.0);
        r.spot(None, 72.0);
        assert_eq!(r.take(80.0).spot, None);
    }
}
