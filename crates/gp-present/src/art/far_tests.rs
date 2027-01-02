//! Far layers (GitHub issue 338): their line, where a camera puts them, and
//! where they are among a frame's draws.

use super::super::{Art, ArtRules, Of, Painter};
use super::*;
use crate::view::{Framed, Window};
use crate::{CellLook, Draw, LevelLook, Picture, Present, Scene};

/// A level 512 by 240, a hero, and a coin's cell emptied: its picture, and
/// the same with its backdrop clear.
fn present() -> Present {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    let empty = gp_sim::spec::Tile::Empty as u8;
    Present {
        pictures: vec![
            pic("level.png", 512, 240),
            pic("hero.png", 16, 16),
            pic("sky.png", 16, 16),
            pic("sky-clear.png", 16, 16),
            pic("used.png", 16, 16),
        ],
        levels: vec![LevelLook {
            cells: Some(CellLook {
                kinds: vec![(empty, 2, 3), (empty + 1, 4, 4)],
                ..CellLook::default()
            }),
            ..LevelLook::default()
        }],
        ..Present::default()
    }
}

fn at(pic: u32, x: i64, y: i64) -> Draw {
    Draw {
        pic,
        x,
        y,
        flip_x: false,
        flip_y: false,
    }
}

fn rules(text: &str) -> ArtRules {
    let r = ArtRules::read(&format!("gp-art 1\n{text}")).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    r
}

/// A frame of the look with the window's top left at `camera`.
fn frame(text: &str, camera: [i64; 2], scene: Scene) -> (Art, crate::art::ArtFrame) {
    let p = present();
    let art = Art::new(rules(text), &p).unwrap();
    let f = Framed {
        scene: Scene {
            clear: [1, 2, 3],
            level: Some(0),
            ..scene
        },
        window: Window {
            x: camera[0],
            y: camera[1],
            w: 256,
            h: 224,
            ..Window::default()
        },
        ..Framed::default()
    };
    let out = Painter::new().frame(&art, &p, &f, 224);
    (art, out)
}

/// The layer's own draws, in game pixels.
fn far(line: &str, camera: [i64; 2]) -> Vec<[i64; 4]> {
    let (_, f) = frame(&format!("{line}\n"), camera, Scene::default());
    f.draws
        .iter()
        .filter(|d| matches!(d.src, Src::Art(_)))
        .map(|d| {
            let v = [d.x, d.y, d.w, d.h];
            assert!(v.iter().all(|n| n % ART_SUB == 0));
            v.map(|n| n / ART_SUB)
        })
        .collect()
}

#[test]
fn a_far_layer_s_line_is_read_and_written() {
    for l in [
        "- hills a/h.png 64 48 0 120 512 1024 along behind",
        "level.png fog a/f.png 32 8 -4 0 0 0 both over",
        "- leaves a/l.png 90 40 10 -5 1536 1280 none front",
        "- mist a/m.png 8 200 0 0 256 1024 across lane -2 40",
        "- clouds a/c.png 100 48 0 0 0 0 along over drift -512 0",
    ] {
        let r = rules(&format!("#+ far_layer {l}\n"));
        assert_eq!(r.depth.far[0].words(), l);
        assert_eq!(r.files(), [l.split(' ').nth(2).unwrap()]);
    }
    for l in [
        // No size, a repeat too narrow, a rate below nothing and one past
        // the most, a word that is no repeat, no place in depth, half a lane.
        "- h a.png 0 48 0 0 512 1024 none behind",
        "- h a.png 4 48 0 0 512 1024 along behind",
        "- h a.png 64 48 0 0 -1 1024 none behind",
        "- h a.png 64 48 0 0 512 4097 none behind",
        "- h a.png 64 48 0 0 512 1024 down behind",
        "- h a.png 64 48 0 0 512 1024 none",
        "- h a.png 64 48 0 0 512 1024 none lane 0",
        "- h a.png 64 48 0 0 0 0 none behind drift 4097 0",
    ] {
        let r = ArtRules::read(&format!("gp-art 1\n#+ far_layer {l}\n")).unwrap();
        assert_eq!((r.skipped.len(), r.depth.far.len()), (1, 0), "{l}");
    }
}

