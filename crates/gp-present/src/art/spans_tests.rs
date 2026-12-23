//! A frame under a radial view (GitHub issue 342): pieces that span rows cut
//! between what is before them and behind them, draws turned with their lane,
//! the lines that say so, and a press read back.

use crate::art::ground::Under;
use crate::art::{ART_SUB, Art, ArtDraw, ArtRules, Painter, Src, cmp_holds};
use crate::view::{Framed, Window};
use crate::{Draw, Picture, Present, Scene};

/// Bodies 8 by 12 that a place reads by their rows, 16 apart.
fn present() -> Present {
    let pic = |f: &str, size| Picture {
        file: f.into(),
        size,
    };
    Present {
        pictures: vec![pic("level.png", [400, 240]), pic("man.png", [8, 12])],
        ..Present::default()
    }
}

/// Four lanes: down, right, up and left, and one between the first two.
const VIEW: &str = "#+ view radial 100 100 0 1024 1024 0 -1024 8\n#+ ray 0 0\n#+ ray 1 2\n\
    #+ ray 2 4\n#+ ray 3 6\n#+ ray 4 1\n#+ place man.png band:y:0:16:0,1,2,3,4 x 0\n\
    pic man.png a/man.png 8 12 0 0\n";

fn read(rules: &str) -> ArtRules {
    ArtRules::read(&format!("gp-art 1\nscale 2\nlimit off\n{rules}")).unwrap()
}

fn art(rules: &str) -> Art {
    let r = read(rules);
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    Art::new(r, &present()).unwrap()
}

/// A frame of bodies, each on a lane and so far along it, in a window whose
/// left edge is at `x` of the room.
fn framed(bodies: &[(i64, i64)], x: i64) -> Framed {
    Framed {
        scene: Scene {
            level: Some(0),
            bodies: bodies
                .iter()
                .map(|&(lane, x)| {
                    Some(Draw {
                        pic: 1,
                        x,
                        y: 16 * lane + 2,
                        flip_x: false,
                        flip_y: false,
                    })
                })
                .collect(),
            ..Scene::default()
        },
        window: Window {
            x,
            w: 256,
            h: 224,
            ..Window::default()
        },
        ..Framed::default()
    }
}

/// Each draw's file and the draw, back to front.
fn drawn(art: &Art, bodies: &[(i64, i64)], x: i64) -> Vec<(String, ArtDraw)> {
    let none = |_: &str, _: &str, _: i64| false;
    Painter::new()
        .frame_by(art, &present(), &framed(bodies, x), 224, &none, &|_, _| {
            None
        })
        .draws
        .into_iter()
        .filter_map(|d| match d.src {
            Src::Art(n) => Some((art.files[n as usize].clone(), d)),
            _ => None,
        })
        .collect()
}

/// The names and the clips in game pixels, `[x, y, w, h]`.
fn parts(list: &[(String, ArtDraw)]) -> Vec<(&str, Option<[i64; 4]>)> {
    list.iter()
        .map(|(n, d)| (n.as_str(), d.clip.map(|c| c.map(|v| v / ART_SUB))))
        .collect()
}

/// A wall from 100, 140 to 160, 170 of the room, 8 high.
const WALL: &str = "#+ piece - wall a/wall.png 60 38 0 -8 0 40 under\n\
    #+ piece_base - wall 0 8 60 38 8\n";

/// A wall that runs down the screen is cut where the row a body stands on
/// crosses it: past that column it is over the body. The two parts are the
/// whole of it, and nothing else cuts it.
#[test]
fn a_wall_across_two_lanes_is_cut_at_a_body_s_row() {
    let a = art(&format!("{VIEW}{WALL}"));
    // On the lane between, 72 out: its foot at 151, 151.
    let f = drawn(&a, &[(4, 72)], 0);
    let p = parts(&f);
    // The wall is on row 151 at column 100 + 22.
    assert_eq!(p[0], ("a/wall.png", Some([99, 131, 23, 41])));
    assert_eq!(p[1], ("a/man.png", None));
    assert_eq!(p[2], ("a/wall.png", Some([122, 131, 40, 41])));
    assert_eq!(p.len(), 3);
    let box_of = |d: &ArtDraw| [d.x, d.y, d.w, d.h].map(|v| v / ART_SUB);
    assert_eq!(box_of(&f[0].1), [100, 132, 60, 38]);
    assert_eq!(box_of(&f[2].1), [100, 132, 60, 38]);
    // The room scrolled by 30: all of it 30 to the left.
    let s = drawn(&a, &[(4, 72)], 30);
    let clip = |v: &[(String, ArtDraw)]| parts(v).into_iter().map(|p| p.1).collect::<Vec<_>>();
    let left = |c: Option<[i64; 4]>| c.map(|[x, y, w, h]| [x - 30, y, w, h]);
    assert_eq!(clip(&s), clip(&f).into_iter().map(left).collect::<Vec<_>>());
    // One that is on a row of it and nowhere near leaves it whole, and so do
    // one wholly before it and one wholly behind it.
    for (body, first) in [
        ((3, 90), None),
        ((0, 80), Some("a/wall.png")),
        ((0, 30), Some("a/man.png")),
    ] {
        let f = drawn(&a, &[body], 0);
        let p = parts(&f);
        assert!(p.len() == 2 && p.iter().all(|p| p.1.is_none()), "{p:?}");
        assert!(first.is_none_or(|w| p[0].0 == w), "{body:?}: {p:?}");
    }
    // The line the other way round is the same line.
    let back = art(&format!(
        "{VIEW}{}",
        WALL.replace("0 8 60 38 8", "60 38 0 8 8")
    ));
    assert_eq!(parts(&drawn(&back, &[(4, 72)], 0)), p);
    // With no line it stands on one spot, and is wholly behind.
    let whole = art(&format!("{VIEW}{}", WALL.lines().next().unwrap()));
    let f = drawn(&whole, &[(4, 72)], 0);
    assert_eq!(parts(&f), [("a/wall.png", None), ("a/man.png", None)]);
}

