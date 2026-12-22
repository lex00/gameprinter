//! Own rule's own code: the scratch game gp's tests hold a game's hook
//! code to (GitHub issue 327). `own_rule_drift` moves its body by a rule no
//! component of the model says, written with gp-sim's maths for a game's
//! code (docs/game-maths.md): thrown to the right on its first frame, it
//! slides to a stop, curves as it goes, bounces off a wall on its right
//! and counts each bounce in the model's counter `bounces`. Its numbers
//! are the model's `ext_params`.

use gp_sim::motion::{Line, bounce, slowed};
use gp_sim::trig::{atan2, cos, length, sin};
use gp_sim::{Ext, ExtCx, Exts};

struct Drift;

impl Ext for Drift {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let (friction, curl) = (cx.param("friction"), cx.param("curl"));
        let (wall, keep, throw) = (cx.param("wall"), cx.param("keep"), cx.param("throw"));
        let bounces = cx.counter("bounces").unwrap_or(0);
        let me = &mut *cx.me;
        // Its first word counts its frames: thrown on the first.
        if me.ext[0] == 0 {
            me.vx = throw;
        }
        me.ext[0] += 1;
        let speed = slowed(length(me.vx, me.vy), friction);
        let heading = atan2(me.vy, me.vx).add(curl);
        me.vx = speed.mul_toward_zero(cos(heading));
        me.vy = speed.mul_toward_zero(sin(heading));
        me.x = me.x.add(me.vx);
        me.y = me.y.add(me.vy);
        if bounce(&mut me.x, &mut me.vx, Line::AtMost(wall), keep) {
            cx.set_counter("bounces", bounces + 1);
        }
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("own_rule_drift".into(), Box::new(Drift) as Box<dyn Ext>);
    out
}
