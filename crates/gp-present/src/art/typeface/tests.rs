use super::*;
use crate::art::{ArtRules, Painter};
use crate::view::Window;
use crate::words::{From, Part, Text, Value};
use crate::{Draw, Picture};

/// The open font the scratch game `words` carries.
fn font() -> Font {
    let f = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../gp-exts/scratch/words/themes/plate/fonts/LeagueSpartan-Bold.otf"
    );
    Font::read(&std::fs::read(f).unwrap()).unwrap()
}

fn text(name: &str) -> Text {
    Text {
        name: name.into(),
        ..Text::default()
    }
}

fn present() -> Present {
    Present {
        pictures: vec![
            Picture {
                file: "level.png".into(),
                size: [256, 240],
            },
            Picture {
                file: "8.png".into(),
                size: [8, 8],
            },
        ],
        texts: vec![text("shout"), text("banner")],
        ..Present::default()
    }
}

const HEAD: &str = "gp-art 1\nscale 4\nlimit off\n\
    #+ font round fonts/a.otf\n#+ font_licence round OFL 1.1, its makers\n";

fn art(lines: &str) -> Art {
    let mut a = Art::new(
        ArtRules::read(&format!("{HEAD}{lines}")).unwrap(),
        &present(),
    )
    .unwrap();
    a.set_font("round", font()).unwrap();
    a
}

fn said(of: Of, words: &str, on: On, at: [i64; 2]) -> Said {
    Said {
        of,
        words: words.into(),
        on,
        at,
        wide: 32,
        align: Align::Left,
    }
}

fn framed(said: Vec<Said>, bodies: Vec<Option<Draw>>) -> Framed {
    Framed {
        scene: Scene {
            level: Some(0),
            bodies,
            said,
            ..Scene::default()
        },
        window: Window {
            w: 256,
            h: 240,
            ..Window::default()
        },
        ..Framed::default()
    }
}

