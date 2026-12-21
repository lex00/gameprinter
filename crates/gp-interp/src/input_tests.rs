//! Issue #313's input, counters and loading features on a made-up arcade
//! game, Lane Dash: a runner in three lanes, each marked by a post, with a
//! coin slot, a sling and an attract mode that plays recorded presses.
//! Its lifted assets are made here, so nothing comes from a ROM.

use gp_sim::{Spec, World, step};

use crate::Lifted;

const MODEL: &str = r#"
[model]
schema = "0.4.0"
name = "lanedash"
title = "Lane Dash"
view = "side"
frame_rate = "60"
events = ["lane.up", "lane.down", "hero.footstep", "sling.fired"]
systems = ["rules", "entity_states", "counters", "spawn", "platformer.player", "platformer.enemies", "platformer.contact", "exits", "camera"]

[model.extensions]
platformer = "0.4.0"

[input]
device = "arcade"
four_way = true

[input.actions]
coin = "coin"
start1 = "start1"
right = "right"
left = "left"
down = "down"
up = "up"
fire = "button1"

[[input.from_counter]]
counter = "demo_press"
actions = { right = 1, left = 2 }
if = [{ counter = "attract", cmp = "==", value = 1 }]

[assets.area]
kind = "level-grid"
role = "layout"

[assets.area.from]
source = "lanedash"
asset = "grid"

[assets.blocks]
kind = "metatiles"
role = "tileset"
item_roles = ["sky", "terrain"]

[assets.blocks.from]
source = "lanedash"
asset = "blocks"

[assets.settings]
kind = "table"
role = "behavior"

[assets.settings.from]
source = "lanedash"
asset = "settings"

[entities.hero]
role = "player"
size = [16, 16]

[entities.hero.hitbox]
x = 0
y = 0
w = 16
h = 16

[entities.hero.run]
walk_speed = 1
air_control = true
bob = { every = 3, cycle = [-1, 1, 1, -1], word = 2, event = "hero.footstep" }

[entities.hero.lanes]
rows = 3
y = 200
step = -40
next = "up"
previous = "down"
frames = 6
land = 6
word = 0
move_word = 1
anchor = "post"
offset = [-12, 12]
next_event = "lane.up"
previous_event = "lane.down"

[entities.post]
role = "npc"
size = [8, 16]

[entities.post.hitbox]
x = 0
y = 0
w = 8
h = 16

[levels.one]
size = [16, 15]
tile_size = 16
grid = "area"
tileset = "blocks"
solid_property = "solid"

[[levels.one.spawn]]
entity = "hero"
x = 40
y = 200

[[levels.one.spawn]]
entity = "post"
x = 100
y = 200

[[levels.one.spawn]]
entity = "post"
x = 60
y = 160

[[levels.one.spawn]]
entity = "post"
x = 140
y = 120

[rules.game]
initial = "attract"

[[rules.game.states.attract.transition]]
pressed = "start1"
to = "play"
set_from = [{ counter = "lives", from = [{ table = "settings.byte", row = 5 }, { value = 0 }] }]

[rules.game.states.play]

[rules.slot]
initial = "idle"

[[rules.slot.states.idle.transition]]
released = "coin"
to = "idle"
do = ["change:coins:1"]

[rules.sling]
initial = "ready"

[[rules.sling.states.ready.transition]]
released = "fire"
to = "ready"
do = ["emit:sling.fired"]

[counters.lives]

[counters.coins]
carry = { to = "credits", at = { value = 2 } }

[counters.credits]
max = 9

[counters.attract]

[counters.demo_press]

[evidence.assets]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]

[evidence.entities]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]

[evidence.levels]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]

[evidence.input]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]

[evidence.rules]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]

[evidence.counters]
source = "stated"
confidence = 100
refs = [{ at = "lanedash-notes:1" }]
"#;

const MAP: &str = r#"
schema = 1
source = "lanedash"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"

[[asset]]
name = "blocks"
format = "metatiles"
region = "prg"
offset = 0x100
count = 2
names = ["sky", "floor"]
property = [{ name = "solid", region = "prg", offset = 0x108 }]

[[asset]]
name = "grid"
format = "level-grid"
region = "prg"
offset = 0x200
width = 16
height = 15
legend = ".#"
metatiles = "blocks"

[[asset]]
name = "settings"
format = "table"
count = 8
column = [{ name = "byte", region = "prg", offset = 0x5000 }]
"#;

