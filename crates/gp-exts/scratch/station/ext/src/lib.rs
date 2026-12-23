//! Station's own code: the scratch game gp's tests hold lanes at any angle
//! to (GitHub issue 342). `station_walk` takes its body along its row and
//! back, between `near` and `far`. Its pace is the model's and a sixteenth of
//! a pixel more for each row down, and the left stick hurries it or holds it
//! back, so the six are never long abreast. It never stands still and never
//! goes a whole pixel in a frame, so its speed in whole pixels is 0 on the way
//! out and -1 on the way back: which way it faces, for a theme to read. The
//! game knows six rows; that they stand round a centre is a theme's to say.

use gp_sim::{Ext, ExtCx, Exts, Fx};

struct Walk;

/// The word of its state: 1 when it is on its way back.
const BACK: usize = 0;

/// How far apart the rows are, in pixels.
const ROWS: i64 = 32;

/// A sixteenth of a pixel.
const STEP: i64 = Fx::ONE.0 / 16;

impl Ext for Walk {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let [near, far, pace, pull] = ["near", "far", "pace", "pull"].map(|n| cx.param(n));
        let stick = cx.axis("left_x");
        let me = &mut *cx.me;
        let row = me.y.floor() / ROWS;
        let pace = Fx(pace.0 + row * STEP + stick * pull.0 / 127);
        let pace = pace.max(Fx(STEP)).min(Fx(Fx::ONE.0 - STEP));
        me.vx = if me.ext[BACK] == 1 { pace.neg() } else { pace };
        me.x = me.x.add(me.vx).max(near).min(far);
        if me.x == far {
            me.ext[BACK] = 1;
        } else if me.x == near {
            me.ext[BACK] = 0;
        }
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("station_walk".into(), Box::new(Walk) as Box<dyn Ext>);
    out
}
