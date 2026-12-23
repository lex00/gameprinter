use super::super::{At, Perspective, Placing, Thing};
use super::*;

/// `d` degrees.
fn deg(d: i64) -> Fx {
    Fx(d.rem_euclid(360) * FINE / 360)
}

fn w(across: i64, along: i64, up: i64) -> World {
    World { across, along, up }
}

fn camera(heading: i64, pitch: i64, roll: i64) -> Camera {
    Camera {
        vanish: [128, 90],
        focal: 160,
        at: w(300, 500, 48),
        heading: deg(heading),
        pitch: deg(pitch),
        roll: deg(roll),
        tracks: vec![],
    }
}

/// What the sums should give, in floating point: across and down the window
/// in game pixels, and how far ahead.
fn exact(c: &Camera, p: World) -> [f64; 3] {
    exact_at(c, [p.across, p.along, p.up].map(|v| v as f64))
}

fn exact_at(c: &Camera, p: [f64; 3]) -> [f64; 3] {
    let a = |v: Fx| v.raw() as f64 / FINE as f64 * std::f64::consts::TAU;
    let ((sh, ch), (sp, cp), (sr, cr)) = (
        a(c.heading).sin_cos(),
        a(c.pitch).sin_cos(),
        a(c.roll).sin_cos(),
    );
    let d = [
        p[0] - c.at.across as f64,
        p[1] - c.at.along as f64,
        p[2] - c.at.up as f64,
    ];
    let (right, level) = (d[0] * ch - d[1] * sh, d[0] * sh + d[1] * ch);
    let (up, ahead) = (d[2] * cp - level * sp, level * cp + d[2] * sp);
    let f = c.focal as f64 / ahead;
    [
        c.vanish[0] as f64 + f * (right * cr - up * sr),
        c.vanish[1] as f64 - f * (right * sr + up * cr),
        ahead,
    ]
}

/// The turns a camera is tried at.
fn poses() -> Vec<Camera> {
    let mut out = Vec::new();
    for h in [0, 37, 90, 144, 215, 301] {
        for (p, r) in [(0, 0), (-12, 0), (9, 0), (0, 15), (-20, -25), (6, 40)] {
            out.push(camera(h, p, r));
        }
    }
    out
}

/// The lines of a camera's plane as a fixed view says them: the step down
/// the one at the window's middle, `mid` game pixels from the left, all
/// through a line. That each knows its horizon is a camera's alone.
fn as_fixed(lines: &[Slant], mid: i64) -> Vec<Slant> {
    lines
        .iter()
        .map(|&[row, x, y, dx, dy, ex, ey, off]| {
            assert_ne!(off, 0);
            let at = |e: i64, d: i64| {
                let less = nearest(i128::from(mid * d) * F, i128::from(off));
                e - less as i64
            };
            [row, x, y, dx, dy, at(ex, dx), at(ey, dy), 0]
        })
        .collect()
}

/// Whether two planes' lines are the same, to what a rounded step across
/// leaves in the step down.
fn same_lines(a: &[Slant], b: &[Slant]) {
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(b) {
        assert_eq!((&a[..5], a[7]), (&b[..5], b[7]));
        for k in [5, 6] {
            let most = 300 + a[k].abs() / 10_000;
            assert!((a[k] - b[k]).abs() <= most, "{a:?} {b:?}");
        }
    }
}

