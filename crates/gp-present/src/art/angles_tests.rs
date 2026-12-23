//! A look seen by a camera that moves and turns (GitHub issue 326): its
//! numbers from the model's counters and a body's fields, the bodies'
//! pictures by angle, a band at the horizon, and a press read back.

use std::collections::BTreeMap;

use crate::art::depth::Where;
use crate::art::ground::Under;
use crate::art::{ART_SUB, Art, ArtDraw, ArtFrame, ArtRules, Painter, Src, cmp_holds};
use crate::view::{Framed, Window};
use crate::{Draw, Picture, Present, Scene};

/// A post 16 by 24, over a level of 1000 by 800.
fn present() -> Present {
    let pic = |f: &str, size| Picture {
        file: f.into(),
        size,
    };
    Present {
        pictures: vec![pic("level.png", [1000, 800]), pic("post.png", [16, 24])],
        ..Present::default()
    }
}

const VIEW: &str = "#+ view camera 128 80 128 360 field:x counter:north 40 counter:turn \
    counter:nose counter:lean\n#+ place post.png across:x y 0\n";

const PICTURES: &str = "pic post.png a/post.png 16 24 0 0\n\
    #+ faces post.png 0 360\n\
    #+ angle post.png 0 a/front.png 16 24 0 0\n\
    #+ angle post.png 90 a/side.png 20 24 -2 0\n\
    #+ angle post.png 180 a/back.png 16 24 0 0\n\
    #+ angle post.png 270 a/side.png 20 24 -2 0 flip\n";

fn art(rules: &str) -> Art {
    let r = ArtRules::read(&format!("gp-art 1\nscale 2\nlimit off\n{rules}")).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    Art::new(r, &present()).unwrap()
}

/// A frame with posts at `posts` (their feet's place on the ground), seen
/// from a camera over 500 across with the counters `c`.
struct Shot<'a> {
    art: &'a Art,
    posts: &'a [[i64; 2]],
    c: BTreeMap<&'static str, i64>,
}

impl Shot<'_> {
    fn framed(&self) -> Framed {
        Framed {
            scene: Scene {
                level: Some(0),
                bodies: self
                    .posts
                    .iter()
                    .map(|&[x, y]| {
                        Some(Draw {
                            pic: 1,
                            x,
                            y,
                            flip_x: false,
                            flip_y: false,
                        })
                    })
                    .collect(),
                ..Scene::default()
            },
            window: Window {
                w: 256,
                h: 224,
                ..Window::default()
            },
            ..Framed::default()
        }
    }

    fn holds(&self, name: &str, cmp: &str, v: i64) -> bool {
        self.c.get(name).is_some_and(|x| cmp_holds(cmp, *x, v))
    }

    fn drawn(&self) -> ArtFrame {
        let holds = |n: &str, c: &str, v: i64| self.holds(n, c, v);
        // The first body with an `x` of its own is the camera's.
        let x = |_: usize, f: &str| (f == "x").then_some(500);
        Painter::new().frame_by(self.art, &present(), &self.framed(), 224, &holds, &x)
    }

    /// Each art draw's file, and the draw.
    fn files(&self) -> Vec<(String, ArtDraw)> {
        self.drawn()
            .draws
            .into_iter()
            .filter_map(|d| match d.src {
                Src::Art(n) => Some((self.art.files[n as usize].clone(), d)),
                _ => None,
            })
            .collect()
    }

    fn puts(&self) -> Vec<Option<Where>> {
        let holds = |n: &str, c: &str, v: i64| self.holds(n, c, v);
        let x = |_: usize, f: &str| (f == "x").then_some(500);
        Painter::new()
            .puts(self.art, &present(), &self.framed(), &holds, &x)
            .iter()
            .map(|p| p.map(|p| p.to))
            .collect()
    }
}

fn shot<'a>(art: &'a Art, posts: &'a [[i64; 2]], at: [i64; 4]) -> Shot<'a> {
    let names = ["north", "turn", "nose", "lean"];
    Shot {
        art,
        posts,
        c: names.into_iter().zip(at).collect(),
    }
}

