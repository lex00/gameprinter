//! A game's own block of state (GitHub issue 323) in the page's own code,
//! on the scratch game trail, whose hook keeps a growing list in it: a
//! save, a load and a rewind each bring the list back as it was, a save of
//! another version of the hook is refused in words, and a run that differs
//! only in the block has another digest. The game's art is made up here:
//! no ROM.

use gp_interp::baseline::run_on;
use gp_interp::{Bundle, Interp, Lifted};
use gp_runtime::Runtime as _;
use gp_sim::World;
use gp_web::Preview;

const MODEL: &str = include_str!("../../gp-exts/scratch/trail/model.toml");
const RIGHT: u8 = 1 << 7;
const LEFT: u8 = 1 << 6;

/// The game with a floor and no more: a cell is solid from row 12 down.
fn bundle() -> Bundle {
    let model = gp_model::Model::parse(MODEL).unwrap();
    let rows: String = (0..15)
        .map(|r| format!("\"{}\",\n", if r < 12 { "." } else { "#" }.repeat(16)))
        .collect();
    let tiles: String = (0..4)
        .map(|t| {
            format!(
                "[[metatile]]\ntiles = [{t}, {t}, {t}, {t}]\nsolid = {}\n",
                t % 2
            )
        })
        .collect();
    let files = [
        (
            "assets.toml",
            include_str!("../../gp-exts/scratch/trail/asset-map.toml").to_owned(),
        ),
        (
            "metatiles.toml",
            format!("schema = 1\nasset = \"metatiles\"\n{tiles}"),
        ),
        (
            "level.toml",
            format!("schema = 1\nasset = \"level\"\nrows = [\n{rows}]\n"),
        ),
    ];
    let files = files.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    Bundle::new(&model, Lifted { files })
}

fn page() -> Preview {
    Preview::load(&bundle().to_bytes()).unwrap()
}

fn world(p: &Preview) -> World {
    let rt = Interp::from_bundle(&bundle()).unwrap();
    World::from_canonical(rt.spec(), &p.state()).unwrap()
}

/// The list the hook keeps, as the world holds it.
fn list(p: &Preview) -> Vec<u8> {
    world(p).block.bytes().to_vec()
}

fn play(p: &mut Preview, pad: u8, frames: usize) {
    for _ in 0..frames {
        p.step(pad, false).unwrap();
    }
}

#[test]
fn a_save_a_load_and_a_rewind_bring_the_list_back_as_it_was() {
    let mut p = page();
    p.ring_reset(60.0);
    let mut lists = vec![list(&p)];
    assert!(lists[0].is_empty(), "a new game has no list");
    for _ in 0..60 {
        play(&mut p, RIGHT, 1);
        p.ring_note();
        lists.push(list(&p));
    }
    assert!(lists[60].len() > lists[30].len() && lists[30].len() > 100);

    // A save, more play, and the load.
    let save = p.save_record("retro");
    let (at, hash) = (list(&p), p.hash());
    play(&mut p, LEFT, 40);
    assert!(list(&p).len() > at.len());
    let line = p.slot_line(1, Some(&save), None, "retro");
    assert_eq!(line.save.unwrap().refused, None);
    p.load_record(&save).unwrap();
    assert_eq!((list(&p), p.hash()), (at, hash));

    // A rewind, a state at a time, each with the list of its frame.
    let mut back = 0;
    while p.ring_back().unwrap() {
        let f = world(&p).frame as usize;
        assert_eq!(list(&p), lists[f], "frame {f}");
        back += 1;
        if f <= 2 {
            break;
        }
    }
    assert!(back > 25, "{back} states");

    // Played on from the rewind, it is the run it was.
    let f = world(&p).frame as usize;
    play(&mut p, RIGHT, 60 - f);
    assert_eq!(p.hash(), hash);
}

#[test]
fn a_save_of_another_version_of_the_hook_is_refused_in_words() {
    let mut p = page();
    play(&mut p, RIGHT, 20);
    let save = p.save_record("retro");
    // The same save as an older hook's: its block's version, after the
    // part's four letters and its own version.
    let i = save.windows(4).position(|w| w == b"GPBK").unwrap() + 5;
    assert_eq!(save[i..i + 4], 1u32.to_le_bytes());
    let mut older = save.clone();
    older[i] = 9;
    let here = p.hash();
    assert_eq!(
        p.load_record(&older).unwrap_err(),
        "Can't load a save made by other game code (its block is version 9; this code's is 1)"
    );
    assert_eq!(p.hash(), here, "the game is left where it was");
    let line = p.slot_line(1, Some(&older), None, "retro");
    assert_eq!(line.save.unwrap().refused, Some(gp_sim::save::OTHER_CODE));
    p.load_record(&save).unwrap();
}

#[test]
fn two_runs_that_differ_only_in_the_block_have_different_digests() {
    let (exts, _) = gp_exts::registry("trail");
    let mut a = Interp::from_bundle(&bundle())
        .unwrap()
        .with_exts(std::sync::Arc::new(exts));
    let input = |frames, holds: &[&str]| gp_evidence::input_log::generate(frames, holds).unwrap();
    run_on(&mut a, &input(80, &["right@0-79"]), &[]).unwrap();
    // The other run: the first place of the list, which the shadow has
    // walked past, is another.
    let mut state = a.canonical_state();
    let i = state.windows(4).position(|w| w == b"GPBK").unwrap() + 13;
    state[i] ^= 1;
    let mut b = a.clone();
    b.restore(&state).unwrap();
    let last = input(30, &["left@0-29"]);
    let [x, y] = [&mut a, &mut b].map(|rt| run_on(rt, &last, &[]).unwrap());
    assert_ne!(x.digest, y.digest);
    // And what differs is named: the block's hash, and nothing else.
    let differ: Vec<&str> = (x.last.iter().zip(&y.last))
        .filter(|(p, q)| p != q)
        .map(|(p, _)| p.0.as_str())
        .collect();
    assert_eq!(differ, ["block.hash"]);
    let mut same = b.world().clone();
    same.block = a.world().block.clone();
    assert_eq!(&same, a.world());
}

/// What the page is told of the block, for a clip's line on the screen
/// page: its size, its hash and its version, and nothing before a hook
/// has made one.
#[test]
fn the_page_is_told_the_blocks_size_and_hash() {
    let told = |p: &Preview| -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(&p.draw_state()).unwrap()["block"].take()
    };
    let mut p = page();
    assert!(told(&p).is_null());
    play(&mut p, RIGHT, 30);
    let bytes = list(&p);
    assert!(!bytes.is_empty());
    let hash = blake3::hash(&bytes).to_hex()[..16].to_owned();
    assert_eq!(
        told(&p),
        serde_json::json!({"bytes": bytes.len(), "hash": hash, "version": 1})
    );
}