/// A camera with none of the three turns is the fixed one: the same points,
/// the same lines of a plane, the same order.
#[test]
fn a_camera_that_does_not_turn_is_the_fixed_one() {
    let fixed = Perspective {
        vanish: [128, 90],
        focal: 160,
        height: 48,
        eye: 500,
        less: true,
        tracks: vec![[0, -80], [1, 40]],
    };
    let c = Camera {
        at: w(0, 500, 48),
        tracks: fixed.tracks.clone(),
        ..camera(0, 0, 0)
    };
    let (a, b) = (
        Placing::Perspective(fixed.clone()),
        Placing::Camera(c.clone()),
    );
    let mut things = Vec::new();
    for distance in (400..3000).step_by(7) {
        for (lane, across, height) in [(0, None, 0), (1, None, 31), (0, Some(-333), 90)] {
            let at = At {
                lane,
                across,
                distance,
                height,
            };
            assert_eq!(a.point(at), b.point(at), "{at:?}");
            things.push(Thing {
                lane: Some(lane),
                across,
                distance,
                height,
                ..Thing::default()
            });
        }
    }
    assert_eq!(a.order(&things), b.order(&things));
    for height in [0, 100, -30] {
        let p = Plane {
            height,
            along: 77,
            across: 130,
            size: [64, 40],
        };
        let seen = c.plane(&p, [256, 224]).unwrap();
        same_lines(
            &as_fixed(&seen.lines, 128),
            &fixed.turned(&p, Fx::ZERO, [256, 224]),
        );
        assert_eq!(seen.transform, None);
        assert_eq!([seen.cover[0], seen.cover[2]], [0, 256]);
    }
    // Turned on the spot, a plane is the one `turned` makes.
    for h in [1, 45, 133, 300] {
        let c = Camera {
            heading: deg(h),
            ..c.clone()
        };
        let p = Plane {
            height: 0,
            along: 77,
            across: 130,
            size: [64, 40],
        };
        // `turned` leaves the camera's place along the lanes as it was.
        let lines = c.plane(&p, [256, 224]).unwrap().lines;
        same_lines(
            &as_fixed(&lines, 128),
            &fixed.turned(&p, deg(h), [256, 224]),
        );
    }
}

/// Every point is where the sums of a camera put it, to a sixteenth of a
/// pixel for what is not far off the window, and a thing behind it has none.
#[test]
fn a_place_goes_where_the_camera_s_sums_put_it() {
    let (mut shown, mut worst) = (0, 0f64);
    for c in poses() {
        for i in 0..400i64 {
            let p = w(
                300 + (i * 97) % 801 - 400,
                500 + (i * 53) % 907 - 450,
                (i * 31) % 60 - 5,
            );
            let [x, y, ahead] = exact(&c, p);
            let Some(q) = c.point(p) else {
                assert!(ahead < 160.0 / 63.0, "{p:?} is {ahead} ahead of {c:?}");
                continue;
            };
            assert!(ahead > 160.0 / 65.0);
            let scale = 160.0 / ahead * 1024.0;
            // The sines are within 2/65536, so ahead is within a 25th of a step.
            assert!((q.scale as f64 - scale).abs() <= 1.0 + scale * 0.04 / ahead);
            if (-128.0..384.0).contains(&x) && (-128.0..384.0).contains(&y) {
                shown += 1;
                let off = [q.x as f64 / 16.0 - x, q.y as f64 / 16.0 - y];
                worst = worst.max(off[0].hypot(off[1]));
            }
            // And back, by its height, when it is not seen edge on.
            if p.up == 48 {
                continue;
            }
            let (_, back) = c.meet([q.x, q.y], [None, None, Some(p.up)]).unwrap();
            let [bx, by, _] = exact(&c, back);
            // A whole step each way is as near as a place comes.
            let step = [w(1, 0, 0), w(0, 1, 0)].map(|d| {
                let [dx, dy, _] = exact(&c, w(p.across + d.across, p.along + d.along, p.up));
                (dx - x).hypot(dy - y)
            });
            assert!(
                (bx - x).hypot(by - y) < step[0] + step[1] + 0.2,
                "{p:?} {back:?}"
            );
        }
    }
    println!("{shown} points, at worst {worst:.4} of a pixel off");
    assert!(shown > 1000 && worst < 0.1, "{shown} {worst}");
}