/// The letters of a frame: each with its size and its box in canvas pixels
/// at `k`.
fn letters(a: &Art, f: &Framed, k: i64) -> Vec<(char, u32, [i64; 4])> {
    Painter::new()
        .frame(a, &present(), f, 256)
        .draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Letter { ch, size, .. } => Some((
                ch,
                size,
                [d.x, d.y, d.w, d.h].map(|v| (v * k).div_euclid(ART_SUB)),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_look_names_its_fonts_and_what_is_written_in_them() {
    let r = ArtRules::read(&format!(
        "{HEAD}#+ type hud round 8 ffffff\n#+ type hud:2 round 12.5 ff8000 center\n\
         #+ type text round 10 000000\n#+ type text:shout round 20 102030 right\n"
    ))
    .unwrap();
    let t = &r.typeface;
    assert_eq!(t.fonts.len(), 1);
    assert_eq!(t.fonts[0].licence.as_deref(), Some("OFL 1.1, its makers"));
    let p = present();
    let of = |of| t.rule(&p, of).map(|r| (r.size, r.color, r.align));
    assert_eq!(of(Of::Field(0, [0, 0])), Some((128, [255; 3], None)));
    assert_eq!(
        of(Of::Field(2, [0, 0])),
        Some((200, [255, 128, 0], Some(Align::Center)))
    );
    assert_eq!(
        of(Of::Text(0)),
        Some((320, [16, 32, 48], Some(Align::Right)))
    );
    assert_eq!(of(Of::Text(1)), Some((160, [0; 3], None)));
    assert_eq!(of(Of::Screen(0)), None);
    // A line it can't read is passed over, as any `#+` line is: a font not
    // named, a size of nothing, a color of too few digits, a file outside.
    for bad in [
        "#+ type hud square 8 ffffff",
        "#+ type hud round 0 ffffff",
        "#+ type hud round 8 fff",
        "#+ type floor round 8 ffffff",
        "#+ font out ../a.otf",
    ] {
        let r = ArtRules::read(&format!("{HEAD}{bad}\n")).unwrap();
        assert!(
            r.typeface.types.is_empty() && r.typeface.fonts.len() == 1,
            "{bad}"
        );
    }
}

/// Each letter's box is its picture's size at the scale drawn at, on whole
/// canvas pixels, at every scale a page draws at: it is put down one pixel
/// to one.
#[test]
fn a_letter_is_drawn_one_pixel_to_one_at_every_scale() {
    let mut a = art("#+ type text round 9 ffffff\n");
    let f = framed(
        vec![said(Of::Text(1), "AVe, 09", On::Screen, [31, 40])],
        vec![],
    );
    let fnt = font();
    for k in 1..=16 {
        a.canvas = Some(k);
        let got = letters(&a, &f, i64::from(k));
        // The space draws nothing.
        assert_eq!(got.iter().map(|l| l.0).collect::<String>(), "AVe,09");
        for (ch, size, [_, _, w, h]) in got {
            assert_eq!(size, 9 * k * 4);
            let l = fnt.letter(ch, size);
            assert_eq!([w, h], [i64::from(l.w), i64::from(l.h)], "{ch} at {k}");
        }
    }
    a.canvas = Some(4);
    let k4 = letters(&a, &f, 4);
    // The line stands on its baseline.
    let [_, y, _, h] = k4[0].2;
    assert_eq!(y + h, 160);
}

#[test]
fn a_line_is_lined_up_on_its_point() {
    let f = framed(
        vec![said(Of::Text(1), "HOH", On::Screen, [100, 40])],
        vec![],
    );
    let edges = |align: &str| {
        let l = letters(
            &art(&format!("#+ type text round 16 ffffff {align}\n")),
            &f,
            4,
        );
        (l[0].2[0], l[2].2[0] + l[2].2[2])
    };
    let (left, center, right) = (edges("left"), edges("center"), edges("right"));
    // The letters' own room on each side is a few pixels of 64 to an em.
    assert!((400..408).contains(&left.0), "{left:?}");
    assert!((392..=400).contains(&right.1), "{right:?}");
    assert!(((center.0 + center.1) / 2 - 400).abs() <= 1, "{center:?}");
}

/// Words on a body stand where the theme's view puts the body, at the size
/// it has there; those of a body behind the camera are not drawn.
#[test]
fn words_on_a_body_take_the_views_place_and_scale() {
    let body = |y| {
        Some(Draw {
            pic: 1,
            x: 40,
            y,
            flip_x: false,
            flip_y: false,
        })
    };
    // A camera over one lane at the middle: distance is the body's own row.
    let a = art(
        "pic 8.png b.png 8 8 0 0\n#+ type text round 16 ffffff center\n\
         #+ view perspective 128 80 100 60 0 less\n#+ track 0 0\n\
         #+ place 8.png 0 y 0\n",
    );
    let at = |y| {
        let f = framed(
            vec![said(Of::Text(0), "H", On::Body(0, [40, y]), [44, y - 10])],
            vec![body(y)],
        );
        let art = Painter::new()
            .frame(&a, &present(), &f, 256)
            .draws
            .iter()
            .find(|d| matches!(d.src, Src::Art(_)))
            .map(|d| d.transform.map_or(ONE, |t| t[0]));
        (letters(&a, &f, 4), art)
    };
    let ((near, near_body), (far, far_body)) = (at(20), at(140));
    assert_eq!((near.len(), far.len()), (1, 1));
    // The letter's size is the body's scale of the size the theme gives.
    for (l, scale) in [(&near, near_body), (&far, far_body)] {
        let want = 16 * 4 * 4 * scale.unwrap() / ONE;
        assert!((i64::from(l[0].1) - want).abs() <= 1, "{l:?} {want}");
    }
    assert!(far[0].1 * 3 / 2 < near[0].1, "{near:?} {far:?}");
    // And nearer the horizon, as the body is.
    assert!(far[0].2[1] < near[0].2[1]);
    // Behind the camera: neither the body nor its words.
    let (none, art) = at(-400);
    assert_eq!((none.len(), art), (0, None));
}

/// A text with `own_size` is one size at every place of a view, still over
/// the body it is of (GitHub issue 358), and so is the panel under it.
#[test]
fn words_at_their_own_size_are_one_size_near_and_far() {
    let look = |own: &str| {
        art(&format!(
            "pic 8.png b.png 8 8 0 0\n#+ type text round 16 ffffff center{own}\n\
             #+ panel plate p.png 24 24 8 8 8 8\n#+ panel_on text plate\n\
             #+ view perspective 128 80 100 60 0 less\n#+ track 0 0\n\
             #+ place 8.png 0 y 0\n"
        ))
    };
    let at = |own: &str, y| {
        let body = Draw {
            pic: 1,
            x: 40,
            y,
            flip_x: false,
            flip_y: false,
        };
        let f = framed(
            vec![said(Of::Text(0), "H", On::Body(0, [40, y]), [44, y - 10])],
            vec![Some(body)],
        );
        let a = look(own);
        let l = letters(&a, &f, 4)[0];
        // The baseline, the size and the panel's height.
        let parts: Vec<_> = Painter::new()
            .frame(&a, &present(), &f, 256)
            .draws
            .into_iter()
            .filter(|d| matches!(d.src, Src::Part { .. }))
            .collect();
        let top = parts.iter().map(|d| d.y).min().unwrap();
        let end = parts.iter().map(|d| d.y + d.h).max().unwrap();
        (l.2[1] + l.2[3], l.1, end - top)
    };
    let (near, far) = (at(" own_size", 60), at(" own_size", 140));
    assert_eq!((near.1, far.1), (16 * 4 * 4, 16 * 4 * 4));
    assert!((near.2 - far.2).abs() <= ART_SUB / 4, "{near:?} {far:?}");
    // On the baseline it has at the view's size.
    for (y, own) in [(60, near), (140, far)] {
        let scaled = at("", y);
        assert_eq!(own.0, scaled.0, "{y}");
        assert_ne!(own.1, scaled.1, "{y}");
    }
}

/// A text's own place under a view, `#+ place text:NAME`, for one whose
/// body has no picture.
#[test]
fn a_text_can_have_a_place_of_its_own() {
    let a = art("#+ type text round 16 ffffff\n\
         #+ view oblique 100 200 1024 0 0 -10240 0 -1024 more 1 0\n\
         #+ place text:shout 1 x 0\n");
    let one = |of| {
        let f = framed(
            vec![said(of, "H", On::Body(0, [30, 60]), [30, 60])],
            vec![None],
        );
        letters(&a, &f, 4)[0].2
    };
    let shout = one(Of::Text(0));
    // Lane 1 of the two is one step of ten up; distance is x.
    assert_eq!(shout[1] + shout[3], 190 * 4);
    assert!((520..530).contains(&shout[0]), "{shout:?}");
    // One with no such line stands at its own place.
    let banner = one(Of::Text(1));
    assert_eq!(banner[1] + banner[3], 60 * 4);
}

/// A field written in a font has none of the HUD's letters, and one no line
/// covers, or with the font's file not there, keeps them.
#[test]
fn a_field_is_written_in_the_font_in_the_place_of_its_letters() {
    let hud = |x| Draw {
        pic: 1,
        x,
        y: 16,
        flip_x: false,
        flip_y: false,
    };
    let mut f = framed(
        vec![
            said(Of::Field(0, [0, 2]), "42", On::Screen, [8, 16]),
            said(Of::Field(1, [2, 3]), "7", On::Screen, [80, 16]),
        ],
        vec![],
    );
    f.scene.hud = vec![hud(8), hud(16), hud(80)];
    let own = |a: &Art| {
        Painter::new()
            .frame(a, &present(), &f, 256)
            .draws
            .iter()
            .filter(|d| d.src == Src::Own(1))
            .map(|d| d.x / ART_SUB)
            .collect::<Vec<_>>()
    };
    let mut a = art("#+ type hud:0 round 8 ffffff\n");
    assert_eq!(own(&a), [80]);
    let l = letters(&a, &f, 4);
    assert_eq!(l.iter().map(|l| l.0).collect::<String>(), "42");
    // On the row's last line but one.
    assert_eq!(l[0].2[1] + l[0].2[3], 23 * 4);
    a.fonts.clear();
    assert_eq!(own(&a), [8, 16, 80]);
    assert_eq!(letters(&a, &f, 1), []);
}

/// What a text says: its counters, its body's words, the line picked, and
/// nothing while a test of its fails.
#[test]
fn a_text_says_its_numbers_and_the_line_picked() {
    use gp_sim::spec::{Cmp, Guard};
    let mut w = gp_sim::World {
        counters: vec![1234, 1],
        bodies: vec![gp_sim::world::Body {
            ext: [300, 1, 0, 0],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut t = Text {
        from: From::Body(0),
        lines: vec![
            vec![Part::Words("GOOD".into())],
            vec![
                Part::Words("PERFECT +".into()),
                Part::Value(Value::Word(0), 0),
            ],
        ],
        pick: Some(Value::Word(1)),
        ..text("shout")
    };
    assert_eq!(t.says(&w, Some(0)).as_deref(), Some("PERFECT +300"));
    w.bodies[0].ext[1] = 2;
    assert_eq!(t.says(&w, Some(0)), None);
    t.lines = vec![vec![Part::Value(Value::Counter(0), 6)]];
    t.pick = None;
    assert_eq!(t.says(&w, None).as_deref(), Some("001234"));
    // A line picked by what made the newest press, which is no state:
    // the same hash with a pad in hand.
    let keys = w.hash();
    t.lines = ["D", "LEFT", ""]
        .map(|l| vec![Part::Words(l.into())])
        .into();
    t.pick = Some(Value::InputKind);
    assert_eq!(t.says(&w, None).as_deref(), Some("D"));
    w.input_kind = gp_sim::input::Kind::Pad;
    assert_eq!(t.says(&w, None).as_deref(), Some("LEFT"));
    assert_eq!(w.hash(), keys);
    w.input_kind = gp_sim::input::Kind::Keys;
    t.lines = vec![vec![Part::Value(Value::Counter(0), 6)]];
    t.pick = None;
    t.when = vec![Guard {
        counter: 1,
        cmp: Cmp::Eq,
        value: 0,
    }];
    assert_eq!(t.says(&w, None), None);
}

/// A presentation with words is read back as written, and one with none is
/// the text it was.
#[test]
fn a_presentations_words_are_text_and_back() {
    let mut p = present();
    p.texts[0] = Text {
        at: [-4, 9],
        from: From::Body(3),
        alone: true,
        align: Align::Center,
        lines: vec![vec![
            Part::Words("A b".into()),
            Part::Value(Value::Word(2), 3),
            Part::Value(Value::InputKind, 0),
        ]],
        pick: Some(Value::Counter(1)),
        ..text("shout")
    };
    let t = crate::text::write(&p);
    assert_eq!(crate::text::read(&t).unwrap(), p);
    p.texts.clear();
    let bare = crate::text::write(&p);
    assert!(!bare.contains("said"));
    assert_eq!(crate::text::read(&bare).unwrap(), p);
}

/// `#+ type_edge` draws each letter again under the line in the outline's
/// color, at every canvas pixel within its width; `#+ type_pop` makes the
/// words larger by a counter's value in hundredths, outline and all.
#[test]
fn words_have_an_outline_and_pop_by_a_counter() {
    let f = framed(vec![said(Of::Text(1), "H", On::Screen, [100, 40])], vec![]);
    let a = art(
        "#+ type text round 16 ff66cc center\n#+ type_edge text c0c0c0 0.5\n\
                 #+ type_pop text swell\n",
    );
    let drawn = |swell: i64| {
        let holds =
            move |n: &str, c: &str, v: i64| n == "swell" && crate::art::cmp_holds(c, swell, v);
        let draws = Painter::new()
            .frame_when(&a, &present(), &f, 256, &holds)
            .draws;
        (draws.iter())
            .filter_map(|d| match d.src {
                Src::Letter { size, color, .. } => Some((size, color, d.x)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // Half a game pixel at 4 canvas pixels to one is 2: the 20 pixels
    // round the letter's own, then the letter over them.
    let still = drawn(0);
    assert_eq!(still.len(), 21);
    assert!(still[..20].iter().all(|l| l.1 == [0xc0; 3]));
    assert_eq!(still[20].1, [0xff, 0x66, 0xcc]);
    assert!(
        still[..20].iter().any(|l| l.2 < still[20].2)
            && still[..20].iter().any(|l| l.2 > still[20].2)
    );
    // At 50 the words are half as large again, and the outline 3 pixels.
    let popped = drawn(50);
    assert_eq!(popped[0].0 * 2, still[0].0 * 3);
    assert!(popped.len() > still.len());
    // A line it can't read: an outline too wide, a counter that is no word.
    for bad in ["#+ type_edge text c0c0c0 5", "#+ type_pop text a.b"] {
        let r = ArtRules::read(&format!("{HEAD}{bad}\n")).unwrap();
        assert!(
            r.typeface.edges.is_empty() && r.typeface.pops.is_empty(),
            "{bad}"
        );
    }
}