#[test]
fn a_counter_is_read_from_the_tests_a_runtime_answers() {
    for v in [
        0,
        1,
        -1,
        359,
        -70_000,
        1 << 20,
        1 << 31,
        -(1 << 31),
        i64::MAX,
        i64::MIN,
    ] {
        let holds = |n: &str, cmp: &str, x: i64| n == "a" && cmp_holds(cmp, v, x);
        let want = v.clamp(-(1 << 31), 1 << 31);
        assert_eq!(super::super::depth::counter("a", &holds), Some(want));
        assert_eq!(super::super::depth::counter("b", &holds), None);
    }
}

#[test]
fn the_camera_s_and_the_angles_lines_are_read() {
    let a = art(&format!("{VIEW}#+ track 3 -40\n{PICTURES}"));
    assert_eq!(a.rules.depth.lane_numbers(), [3]);
    assert_eq!(a.rules.depth.angles.pictures.len(), 4);
    assert!(a.files.iter().any(|f| f == "a/back.png"));
    for bad in [
        // No whole turn, no focal length, a word that is no number, one too
        // few and one too many.
        "view camera 128 80 128 0 0 0 40 0 0 0",
        "view camera 128 80 0 360 0 0 40 0 0 0",
        "view camera 128 80 128 360 x 0 40 0 0 0",
        "view camera 128 80 128 360 0 0 40 band:y:0:8:1 0 0",
        "view camera 128 80 128 360 0 0 40 0 0",
        "view camera 128 80 128 360 0 0 40 0 0 0 0",
        // So far across is no distance, and a lane is no number across.
        "place post.png 0 across:x 0",
        "place post.png across:band:x:0:8:1 0 0",
        "place post.png across:0 counter: 0",
        "place post.png 0 counter:n 0",
        "place post.png across:across:3 0 0",
        "faces post.png x 0",
        "faces post.png band:x:0:8:1 360",
        "angle post.png 360 a/b.png 16 24 0 0",
        "angle post.png 90 a/b.png 16 0 0 0",
        "angle post.png 90 ../b.png 16 24 0 0",
        "angle post.png 90 a/b.png 16 24 0",
    ] {
        let r = ArtRules::read(&format!("gp-art 1\n#+ {bad}\n")).unwrap();
        assert_eq!(r.skipped.len(), 1, "{bad}");
    }
}

/// The view goes with the counters: a post straight ahead is at the middle,
/// one behind is not drawn, a lean turns the posts and the ground alike.
#[test]
fn a_post_is_where_the_counters_have_the_camera() {
    let a = art(&format!(
        "{VIEW}{PICTURES}#+ plane - ground a/g.png 64 64 0 64 64 turn 90 360\n"
    ));
    // Feet at 508, 324: 8 right of the camera and 224 along.
    let posts = [[500, 324 - 24], [500, 20]];
    let s = shot(&a, &posts, [100, 0, 0, 0]);
    let at = s.puts();
    let Some(Where::At(p)) = at[0] else {
        panic!("{at:?}")
    };
    // The place is the body's own x and y: 0 across, 200 along.
    assert_eq!(
        [p.x, p.y],
        [128 * ART_SUB, 80 * ART_SUB + 40 * 16 * 128 / 200 + 1]
    );
    assert_eq!((p.scale, p.turn), (655, 0));
    assert_eq!(at[1], Some(Where::Hidden));
    let f = s.files();
    // The ground, then the one post; the plane's own turn is not read.
    assert_eq!(f.len(), 2);
    assert_eq!(f[0].0, "a/g.png");
    assert!(f[0].1.transform.is_none() && f[0].1.slants[0][4] == 0);
    // Turned half round, the other one.
    let back = shot(&a, &posts, [100, 180, 0, 0]).puts();
    assert_eq!(back[0], Some(Where::Hidden));
    assert!(matches!(back[1], Some(Where::At(_))));
    // Leaned 30 to the right, all it sees is turned 30 to the left.
    let f = shot(&a, &posts, [100, 0, 0, 30]).files();
    let left = [887, -512, 512, 887];
    assert_eq!(f[0].1.transform.unwrap()[..4], left);
    let t = f[1].1.transform.unwrap();
    for k in 0..4 {
        assert!((t[k] - left[k] * 655 / 1024).abs() <= 1, "{t:?}");
    }
}

