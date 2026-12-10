use super::*;
use crate::art::{Art as LookArt, ArtRules, cmp_holds};
use crate::{Picture, Present};

const SCENE: &str = "gp-scene 1\n\
    # A made-up scene.\n\
    clear 1 2 3\n\
    before 10\n\
    still 0 0 64 48 scene/back.png\n\
    slide 0 40 64 8 -16 0 scene/road.png tile\n\
    slide 10 4 16 8 8 0 scene/ship.png\n\
    cycle 4 4 8 8 scene/sun-1.png:2 scene/sun-2.png:3\n\
    figure 20 30 2 hero.png:4 foe.png:4\n\
    figure 40 30 1 hero.png:1 flip\n\
    roll 0 64 8 scale=2 gap=4\n\
    text HI A\n\
    text\n\
    text A:\n";

/// The look the scene plays in: a screen of 64 by 48, a hero and a foe,
/// the letters A, H, I and a colon.
fn look() -> LookArt {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    let p = Present {
        pictures: vec![
            pic("hero.png", 16, 16),
            pic("foe.png", 16, 16),
            pic("letter-A", 8, 8),
            pic("letter-H", 8, 8),
            pic("letter-I", 8, 8),
            pic("letter-x03a", 8, 8),
        ],
        ..Present::default()
    };
    let rules = "gp-art 1\nscale 4\n\
        pic hero.png a/hero.png 16 20 0 -4\n\
        pic foe.png a/foe.png 16 16 0 0\n\
        pic letter-A a/A.png 8 8 0 0\n\
        pic letter-H a/H.png 8 8 0 0\n\
        pic letter-I a/I.png 6 8 1 0\n\
        pic letter-x03a a/colon.png 8 8 0 0\n\
        #+ scene credits scenes/credits.txt settings Credits and thanks\n\
        #+ scene_when credits once after bonus == 1 then bonus == 0 shown == 3\n";
    LookArt::new(ArtRules::read(rules).unwrap(), &p).unwrap()
}

/// A scene file is read line by line: its colour, the frames before the
/// roll, each layer in order, the roll and its text with the spaces
/// between words kept. A line it can't read is refused with its number.
#[test]
fn a_scene_file_is_read_and_a_bad_line_is_refused_by_its_number() {
    let s = Scene::read(SCENE).unwrap();
    assert_eq!((s.clear, s.before, s.layers.len()), ([1, 2, 3], 10, 6));
    assert!(matches!(
        &s.layers[0],
        Layer::Cycle { rect: [0, 0, 64, 48], steps, line: 5 } if steps == &[("scene/back.png".to_owned(), 1)]
    ));
    assert!(matches!(
        &s.layers[1],
        Layer::Slide {
            v: [-16, 0],
            tile: true,
            line: 6,
            ..
        }
    ));
    assert!(matches!(
        &s.layers[4],
        Layer::Figure { at: [20, 30], times: 2, flip: false, steps, .. } if steps.len() == 2
    ));
    assert!(matches!(&s.layers[5], Layer::Figure { flip: true, .. }));
    let roll = s.roll.as_ref().unwrap();
    assert_eq!(
        (roll.left, roll.right, roll.speed, roll.scale, roll.gap),
        (0, 64, 8, 2, 4)
    );
    assert_eq!(
        roll.lines,
        [
            (12, "HI A".to_owned()),
            (13, String::new()),
            (14, "A:".to_owned())
        ]
    );
    assert_eq!(
        s.files(),
        [
            ("scene/back.png", 5),
            ("scene/road.png", 6),
            ("scene/ship.png", 7),
            ("scene/sun-1.png", 8),
            ("scene/sun-2.png", 8)
        ]
    );
    let named: Vec<(String, usize)> = s.pictures();
    let names: Vec<(&str, usize)> = named.iter().map(|(n, l)| (n.as_str(), *l)).collect();
    assert_eq!(
        names,
        [
            ("hero.png", 9),
            ("foe.png", 9),
            ("letter-H", 12),
            ("letter-I", 12),
            ("letter-A", 12),
            ("letter-x03a", 14)
        ]
    );
    assert_eq!(letter_name('7'), "letter-7");
    assert_eq!(letter_name('.'), "letter-x02e");
    // Refused, each by its line: no header, an unknown line, a box of no
    // size, a file outside the folder, a figure 0 times its size, a cycle
    // step of no frames, a slide that doesn't move, a second roll, a roll
    // of no speed, text before the roll.
    assert_eq!(
        Scene::read("clear 0 0 0\n").unwrap_err(),
        "not a scene (no `gp-scene 1` line)"
    );
    for (bad, line) in [
        ("sparkle 3", 2),
        ("still 0 0 0 8 a.png", 2),
        ("before 3\nstill 0 0 8 8 ../a.png", 3),
        ("figure 0 0 0 hero.png:1", 2),
        ("figure 0 0 17 hero.png:1", 2),
        ("cycle 0 0 8 8 a.png:0", 2),
        ("cycle 0 0 8 8", 2),
        ("slide 0 0 8 8 0 0 a.png", 2),
        ("slide 0 0 8 8 1 0 a.png tiles", 2),
        ("roll 0 64 8\nroll 0 64 8", 3),
        ("roll 0 64 0", 2),
        ("roll 64 0 8", 2),
        ("roll 0 64 8 scale=0", 2),
        ("text EARLY", 2),
        ("clear 0 0 256", 2),
    ] {
        let e = Scene::read(&format!("gp-scene 1\n{bad}\n")).unwrap_err();
        assert!(
            e.starts_with(&format!("scene line {line}: `")),
            "{bad}: {e}"
        );
    }
}

