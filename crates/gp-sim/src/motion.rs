//! Motion a game's hook code calls (docs/game-maths.md): a slide that slows
//! to a stop, a spring that settles and a bounce off a line. Each works on
//! one axis, a place and its speed in pixels a frame, so a hook calls it on
//! `me.x` and `me.vx` or on `me.y` and `me.vy`.
//!
//! They are plain functions, for a hook crate depends on gp-sim. They keep
//! the components' ways: the speed changes first and the body then moves by
//! it, as `oscillate` does, and only a body moving into a line bounces, as
//! `bounce` does. What they do differently is what the components can't say:
//! `oscillate`'s force is the same at any distance, where [`spring`]'s grows
//! with it, and `bounce` gives a set speed, where [`bounce`] keeps a share.
//!
//! Shares are rounded toward zero ([`Fx::mul_toward_zero`]), so a body
//! moves the same left as right and comes to a full stop. Sums wrap as
//! [`Fx`]'s do.

use crate::fx::Fx;

/// A speed after one frame of friction: `friction` nearer 0, and 0 once
/// that near. A friction of 0 or less changes nothing. For a body that
/// slides both across and down, slow its [`length`](crate::trig::length).
pub fn slowed(speed: Fx, friction: Fx) -> Fx {
    let friction = friction.max(Fx::ZERO);
    if speed > Fx::ZERO {
        speed.sub(friction).max(Fx::ZERO)
    } else {
        speed.add(friction).min(Fx::ZERO)
    }
}

/// One frame of a slide: the speed falls by `friction` ([`slowed`]) and the
/// body moves by it.
pub fn slide(pos: &mut Fx, speed: &mut Fx, friction: Fx) {
    *speed = slowed(*speed, friction);
    *pos = pos.add(*speed);
}

/// One frame of a spring toward `rest`: the speed gains `stiffness` times
/// the distance to `rest`, loses the share `damping` of itself, and the body
/// moves by it.
///
/// `damping` is from 0, which swings on, to 1, which never moves; outside
/// that it is taken as the nearer end. A damped spring comes to a full stop:
/// with a damping of a half or less, within 2 / `stiffness` 65536ths of a
/// pixel of `rest`.
/// `stiffness` is a small share, such as 1/16: at 4 or more an undamped
/// spring is thrown further each frame.
pub fn spring(pos: &mut Fx, speed: &mut Fx, rest: Fx, stiffness: Fx, damping: Fx) {
    let kept = Fx::ONE.sub(damping.max(Fx::ZERO).min(Fx::ONE));
    let pull = rest.sub(*pos).mul_toward_zero(stiffness);
    *speed = speed.add(pull).mul_toward_zero(kept);
    *pos = pos.add(*speed);
}

/// A line on one axis and the side of it a body keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The place never falls below this: a wall on the left, a ceiling.
    AtLeast(Fx),
    /// The place never passes this: a wall on the right, a floor.
    AtMost(Fx),
}