/// A spot of a plane is drawn where the plane's line of its row has it: the
/// rows' own pixels, taken back through the lean, show the picture's point
/// that is there.
#[test]
fn a_plane_shows_each_spot_where_the_camera_puts_it() {
    let p = Plane {
        height: 0,
        along: 1024,
        across: 1024,
        size: [1024, 1024],
    };
    let mut seen = 0;
    for c in poses() {
        let Some(s) = c.plane(&p, [256, 224]) else {
            continue;
        };
        assert!(s.lines.windows(2).all(|l| l[0][0] + 1 == l[1][0]));
        assert_eq!(s.lines[0][0], s.cover[1]);
        assert_eq!(s.lines.len() as i64, s.cover[3]);
        for l in s.lines.iter().step_by(9) {
            for px in (s.cover[0]..s.cover[0] + s.cover[2]).step_by(31) {
                // The middle of the line under the pixel, leaned.
                let (x, y) = (px as f64, l[0] as f64 + 0.5);
                let mid = [0, 1].map(|k| s.cover[k] as f64 + s.cover[k + 2] as f64 / 2.0);
                let t = s
                    .transform
                    .unwrap_or(super::super::IDENTITY)
                    .map(|v| v as f64);
                let (dx, dy) = (x - mid[0], y - mid[1]);
                let on = [
                    mid[0] + (t[0] * dx + t[2] * dy) / 1024.0 + t[4] / 16.0,
                    mid[1] + (t[1] * dx + t[3] * dy) / 1024.0 + t[5] / 16.0,
                ];
                // The world's spot there, a step to a pixel of the picture.
                let step = (px - s.cover[0]) as f64;
                let u = (l[1] as f64 + l[3] as f64 * step) / 65536.0 - 512.0;
                let v = -(l[2] as f64 + l[4] as f64 * step) / 65536.0;
                // The picture repeats: the copy by the spot the camera has.
                let at = on.map(|v| (v * 16.0).round() as i64);
                let Some((_, g)) = c.meet(at, [None, None, Some(0)]) else {
                    continue;
                };
                let near = |v: f64, to: i64| v + ((to as f64 - v) / 1024.0).round() * 1024.0;
                let place = [near(u, g.across), near(v, g.along), 0.0];
                let [x, y, ahead] = exact_at(&c, place);
                // The turn is in 1024ths, so a line's end is a tenth of a
                // pixel off at most, and that is more of the way to the
                // horizon the nearer it is.
                let under = 160.0 * 48.0 / ahead;
                let off = (x - on[0]).hypot(y - on[1]);
                assert!(
                    off < 0.3 + 0.1 * 180.0 / under,
                    "{off} px at {on:?}, {place:?} of {c:?}"
                );
                seen += 1;
            }
        }
    }
    assert!(seen > 3000, "{seen}");
}