/// A `tune` line: each latch and where its byte comes from, a byte, a
/// number of a lifted `byte-rows` asset or the latch's byte turned; once
/// in a file, and a bad write is refused by its line.
#[test]
fn a_tune_line_names_each_latchs_byte() {
    let s = Scene::read(
        "gp-scene 1\nbefore 30\n# the game's tune\ntune 1=music:0x11B 2=music:320 3=0 0=^0x80\n",
    )
    .unwrap();
    let t = s.tune.as_ref().unwrap();
    assert_eq!(t.line, 4);
    assert_eq!(
        t.writes,
        [
            (
                1,
                TuneByte::Row {
                    rows: "music".into(),
                    index: 0x11B
                }
            ),
            (
                2,
                TuneByte::Row {
                    rows: "music".into(),
                    index: 320
                }
            ),
            (3, TuneByte::Byte(0)),
            (0, TuneByte::Turn(0x80)),
        ]
    );
    assert_eq!(t.rows(), [("music", 320)]);
    assert!(
        Scene::read("gp-scene 1\nbefore 30\n")
            .unwrap()
            .tune
            .is_none()
    );
    for bad in [
        "tune",
        "tune 4=0",
        "tune 1=256",
        "tune 1",
        "tune 1=Music:3",
        "tune 1=:3",
        "tune 1=music:x",
        "tune 0=^256",
        "tune 1=2\ntune 1=3",
    ] {
        let e = Scene::read(&format!("gp-scene 1\n{bad}\n")).unwrap_err();
        assert!(e.starts_with("scene line "), "{bad}: {e}");
    }
}

/// The look's rules name a scene, its file, its row on the settings
/// screen and when it starts; lines that can't be read are passed over.
#[test]
fn the_rules_name_a_scene_its_settings_row_and_its_start() {
    let r = look().rules;
    assert_eq!(r.scenes.len(), 1);
    assert_eq!(
        (
            r.scenes[0].name.as_str(),
            r.scenes[0].file.as_str(),
            r.scenes[0].line
        ),
        ("credits", "scenes/credits.txt", 9)
    );
    assert_eq!(r.scenes[0].settings.as_deref(), Some("Credits and thanks"));
    let w = &r.scene_when[0];
    assert!(w.once && w.name == "credits" && w.line == 10);
    assert_eq!(w.after, [("bonus".to_owned(), "==".to_owned(), 1)]);
    assert_eq!(w.then.len(), 2);
    let r = ArtRules::read(
        "gp-art 1\n\
         #+ scene intro scenes/intro.txt\n\
         #+ scene_when intro shown == 1\n\
         #+ scene intro scenes/again.txt\n\
         #+ scene Outro scenes/outro.txt\n\
         #+ scene outro ../outro.txt\n\
         #+ scene outro scenes/outro.txt settings\n\
         #+ scene outro scenes/outro.txt rows Credits\n\
         #+ scene_when outro shown == 1\n\
         #+ scene_when intro\n\
         #+ scene_when intro after shown == 1 shown == 2\n\
         #+ scene_when intro after then shown == 2\n\
         #+ scene_when intro once shown = 2\n",
    )
    .unwrap();
    assert_eq!((r.scenes.len(), r.scene_when.len()), (1, 1));
    assert!(r.scenes[0].settings.is_none());
    assert!(!r.scene_when[0].once && r.scene_when[0].after.is_empty());
    assert_eq!(
        r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(),
        [4, 5, 6, 7, 8, 9, 10, 11, 12, 13]
    );
}

