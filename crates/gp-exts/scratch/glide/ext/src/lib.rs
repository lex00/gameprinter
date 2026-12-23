//! Glide's own code: the scratch game gp's tests hold a camera that moves
//! and turns to (GitHub issue 326). `glide_fly` flies its body on at one
//! speed the way it heads: the left stick turns it, leans it into the turn
//! and moves its nose, and with the nose up it climbs. Its body's `x` and
//! `y` are where it is over the field; which way it is turned and how high
//! it is are in the model's counters `heading`, `lean`, `nose` and `high`,
//! for a view's camera to read. `glide_stand` keeps a post where it is.

use gp_sim::trig::{cos, sin};
use gp_sim::{Ext, ExtCx, Exts, Fx};

struct Fly;

/// Parts of a turn: the most it turns in a frame, leans, and noses up.
const TURNS: i64 = Fx::ONE.0 / 240;
const LEANS: i64 = Fx::ONE.0 / 14;
const NOSES: i64 = Fx::ONE.0 / 30;

/// The words of its state: its heading, lean and nose in parts of a turn, and
/// its height, a fixed-point number that is 0 until it flies.
const HEADING: usize = 0;
const LEAN: usize = 1;
const NOSE: usize = 2;
const HIGH: usize = 3;

impl Ext for Fly {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let [speed, high, least, most, right, bottom] =
            ["speed", "high", "least", "most", "right", "bottom"].map(|n| cx.param(n));
        let stick = [cx.axis("left_x"), cx.axis("left_y")];
        let me = &mut *cx.me;
        if me.ext[HIGH] == 0 {
            me.ext[HIGH] = high.0;
        }
        me.ext[HEADING] = (me.ext[HEADING] + stick[0] * TURNS / 127).rem_euclid(Fx::ONE.0);
        // It leans and noses a sixteenth of the way to the stick's each frame.
        me.ext[LEAN] += (stick[0] * LEANS / 127 - me.ext[LEAN]) / 16;
        me.ext[NOSE] += (-stick[1] * NOSES / 127 - me.ext[NOSE]) / 16;
        let (heading, nose) = (Fx(me.ext[HEADING]), Fx(me.ext[NOSE]));
        (me.vx, me.vy) = (speed.mul(sin(heading)), speed.mul(cos(heading)));
        me.x = me.x.add(me.vx).max(Fx::ZERO).min(right);
        me.y = me.y.add(me.vy).max(Fx::ZERO).min(bottom);
        let up = Fx(me.ext[HIGH]).add(speed.mul(sin(nose)));
        me.ext[HIGH] = up.max(least).min(most).0;
        let words = [
            ("heading", me.ext[HEADING]),
            ("lean", me.ext[LEAN]),
            ("nose", me.ext[NOSE]),
            ("high", Fx(me.ext[HIGH]).floor()),
        ];
        for (name, v) in words {
            cx.set_counter(name, v);
        }
    }
}

struct Stand;

impl Ext for Stand {
    fn step(&self, _: &mut ExtCx<'_>) {}
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("glide_fly".into(), Box::new(Fly) as Box<dyn Ext>);
    out.insert("glide_stand".into(), Box::new(Stand) as Box<dyn Ext>);
    out
}