/// The made-up lift: an empty room, and a settings table whose byte 5,
/// the lives a game starts with, is 3.
fn lifted() -> Lifted {
    let grid: Vec<String> = (0..15)
        .map(|_| format!("  \"{}\",", ".".repeat(16)))
        .collect();
    let settings: String = [1, 0, 0, 0, 0, 3, 0, 0]
        .iter()
        .map(|b| format!("[[row]]\nbyte = {b}\n"))
        .collect();
    let mut l = Lifted::default();
    l.files.insert("assets.toml".into(), MAP.into());
    l.files.insert(
        "grid.toml".into(),
        format!(
            "schema = 1\nasset = \"grid\"\nrows = [\n{}\n]\n",
            grid.join("\n")
        ),
    );
    l.files.insert(
        "blocks.toml".into(),
        "schema = 1\nasset = \"blocks\"\n[[metatile]]\ntiles = [0, 0, 0, 0]\nsolid = 0\n[[metatile]]\ntiles = [1, 1, 1, 1]\nsolid = 1\n".into(),
    );
    l.files.insert(
        "settings.toml".into(),
        format!("schema = 1\nasset = \"settings\"\n{settings}"),
    );
    l
}

const COIN: u8 = 0x01;
const START: u8 = 0x02;
const RIGHT: u8 = 0x04;
const LEFT: u8 = 0x08;
const UP: u8 = 0x20;
const FIRE: u8 = 0x40;

fn spec_of(text: &str) -> Spec {
    let m = gp_model::Model::parse(text).unwrap();
    let problems = gp_model::validate::validate(&m);
    assert!(problems.is_empty(), "{problems:?}");
    crate::compile::compile(&m, &lifted()).unwrap()
}

/// The model, its posts marking their rows (mechanic word 0) as a scene
/// or a start's mapping would.
fn start(text: &str) -> (Spec, World) {
    let spec = spec_of(text);
    let mut w = World::power_on(&spec);
    let post = spec.kinds.index_of("post").unwrap();
    // The second post faces left, the runner standing to its right; the
    // others face right.
    for (row, b) in w.bodies.iter_mut().filter(|b| b.kind == post).enumerate() {
        b.ext[0] = row as i64;
        b.facing_left = row == 1;
    }
    (spec, w)
}

fn hero(spec: &Spec, w: &World) -> gp_sim::world::Body {
    let k = spec.kinds.index_of("hero").unwrap();
    *w.bodies.iter().find(|b| b.kind == k).unwrap()
}

fn counter(spec: &Spec, w: &World, name: &str) -> i64 {
    w.counters[spec.counters.index_of(name).unwrap()]
}

fn fired(spec: &Spec, events: &[gp_sim::Event], name: &str) -> usize {
    let k = spec.events.iter().position(|e| e == name).unwrap();
    events.iter().filter(|e| e.kind.0 == k).count()
}

/// Feature `input.four_way`: with right held and up added, the stick
/// passes up alone, so the hero stops walking and starts up a lane; right
/// and left together pass neither.
#[test]
fn a_four_way_stick_keeps_the_direction_that_just_changed() {
    let (spec, mut w) = start(MODEL);
    step(&spec, &mut w, RIGHT);
    step(&spec, &mut w, RIGHT);
    let x = hero(&spec, &w).x.floor();
    step(&spec, &mut w, RIGHT | UP);
    assert_eq!(w.held & (RIGHT | UP), UP, "the diagonal keeps up");
    assert_eq!(hero(&spec, &w).x.floor(), x, "no step right");
    // Up let go, right alone again: it walks.
    step(&spec, &mut w, RIGHT);
    assert_eq!(w.held & (RIGHT | UP), RIGHT);
    step(&spec, &mut w, RIGHT | LEFT);
    assert_eq!(w.held & (RIGHT | LEFT), 0, "opposites cancel");
    // Without the filter both directions reach the game.
    let (spec, mut w) = start(&MODEL.replace("four_way = true\n", ""));
    step(&spec, &mut w, RIGHT);
    step(&spec, &mut w, RIGHT | UP);
    assert_eq!(w.held & (RIGHT | UP), RIGHT | UP);
}

/// Feature `transition.released`, with feature `counter.carry`: a coin
/// held 3 frames counts on the frame it is let go, and 2 coins make a
/// credit, credits holding at 9; the sling fires as its button comes up.
#[test]
fn a_release_counts_the_coin_and_two_coins_carry_a_credit() {
    let (spec, mut w) = start(MODEL);
    for _ in 0..3 {
        step(&spec, &mut w, COIN);
    }
    assert_eq!(counter(&spec, &w, "coins"), 0, "held: nothing yet");
    step(&spec, &mut w, 0);
    assert_eq!(counter(&spec, &w, "coins"), 1, "counted on the release");
    step(&spec, &mut w, COIN);
    step(&spec, &mut w, 0);
    assert_eq!(
        (counter(&spec, &w, "coins"), counter(&spec, &w, "credits")),
        (0, 1),
        "the second coin carries"
    );
    for _ in 0..40 {
        step(&spec, &mut w, COIN);
        step(&spec, &mut w, 0);
    }
    assert_eq!(
        counter(&spec, &w, "credits"),
        9,
        "credits hold at their max"
    );
    assert_eq!(counter(&spec, &w, "coins"), 0);
    let mut shots = 0;
    for b in [FIRE, FIRE, 0, 0, FIRE, 0] {
        shots += fired(&spec, &step(&spec, &mut w, b), "sling.fired");
    }
    assert_eq!(shots, 2, "one shot a release");
}