/// One that runs up the screen to the left is cut the other way about, and
/// one that runs straight down is cut by rows, its height up from the foot.
#[test]
fn a_wall_is_cut_by_columns_or_by_rows() {
    let left = art(&format!(
        "{VIEW}#+ piece - wall a/wall.png 60 38 0 -38 0 70 under\n#+ piece_base - wall 60 8 0 38 8\n"
    ));
    // From 160, 140 to 100, 170: on row 151 at column 138.
    assert_eq!(
        parts(&drawn(&left, &[(4, 72)], 0)),
        [
            ("a/wall.png", Some([138, 131, 24, 41])),
            ("a/man.png", None),
            ("a/wall.png", Some([99, 131, 39, 41])),
        ]
    );
    let down = art(&format!(
        "{VIEW}#+ piece - bar a/bar.png 8 60 -2 -10 0 20 over\n#+ piece_base - bar 4 10 4 60 10\n"
    ));
    // The bar's top at 110, and a body beside it at 0 across, row 150.
    assert_eq!(
        parts(&drawn(&down, &[(0, 50)], 0)),
        [
            ("a/bar.png", Some([97, 109, 11, 31])),
            ("a/man.png", None),
            ("a/bar.png", Some([97, 140, 11, 32])),
        ]
    );
}

/// Two walls over the same rows are in order by the columns both are in,
/// whichever the theme lists first, cut or whole.
#[test]
fn walls_that_overlap_are_in_order_by_their_lines() {
    let near =
        "#+ piece - near a/near.png 60 38 0 -3 0 40 under\n#+ piece_base - near 0 8 60 38 8\n";
    for rules in [format!("{WALL}{near}"), format!("{near}{WALL}")] {
        let a = art(&format!("{VIEW}{rules}"));
        // The far one is cut at the row the near one starts on.
        let f = drawn(&a, &[], 0);
        let names: Vec<&str> = parts(&f).into_iter().map(|p| p.0).collect();
        assert_eq!(names, ["a/wall.png", "a/wall.png", "a/near.png"]);
        // Of the parts that share a column the near one's is later.
        let f = drawn(&a, &[(4, 72)], 0);
        let p = parts(&f);
        assert_eq!(p.len(), 6, "{p:?}");
        for (i, x) in p.iter().enumerate() {
            for y in &p[i + 1..] {
                let (Some(c), Some(d)) = (x.1, y.1) else {
                    continue;
                };
                let share = c[0].max(d[0]) < (c[0] + c[2]).min(d[0] + d[2]);
                assert!(
                    !share || (x.0, y.0) == ("a/wall.png", "a/near.png"),
                    "{p:?}"
                );
            }
        }
    }
}

/// A body and a piece the theme says are turned lie along their lane, about
/// the spot they stand on; the others stay upright.
#[test]
fn what_is_turned_goes_with_its_lane() {
    let piece = "#+ piece - bar a/bar.png 4 30 -2 0 1 20 under\n";
    let a = art(&format!(
        "{VIEW}#+ turned man.png\n{piece}#+ piece_turned - bar\n"
    ));
    let f = drawn(&a, &[(0, 40), (1, 60)], 0);
    let of = |n: &str, k: usize| {
        let d = &f.iter().filter(|x| x.0 == n).nth(k).unwrap().1;
        (d.transform, d.bounds().map(|v| v / ART_SUB))
    };
    // Lane 1 runs to the right: a quarter turn to the left.
    let quarter = |t: Option<[i64; 6]>| t.unwrap()[..4] == [0, -1024, 1024, 0];
    let (t, b) = of("a/bar.png", 0);
    assert!(quarter(t));
    assert_eq!(b, [120, 98, 150, 102]);
    // Its foot at 160, 100, its head toward the centre.
    let (t, b) = of("a/man.png", 0);
    assert!(quarter(t));
    assert_eq!(b, [148, 96, 160, 104]);
    let (t, b) = of("a/man.png", 1);
    assert_eq!((t, b), (None, [96, 128, 104, 140]));
    let plain = art(&format!("{VIEW}{piece}"));
    assert!(
        drawn(&plain, &[(0, 40), (1, 60)], 0)
            .iter()
            .all(|x| x.1.transform.is_none())
    );
}