/// All through a line the plane is where the camera has it, at the window's
/// sides as at its middle, for a floor and a ceiling (GitHub issue 362).
#[test]
fn a_line_has_the_plane_s_own_steps_down_it() {
    let (mut seen, mut worst, mut even) = (0, 0f64, 0f64);
    for c in poses().into_iter().filter(|c| c.roll == Fx::ZERO) {
        for height in [0, 200] {
            let p = Plane {
                height,
                along: 1024,
                across: 1024,
                size: [1024, 1024],
            };
            let Some(s) = c.plane(&p, [256, 224]) else {
                continue;
            };
            for l in &s.lines {
                let [x, y, dx, dy, ex, ey, off] =
                    [1, 2, 3, 4, 5, 6, 7].map(|k| l[k] as f64 / 65536.0);
                for t in [-0.45, -0.2, 0.0, 0.3, 0.45] {
                    // The first row of an image at a scale of 4 is an eighth
                    // under the horizon. The nearer it is, the more the
                    // sines' own rounding is of the way there.
                    if (off + t) * off.signum() < 0.125 {
                        continue;
                    }
                    let k = off / (off + t);
                    for px in [0.0, 60.0, 128.0, 256.0] {
                        // Where the row is `t` down, and where what a painter
                        // has there is on the window. The picture repeats: the
                        // copy is the one by the ray's own spot.
                        let on = [px, l[0] as f64 + 0.5 + t];
                        let a = |v: Fx| v.raw() as f64 / 65536.0 * std::f64::consts::TAU;
                        let ((sh, ch), (sp, cp)) = (a(c.heading).sin_cos(), a(c.pitch).sin_cos());
                        let (r, over) = (on[0] - 128.0, 90.0 - on[1]);
                        let level = 160.0 * cp - over * sp;
                        let far = (height - 48) as f64 / (160.0 * sp + over * cp);
                        let want = [
                            300.0 + far * (r * ch + level * sh),
                            500.0 + far * (level * ch - r * sh),
                        ];
                        let off_by = |[u, v]: [f64; 2]| {
                            let near = |v: f64, to: f64| v + ((to - v) / 1024.0).round() * 1024.0;
                            let place =
                                [near(u - 512.0, want[0]), near(-v, want[1]), height as f64];
                            let [x, y, _] = exact_at(&c, place);
                            (x - on[0]).hypot(y - on[1])
                        };
                        let put =
                            off_by([x + ex * t * k + dx * k * px, y + ey * t * k + dy * k * px]);
                        worst = worst.max(put);
                        // As it was: the step down at the middle all through.
                        let [mx, my] = [ex - 128.0 * dx / off, ey - 128.0 * dy / off];
                        even = even.max(off_by([x + mx * t + dx * px, y + my * t + dy * px]));
                        seen += 1;
                    }
                }
            }
        }
    }
    println!("{seen} points, at worst {worst:.4} px off, {even:.4} with one step down a line");
    assert!(seen > 10_000 && worst < 0.7 && even > 4.0, "{seen} {worst}");
}

/// A plane over the camera is seen above the horizon, one under it below,
/// and the first row of the ground is at the horizon.
#[test]
fn the_horizon_goes_with_the_pitch() {
    let p = |height| Plane {
        height,
        along: 64,
        across: 64,
        size: [64, 64],
    };
    let mut rows = Vec::new();
    for pitch in [-20, -7, 0, 5, 14] {
        let c = camera(70, pitch, 0);
        let y = super::super::round(c.horizon().unwrap(), SUB);
        assert_eq!(c.plane(&p(0), [256, 224]).unwrap().lines[0][0], y.max(0));
        let sky = c
            .plane(&p(200), [256, 224])
            .map(|s| s.lines.last().unwrap()[0]);
        assert_eq!(sky, (y > 0).then_some(y - 1), "{pitch}");
        rows.push(y);
    }
    assert!(rows.windows(2).all(|r| r[0] < r[1]), "{rows:?}");
    // Straight down there is no horizon, and the ground is everywhere.
    let c = camera(70, -90, 0);
    assert_eq!(c.horizon(), None);
    assert_eq!(c.plane(&p(0), [256, 224]).unwrap().lines.len(), 224);
    assert_eq!(c.plane(&p(200), [256, 224]), None);
    // One as high as the camera is seen edge on.
    assert_eq!(camera(0, 0, 0).plane(&p(48), [256, 224]), None);
}

/// The window is covered at every lean: each of its corners is in the box
/// when it is turned back.
#[test]
fn a_leaning_plane_covers_the_window() {
    for roll in (-180..180).step_by(17) {
        let c = camera(20, -90, roll);
        let s = c
            .plane(
                &Plane {
                    height: 0,
                    along: 64,
                    across: 64,
                    size: [64, 64],
                },
                [256, 224],
            )
            .unwrap();
        let Some([a, b, cc, d, e, f]) = s.transform else {
            assert_eq!(roll, 0);
            continue;
        };
        let [x0, y0, bw, bh] = s.cover.map(|v| v as f64);
        let det = (a * d - b * cc) as f64 / 1048576.0;
        for (x, y) in [(0.0, 0.0), (256.0, 0.0), (0.0, 224.0), (256.0, 224.0)] {
            let (x, y) = (
                x - x0 - bw / 2.0 - e as f64 / 16.0,
                y - y0 - bh / 2.0 - f as f64 / 16.0,
            );
            let u = (d as f64 * x - cc as f64 * y) / 1024.0 / det;
            let v = (a as f64 * y - b as f64 * x) / 1024.0 / det;
            assert!(u.abs() < bw / 2.0 && v.abs() < bh / 2.0, "{roll}: {u} {v}");
        }
    }
}

