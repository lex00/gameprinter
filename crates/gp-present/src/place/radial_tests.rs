//! A radial view's sums (GitHub issue 342), against floating point.

use super::*;
use crate::place::{Placing, Thing};

/// Lanes at every ten degrees and at some odd ones, the ground seen from
/// straight above or, with `down` under [`ONE`], from the side.
fn view(down: i64) -> Radial {
    let angles = (0..36).map(|k| k * 10).chain([7, 61, 123, 299]);
    Radial {
        origin: [128, 120],
        start: 12,
        along: [ONE, down],
        up: [0, -ONE],
        circle: 360,
        rays: angles
            .map(|a| Ray {
                lane: a,
                angle: Fx::from_raw(a * FINE / 360),
            })
            .collect(),
    }
}

fn at(lane: i64, distance: i64, height: i64) -> At {
    At {
        lane,
        across: None,
        distance,
        height,
    }
}

#[test]
fn a_lane_runs_straight_at_any_angle() {
    let mut worst = 0f64;
    for down in [ONE, 600] {
        let r = view(down);
        let v = Placing::Radial(r.clone());
        for ray in &r.rays {
            let (sin, cos) = (ray.lane as f64).to_radians().sin_cos();
            for distance in 0..200 {
                let p = v.point(at(ray.lane, distance, 9)).unwrap().unwrap();
                assert_eq!((p.x % SUB, p.y % SUB, p.scale, p.turn), (0, 0, ONE, 0));
                let out = (distance + 12) as f64;
                let want = [
                    128.0 + out * sin,
                    120.0 + out * cos * down as f64 / ONE as f64 - 9.0,
                ];
                for (g, w) in [p.x, p.y].into_iter().zip(want) {
                    worst = worst.max((g as f64 / SUB as f64 - w).abs());
                }
            }
        }
    }
    println!("off its line, game pixels: {worst:.4} at most");
    // The nearest whole pixel, and the hundredths of its angle's rounding.
    assert!(worst < 0.52, "{worst}");
    let r = Placing::Radial(view(ONE));
    let on = |lane| {
        let p = r.point(at(lane, 88, 0)).unwrap().unwrap();
        [p.x / SUB, p.y / SUB]
    };
    assert_eq!(
        [on(0), on(90), on(180), on(270)],
        [[128, 220], [228, 120], [128, 20], [28, 120]]
    );
    // Numbers at the ends of what a record and a body may hold.
    let far = Placing::Radial(Radial {
        origin: [1 << 20, -(1 << 20)],
        start: 1 << 20,
        along: [1 << 20; 2],
        up: [1 << 20; 2],
        ..view(ONE)
    });
    for n in [i64::MAX, i64::MIN] {
        assert!(far.point(at(61, n, n)).unwrap().is_some());
        assert!(far.back([n, n], n).is_some());
        let _ = far.meet([n, n], 61, None, None);
        let _ = far.on_lanes([n, n], n);
    }
}

/// A thing drawn for the lane straight down lies along each lane when it is
/// turned with it, on a slanted ground too.
#[test]
fn a_turn_lays_a_thing_along_its_lane() {
    for down in [ONE, 600] {
        let r = view(down);
        for ray in &r.rays {
            let p = Point {
                x: 0,
                y: 0,
                scale: ONE,
                turn: r.turn(ray.lane).unwrap(),
            };
            let [x, y] = p.carry([0, 100 * SUB]).map(|v| v as f64);
            let (sin, cos) = (ray.lane as f64).to_radians().sin_cos();
            let (wx, wy) = (sin, cos * down as f64 / ONE as f64);
            let off = (x * wy - y * wx) / wx.hypot(wy) / SUB as f64;
            assert!(
                off.abs() < 0.1 && x * wx + y * wy > 0.0,
                "{}: {off}",
                ray.lane
            );
        }
    }
    assert_eq!(view(ONE).turn(0), Ok(0));
    assert_eq!(view(ONE).turn(90), Ok(FINE * 3 / 4));
    assert!(view(ONE).turn(5).is_err());
    assert_eq!(Placing::Radial(view(ONE)).lane_turn(5), 0);
}

/// The angle a thing is seen from is its lane's less the way it faces.
#[test]
fn a_thing_shows_the_side_its_lane_s_angle_says() {
    let v = Placing::Radial(view(ONE));
    let seen = |lane, faces: i64| {
        let a = v.seen_from(at(lane, 50, 0), Fx::from_raw(faces * FINE / 360));
        (a.unwrap().raw() * 360 + FINE / 2) / FINE
    };
    for (lane, faces, want) in [
        (0, 0, 0),
        (90, 0, 90),
        (180, 0, 180),
        (270, 0, 270),
        // Turned round: it comes in along its lane.
        (0, 180, 180),
        (90, 180, 270),
        (60, 90, 330),
    ] {
        assert_eq!(seen(lane, faces), want, "{lane} {faces}");
    }
    assert!(v.sees_sides() && !v.takes_across() && !v.on_window());
    let nowhere = At {
        across: Some(4),
        ..At::default()
    };
    assert!(v.point(nowhere).unwrap_err().contains("no lane"));
}

