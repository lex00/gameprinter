use super::*;
use crate::art::{Art, ArtFrame, ArtRules, Painter};
use crate::view::Framed;
use crate::{Animator, Draw, Effect, Picture, Scene, text};

const TURN: f64 = std::f64::consts::TAU;

/// A style's particle as the page's JavaScript worked it out before GitHub
/// issue 337, in floats: x, y, height and strength (0 to 1).
fn was(style: Style, i: u32, t: f64, b: [f64; 4], follows: bool) -> [f64; 4] {
    let of = |s| f64::from(hash24(7, i, s)) / 16_777_216.0;
    let (u, v, w) = (of(1), of(2), of(3));
    let [bx, by, bw, bh] = b;
    match style {
        Style::Fireflies => {
            let r = if follows { 12.0 } else { 0.0 };
            let (ww, hh) = (bw + 2.0 * r, bh + 2.0 * r);
            [
                bx - r + (u * ww + 6.0 * (t * 0.02 + w * TURN).sin()).rem_euclid(ww),
                by - r + (v * hh + 4.0 * (t * 0.017 + u * TURN).cos()).rem_euclid(hh),
                1.0,
                0.5 + 0.5 * (t * 0.05 + w * TURN).sin(),
            ]
        }
        Style::Snow => [
            bx + (u * bw + 3.0 * (t * 0.03 + w * TURN).sin()).rem_euclid(bw),
            by + (v * bh + t * (0.3 + 0.4 * w)).rem_euclid(bh),
            1.0,
            0.9,
        ],
        Style::Rain => [
            bx + (u * bw - t).rem_euclid(bw),
            by + (v * bh + t * (3.0 + 2.0 * w)).rem_euclid(bh),
            4.0,
            0.6,
        ],
        Style::Sparks => {
            let age = (t + w * 30.0).rem_euclid(30.0);
            [
                bx + u * bw + (v - 0.5) * age * 0.6,
                by + bh - age * (0.8 + v) + 0.02 * age * age,
                1.0,
                1.0 - age / 30.0,
            ]
        }
    }
}

/// The four styles in whole numbers are where the floats had them: on the
/// same pixel but where a place falls on a pixel's edge, never more than one
/// away, and as strong to 2 of 255.
#[test]
fn the_four_styles_are_where_they_were() {
    for style in Style::ALL {
        for (area, follows) in [([0, 0, 256, 240], false), ([40, 60, 16, 24], true)] {
            let s = Styled {
                style,
                color: [1, 2, 3],
                count: 64,
                seed: 7,
            };
            let (mut all, mut off) = (0, 0);
            for frame in (0..3000).chain(200_000..200_300) {
                for (i, d) in (0u32..).zip(s.draws(frame, &[area], follows)) {
                    let [x, y, h, a] = was(style, i, frame as f64, area.map(|v| v as f64), follows);
                    let px = [d.x / ART_SUB, d.y / ART_SUB];
                    let by = [0, 1].map(|k| {
                        // An edge of the area is one place with its other.
                        let r = if follows && style == Style::Fireflies {
                            24
                        } else {
                            0
                        };
                        let n = (px[k] - [x, y][k].floor() as i64).abs();
                        n.min((n - (area[k + 2] + r)).abs())
                    });
                    assert!(by[0] <= 1 && by[1] <= 1, "{style:?} {i} at {frame}: {by:?}");
                    assert_eq!((d.w, d.h), (ART_SUB, h as i64 * ART_SUB));
                    assert!(
                        (f64::from(d.alpha) - 255.0 * a).abs() <= 2.0,
                        "{style:?} {frame}"
                    );
                    all += 1;
                    off += u32::from(by != [0, 0]);
                }
            }
            assert!(off * 200 <= all, "{style:?}: {off} of {all} a pixel off");
        }
    }
}

