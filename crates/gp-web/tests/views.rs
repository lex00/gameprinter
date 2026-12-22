//! A view that places what it draws, in both painters: the page's module
//! (this crate, which gp_web.wasm is) and a native runtime driving
//! gp_present give the same draws, on Moss Hop and on the scratch game, in
//! every frame of a run (GitHub issues 310, 311 and 329). The games' art is
//! made up here: no ROM.

use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtDraw, ArtFrame, ArtRules, Painter, Src};
use gp_present::{Animator, Frame, LevelLook, Look, Picture, Present};
use gp_runtime::InputFrame;
use gp_sim::{Spec, World};
use gp_web::Preview;

const MOSSHOP: &str = include_str!("../../../templates/mosshop/model.toml");

/// A model with a level of open floor, `cells` wide, the ground's top at
/// 192.
fn bundle(model: &str, assets: &str, cells: usize, more: &[(&str, &str)]) -> Vec<u8> {
    let model = gp_model::Model::parse(model).unwrap();
    let tile = |t: u8| {
        format!(
            "[[metatile]]\ntiles = [{t}, {t}, {t}, {t}]\nsolid = {}\nkind = 0\n",
            u8::from((1..=3).contains(&t))
        )
    };
    let rows: Vec<String> = (0..15)
        .map(|r| {
            let c = if r >= 13 {
                "S"
            } else if r == 12 {
                "M"
            } else {
                "."
            };
            format!("\"{}\",", c.repeat(cells))
        })
        .collect();
    let mut files = vec![
        ("assets.toml", assets.to_owned()),
        (
            "metatiles.toml",
            format!(
                "schema = 1\nasset = \"metatiles\"\n{}",
                (0..9).map(tile).collect::<String>()
            ),
        ),
        (
            "level.toml",
            format!(
                "schema = 1\nasset = \"level\"\nrows = [\n{}\n]\n",
                rows.join("\n")
            ),
        ),
    ];
    files.extend(more.iter().map(|(n, t)| (*n, (*t).to_owned())));
    let files = files.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    Bundle::new(&model, Lifted { files }).to_bytes()
}

fn mosshop() -> Vec<u8> {
    bundle(
        MOSSHOP,
        include_str!("../../../assets/mosshop.toml"),
        32,
        &[(
            "slugs.toml",
            "schema = 1\nasset = \"slugs\"\n[[row]]\nstart = 64\nend = 96\n[[row]]\nstart = 160\nend = 192\n",
        )],
    )
}

/// A picture for the level and one 16 by 16 for each kind, in the spec's
/// order (`KIND.png`).
fn present(spec: &Spec) -> Present {
    let pic = |f: String, w, h| Picture {
        file: f,
        size: [w, h],
    };
    let mut pictures = vec![pic("level.png".into(), 256, 240)];
    pictures.extend(
        spec.kinds
            .iter()
            .map(|k| pic(format!("{}.png", k.name), 16, 16)),
    );
    let look = |id: usize| Look {
        base: Frame {
            id: id as u32,
            ..Frame::default()
        },
        ..Look::default()
    };
    Present {
        frames: (1..pictures.len()).map(|p| vec![p as u32]).collect(),
        pictures,
        kinds: (0..spec.kinds.len())
            .map(|k| vec![Some(look(k)); 8])
            .collect(),
        levels: spec
            .levels
            .iter()
            .map(|_| LevelLook {
                picture: Some(0),
                ..LevelLook::default()
            })
            .collect(),
        ..Present::default()
    }
}

/// A draw as the page's JSON has it.
fn json_of(d: &ArtDraw) -> serde_json::Value {
    let src = match d.src {
        Src::Own(i) => serde_json::json!(["own", i]),
        Src::Art(i) => serde_json::json!(["art", i]),
        _ => panic!("{:?} is in no test here", d.src),
    };
    let mut v = serde_json::json!([
        src, d.x, d.y, d.w, d.h, d.flip_x, d.flip_y, d.alpha, d.cut, d.clip
    ]);
    if d.transform.is_some() || !d.lines.is_empty() {
        let a = v.as_array_mut().unwrap();
        a.push(serde_json::json!(d.transform));
        a.push(serde_json::json!(d.lines));
    }
    v
}