/// Bounces a body that has moved to or past `line` and is still moving into
/// it: its speed turns round and keeps the share `keep` of its size (1 all
/// of it, 0 stops it). A body past the line is put on it, moving into it or
/// not. Call it after the move. True when it bounced.
///
/// The place is the body's own, its left or top edge: for a wall on the
/// right, take the body's width off the wall's place.
pub fn bounce(pos: &mut Fx, speed: &mut Fx, line: Line, keep: Fx) -> bool {
    let (at, reached, into) = match line {
        Line::AtLeast(at) => (at, *pos <= at, *speed < Fx::ZERO),
        Line::AtMost(at) => (at, *pos >= at, *speed > Fx::ZERO),
    };
    if !reached {
        return false;
    }
    *pos = at;
    if into {
        *speed = speed.mul_toward_zero(keep).neg();
    }
    into
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trig::{atan2, cos, length, sin};

    fn n(v: i64) -> Fx {
        Fx::from_int(v)
    }

    #[test]
    fn a_slide_stops_and_is_the_same_either_way() {
        let run = |v: i64| {
            let (mut x, mut v) = (Fx::ZERO, Fx(v));
            let mut frames = 0;
            while v != Fx::ZERO {
                slide(&mut x, &mut v, Fx(0x3000));
                frames += 1;
            }
            (x, frames)
        };
        let (right, frames) = run(0x2_0000);
        // 2 less 3/16 a frame: ten frames moving, stopped on the eleventh.
        assert_eq!((right, frames), (Fx(10 * 0x2_0000 - 55 * 0x3000), 11));
        assert_eq!(run(-0x2_0000), (right.neg(), frames));
        assert_eq!(slowed(n(2), n(-1)), n(2));
        assert_eq!(slowed(Fx(i64::MIN), Fx(1)), Fx(i64::MIN + 1));
    }

    #[test]
    fn a_damped_spring_comes_to_a_full_stop_by_its_rest() {
        for (stiffness, damping) in [(0x1000, 0x2000), (0x400, 0x100), (0x8000, 0x4000)] {
            let (mut x, mut v) = (n(-40), n(3));
            for _ in 0..10_000 {
                spring(&mut x, &mut v, n(10), Fx(stiffness), Fx(damping));
            }
            assert_eq!(v, Fx::ZERO, "{stiffness} {damping}");
            let off = x.sub(n(10)).0.abs();
            assert!(off <= 2 * 65536 / stiffness, "{stiffness}: {off} off");
            let at = x;
            spring(&mut x, &mut v, n(10), Fx(stiffness), Fx(damping));
            assert_eq!(x, at);
        }
        // No damping swings on; all of it never moves.
        let (mut x, mut v) = (n(-40), Fx::ZERO);
        let mut far = Fx::ZERO;
        for _ in 0..1000 {
            spring(&mut x, &mut v, Fx::ZERO, Fx(0x1000), Fx::ZERO);
            far = far.max(x);
        }
        assert!(far > n(39) && far < n(42), "{far}");
        let (mut x, mut v) = (n(-40), n(3));
        spring(&mut x, &mut v, Fx::ZERO, Fx(0x1000), n(2));
        assert_eq!((x, v), (n(-40), Fx::ZERO));
    }

    #[test]
    fn a_bounce_turns_only_a_body_moving_into_its_line() {
        let run = |pos: i64, speed: i64, line| {
            let (mut p, mut v) = (n(pos), n(speed));
            let hit = bounce(&mut p, &mut v, line, Fx(0x8000));
            (hit, p, v)
        };
        let half = Fx(0x8000);
        assert_eq!(run(12, 1, Line::AtMost(n(10))), (true, n(10), half.neg()));
        assert_eq!(run(-2, -1, Line::AtLeast(n(0))), (true, n(0), half));
        assert_eq!(run(10, 1, Line::AtMost(n(10))), (true, n(10), half.neg()));
        // Short of it, moving away past it, and at rest on it.
        assert_eq!(run(9, 1, Line::AtMost(n(10))), (false, n(9), n(1)));
        assert_eq!(run(12, -1, Line::AtMost(n(10))), (false, n(10), n(-1)));
        assert_eq!(run(10, 0, Line::AtMost(n(10))), (false, n(10), n(0)));
    }

    /// A thousand steps of each helper, every value in order.
    fn thousand_steps() -> Vec<(&'static str, Vec<i64>)> {
        let each = |f: &dyn Fn(i64) -> Fx| (0..1000).map(|i| f(i).0).collect::<Vec<_>>();
        // Places all over, of both signs, from a fixed stride.
        let far = |i: i64| Fx((i * 0x9E37_79B9) % 0x400_0000 - 0x200_0000);

        let (mut x, mut v) = (Fx::ZERO, n(9));
        let mut slid = Vec::new();
        for _ in 0..1000 {
            slide(&mut x, &mut v, Fx(0x25B));
            slid.extend([x.0, v.0]);
        }
        let (mut x, mut v) = (n(-40), n(3));
        let mut sprung = Vec::new();
        for _ in 0..1000 {
            spring(&mut x, &mut v, Fx(0xA_1234), Fx(0x6A7), Fx(0x1B5));
            sprung.extend([x.0, v.0]);
        }
        let (mut x, mut v) = (n(5), Fx(0x7_3219));
        let mut bounced = Vec::new();
        for _ in 0..1000 {
            x = x.add(v);
            let hit = bounce(&mut x, &mut v, Line::AtMost(n(200)), Fx(0xFD71))
                | bounce(&mut x, &mut v, Line::AtLeast(n(3)), Fx(0xFE20));
            bounced.extend([x.0, v.0, i64::from(hit)]);
        }
        vec![
            ("sin", each(&|i| sin(Fx(i * 197 - 70_000)))),
            ("cos", each(&|i| cos(Fx(i * 197 - 70_000)))),
            ("atan2", each(&|i| atan2(far(i), far(i + 7)))),
            ("length", each(&|i| length(far(i), far(i + 7)))),
            ("sqrt", each(&|i| Fx(i * i * i * 91).sqrt())),
            ("div", each(&|i| far(i).div(Fx((i - 500) * 1237)))),
            (
                "mul_toward_zero",
                each(&|i| far(i).mul_toward_zero(far(i + 7))),
            ),
            ("slide", slid),
            ("spring", sprung),
            ("bounce", bounced),
        ]
    }

    /// The BLAKE3 hash of each run of [`thousand_steps`], its values as
    /// little-endian 64-bit integers, so one different bit of one value
    /// fails. This same test runs natively and in wasm (docs/game-maths.md),
    /// and both must give what is written here.
    const RECORDED: [(&str, &str); 10] = [
        (
            "sin",
            "c901a8440abe8884b788c70494166cedfd0bd03dc86e6be67882fa6136e14f51",
        ),
        (
            "cos",
            "d039b0c30d7867f915aba4504631f3c54c9146b4dc861cc59d4cede2185ecc81",
        ),
        (
            "atan2",
            "1680056dfb8d489dd26206d5869b3c2bd7e98506235ada422c2e18285f7450eb",
        ),
        (
            "length",
            "ca22efd0a8ff0c6117f9141eae46ae17b328b07624d867fec3ef8d154a1dce38",
        ),
        (
            "sqrt",
            "34c50d02bc6e71677ddfbf9559edc77894a883ee9d11398fbe52b6a2be709eb4",
        ),
        (
            "div",
            "1d49e68e24bfe4416343a4a2e5b591d017a8ade9de798c5cbd91d7eee13f81b7",
        ),
        (
            "mul_toward_zero",
            "c14e32d002a2c4524ccb08e7a693e01be2b7d090e5e4f022fa9dc3f3d6fe4261",
        ),
        (
            "slide",
            "0022abc27ac1c30aacdef2f5952915f59e62d82d7ccbaf0eda3495dfcb735aac",
        ),
        (
            "spring",
            "5dd8ec63a1a57b9986d2dbf9e2f5386cbeb745f169273ff490f2f8745badf428",
        ),
        (
            "bounce",
            "90003b60d7310553a7c115a7cb0910c208c127d64a140adec943382fdc0bd853",
        ),
    ];

    #[test]
    fn a_thousand_steps_of_each_helper_give_the_recorded_values() {
        let got: Vec<_> = thousand_steps()
            .into_iter()
            .map(|(name, values)| {
                let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
                (name, blake3::hash(&bytes).to_hex().to_string())
            })
            .collect();
        let got: Vec<_> = got.iter().map(|(n, h)| (*n, h.as_str())).collect();
        assert_eq!(got, RECORDED, "\n{got:#?}");
    }
}