#[test]
fn a_far_layer_slides_at_its_rate_of_the_camera() {
    let one = |along, across, camera| {
        far(
            &format!("#+ far_layer - h a.png 64 48 100 60 {along} {across} none behind"),
            camera,
        )[0]
    };
    // With the camera at the level's top left it is where the line says.
    assert_eq!(one(512, 256, [0, 0]), [100, 60, 64, 48]);
    // Half as far across, a quarter as far down.
    assert_eq!(one(512, 256, [80, 40]), [60, 50, 64, 48]);
    // Never, and with the level.
    assert_eq!(one(0, 0, [80, 40]), [100, 60, 64, 48]);
    assert_eq!(one(1024, 1024, [80, 40]), [20, 20, 64, 48]);
    // A camera a pixel on moves it every other pixel, left of the level's
    // start too.
    let xs: Vec<i64> = (-3..4).map(|x| one(512, 1024, [x, 0])[0]).collect();
    assert_eq!(xs, [102, 101, 101, 100, 100, 99, 99]);
    // Out of the window it has no draw.
    assert!(
        far(
            "#+ far_layer - h a.png 64 48 100 60 1024 1024 none behind",
            [164, 0]
        )
        .is_empty()
    );
}

#[test]
fn a_far_layer_repeats_from_edge_to_edge() {
    let line = "#+ far_layer - h a.png 100 48 0 120 512 1024 along behind";
    let xs = |camera| -> Vec<i64> { far(line, [camera, 0]).iter().map(|d| d[0]).collect() };
    assert_eq!(xs(0), [0, 100, 200]);
    assert_eq!(xs(2), [-1, 99, 199]);
    assert_eq!(xs(200), [0, 100, 200]);
    assert_eq!(xs(300), [-50, 50, 150, 250]);
    assert_eq!(xs(-2), [-99, 1, 101, 201]);
    let both = far("#+ far_layer - h a.png 128 112 0 0 0 0 both behind", [9, 9]);
    assert_eq!(
        both,
        [
            [0, 0, 128, 112],
            [128, 0, 128, 112],
            [0, 112, 128, 112],
            [128, 112, 128, 112]
        ]
    );
    // GitHub issue 499: one that drifts moves by the painter's clock, half
    // a game pixel a frame to the left here, and comes round.
    let p = present();
    let text = "#+ far_layer - c a.png 100 48 0 0 0 0 along behind drift -512 0\n";
    let art = Art::new(rules(text), &p).unwrap();
    let f = Framed {
        scene: Scene {
            level: Some(0),
            ..Scene::default()
        },
        window: Window {
            w: 256,
            h: 224,
            ..Window::default()
        },
        ..Framed::default()
    };
    let mut painter = Painter::new();
    // After this many more frames: 0, 1, 3 and 200 in all.
    let mut first = |frames: usize| {
        for _ in 0..frames {
            painter.step(&art, &f.scene);
        }
        painter.frame(&art, &p, &f, 224).draws[0].x
    };
    assert_eq!(
        [first(0), first(1), first(2), first(197)],
        [0, -ART_SUB / 2, -3 * ART_SUB / 2, 0]
    );
}