/// Plays `frames` frames with `input` in the page's module and in a native
/// runtime, holds every frame's draws of the one to the other's, and hands
/// each to `see`. Every line of `rules` must be read.
fn both(
    bundle: &[u8],
    rules: &str,
    frames: u32,
    input: &dyn Fn(u32) -> u8,
    see: &mut dyn FnMut(u32, &Spec, &World, &Art, &ArtFrame),
) {
    let mut page = Preview::load(bundle).unwrap();
    let b = Bundle::from_bytes(bundle).unwrap();
    let interp = Interp::from_bundle(&b).unwrap();
    let (exts, _) = gp_exts::registry(&interp.spec().name);
    let mut interp = interp.with_exts(std::sync::Arc::new(exts));
    let present = present(interp.spec());
    page.load_present(&gp_present::text::write(&present))
        .unwrap();
    page.load_art(rules).unwrap();
    let read = ArtRules::read(rules).unwrap();
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    let art = Art::new(read, &present).unwrap();
    let mut anim = Animator::new();
    let mut viewer = gp_present::view::Viewer::default();
    viewer.options.sprite_limit = art.rules.limit && viewer.options.sprite_limit;
    let mut painter = Painter::new();
    for f in 0..frames {
        page.step(input(f), false).unwrap();
        let events = interp
            .advance(&InputFrame {
                buttons: input(f).into(),
                ..InputFrame::default()
            })
            .unwrap();
        let (spec, world) = (interp.spec(), interp.world());
        anim.step(&present, spec, world);
        anim.fired(&present, spec, world, &events);
        let scene = anim.scene(&present, spec, world);
        viewer.step(&present, world, &scene);
        painter.step(&art, &scene);
        let framed = viewer.frame(&present, spec, world, &scene, gp_present::view::SUB);
        let fields = |i: usize, n: &str| gp_interp::state::body_field(spec, world, i, n);
        let native = painter.frame_by(
            &art,
            &present,
            &framed,
            present.screen.visible()[3],
            &|_, _, _| false,
            &fields,
        );
        let json: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
        let want: Vec<serde_json::Value> = native.draws.iter().map(json_of).collect();
        assert_eq!(json["draws"], serde_json::json!(want), "frame {f}");
        see(f, spec, world, &art, &native);
    }
}

/// The frame's art draws, by file, in the order painted.
fn arts<'a>(art: &'a Art, f: &'a ArtFrame) -> Vec<(&'a str, &'a ArtDraw)> {
    f.draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Art(i) => Some((art.files[i as usize].as_str(), d)),
            _ => None,
        })
        .collect()
}

/// Right, with a hop now and then.
fn right(f: u32) -> u8 {
    if f % 40 < 8 { 0x81 } else { 0x80 }
}

/// GitHub issue 310: Moss Hop under an oblique view. Its bodies and its
/// piece are where the view puts their places, back to front, the same in
/// both painters.
#[test]
fn moss_hop_is_placed_by_an_oblique_view_in_both_painters() {
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic player.png a/hero.png 16 20 0 -4\n\
        pic slug.png a/slug.png 16 16 0 0\n\
        #+ view oblique 8 60 1024 0 0 -8192 0 768 more 0 1\n\
        #+ place player.png 1 x y\n\
        #+ place slug.png 0 x field:y\n\
        #+ piece level.png post a/post.png 8 40 -4 -40 1 90 over\n";
    let mut in_front = std::collections::BTreeSet::new();
    both(&mosshop(), rules, 160, &right, &mut |_, _, w, art, f| {
        let a = arts(art, f);
        let at = |n: &str| a.iter().position(|(x, _)| *x == n).unwrap();
        let (hero, post) = (a[at("a/hero.png")].1, a[at("a/post.png")].1);
        // The hero's x is his picture's here, and the room does not
        // scroll before he is past the middle.
        let (x, y) = (w.bodies[0].x.floor(), w.bodies[0].y.floor());
        let foot = gp_present::place::round(y * 768, 1024) + 60;
        let scroll = post.x - (8 + 90 - 4) * 16;
        assert_eq!(hero.x - scroll, x * 16, "{x}");
        assert_eq!(hero.y, (foot - 20) * 16);
        // The slugs' lane is behind his.
        assert!(at("a/slug.png") < at("a/hero.png"));
        in_front.insert(at("a/hero.png") > at("a/post.png"));
    });
    assert_eq!(in_front.len(), 2, "he walks past the post");
}