/// A press finds the place it shows (GitHub issue 330), whichever of its
/// numbers is left to find.
#[test]
fn a_point_is_turned_back_to_its_place() {
    for down in [ONE, 600] {
        let mut r = view(down);
        r.rays.retain(|r| r.lane % 60 == 0 || r.lane == 7);
        let v = Placing::Radial(r);
        for lane in v.lanes() {
            for distance in (10..120).step_by(7) {
                for height in [0, 9] {
                    let a = at(lane, distance, height);
                    let p = v.point(a).unwrap().unwrap();
                    let spot = [p.x, p.y];
                    // A step down a slanted ground is over half a pixel.
                    let near = |b: At| (b.distance - distance).abs() <= 1;
                    let b = v.back(spot, height).unwrap();
                    assert!(b.lane == lane && near(b), "{a:?} {b:?}");
                    assert!(v.on_lanes(spot, height), "{a:?}");
                    for (d, h) in [
                        (Some(distance), Some(height)),
                        (None, Some(height)),
                        (Some(distance), None),
                    ] {
                        let (off, b) = v.meet(spot, lane, d, h).unwrap();
                        assert!(off <= 256 && near(b), "{a:?} {b:?}: {off}");
                        assert!((b.height - height).abs() <= 1, "{a:?} {b:?}");
                    }
                    // A lane as a wall, seen from its side.
                    let wall = v.meet(spot, lane, None, None);
                    if lane % 180 == 0 {
                        assert_eq!(wall, None);
                    } else if lane % 60 == 0 {
                        let (_, b) = wall.unwrap();
                        assert!(near(b) && (b.height - height).abs() <= 2, "{a:?} {b:?}");
                    }
                }
            }
        }
        // Behind the centre a lane has no place: the nearest is its start.
        let (off, b) = v.meet([128 * SUB, 100 * SUB], 0, None, Some(0)).unwrap();
        assert_eq!((b.distance, off), (-12, (20 * SUB as i128).pow(2)));
    }
}

/// The ground between two lanes is theirs; where they are more than half a
/// turn apart each has as much of it as on its other side.
#[test]
fn a_lane_goes_half_way_round_to_the_next() {
    let on = |lanes: &[i64], deg: f64| {
        let mut r = view(600);
        r.rays = lanes
            .iter()
            .map(|a| Ray {
                lane: *a,
                angle: Fx::from_raw(a * FINE / 360),
            })
            .collect();
        let (sin, cos) = deg.to_radians().sin_cos();
        let p = [128.0 + 90.0 * sin, 120.0 + 90.0 * cos * 600.0 / 1024.0];
        Placing::Radial(r).on_lanes(p.map(|v| (v * SUB as f64) as i64), 0)
    };
    for deg in 0..360 {
        let deg = f64::from(deg) + 0.5;
        assert!(on(&[0, 60, 120, 180, 240, 300], deg));
        assert!(on(&[0, 180], deg) && on(&[77], deg) && !on(&[], deg));
        // A fan of three: 20 past the first and 40 past the last.
        let fan = deg < 160.0 || deg > 340.0;
        assert_eq!(on(&[0, 40, 120], deg), fan, "{deg}");
    }
}

/// What stands lower on the screen is in front, whatever its lane; a jump
/// does not change what a thing stands behind; at one row a piece and an
/// actor fall as on any lane.
#[test]
fn things_sort_by_the_foot_across_lanes() {
    let v = Placing::Radial(view(ONE));
    let thing = |lane, distance, height, piece, over_actors| Thing {
        piece,
        lane: Some(lane),
        across: None,
        distance,
        height,
        over_actors,
    };
    let things = [
        thing(0, 10, 0, false, false),
        thing(60, 10, 0, false, false),
        // Farther out on the lane beside it, and lower.
        thing(60, 60, 0, false, false),
        thing(180, 60, 0, false, false),
        thing(120, 60, 70, false, false),
        thing(0, 10, 0, true, false),
        thing(0, 10, 0, true, true),
        Thing::default(),
    ];
    assert_eq!(v.order(&things).unwrap(), [7, 3, 4, 1, 5, 0, 6, 2]);
    assert!(v.order(&[thing(5, 0, 0, false, false)]).is_err());
}