/// A thing that flies has its height in a counter, as the camera has.
#[test]
fn a_place_on_no_lane_reads_counters_as_numbers() {
    let a = art(&format!(
        "{}pic post.png a/post.png 16 24 0 0\n",
        VIEW.replace(
            "across:x y 0",
            "across:counter:side counter:far counter:high"
        )
    ));
    let posts = [[0, 0]];
    let mut s = shot(&a, &posts, [100, 0, 0, 0]);
    s.c.extend([("side", 400), ("far", 228), ("high", 40)]);
    // As far off as a thing is its own size, as high as the camera.
    let Some(Where::At(p)) = s.puts()[0] else {
        panic!("it is not drawn")
    };
    assert_eq!([p.x, p.y, p.scale], [28 * ART_SUB, 80 * ART_SUB, 1024]);
}

/// The post's picture is the one of the angle it is seen from, mirrored where
/// its line says so, and with no angles or a view with one side the `pic`
/// line's.
#[test]
fn a_body_shows_the_picture_of_the_angle_it_is_seen_from() {
    let a = art(&format!("{VIEW}{PICTURES}"));
    // The camera at 500, 400, turned to each of four posts round it.
    let seen = |a: &Art, post: [i64; 2], turn| {
        let posts = [post];
        let f = shot(a, &posts, [400, turn, 0, 0]).files();
        assert_eq!(f.len(), 1);
        (f[0].0.clone(), f[0].1.flip_x)
    };
    let front = ("a/front.png".to_owned(), false);
    // A post behind the camera's start faces along, to the camera.
    assert_eq!(seen(&a, [500, 200], 180), front);
    assert_eq!(seen(&a, [500, 600], 0), ("a/back.png".into(), false));
    // The camera is at the right hand of one on its left.
    assert_eq!(seen(&a, [300, 400], 270), ("a/side.png".into(), false));
    assert_eq!(seen(&a, [700, 400], 90), ("a/side.png".into(), true));
    // One that has turned round itself.
    let round = art(&format!(
        "{VIEW}{}",
        PICTURES.replace("faces post.png 0", "faces post.png 180")
    ));
    assert_eq!(seen(&round, [500, 600], 0), front);
    // No angles, and a view that has one side.
    let plain = art(&format!("{VIEW}pic post.png a/post.png 16 24 0 0\n"));
    assert_eq!(seen(&plain, [500, 600], 0).0, "a/post.png");
    let oblique = art(&format!(
        "#+ view oblique 0 0 256 0 0 0 0 -256 more 1\n#+ place post.png 1 x 0\n{PICTURES}"
    ));
    assert_eq!(seen(&oblique, [500, 200], 0).0, "a/post.png");
}