/// The angle a thing is seen from: its front, right side, back and left.
#[test]
fn a_thing_is_seen_from_the_side_the_camera_is_on() {
    let thing = w(300, 500, 0);
    let at = |across, along| Camera {
        at: w(across, along, 48),
        ..camera(0, 0, 0)
    };
    // It faces along: the camera past it sees its front.
    for (c, degrees) in [
        (at(300, 900), 0),
        (at(700, 500), 90),
        (at(300, 100), 180),
        (at(-100, 500), 270),
        (at(500, 700), 45),
    ] {
        assert_eq!(c.sees(thing, Fx::ZERO), deg(degrees), "{:?}", c.at);
        // Turned to its right by 90, what was its right side is its front.
        assert_eq!(c.sees(thing, deg(90)), deg(degrees - 90));
    }
    let four = [0, 90, 180, 270].map(deg);
    let pick = |d| nearest_angle(&four, deg(d)).unwrap();
    assert_eq!(
        [0, 44, 46, 200, 314, 316, 359].map(pick),
        [0, 0, 1, 2, 3, 0, 0]
    );
    assert_eq!(nearest_angle(&[], Fx::ZERO), None);
    // Half way between two it is the first.
    assert_eq!(nearest_angle(&four, deg(45)), Some(0));
    // A camera that does not turn sees a thing from an angle too.
    let hall = Placing::Perspective(Perspective {
        vanish: [128, 80],
        focal: 200,
        height: 60,
        eye: 0,
        less: false,
        tracks: vec![[0, 0]],
    });
    let at = |distance, across| At {
        across: Some(across),
        distance,
        ..At::default()
    };
    // It looks toward the smaller distances, and so does what faces 0.
    assert_eq!(hall.seen_from(at(-100, 0), Fx::ZERO), Some(deg(180)));
    assert_eq!(hall.seen_from(at(-100, 100), Fx::ZERO), Some(deg(225)));
}

/// A place given by how far across it is goes there and back, in a fixed
/// camera's view and a turned one's, by its height, its distance or its side.
#[test]
fn a_place_across_is_found_again() {
    let hall = |less| {
        Placing::Perspective(Perspective {
            vanish: [128, 80],
            focal: 200,
            height: 60,
            eye: if less { -100 } else { 700 },
            less,
            tracks: vec![],
        })
    };
    for v in [hall(true), hall(false), Placing::Camera(camera(25, -8, 12))] {
        let mut n = 0;
        for (across, distance, height) in
            [(-40, 60, 0), (333, 640, 20), (420, 700, 90), (5, 300, 0)]
        {
            let Some(p) = v
                .point(At {
                    lane: 9,
                    across: Some(across),
                    distance,
                    height,
                })
                .unwrap()
            else {
                continue;
            };
            n += 1;
            let want = [across, distance, height];
            for k in 0..3 {
                let mut known = [None; 3];
                known[k] = Some(want[k]);
                let (off, got) = v.meet_across([p.x, p.y], known).unwrap();
                assert!(off <= 128, "{want:?} by {k}: {got:?} is {off} off");
                for i in 0..3 {
                    assert!((got[i] - want[i]).abs() <= 8, "{want:?} by {k}: {got:?}");
                }
            }
        }
        assert!(n >= 2, "{n}");
        assert!(v.meet_across([0, 0], [None; 3]).is_none());
    }
    let flat = Placing::Oblique(super::super::Oblique::default());
    assert!(
        flat.point(At {
            across: Some(1),
            ..At::default()
        })
        .is_err()
    );
}