/// Feature `input.from_counter`: in attract with the counter at 1 the
/// runner walks right with nothing pressed; out of attract it stands.
#[test]
fn attract_presses_come_from_a_counter() {
    let (spec, mut w) = start(MODEL);
    let attract = spec.counters.index_of("attract").unwrap();
    let press = spec.counters.index_of("demo_press").unwrap();
    w.counters[attract] = 1;
    w.counters[press] = 1;
    let x = hero(&spec, &w).x.floor();
    for _ in 0..4 {
        step(&spec, &mut w, 0);
    }
    assert_eq!(hero(&spec, &w).x.floor(), x + 4, "walked right");
    w.counters[press] = 2;
    step(&spec, &mut w, RIGHT);
    assert_eq!(
        hero(&spec, &w).x.floor(),
        x + 3,
        "the counter's left, not the pad's right"
    );
    w.counters[attract] = 0;
    step(&spec, &mut w, 0);
    assert_eq!(hero(&spec, &w).x.floor(), x + 3, "out of attract: the pad");
}

/// Feature `lanes`: up moves the runner to the lane above in 6 frames,
/// landing beside that lane's post (to its right, the post facing left),
/// once however long up is held; let go and pressed again, it moves on.
#[test]
fn a_lane_move_takes_its_frames_lands_by_the_post_and_moves_once() {
    let (spec, mut w) = start(MODEL);
    let mut landed = Vec::new();
    for frame in 1..=20 {
        let ev = step(&spec, &mut w, UP);
        if fired(&spec, &ev, "lane.up") > 0 {
            landed.push(frame);
        }
        let h = hero(&spec, &w);
        if frame < 7 {
            assert_eq!((h.ext[0], h.y.floor()), (0, 200), "frame {frame}");
        }
    }
    assert_eq!(landed, vec![7], "one landing, 6 frames after the press");
    let h = hero(&spec, &w);
    assert_eq!((h.ext[0], h.y.floor(), h.x.floor()), (1, 160, 72));
    step(&spec, &mut w, 0);
    for _ in 0..8 {
        step(&spec, &mut w, UP);
    }
    let h = hero(&spec, &w);
    assert_eq!((h.ext[0], h.y.floor(), h.x.floor()), (2, 120, 128));
    // No lane past the top without `wrap`.
    step(&spec, &mut w, 0);
    for _ in 0..8 {
        step(&spec, &mut w, UP);
    }
    assert_eq!(hero(&spec, &w).ext[0], 2);
}

/// Feature `walk.bob`: walking, the runner bobs 1 down, 1 down, 1 up, 1
/// up, a step every 3 frames, with a footstep each fourth step; the count
/// and the step are kept while it stands.
#[test]
fn a_walk_bobs_every_three_frames_with_a_footstep_each_fourth_step() {
    let (spec, mut w) = start(MODEL);
    let mut ys = Vec::new();
    let mut steps = 0;
    for _ in 0..13 {
        steps += fired(&spec, &step(&spec, &mut w, RIGHT), "hero.footstep");
        ys.push(hero(&spec, &w).y.floor());
    }
    assert_eq!(
        ys,
        [
            201, 201, 201, 202, 202, 202, 201, 201, 201, 200, 200, 200, 201
        ]
    );
    assert_eq!(steps, 1, "the fourth step's footstep");
    // Standing keeps the count: the next step comes 3 frames after the
    // last, standing frames not counted.
    for _ in 0..5 {
        step(&spec, &mut w, 0);
    }
    step(&spec, &mut w, RIGHT);
    step(&spec, &mut w, RIGHT);
    assert_eq!(hero(&spec, &w).y.floor(), 201);
    step(&spec, &mut w, RIGHT);
    assert_eq!(hero(&spec, &w).y.floor(), 202);
}