/// A scene's pictures are numbered after the look's own, and each frame's
/// draws are the layers in the order of their lines, then the roll: a
/// cycle's step by the frame, a figure at a multiple of its size with its
/// `pic` line's offset, a slide moved and wrapped, the roll's lines
/// centred and moving up once `before` frames have passed. The scene is
/// over when the last line has left the top.
#[test]
fn a_frames_draws_are_the_layers_then_the_roll() {
    let mut art = look();
    let own = art.files.len();
    assert!(art.scene_frame("credits", 0, [64, 48]).is_none());
    assert_eq!(
        art.add_scene("outro", SCENE).unwrap_err(),
        "the look names no scene `outro`"
    );
    assert!(
        art.add_scene("credits", "gp-scene 1\nsparkle\n")
            .unwrap_err()
            .starts_with("scene line 2")
    );
    art.add_scene("credits", SCENE).unwrap();
    // Given again (a restart), it numbers nothing twice.
    art.add_scene("credits", SCENE).unwrap();
    assert_eq!(
        &art.files[own..],
        [
            "scene/back.png",
            "scene/road.png",
            "scene/ship.png",
            "scene/sun-1.png",
            "scene/sun-2.png"
        ]
    );
    let file = |n: &str| art.files.iter().position(|f| f == n).unwrap() as u32;
    let u = ART_SUB;
    // (file, x, y, w, h) in sixteenths, and whether it is mirrored.
    let at = |frame: u64| -> Vec<(u32, [i64; 4], bool)> {
        let f = art.scene_frame("credits", frame, [64, 48]).unwrap();
        assert_eq!((f.size, f.scale, f.clear), ([64, 48], 4, [1, 2, 3]));
        f.draws
            .iter()
            .map(|d| match d.src {
                Src::Art(a) => (a, [d.x, d.y, d.w, d.h], d.flip_x),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let px = |x: i64, y: i64, w: i64, h: i64| [x * u, y * u, w * u, h * u];
    let f0 = at(0);
    assert_eq!(
        f0,
        [
            (file("scene/back.png"), px(0, 0, 64, 48), false),
            // The road, tiled at its own width: one copy off the left
            // edge, one on the screen.
            (file("scene/road.png"), px(-64, 40, 64, 8), false),
            (file("scene/road.png"), px(0, 40, 64, 8), false),
            (file("scene/ship.png"), px(10, 4, 16, 8), false),
            (file("scene/sun-1.png"), px(4, 4, 8, 8), false),
            // The hero at twice his size, his offset doubled with him.
            (file("a/hero.png"), px(20, 22, 32, 40), false),
            (file("a/hero.png"), px(40, 26, 16, 20), true),
        ]
    );
    // The cycle: two frames of the first sun, three of the second.
    let sun = |frame: u64| at(frame)[4].0;
    assert_eq!(
        (0..6).map(sun).collect::<Vec<_>>(),
        [
            file("scene/sun-1.png"),
            file("scene/sun-1.png"),
            file("scene/sun-2.png"),
            file("scene/sun-2.png"),
            file("scene/sun-2.png"),
            file("scene/sun-1.png")
        ]
    );
    // The figure: four frames of the hero, then the foe.
    assert_eq!(at(4)[5], (file("a/foe.png"), px(20, 30, 32, 32), false));
    // The road slides a pixel left each frame and wraps at its width.
    assert_eq!(at(3)[1].1, [-3 * u, 40 * u, 64 * u, 8 * u]);
    assert_eq!(at(3)[2].1, [61 * u, 40 * u, 64 * u, 8 * u]);
    assert_eq!(at(64)[1].1, at(0)[1].1);
    // The ship moves half a pixel right each frame, leaves by the right
    // edge and comes back by the left one, a screen and its width later.
    assert_eq!(at(5)[3].1, [10 * u + 40, 4 * u, 16 * u, 8 * u]);
    assert_eq!(at(2 * (64 - 10))[3].1[0], -16 * u);
    assert_eq!(at(2 * (64 + 16))[3].1, at(0)[3].1);
    // No letter before the roll moves: it starts under the bottom edge.
    assert_eq!(at(10).len(), f0.len());
    // One frame on, the first line is half a pixel up: "HI A" in cells of
    // 16 (the letters twice their 8), centred in 64, the I at its own
    // size and offset, the space a gap.
    let rolled = at(11);
    assert_eq!(
        &rolled[f0.len()..],
        [
            (file("a/H.png"), [0, 48 * u - 8, 16 * u, 16 * u], false),
            (file("a/I.png"), [18 * u, 48 * u - 8, 12 * u, 16 * u], false),
            (file("a/A.png"), [48 * u, 48 * u - 8, 16 * u, 16 * u], false),
        ]
    );
    // The third line is two lines of 16 and their gaps of 4 lower, and
    // its two letters are centred.
    let later = at(10 + 2 * 44);
    let last = &later[later.len() - 2..];
    assert_eq!(
        last,
        [
            (
                file("a/A.png"),
                [16 * u, (48 + 40 - 44) * u, 16 * u, 16 * u],
                false
            ),
            (
                file("a/colon.png"),
                [32 * u, (48 + 40 - 44) * u, 16 * u, 16 * u],
                false
            ),
        ]
    );
    // The end: 10 frames, then the screen's 48 and the text's 56 pixels
    // at half a pixel a frame.
    let playing = art.scene("credits").unwrap();
    // A letter's cell before the roll's scale, and the roll's width.
    assert_eq!(playing.roll_widths(), Some((8, 64)));
    assert_eq!(playing.length([64, 48]), 10 + 2 * (48 + 56));
    assert!(art.scene_frame("credits", 217, [64, 48]).is_some());
    assert!(art.scene_frame("credits", 218, [64, 48]).is_none());
    // A scene with no text lasts its `before` frames.
    art.add_scene("credits", "gp-scene 1\nbefore 7\nroll 0 64 8\n")
        .unwrap();
    assert_eq!(art.scene("credits").unwrap().length([64, 48]), 7);
    // What the look hasn't got is drawn as nothing.
    art.add_scene(
        "credits",
        "gp-scene 1\nbefore 1\nfigure 0 0 1 nobody.png:1\nroll 0 64 16\ntext Z\n",
    )
    .unwrap();
    assert!(
        art.scene_frame("credits", 2, [64, 48])
            .unwrap()
            .draws
            .is_empty()
    );
}

/// A start rule is an edge on the model's counters: with `after`, its
/// tests hold on a frame after one where the `after` tests held; without,
/// they hold on a frame after one where they did not all hold. Nothing
/// fires on the first frame, nor on the first after a load, and a `once`
/// rule fires once, a look loaded again included.
#[test]
fn a_start_rule_fires_on_its_edge_and_once() {
    let rules = ArtRules::read(
        "gp-art 1\n\
         #+ scene credits c.txt\n\
         #+ scene card d.txt\n\
         #+ scene_when credits once after bonus == 1 then bonus == 0 shown == 3\n\
         #+ scene_when card shown == 2\n",
    )
    .unwrap();
    let mut s = Starter::new(&rules.scene_when);
    assert!(!s.is_empty() && Starter::default().is_empty());
    let step = |s: &mut Starter, bonus: i64, shown: i64| {
        let holds = |c: &str, cmp: &str, v: i64| match c {
            "bonus" => cmp_holds(cmp, bonus, v),
            "shown" => cmp_holds(cmp, shown, v),
            _ => false,
        };
        s.step(&holds)
    };
    // The level's own frames hold the tests after `then`, and nothing
    // fires: the bonus round has not been.
    assert_eq!(step(&mut s, 0, 3), None);
    assert_eq!(step(&mut s, 0, 3), None);
    // The bonus round, then the frame it ends on.
    assert_eq!(step(&mut s, 1, 3), None);
    assert_eq!(step(&mut s, 1, 3), None);
    assert_eq!(step(&mut s, 0, 3), Some("credits".to_owned()));
    assert_eq!(step(&mut s, 0, 3), None);
    // Once: the same edge again fires nothing.
    assert_eq!(step(&mut s, 1, 3), None);
    assert_eq!(step(&mut s, 0, 3), None);
    // Another bar's bonus round ends: not this rule's.
    assert_eq!(step(&mut s, 1, 1), None);
    assert_eq!(step(&mut s, 0, 1), None);
    // A rule with no `after` fires as its tests come to hold, each time.
    assert_eq!(step(&mut s, 0, 2), Some("card".to_owned()));
    assert_eq!(step(&mut s, 0, 2), None);
    assert_eq!(step(&mut s, 0, 1), None);
    assert_eq!(step(&mut s, 0, 2), Some("card".to_owned()));
    // The first frame after a load has no frame before it.
    assert_eq!(step(&mut s, 0, 1), None);
    s.forget();
    assert_eq!(step(&mut s, 0, 2), None);
    assert_eq!(step(&mut s, 0, 2), None);
    // The rules given again keep what has fired.
    let mut again = Starter::new(&rules.scene_when).keeping(&s);
    assert_eq!(step(&mut again, 1, 3), None);
    assert_eq!(step(&mut again, 0, 3), None);
    let mut fresh = Starter::new(&rules.scene_when);
    assert_eq!(step(&mut fresh, 1, 3), None);
    assert_eq!(step(&mut fresh, 0, 3), Some("credits".to_owned()));
}

/// The example scene of docs/formats/theme.md is one the reader takes.
#[test]
fn the_docs_example_scene_is_read() {
    let doc = include_str!("../../../../docs/formats/theme.md");
    let from = doc.find("```\ngp-scene 1\n").expect("the example") + 4;
    let text = &doc[from..from + doc[from..].find("```").unwrap()];
    let s = Scene::read(text).unwrap();
    assert_eq!(s.before, 120);
    assert_eq!(s.layers.len(), 3);
    let roll = s.roll.unwrap();
    assert_eq!(roll.lines.len(), 4);
    assert_eq!(roll.small_lines.len(), 1);
    assert_eq!((roll.back, roll.hold), (Some([0, 0, 0, 128]), Some(180)));
}

/// What a runtime reads of a look's scenes: the rules' list, the files
/// and a frame, as JSON.
#[test]
fn a_runtime_reads_the_scenes_and_a_frame_as_json() {
    let mut art = look();
    assert_eq!(
        rules_json(&art.rules),
        r#"[["credits","scenes/credits.txt","Credits and thanks"]]"#
    );
    let untitled = ArtRules::read("gp-art 1\n#+ scene end e.txt\n").unwrap();
    assert_eq!(rules_json(&untitled), r#"[["end","e.txt",null]]"#);
    assert_eq!(files_json(&["a\\b.png".to_owned()]), r#"["a\\b.png"]"#);
    art.add_scene(
        "credits",
        "gp-scene 1\nclear 1 2 3\nbefore 5\nstill 0 0 64 48 scene/back.png\n",
    )
    .unwrap();
    let n = art
        .files
        .iter()
        .position(|f| f == "scene/back.png")
        .unwrap();
    let f = art.scene_frame("credits", 0, [64, 48]).unwrap();
    assert_eq!(
        frame_json(&f),
        format!(
            "{{\"size\":[64,48],\"scale\":{},\"clear\":[1,2,3],\"draws\":[[[\"art\",{n}],0,0,{},{},false,false,255,[],null]],\"backdrop\":null}}",
            f.scale,
            64 * ART_SUB,
            48 * ART_SUB
        )
    );
}

/// The roll's box behind each block of text, its small lines, its hold,
/// and a step of a cycle or a figure that shows nothing.
#[test]
fn a_roll_has_a_box_behind_each_block_small_lines_and_a_hold() {
    let scene = "gp-scene 1\n\
        before 2\n\
        cycle 4 4 8 8 scene/sun-1.png:2 -:3\n\
        figure 20 30 1 -:1 hero.png:1\n\
        roll 0 64 16 scale=2 small=1 gap=2 back=10,20,30,128 pad=3 hold=7\n\
        small HI\n\
        text A\n\
        text\n\
        text AA\n\
        small A:A\n";
    let read = Scene::read(scene).unwrap();
    let roll = read.roll.as_ref().unwrap();
    assert_eq!(
        (roll.scale, roll.small, roll.back, roll.pad, roll.hold),
        (2, 1, Some([10, 20, 30, 128]), 3, Some(7))
    );
    assert_eq!(roll.small_lines, [6, 10]);
    assert_eq!((roll.scale_of(6), roll.scale_of(7)), (1, 2));
    // Nothing is no file and no picture.
    assert_eq!(read.files(), [("scene/sun-1.png", 3)]);
    assert!(read.pictures().iter().all(|(p, _)| p != "-"));
    // Without `small=` a small line is as large as the rest, and the box
    // is 4 pixels past its text.
    let plain = Scene::read("gp-scene 1\nroll 0 64 16 scale=3\nsmall A\n").unwrap();
    let plain = plain.roll.unwrap();
    assert_eq!(
        (plain.scale_of(3), plain.pad, plain.back, plain.hold),
        (3, 4, None, None)
    );
    for bad in [
        "roll 0 64 16 back=1,2,3",
        "roll 0 64 16 back=1,2,3,256",
        "roll 0 64 16 pad=-1",
        "roll 0 64 16 small=0",
        "roll 0 64 16 hold=soon",
        "cycle 0 0 8 8 -:4",
        "figure 0 0 1 -:4 -:2",
        "small A",
    ] {
        assert!(
            Scene::read(&format!("gp-scene 1\n{bad}\n")).is_err(),
            "{bad}"
        );
    }

    let mut art = look();
    art.add_scene("credits", scene).unwrap();
    let file = |n: &str| art.files.iter().position(|f| f == n).unwrap() as u32;
    let u = ART_SUB;
    let frame = |n: u64| art.scene_frame("credits", n, [64, 48]).unwrap().draws;
    // The cycle shows its picture two frames in five; the figure, one in
    // two.
    let layers = |n: u64| -> Vec<u32> {
        frame(n)
            .iter()
            .take_while(|d| !matches!(d.src, Src::Fill(_)))
            .filter_map(|d| match d.src {
                Src::Art(i) => Some(i),
                _ => None,
            })
            .collect()
    };
    assert_eq!(layers(0), [file("scene/sun-1.png")]);
    assert_eq!(layers(1), [file("scene/sun-1.png"), file("a/hero.png")]);
    assert_eq!(layers(2), Vec::<u32>::new());
    assert_eq!(layers(3), [file("a/hero.png")]);
    // The lines' tops from the first: 0 (8 high), 10 (16 high), 28 (the
    // empty one, 16), 46 (16), 64 (8), so 72 in all. Two blocks: lines 0
    // to 1 and 3 to 4. Moved 48 pixels (48 frames after the 2 before),
    // the first line's top is at the screen's top.
    let boxes = |n: u64| -> Vec<([i64; 4], u8)> {
        frame(n)
            .iter()
            .filter(|d| d.src == Src::Fill([10, 20, 30]))
            .map(|d| ([d.x, d.y, d.w, d.h], d.alpha))
            .collect()
    };
    // The first block is as wide as its widest line: `HI` small is 16,
    // `A` large is 16, centred in 64, with 3 more on each side; from 3
    // over its first line to 3 under its second (26 high in all, and 6).
    // The second: `AA` large, 32 wide; `A:A` small, 24.
    assert_eq!(
        boxes(50),
        [
            ([21 * u, -3 * u, 22 * u, 32 * u], 128),
            ([13 * u, 43 * u, 38 * u, 32 * u], 128),
        ]
    );
    // The boxes come after every layer and before every letter.
    let f = frame(50);
    let first_box = f
        .iter()
        .position(|d| matches!(d.src, Src::Fill(_)))
        .unwrap();
    let last_box = f
        .iter()
        .rposition(|d| matches!(d.src, Src::Fill(_)))
        .unwrap();
    assert_eq!(last_box, first_box + 1);
    assert!(f[last_box + 1..].iter().all(|d| d.w <= 16 * u && d.y >= 0));
    assert_eq!(f[last_box + 1].w, 8 * u, "a small letter is its own size");
    assert_eq!(f[last_box + 3].w, 16 * u, "a large letter is twice it");
    // Before the roll moves only the first box's 3 pixels over its text
    // are on the screen, and the second box, under it, isn't drawn.
    assert_eq!(boxes(0), [([21 * u, 45 * u, 22 * u, 32 * u], 128)]);
    // The hold: the last block's middle (from 46 to 72, so 59) comes to
    // the screen's middle after 48 + 59 - 24 = 83 pixels, a frame each;
    // there the roll stays 7 frames and the scene ends.
    let playing = art.scene("credits").unwrap();
    assert_eq!(playing.length([64, 48]), 2 + 83 + 7);
    let stopped = boxes(2 + 83);
    assert_eq!(stopped.last().unwrap().0[1], (48 + 46 - 83 - 3) * u);
    assert_eq!(boxes(2 + 83 + 6), stopped);
    assert!(art.scene_frame("credits", 2 + 83 + 7, [64, 48]).is_none());
    // The box reaches a runtime as a fill with its alpha.
    let json = frame_json(&art.scene_frame("credits", 50, [64, 48]).unwrap());
    assert!(
        json.contains(&format!(
            "[[\"fill\",[10,20,30]],{},{},{},{},false,false,128,[],null]",
            21 * u,
            -3 * u,
            22 * u,
            32 * u
        )),
        "{json}"
    );
}
