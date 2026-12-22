//! Sine, cosine, arctangent and length in fixed point, from tables written
//! below as whole numbers, so every machine gets the same bits
//! (docs/game-maths.md).
//!
//! An angle is an [`Fx`] in turns: [`Fx::ONE`] is a whole turn and 0.25 a
//! quarter. 0 points right (+x) and angles grow toward +y, which is down on
//! the screen, so a growing angle turns clockwise as seen. Any angle is
//! taken: a sine reads its fraction alone, so an angle that only ever grows
//! needs no wrapping by the game.

use crate::fx::{FRAC_BITS, Fx};

const QUARTER: i64 = Fx::ONE.0 / 4;
const HALF: i64 = Fx::ONE.0 / 2;

/// `round(65536 * sin(i / 1024 turn))`: a quarter turn and its end.
static SINE: [i32; 257] = [
    0, 402, 804, 1206, 1608, 2010, 2412, 2814, 3216, 3617, 4019, 4420, 4821, 5222, 5623, 6023,
    6424, 6824, 7224, 7623, 8022, 8421, 8820, 9218, 9616, 10014, 10411, 10808, 11204, 11600, 11996,
    12391, 12785, 13180, 13573, 13966, 14359, 14751, 15143, 15534, 15924, 16314, 16703, 17091,
    17479, 17867, 18253, 18639, 19024, 19409, 19792, 20175, 20557, 20939, 21320, 21699, 22078,
    22457, 22834, 23210, 23586, 23961, 24335, 24708, 25080, 25451, 25821, 26190, 26558, 26925,
    27291, 27656, 28020, 28383, 28745, 29106, 29466, 29824, 30182, 30538, 30893, 31248, 31600,
    31952, 32303, 32652, 33000, 33347, 33692, 34037, 34380, 34721, 35062, 35401, 35738, 36075,
    36410, 36744, 37076, 37407, 37736, 38064, 38391, 38716, 39040, 39362, 39683, 40002, 40320,
    40636, 40951, 41264, 41576, 41886, 42194, 42501, 42806, 43110, 43412, 43713, 44011, 44308,
    44604, 44898, 45190, 45480, 45769, 46056, 46341, 46624, 46906, 47186, 47464, 47741, 48015,
    48288, 48559, 48828, 49095, 49361, 49624, 49886, 50146, 50404, 50660, 50914, 51166, 51417,
    51665, 51911, 52156, 52398, 52639, 52878, 53114, 53349, 53581, 53812, 54040, 54267, 54491,
    54714, 54934, 55152, 55368, 55582, 55794, 56004, 56212, 56418, 56621, 56823, 57022, 57219,
    57414, 57607, 57798, 57986, 58172, 58356, 58538, 58718, 58896, 59071, 59244, 59415, 59583,
    59750, 59914, 60075, 60235, 60392, 60547, 60700, 60851, 60999, 61145, 61288, 61429, 61568,
    61705, 61839, 61971, 62101, 62228, 62353, 62476, 62596, 62714, 62830, 62943, 63054, 63162,
    63268, 63372, 63473, 63572, 63668, 63763, 63854, 63944, 64031, 64115, 64197, 64277, 64354,
    64429, 64501, 64571, 64639, 64704, 64766, 64827, 64884, 64940, 64993, 65043, 65091, 65137,
    65180, 65220, 65259, 65294, 65328, 65358, 65387, 65413, 65436, 65457, 65476, 65492, 65505,
    65516, 65525, 65531, 65535, 65536,
];