/// The line a turned piece stands on is turned with it: a plank laid along
/// the lane between, with a body on it, is cut at the body's foot.
#[test]
fn a_turned_piece_is_cut_along_its_lane() {
    let a = art(&format!(
        "{VIEW}#+ piece - plank a/plank.png 4 60 -2 0 4 10 under\n#+ piece_turned - plank\n\
         #+ piece_base - plank 2 0 2 60 0\n"
    ));
    let f = drawn(&a, &[(4, 40)], 0);
    let names: Vec<&str> = f.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(names, ["a/plank.png", "a/man.png", "a/plank.png"]);
    assert!(f[0].1.transform.is_some() && f[0].1.transform == f[2].1.transform);
    // 40 out on a lane half way between down and right is 28 each way.
    let [far, near] = [&f[0].1, &f[2].1].map(|d| d.clip.unwrap().map(|v| v / ART_SUB));
    assert_eq!(far[0] + far[2], near[0]);
    assert!((127..=129).contains(&near[0]), "{far:?} {near:?}");
    assert_eq!([far[1], far[3]], [near[1], near[3]]);
}

/// A press under the view is the place it shows: on the ground the lane and
/// how far along it, and on a body, a turned one too, its own.
#[test]
fn a_press_is_the_place_on_the_lane_it_shows() {
    let none = |c: &str, cmp: &str, v: i64| c == "none" && cmp_holds(cmp, 0, v);
    for rules in [VIEW.to_owned(), format!("{VIEW}#+ turned man.png\n")] {
        let a = art(&rules);
        let press = |bodies: &[(i64, i64)], x: i64, spot: [i64; 2]| {
            let spot = spot.map(|v| v * ART_SUB);
            Painter::new().under(&a, &present(), &framed(bodies, x), spot, &none, &|_, _| {
                None
            })
        };
        // The middle of the lane's row of the board, and the foot of a body
        // there: 4 across, 12 down.
        let foot = |lane: i64, along: i64| Under::At([along + 4, 16 * lane + 8 + 12]);
        for x in [0, 20] {
            assert_eq!(press(&[], x, [100 - x, 150]), foot(0, 50));
            assert_eq!(press(&[], x, [160 - x, 100]), foot(1, 60));
            assert_eq!(press(&[], x, [100 - x, 30]), foot(2, 70));
            assert_eq!(press(&[], x, [60 - x, 100]), foot(3, 40));
            assert_eq!(press(&[], x, [135 - x, 135]), foot(4, 49));
        }
    }
    // On a turned body's head, which is where its lane is and its box
    // upright is not.
    let a = art(&format!("{VIEW}#+ turned man.png\n"));
    let on = |spot: [i64; 2]| {
        let spot = spot.map(|v| v * ART_SUB);
        Painter::new().under(
            &a,
            &present(),
            &framed(&[(1, 60)], 0),
            spot,
            &none,
            &|_, _| None,
        )
    };
    assert!(matches!(on([150, 100]), Under::At(_)));
}

/// The lines are read whole or passed over, and a view that is not radial
/// draws a piece as it did.
#[test]
fn the_view_s_lines_are_read() {
    let a = art(&format!("{VIEW}{WALL}#+ piece_turned - wall\n"));
    assert_eq!(a.rules.depth.lane_numbers(), [0, 1, 2, 3, 4]);
    let p = &a.rules.depth.pieces[0];
    assert!(
        p.turned
            && p.base
                .is_some_and(|b| b.ends == [[0, 8], [60, 38]] && b.tall == 8)
    );
    for bad in [
        "#+ view radial 0 0 0 1024 1024 0 -1024",
        "#+ view radial 0 0 0 0 1024 0 -1024 360",
        "#+ view radial 0 0 0 1024 -1 0 -1024 360",
        "#+ view radial 0 0 0 1024 1024 0 -1024 0",
        "#+ ray 0 3",
        "#+ ray 9 x",
        "#+ turned",
        "#+ piece_turned - none",
        "#+ piece_turned level.png wall",
        "#+ piece_base - wall 0 8 60 38 -1",
        "#+ piece_base - wall 0 8 60 38",
    ] {
        assert_eq!(
            read(&format!("{VIEW}{WALL}{bad}\n")).skipped.len(),
            1,
            "{bad}"
        );
    }
    // A lane of a radial view has no place in another.
    assert_eq!(read("#+ view flat\n#+ ray 0 0\n").skipped.len(), 1);
    let flat = "#+ view flat\n#+ lane 0 0 0 1 0 0 1 more\n#+ place man.png 0 x 0\n";
    let piece = WALL.lines().next().unwrap();
    let with = art(&format!(
        "{flat}{WALL}#+ piece_turned - wall\n#+ turned man.png\n"
    ));
    let without = art(&format!("{flat}{piece}\n"));
    assert_eq!(drawn(&with, &[(0, 72)], 0), drawn(&without, &[(0, 72)], 0));
}
