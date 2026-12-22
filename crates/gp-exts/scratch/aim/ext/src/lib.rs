//! Aim's own code: the scratch game gp's tests hold analog input to
//! (docs/controls.md; GitHub issues 322, 330 and 331). `aim_roll` moves its
//! body at a speed that follows the left stick, twice as fast with the
//! right trigger in, and a press of the pointer sends it to the spot
//! pressed until the stick moves it again. It counts the presses in the
//! model's counter `presses`.

use gp_sim::{Ext, ExtCx, Exts, Fx};

struct Roll;

/// Pixels a frame at the stick's end, and on the way to a spot.
const FAST: i64 = 2;

impl Ext for Roll {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let (right, bottom) = (cx.param("right"), cx.param("bottom"));
        let stick = [cx.axis("left_x"), cx.axis("left_y")];
        let twice = 1 + i64::from(cx.axis("right_trigger") > 63);
        let pressed = cx.pointer().filter(|_| cx.pointer_pressed());
        if let Some(p) = pressed {
            let n = cx.counter("presses").unwrap_or(0);
            cx.set_counter("presses", n + 1);
            // The first word: whether it is on its way; then the spot, for
            // the ball's middle.
            cx.me.ext[..3].copy_from_slice(&[1, i64::from(p.x) - 8, i64::from(p.y) - 8]);
        }
        let me = &mut *cx.me;
        if stick != [0, 0] {
            me.ext[0] = 0;
            let speed = |v: i64| Fx::from_int(v * FAST * twice).div(Fx::from_int(127));
            (me.vx, me.vy) = (speed(stick[0]), speed(stick[1]));
        } else if me.ext[0] == 1 {
            let most = Fx::from_int(FAST);
            let to = |at: Fx, spot: i64| {
                (Fx::from_int(spot).sub(at))
                    .max(Fx::ZERO.sub(most))
                    .min(most)
            };
            (me.vx, me.vy) = (to(me.x, me.ext[1]), to(me.y, me.ext[2]));
        } else {
            (me.vx, me.vy) = (Fx::ZERO, Fx::ZERO);
        }
        me.x = me.x.add(me.vx).max(Fx::ZERO).min(right);
        me.y = me.y.add(me.vy).max(Fx::ZERO).min(bottom);
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("aim_roll".into(), Box::new(Roll) as Box<dyn Ext>);
    out
}