/// `round(65536 * atan(i / 256))`, in turns: the slopes from 0 to 1.
static ARCTANGENT: [i32; 257] = [
    0, 41, 81, 122, 163, 204, 244, 285, 326, 367, 407, 448, 489, 529, 570, 610, 651, 692, 732, 773,
    813, 854, 894, 935, 975, 1015, 1056, 1096, 1136, 1177, 1217, 1257, 1297, 1337, 1377, 1417,
    1457, 1497, 1537, 1577, 1617, 1656, 1696, 1736, 1775, 1815, 1854, 1894, 1933, 1973, 2012, 2051,
    2090, 2129, 2168, 2207, 2246, 2285, 2324, 2363, 2401, 2440, 2478, 2517, 2555, 2594, 2632, 2670,
    2708, 2746, 2784, 2822, 2860, 2897, 2935, 2973, 3010, 3047, 3085, 3122, 3159, 3196, 3233, 3270,
    3307, 3344, 3380, 3417, 3453, 3490, 3526, 3562, 3599, 3635, 3670, 3706, 3742, 3778, 3813, 3849,
    3884, 3920, 3955, 3990, 4025, 4060, 4095, 4129, 4164, 4199, 4233, 4267, 4302, 4336, 4370, 4404,
    4438, 4471, 4505, 4539, 4572, 4605, 4639, 4672, 4705, 4738, 4771, 4803, 4836, 4869, 4901, 4933,
    4966, 4998, 5030, 5062, 5094, 5125, 5157, 5188, 5220, 5251, 5282, 5313, 5344, 5375, 5406, 5437,
    5467, 5498, 5528, 5559, 5589, 5619, 5649, 5679, 5708, 5738, 5768, 5797, 5826, 5856, 5885, 5914,
    5943, 5972, 6000, 6029, 6058, 6086, 6114, 6142, 6171, 6199, 6227, 6254, 6282, 6310, 6337, 6365,
    6392, 6419, 6446, 6473, 6500, 6527, 6554, 6580, 6607, 6633, 6660, 6686, 6712, 6738, 6764, 6790,
    6815, 6841, 6867, 6892, 6917, 6943, 6968, 6993, 7018, 7043, 7068, 7092, 7117, 7141, 7166, 7190,
    7214, 7238, 7262, 7286, 7310, 7334, 7358, 7381, 7405, 7428, 7451, 7475, 7498, 7521, 7544, 7566,
    7589, 7612, 7635, 7657, 7679, 7702, 7724, 7746, 7768, 7790, 7812, 7834, 7856, 7877, 7899, 7920,
    7942, 7963, 7984, 8005, 8026, 8047, 8068, 8089, 8110, 8131, 8151, 8172, 8192,
];

/// The table's value at `at`, which is `k << bits` at entry `k`, on a
/// straight line between entries and rounded to the nearest.
fn between(table: &[i32; 257], at: i64, bits: u32) -> i64 {
    let (k, rest) = ((at >> bits) as usize, at & ((1 << bits) - 1));
    let v = i64::from(table[k]);
    if rest == 0 {
        return v;
    }
    let rise = i64::from(table[k + 1]) - v;
    v + ((rise * rest + (1 << (bits - 1))) >> bits)
}

/// The sine of an angle in turns, from -1 to 1, within 2/65536 of the true
/// value.
pub fn sin(angle: Fx) -> Fx {
    let at = angle.frac();
    let (half, sign) = if at >= HALF { (at - HALF, -1) } else { (at, 1) };
    // Up to the quarter, then back down.
    let q = half.min(HALF - half);
    Fx(sign * between(&SINE, q, FRAC_BITS - 10))
}

/// The cosine of an angle in turns: the sine a quarter turn on.
pub fn cos(angle: Fx) -> Fx {
    sin(angle.add(Fx(QUARTER)))
}

/// The angle, in turns from -0.5 to 0.5, of the way from 0, 0 to `x`, `y`:
/// the `a` for which `cos(a)` and `sin(a)` point there. It takes `y` first,
/// as the usual `atan2` does. 0, 0 points nowhere and gives 0. Within
/// 2/65536 of a turn of the true angle.
pub fn atan2(y: Fx, x: Fx) -> Fx {
    let (ax, ay) = (x.0.unsigned_abs(), y.0.unsigned_abs());
    let (low, high) = (ax.min(ay), ax.max(ay));
    if high == 0 {
        return Fx::ZERO;
    }
    let slope = ((u128::from(low) << FRAC_BITS) + u128::from(high / 2)) / u128::from(high);
    let mut a = between(&ARCTANGENT, slope as i64, FRAC_BITS - 8);
    if ay > ax {
        a = QUARTER - a;
    }
    if x.0 < 0 {
        a = HALF - a;
    }
    Fx(if y.0 < 0 { -a } else { a })
}