fn sparks() -> Emitter {
    Emitter::read(
        &"sparks 40 10 30 128 640 180 360 24 8 5 2 2 color=ffcc00"
            .split(' ')
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn an_emitter_s_line_reads_back_and_a_bad_number_is_refused() {
    let e = sparks();
    assert_eq!(
        e.words(),
        "sparks 40 10 30 128 640 180 360 24 8 5 2 2 color=ffcc00"
    );
    let of = |t: &str| Emitter::read(&t.split(' ').collect::<Vec<_>>());
    assert_eq!(
        of("a 1 9 9 0 0 0 0 0 0 0 4 4 art=art/leaf.png")
            .unwrap()
            .shows,
        Shows::Art("art/leaf.png".into())
    );
    for bad in [
        "a 257 9 9 0 0 0 0 0 0 0 4 4 color=ffffff",
        "a 1 9 8 0 0 0 0 0 0 0 4 4 color=ffffff",
        "a 1 9 601 0 0 0 0 0 0 0 4 4 color=ffffff",
        "a 1 9 9 0 0 0 0 0 0 0 0 4 color=ffffff",
        "a 1 9 9 0 0 0 0 0 0 0 4 4 color=red",
        "a 1 9 9 0 0 0 0 0 0 0 4 4",
    ] {
        assert!(of(bad).is_err(), "{bad}");
    }
}

/// A burst starts at its place, spreads in its half circle, falls by its
/// pull, fades and is over; the same numbers give the same draws, and
/// another frame, another burst of the frame or another seed gives others.
#[test]
fn a_burst_is_worked_out_from_its_frame_its_place_and_the_seed() {
    let e = sparks();
    let b = |age: u32| Burst {
        frame: 77,
        age,
        at: [100, 50],
        ..Burst::default()
    };
    let at = |b: &Burst| e.draws(b, Src::Fill([255, 204, 0]), [0, 0]);
    let first = at(&b(0));
    assert_eq!(first.len(), 40);
    assert!(
        first
            .iter()
            .all(|d| [d.x, d.y, d.w, d.h] == [99 * 16, 49 * 16, 32, 32])
    );
    // Thrown up: over the place on its first frames, on both sides of it.
    let next = at(&b(4));
    assert!(next.iter().all(|d| d.y <= 49 * 16 + 9), "{next:?}");
    assert!(next.iter().any(|d| d.x < 99 * 16) && next.iter().any(|d| d.x > 99 * 16));
    // Each lives 10 to 30 frames.
    let left: Vec<usize> = (0..=30).map(|t| at(&b(t)).len()).collect();
    assert!(left[..10].iter().all(|n| *n == 40), "{left:?}");
    assert!(left[10..].is_sorted_by(|a, b| a >= b) && left[29] > 0 && left[30] == 0);
    assert!(at(&b(9)).iter().any(|d| d.alpha < 255));
    assert!(at(&b(1)).iter().all(|d| d.alpha == 255));
    // The pull: a particle's fall over two frames grows by it each frame.
    let still = Emitter {
        speed: [0, 0],
        life: [60, 60],
        ..e.clone()
    };
    let y = |t: u32| still.draws(&b(t), Src::Fill([0; 3]), [0, 0])[0].y - 49 * 16;
    assert_eq!([y(0), y(1), y(2), y(3), y(20)], [0, 0, 1, 4, 24 * 190 / 16]);
    assert_eq!(at(&b(7)), at(&b(7)));
    let other = [Burst { frame: 78, ..b(7) }, Burst { nth: 1, ..b(7) }];
    for o in &other {
        assert_ne!(at(&b(7)), at(o));
    }
    let seeded = Emitter {
        seed: 6,
        ..e.clone()
    };
    assert_ne!(
        at(&b(7)),
        seeded.draws(&b(7), Src::Fill([255, 204, 0]), [0, 0])
    );
}

fn hero(x: i64, y: i64) -> Option<Draw> {
    Some(Draw {
        pic: 0,
        x,
        y,
        flip_x: false,
        flip_y: false,
    })
}

fn present() -> Present {
    Present {
        pictures: vec![
            Picture {
                file: "hero.png".into(),
                size: [16, 16],
            },
            Picture {
                file: "room.png".into(),
                size: [256, 240],
            },
        ],
        effects: vec![Effect {
            emitter: Some("sparks".into()),
            ..Effect::default()
        }],
        emitters: vec![Follow {
            styled: Styled {
                style: Style::Rain,
                color: [9, 8, 7],
                count: 3,
                seed: 4,
            },
            kinds: Some(vec![2, 5]),
        }],
        ..Present::default()
    }
}

#[test]
fn the_text_keeps_the_particles_and_a_game_with_none_has_the_text_it_had() {
    let p = present();
    let t = text::write(&p);
    assert_eq!(text::read(&t).unwrap(), p);
    let none = Present {
        effects: vec![Effect::default()],
        emitters: Vec::new(),
        ..p
    };
    let without = text::write(&none);
    assert_eq!(text::read(&without).unwrap(), none);
    assert!(t.starts_with(&without) && t.len() > without.len());
}

/// The rules of a camera over two lanes, the hero's lane by his height.
const HALL: &str = "gp-art 1\nscale 2\npic hero.png a/hero.png 16 16 0 0\n\
    #+ view perspective 128 80 100 60 -100 less\n#+ track 0 -40\n#+ track 1 40\n\
    #+ place hero.png band:y:0:100:0,1 x 0\n\
    #+ emitter sparks 12 30 30 256 512 0 360 0 0 1 2 2 color=ffcc00\n";

fn frame(a: &Art, painter: &Painter, s: Scene) -> ArtFrame {
    let f = Framed {
        scene: s,
        ..Framed::default()
    };
    painter.frame(a, &present(), &f, 240)
}

/// Under a camera a burst has the scale and the depth of the body its event
/// was of, where that body was: farther off it is smaller, and a body nearer
/// is drawn over it.
#[test]
fn a_burst_takes_the_scale_and_the_depth_of_a_view() {
    let p = present();
    let a = Art::new(ArtRules::read(HALL).unwrap(), &p).unwrap();
    assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
    let no = |_: &str, _: &str, _: i64| false;
    let none = |_: usize, _: &str| None;
    let burst = |age| Burst {
        frame: 5,
        age,
        at: [8, 16],
        entity: Some(0),
        ..Burst::default()
    };
    // The one that bursts at distance 0 (its own size) or 100 (half of it),
    // another behind at 150 and one before at -50.
    let run = |far: i64| {
        let mut painter = Painter::new();
        let mut s = Scene {
            level: Some(1),
            bodies: vec![hero(far, 0), hero(150, 0), hero(-50, 0)],
            bursts: vec![Burst {
                at: [far + 8, 16],
                ..burst(0)
            }],
            ..Scene::default()
        };
        painter.step_by(&a, &p, &s, &no, &none);
        let start = frame(&a, &painter, s.clone());
        // It walks off and is gone; the burst stays where it was.
        s.bodies[0] = None;
        s.bursts[0].age = 6;
        painter.step_by(&a, &p, &s, &no, &none);
        (start, frame(&a, &painter, s))
    };
    let dots = |f: &ArtFrame| -> Vec<(usize, [i64; 4])> {
        f.draws
            .iter()
            .enumerate()
            .filter(|(_, d)| matches!(d.src, Src::Fill(_)))
            .map(|(i, d)| (i, [d.x, d.y, d.w, d.h]))
            .collect()
    };
    let (near, near_later) = run(0);
    let (far, far_later) = run(100);
    // At the foot: column 128 - 40, row 80 + 60, at its own size.
    let d = dots(&near);
    assert_eq!(d.len(), 12);
    assert!(
        d.iter().all(|x| x.1 == [87 * 16, 139 * 16, 32, 32]),
        "{d:?}"
    );
    // Twice as far off: half as far from the vanishing point, half the size.
    let d = dots(&far);
    assert!(
        d.iter()
            .all(|x| x.1 == [107 * 16 + 8, 109 * 16 + 8, 16, 16]),
        "{d:?}"
    );
    for (own, half) in dots(&near_later).iter().zip(dots(&far_later)) {
        // The two bursts are one but for where they are.
        let from = |v: [i64; 4], foot: [i64; 2]| [v[0] - foot[0], v[1] - foot[1]];
        let (o, h) = (
            from(own.1, [88 * 16, 140 * 16]),
            from(half.1, [108 * 16, 110 * 16]),
        );
        assert!((0..2).all(|k| (o[k] - 2 * h[k]).abs() <= 1), "{o:?} {h:?}");
    }
    // Drawn after the one behind and the one that bursts, before the nearer.
    let order: Vec<Option<usize>> = near.draws.iter().map(|d| d.by).collect();
    let mut want = vec![Some(1), Some(0)];
    want.extend([None; 12]);
    want.push(Some(2));
    assert_eq!(order, want);
    // A look with no line for it draws none, and one whose view it has no
    // place in draws it where the game has it.
    let bare = HALL.split("#+ emitter").next().unwrap();
    let b = Art::new(ArtRules::read(bare).unwrap(), &p).unwrap();
    let s = Scene {
        level: Some(1),
        bursts: vec![burst(0)],
        ..Scene::default()
    };
    assert!(dots(&frame(&b, &Painter::new(), s.clone())).is_empty());
    let d = dots(&frame(&a, &Painter::new(), s));
    assert!(d.iter().all(|x| x.1 == [7 * 16, 15 * 16, 32, 32]), "{d:?}");
    assert_eq!(a.rules.emitters_passed_over(&p), Vec::<&str>::new());
    assert_eq!(
        a.rules.emitters_passed_over(&Present::default()),
        ["sparks"]
    );
}

/// Bursts wait while the world is frozen, are numbered on their frame, go
/// after the longest life there is and never are more than the most kept.
#[test]
fn the_animator_keeps_a_burst_and_lets_it_go() {
    let (p, spec) = (present(), crate::tests::cell_spec());
    let mut w = crate::tests::world(0);
    w.level = 0;
    let mut a = Animator::new();
    a.step(&p, &spec, &w);
    let (x, y) = (w.bodies[0].x.floor(), w.bodies[0].y.floor());
    a.fired_kinds(
        &p,
        &spec,
        &w,
        &[(0, Some(0)), (0, Some(0)), (1, Some(0)), (0, None)],
    );
    let s = a.scene(&p, &spec, &w);
    let of: Vec<_> = s
        .bursts
        .iter()
        .map(|b| (b.frame, b.nth, b.age, b.at))
        .collect();
    assert_eq!(of, [(w.frame, 0, 0, [x, y]), (w.frame, 1, 0, [x, y])]);
    for n in 1..MOST_LIFE {
        w.frame += 1;
        a.step(&p, &spec, &w);
        assert_eq!(i64::from(a.scene(&p, &spec, &w).bursts[0].age), n);
    }
    w.frame += 1;
    a.step(&p, &spec, &w);
    assert!(a.scene(&p, &spec, &w).bursts.is_empty());
    a.fired_kinds(&p, &spec, &w, &[(0, Some(0)); MOST_BURSTS + 3]);
    let s = a.scene(&p, &spec, &w);
    assert_eq!((s.bursts.len(), s.bursts[0].nth), (MOST_BURSTS, 3));
}