/// Every place in depth, back to front, and a look without one drawn as it
/// was.
#[test]
fn a_far_layer_is_behind_over_or_in_front() {
    let scene = || Scene {
        bodies: vec![Some(at(1, 40, 100)), Some(at(1, 60, 100))],
        behind: vec![true, false],
        ..Scene::default()
    };
    let pics = "pic hero.png a/hero.png 16 16 0 0\n";
    let layer = |n: &str, stand: &str| {
        format!("#+ far_layer level.png {n} {n} 256 224 0 0 512 1024 none {stand}\n")
    };
    let all = layer("front", "front") + &layer("over", "over") + &layer("behind", "behind");
    let names = |text: &str| -> Vec<String> {
        let (art, f) = frame(text, [0, 0], scene());
        f.draws
            .iter()
            .map(|d| match d.src {
                Src::Art(i) => art.files[i as usize].clone(),
                _ => format!("{:?}", d.of),
            })
            .collect()
    };
    assert_eq!(
        names(&format!("{pics}{all}")),
        [
            "behind",
            "a/hero.png",
            "Level",
            "over",
            "a/hero.png",
            "front"
        ]
    );
    // Without them, the same but for them.
    let without = frame(pics, [0, 0], scene()).1;
    let mut with = frame(&format!("{pics}{all}"), [0, 0], scene()).1;
    with.draws.retain(|d| d.by.is_some() || d.of == Of::Level);
    assert_eq!(with, without);
    // Another screen's is not drawn, and a name the game hasn't got is
    // passed over by name.
    let other = "#+ far_layer other.png x x 8 8 0 0 0 0 none front\n";
    assert_eq!(names(&format!("{pics}{other}")).len(), 3);
    assert_eq!(rules(other).passed_over(&["level.png"]), ["other.png"]);
    // On a lane it is sorted with what has a place there, and with no view
    // it is not drawn.
    let lanes = "#+ view flat\n#+ lane 0 0 0 1 0 0 1 more\n#+ lane 1 0 0 1 0 0 1 more\n\
                 #+ place hero.png 1 x y\n";
    assert_eq!(
        names(&format!("{pics}{lanes}{}", layer("mist", "lane 0 0"))),
        ["a/hero.png", "Level", "mist", "a/hero.png"]
    );
    assert_eq!(
        names(&format!("{pics}{lanes}{}", layer("mist", "lane 1 90"))),
        ["a/hero.png", "Level", "a/hero.png", "mist"]
    );
    assert_eq!(
        names(&format!("{pics}{}", layer("mist", "lane 0 0"))).len(),
        3
    );
}

/// A cell the game emptied shows the layer behind the level, not a square
/// of the backdrop, and not the cell as it was built.
#[test]
fn an_emptied_cell_shows_the_layer_behind_the_level() {
    let hills = "#+ far_layer - h a/h.png 64 48 0 100 512 1024 along behind\n";
    let scene = || Scene {
        cells: vec![at(2, 104, 112), at(4, 200, 112)],
        ..Scene::default()
    };
    let (_, f) = frame(hills, [80, 0], scene());
    // The layer's copies start at -40; the cell is 24 pixels right.
    let u = ART_SUB;
    let from = f.draws.iter().position(|d| d.of == Of::Level).unwrap() + 1;
    let cell = Some([24 * u, 112 * u, 16 * u, 16 * u]);
    let got: Vec<_> = f.draws[from..]
        .iter()
        .map(|d| (d.src, d.x / u, d.clip))
        .collect();
    // A copy that only touches the cell's edge isn't drawn in it.
    assert_eq!(
        got[..3],
        [
            (Src::Fill([1, 2, 3]), 24, None),
            (Src::Art(0), 24, cell),
            (Src::Own(3), 24, None),
        ]
    );
    // A used block is its own picture still.
    assert_eq!(f.draws.last().unwrap().src, Src::Own(4));
    // The theme's own picture of the cell is drawn over the layer.
    let (art, f) = frame(
        &format!("{hills}pic sky.png a/sky.png 16 16 0 0\n"),
        [80, 0],
        scene(),
    );
    let last = f.draws.iter().rfind(|d| d.of == Of::Cell(0)).unwrap();
    assert!(matches!(last.src, Src::Art(i) if art.files[i as usize] == "a/sky.png"));
    // With nothing behind the level, the cell is drawn as it was.
    let (_, f) = frame("", [80, 0], scene());
    assert_eq!(
        f.draws.iter().map(|d| d.src).collect::<Vec<_>>(),
        [Src::Own(0), Src::Own(2), Src::Own(4)]
    );
}