/// A band at the horizon slides with the heading and rises with the pitch, on
/// the ground's far edge, has no seam where a turn comes round, and is turned
/// with the ground.
#[test]
fn a_band_stays_on_the_horizon() {
    let a = art(&format!(
        "{VIEW}#+ far_layer - hills a/h.png 100 30 0 50 0 0 along behind turn 1024 1024\n\
         #+ far_layer - sun a/s.png 16 16 120 10 0 0 none behind turn 1024 512\n\
         #+ plane - ground a/g.png 64 64 0 64 64\n"
    ));
    let bands = |at: [i64; 4]| {
        let f = shot(&a, &[], at).files();
        let of = |n: &str| -> Vec<ArtDraw> {
            f.iter().filter(|x| x.0 == n).map(|x| x.1.clone()).collect()
        };
        (of("a/h.png"), of("a/s.png"), of("a/g.png"))
    };
    let mut before: Option<i64> = None;
    for turn in 0..=360 {
        let (hills, _, _) = bands([0, turn, 0, 0]);
        assert!(hills[0].x <= 0 && hills.last().unwrap().x + 100 * 16 >= 256 * 16);
        assert!(hills.windows(2).all(|h| h[0].x + h[0].w == h[1].x));
        let x = hills[0].x / 16;
        if let Some(b) = before {
            // Eight copies are a whole turn: 2 pi 128 is 804 pixels.
            let step: i64 = (b - x).rem_euclid(100);
            assert!((2..=3).contains(&step), "{turn}: {step}");
        }
        before = Some(x);
    }
    assert_eq!(bands([0, 0, 0, 0]).0, bands([0, 360, 0, 0]).0);
    // Its foot is on the ground's first row at any pitch.
    for nose in [-25, -10, 0, 7, 20] {
        let (hills, sun, ground) = bands([0, 33, nose, 0]);
        assert_eq!(hills[0].y + hills[0].h, ground[0].y, "{nose}");
        // Half as far up and down.
        if let Some(sun) = sun.first() {
            let level = ground[0].y / 16 - 80;
            assert!((2 * (sun.y / 16 - 10) - level).abs() <= 1, "{nose}");
        }
    }
    // Behind the planes, and with `over` on them, whatever the lines' order.
    let order = |text: &str| -> Vec<String> {
        let a = art(&format!("{VIEW}{text}"));
        let f = shot(&a, &[], [0, 0, 0, 0]).files();
        let mut names: Vec<String> = f.into_iter().map(|x| x.0).collect();
        names.dedup();
        names
    };
    let hills = "#+ far_layer - hills a/h.png 256 30 0 50 0 0 along behind turn 1024 1024\n";
    let ground = "#+ plane - ground a/g.png 64 64 0 64 64\n";
    assert_eq!(order(&format!("{hills}{ground}")), ["a/h.png", "a/g.png"]);
    let over = hills.replace("behind", "over");
    assert_eq!(order(&format!("{over}{ground}")), ["a/g.png", "a/h.png"]);
    // The sun is in one place, and out of sight behind.
    assert_eq!(bands([0, 0, 0, 0]).1[0].x, 120 * 16);
    let right = bands([0, 350, 0, 0]).1[0].x / 16;
    assert_eq!(right - 120, 22);
    assert!(bands([0, 180, 0, 0]).1.is_empty());
    // Leaning, the copies are turned as the ground is, and lie over one
    // another by a pixel.
    let (hills, _, ground) = bands([0, 0, 0, 20]);
    let turned = ground[0].transform.unwrap();
    assert!(
        hills
            .iter()
            .all(|h| h.transform.unwrap()[..4] == turned[..4])
    );
    assert!(hills.windows(2).all(|h| h[0].x + h[0].w == h[1].x + 16));
}

/// GitHub issue 351: a press under the camera is the place on the ground it
/// shows, by the two numbers of it, wherever the camera has turned.
#[test]
fn a_press_is_the_place_on_the_ground_it_shows() {
    let a = art(&format!("{VIEW}{PICTURES}"));
    let mut n = 0;
    for at in [[100, 0, 0, 0], [200, 70, -10, 0], [700, 200, 5, 25]] {
        let posts = [[900, 780]];
        let s = shot(&a, &posts, at);
        let holds = |n: &str, c: &str, v: i64| s.holds(n, c, v);
        let x = |_: usize, f: &str| (f == "x").then_some(500);
        let under =
            |spot: [i64; 2]| Painter::new().under(&a, &present(), &s.framed(), spot, &holds, &x);
        let view = a.rules.depth.now(1, &holds, &x).unwrap();
        for (across, distance) in [(500, 150), (430, 300), (620, 260), (380, 620), (700, 240)] {
            let place = crate::place::At {
                across: Some(across),
                distance,
                ..Default::default()
            };
            let Some(p) = view.point(place).unwrap() else {
                continue;
            };
            if !(0..256 * 16).contains(&p.x) || !(0..224 * 16).contains(&p.y) || p.scale < 300 {
                continue;
            }
            let Under::At(got) = under([p.x, p.y]) else {
                panic!("{across} {distance} from {at:?}");
            };
            // The pixel under the foot of a post there: 8 across, 24 down.
            let off = [got[0] - 8 - across, got[1] - 24 - distance];
            assert!(off.iter().all(|v| v.abs() <= 2), "{at:?}: {off:?}");
            n += 1;
        }
        // The sky, level or leaned left as the last one sees it.
        assert!(under([0, 0]) == Under::Off, "{at:?}");
    }
    assert!(n >= 5, "{n} presses");
}