/// Feature `action.set_from`: lives at a start are byte 5 of the settings
/// table, 3; a profile's number of 5 wins as the larger.
#[test]
fn a_start_sets_lives_from_the_table_or_a_larger_number() {
    let (spec, mut w) = start(MODEL);
    step(&spec, &mut w, START);
    assert_eq!(counter(&spec, &w, "lives"), 3);
    let (spec, mut w) = start(&MODEL.replace("{ value = 0 }", "{ value = 5 }"));
    step(&spec, &mut w, START);
    assert_eq!(counter(&spec, &w, "lives"), 5);
    // A profile's switch may change that number: it is a parameter.
    let m = gp_model::Model::parse(MODEL).unwrap();
    let path =
        gp_model::Path::parse("rules.game.states.attract.transition[0].set_from[0].from[1].value")
            .unwrap();
    let concrete = path.resolve(&m.to_tree()).remove(0);
    let class =
        gp_model::classify::classify_path(&m, &concrete, &gp_model::classify::simulation_slots(&m));
    assert_eq!(class.class, gp_model::classify::Class::Parameter);
}

/// Each feature's misuse is refused by `gp model check` with what to fix.
#[test]
fn misused_input_and_counter_features_are_refused() {
    let problems = |text: &str| -> Vec<String> {
        let m = gp_model::Model::parse(text).unwrap();
        gp_model::validate::validate(&m)
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let has = |text: &str, want: &str| {
        let p = problems(text);
        assert!(p.iter().any(|p| p.contains(want)), "{want}: {p:?}");
    };
    has(
        &MODEL.replace("counter = \"demo_press\"", "counter = \"nothing\""),
        "input.from_counter[0].counter: no counter named `nothing`",
    );
    has(
        &MODEL.replace(
            "actions = { right = 1, left = 2 }",
            "actions = { jump = 1 }",
        ),
        "the input has no action `jump`",
    );
    has(
        &MODEL.replace(
            "released = \"coin\"",
            "released = \"coin\"\npressed = \"coin\"",
        ),
        "give one of `pressed`, `held` and `released`",
    );
    has(
        &MODEL.replace("released = \"fire\"", "released = \"kick\""),
        "the input has no action `kick`",
    );
    has(
        &MODEL.replace("land = 6", "land = 7"),
        "lanes.land: must be 1 to `frames`",
    );
    has(
        &MODEL.replace("move_word = 1", "move_word = 0"),
        "must be another word than `word`",
    );
    has(
        &MODEL.replace("anchor = \"post\"", "anchor = \"pole\""),
        "no entity named `pole`",
    );
    has(
        &MODEL.replace("cycle = [-1, 1, 1, -1]", "cycle = []"),
        "run.bob.cycle: lists no step",
    );
    has(
        &MODEL.replace("event = \"hero.footstep\"", "event = \"hero.stomp\""),
        "`hero.stomp` isn't an event",
    );
    has(
        &MODEL.replace("carry = { to = \"credits\"", "carry = { to = \"coins\""),
        "carries into another counter, not itself",
    );
    has(
        &MODEL.replace(
            "at = { value = 2 }",
            "at = { value = 2, table = \"settings.byte\" }",
        ),
        "one of `value`, `imm` (with `code`) and `table` (with `row`)",
    );
    has(
        &MODEL.replace("table = \"settings.byte\"", "table = \"nowhere.byte\""),
        "isn't SLOT.COLUMN of an asset slot",
    );
    has(
        &MODEL.replace(
            "role = \"npc\"\nsize = [8, 16]",
            "role = \"npc\"\nsize = [8, 16]\nlanes = { rows = 2, y = 0, step = 8, next = \"up\", previous = \"down\", frames = 1, land = 1, word = 0, move_word = 1 }",
        ),
        "entities.post.lanes: belongs to a player",
    );
}

/// The model is in canonical form round trip (`gp model fmt`), its
/// fields name each feature it uses, and a model that lists them is read.
#[test]
fn the_model_round_trips_and_its_features_are_found_and_listed() {
    let m = gp_model::Model::parse(MODEL).unwrap();
    let text = m.to_toml();
    let again = gp_model::Model::parse(&text).unwrap();
    assert_eq!(again, m);
    assert_eq!(again.to_toml(), text);
    let names = [
        "input.four_way",
        "transition.released",
        "input.from_counter",
        "lanes",
        "walk.bob",
        "counter.carry",
        "action.set_from",
    ];
    let used = gp_model::features::used(&m.to_tree(), gp_model::feature_list::FEATURES);
    for n in names {
        assert!(used.contains(n), "{n}: {used:?}");
    }
    let list = names
        .iter()
        .chain(&["action.emit", "transition.pressed"])
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let listed = MODEL.replace(
        "frame_rate = \"60\"\n",
        &format!("frame_rate = \"60\"\nfeatures = [{list}]\n"),
    );
    spec_of(&listed);
}