/// How long the way from 0, 0 to `x`, `y` is, rounded down: a speed from its
/// parts across and down. Exact for small and large parts alike, where
/// `x * x + y * y` would lose the small and wrap the large; one too long for
/// an [`Fx`] gives the largest.
pub fn length(x: Fx, y: Fx) -> Fx {
    let square = |v: Fx| u128::from(v.0.unsigned_abs()).pow(2);
    let root = (square(x) + square(y)).isqrt();
    Fx(i64::try_from(root).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const ONE: f64 = 65536.0;

    #[test]
    fn sine_and_cosine_are_within_their_bound_at_every_angle() {
        let mut worst = 0f64;
        for raw in 0..=Fx::ONE.0 {
            let a = raw as f64 / ONE * TAU;
            worst = worst
                .max((sin(Fx(raw)).0 as f64 - a.sin() * ONE).abs())
                .max((cos(Fx(raw)).0 as f64 - a.cos() * ONE).abs());
        }
        println!("worst {worst}/65536");
        // One part in 4096 is 16/65536.
        assert!(worst <= 2.0, "{worst}/65536");
    }

    #[test]
    fn sine_is_exact_at_the_quarters_and_odd_and_repeats() {
        let at = |raw| sin(Fx(raw));
        assert_eq!(at(0), Fx::ZERO);
        assert_eq!(at(QUARTER), Fx::ONE);
        assert_eq!(at(HALF), Fx::ZERO);
        assert_eq!(at(-QUARTER), Fx::from_int(-1));
        assert_eq!(cos(Fx::ZERO), Fx::ONE);
        assert_eq!(cos(Fx(HALF)), Fx::from_int(-1));
        for raw in (0..Fx::ONE.0).step_by(37) {
            assert_eq!(at(-raw), at(raw).neg());
            assert_eq!(at(raw + 5 * Fx::ONE.0), at(raw));
        }
        // The ends of what an Fx holds.
        assert_eq!(cos(Fx(i64::MAX)), at(QUARTER - 1));
        assert_eq!(at(i64::MIN), Fx::ZERO);
    }

    #[test]
    fn arctangent_is_within_its_bound_all_round() {
        let mut worst = 0f64;
        for size in [40.0, 3_000.0, 65_536.0, 9e9, 9e18] {
            for i in 0..5000 {
                let a = f64::from(i) / 5000.0 * TAU;
                let (x, y) = ((a.cos() * size) as i64, (a.sin() * size) as i64);
                let want = (y as f64).atan2(x as f64) / TAU * ONE;
                let off = (atan2(Fx(y), Fx(x)).0 as f64 - want).abs();
                // Half a turn either way is one direction.
                worst = worst.max(off.min(ONE - off));
            }
        }
        println!("worst {worst}/65536 of a turn");
        assert!(worst <= 2.0, "{worst}/65536 of a turn");
        let n = Fx::from_int;
        assert_eq!(atan2(n(0), n(0)), Fx::ZERO);
        assert_eq!(atan2(n(0), n(5)), Fx::ZERO);
        assert_eq!(atan2(n(5), n(0)), Fx(QUARTER));
        assert_eq!(atan2(n(0), n(-5)), Fx(HALF));
        assert_eq!(atan2(n(-5), n(0)), Fx(-QUARTER));
        assert_eq!(atan2(n(3), n(3)), Fx(QUARTER / 2));
        assert_eq!(atan2(Fx(i64::MIN), Fx(i64::MIN)), Fx(-HALF * 3 / 4));
    }

    #[test]
    fn length_is_the_root_of_the_squares() {
        let n = Fx::from_int;
        assert_eq!(length(n(3), n(-4)), n(5));
        assert_eq!(length(Fx(3), Fx(4)), Fx(5), "small parts count");
        assert_eq!(length(n(3 << 40), n(4 << 40)), n(5 << 40));
        assert_eq!(length(Fx::ZERO, Fx::ZERO), Fx::ZERO);
        assert_eq!(length(Fx(i64::MIN), Fx(i64::MIN)), Fx(i64::MAX));
    }
}
