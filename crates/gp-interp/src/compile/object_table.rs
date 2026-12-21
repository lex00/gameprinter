//! An object table worked in slot order, on one made-up game written
//! here: a fairground whose bees take flowers and drop seeds, a goalie
//! stops balls, a tank fires shells, carts run to the ends of their
//! tracks, diners wait the frames on their table's card, a frog crosses
//! between logs and a puck slides along a byte (`gp_model::objects`,
//! `gp_sim::objects`). Every body is put in the world by hand, its words
//! set, so each test holds only what it is about.

use gp_sim::{Fx, Spec, World, step};

use crate::Lifted;

/// The fairground. A bee that reaches a flower takes it, and its `drop`
/// scene puts a seed in the first free seed slot 8 above it. A goalie
/// stops a rolling ball within 15 px; a tank fires a shell into the
/// first free shell slot while it has ammunition; a cart falls once past
/// its track's end (a long cart's margin later); a diner leaves after
/// the frames on its table's card; a frog looks for logs on its row and
/// crosses when none is near; the puck slides 1.5 px a frame.
pub(super) const MODEL: &str = r#"
[model]
schema = "0.4.0"
name = "fairground"
title = "Fairground"
view = "side"
frame_rate = "60"
systems = ["rules", "entity_states", "counters", "spawn", "platformer.player", "platformer.enemies", "platformer.contact", "scenes", "exits", "camera"]

[model.extensions]
platformer = "0.4.0"

[input]
device = "nes-pad"

[input.actions]
left = "left"
right = "right"

[assets.area]
kind = "level-grid"
role = "layout"

[assets.area.from]
source = "fairground"
asset = "grid"

[assets.blocks]
kind = "metatiles"
role = "tileset"
item_roles = ["sky", "terrain"]

[assets.blocks.from]
source = "fairground"
asset = "blocks"

[assets.tracks]
kind = "table"
role = "behavior"

[assets.tracks.from]
source = "fairground"
asset = "tracks"

[assets.code]
kind = "table"
role = "behavior"

[assets.code.from]
source = "fairground"
asset = "code"

[entities.visitor]
role = "player"
size = [8, 16]
hitbox = { x = 0, y = 0, w = 8, h = 16 }

[entities.bee]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }
slot_order = { field = "word0" }

[entities.bee.machine]
initial = "fly"

[[entities.bee.machine.states.fly.transition]]
reach = { other = "flower", within = [8, 8], remove = true }
to = "full"
do = ["run:drop"]

[entities.bee.machine.states.full]

[entities.flower]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }

[entities.seed]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }

[entities.goalie]
role = "enemy"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.goalie.machine]
initial = "guard"

[[entities.goalie.machine.states.guard.transition]]
reach = { other = "ball", within = [15, 15], states = ["roll"], other_to = "stopped" }
to = "guard"

[entities.ball]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }
slot_order = { field = "word0" }

[entities.ball.machine]
initial = "roll"

[entities.ball.machine.states.roll]

[entities.ball.machine.states.stopped]

[entities.tank]
role = "enemy"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.tank.machine]
initial = "ready"

[[entities.tank.machine.states.ready.transition]]
after = 1
count_down = "word1"
spawn = { entity = "shell", slots = 3, field = "word0", at = [8, 0] }
to = "ready"

[entities.shell]
role = "enemy"
size = [4, 4]
hitbox = { x = 0, y = 0, w = 4, h = 4 }

[entities.cart]
role = "enemy"
size = [16, 8]
hitbox = { x = 0, y = 0, w = 16, h = 8 }
byte_move = { speed = { value = 256 }, fraction = "word1.b0" }

[entities.cart.machine]
initial = "ride"

[[entities.cart.machine.states.ride.transition]]
past = { right = "tracks.end", row = "word0", margin = "word2" }
to = "fallen"

[entities.cart.machine.states.fallen]

[entities.card]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }
slot_order = { field = "word0" }

[entities.diner]
role = "enemy"
size = [8, 16]
hitbox = { x = 0, y = 0, w = 8, h = 16 }

[entities.diner.machine]
initial = "wait"

[[entities.diner.machine.states.wait.transition]]
after_from = { field = "word1", of = "card", by = "word0" }
to = "gone"

[entities.diner.machine.states.gone]

[entities.frog]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }

[entities.frog.machine]
initial = "sit"

[[entities.frog.machine.states.sit.transition]]
after = 1
word = { index = 1, at_least = 1 }
to = "cross"

[[entities.frog.machine.states.sit.transition]]
after = 1
to = "sit"
do = ["run:look"]

[entities.frog.machine.states.cross]

[entities.log]
role = "enemy"
size = [24, 8]
hitbox = { x = 0, y = 0, w = 24, h = 8 }

[entities.puck]
role = "enemy"
size = [4, 4]
hitbox = { x = 0, y = 0, w = 4, h = 4 }
byte_move = { speed = { value = 256 }, add = 128, fraction = "word1.b0", percent = 100 }

[levels.one]
size = [16, 15]
tile_size = 16
grid = "area"
tileset = "blocks"
solid_property = "solid"

[[levels.one.spawn]]
entity = "visitor"
x = 8
y = 8

[counters.logs_on_row]
count_of = { entity = "log", where = [{ field = "y", equals = { value = 40 } }] }

[rules.game]
initial = "play"

[rules.game.states.play]

[scenes.drop]
routine = "$C000"
code = ["code"]

[scenes.drop.actors.bee]
entity = "bee"
bind = { caller = true }

[[scenes.drop.steps]]
pc = "$C000"
spawn = { entity = "seed", slots = 3, field = "word0", at = [0, -8], from = "bee" }

[scenes.look]
routine = "$C010"
code = ["code"]

[scenes.look.actors.frog]
entity = "frog"
bind = { caller = true }

[[scenes.look.steps]]
pc = "$C010"
when = { none = { entity = "log", where = [{ field = "y", equals = { actor = "frog", field = "y" } }, { field = "x", near = { actor = "frog", field = "x" }, within = 8 }] } }
set = { actor = "frog", field = "word1", from = { value = 1 } }

[evidence.assets]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.assets.refs]]
at = "test:fairground"

[evidence.counters]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.counters.refs]]
at = "test:fairground"

[evidence.entities]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.entities.refs]]
at = "test:fairground"

[evidence.input]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.input.refs]]
at = "test:fairground"

[evidence.levels]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.levels.refs]]
at = "test:fairground"

[evidence.rules]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.rules.refs]]
at = "test:fairground"

[evidence.scenes]
source = "stated"
confidence = 100
note = "The made-up game's"

[[evidence.scenes.refs]]
at = "test:fairground"
"#;

const MAP: &str = r#"
schema = 1
source = "fairground"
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
name = "tracks"
format = "table"
count = 3
column = [{ name = "end", region = "prg", offset = 0x5000 }]

[[asset]]
name = "code"
format = "table"
count = 32
column = [{ name = "byte", region = "prg", offset = 0x4000 }]
"#;

/// The made-up lift: an empty sky, and the tracks ending at x 40, 60
/// and 80.
pub(super) fn lifted() -> Lifted {
    let grid: Vec<String> = (0..15)
        .map(|_| format!("  \"{}\",", ".".repeat(16)))
        .collect();
    let code: String = (0..32).map(|_| "[[row]]\nbyte = 0\n").collect();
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
        "tracks.toml".into(),
        "schema = 1\nasset = \"tracks\"\n[[row]]\nend = 40\n[[row]]\nend = 60\n[[row]]\nend = 80\n"
            .into(),
    );
    l.files.insert(
        "code.toml".into(),
        format!("schema = 1\nasset = \"code\"\n{code}"),
    );
    l
}

pub(super) fn model(text: &str) -> gp_model::Model {
    gp_model::Model::parse(text).unwrap()
}

pub(super) fn spec_of(text: &str) -> Spec {
    crate::compile::compile(&model(text), &lifted()).unwrap()
}

pub(super) fn kind(spec: &Spec, name: &str) -> usize {
    spec.kinds.iter().position(|k| k.name == name).unwrap()
}

fn state(spec: &Spec, w: &World, i: usize) -> String {
    let k = &spec.kinds[w.bodies[i].kind];
    k.machine.as_ref().unwrap().states[w.bodies[i].state]
        .name
        .clone()
}

/// A body of `name` put at x, y with its words.
pub(super) fn put(
    spec: &Spec,
    w: &mut World,
    name: &str,
    x: i64,
    y: i64,
    words: [i64; 4],
) -> usize {
    let mut b = gp_sim::systems::new_body(
        spec,
        w,
        kind(spec, name),
        Fx::from_int(x),
        Fx::from_int(y),
        false,
    );
    b.ext = words;
    w.bodies.push(b);
    w.bodies.len() - 1
}

fn alive(spec: &Spec, w: &World, name: &str) -> Vec<usize> {
    let k = kind(spec, name);
    (0..w.bodies.len())
        .filter(|i| w.bodies[*i].kind == k && w.bodies[*i].alive)
        .collect()
}

pub(super) fn fresh(spec: &Spec) -> World {
    let mut w = World::power_on(spec);
    w.bodies.clear();
    w
}

/// The model's problems, as `gp model check` gives them.
pub(super) fn problems(text: &str) -> Vec<String> {
    gp_model::validate::validate(&model(text))
        .into_iter()
        .map(|p| p.to_string())
        .collect()
}

#[test]
fn the_fairground_is_accepted_used_and_written_back() {
    assert_eq!(problems(MODEL), Vec::<String>::new());
    let m = model(MODEL);
    let used = m.features_used();
    for f in [
        "bodies.slot_order",
        "contact.reach",
        "spawn.first_free_slot",
        "transition.past_bound",
        "machine.after_from_word",
        "test.any_body",
        "move.byte_wrap",
        "scene.caller_actor",
    ] {
        assert!(used.contains(f), "{f} isn't used: {used:?}");
    }
    // `gp model fmt`: the canonical text reads back to the same model.
    let again = model(&m.to_toml());
    assert_eq!(again, m);
    spec_of(MODEL);
}

/// Misuse of each part, refused by `gp model check` with what's wrong.
#[test]
fn misuse_is_refused_by_path() {
    let cases = [
        (
            "slot_order = { field = \"word0\" }\n\n[entities.bee.machine]",
            "slot_order = { field = \"wing\" }\n\n[entities.bee.machine]",
            "entities.bee.slot_order.field",
        ),
        (
            "reach = { other = \"flower\", within = [8, 8], remove = true }",
            "reach = { other = \"flower\", remove = true }",
            "one of `within` and `ahead`",
        ),
        (
            "reach = { other = \"ball\", within = [15, 15], states = [\"roll\"], other_to = \"stopped\" }",
            "reach = { other = \"ball\", within = [15, 15], states = [\"spin\"], other_to = \"stopped\" }",
            "isn't a state of the other entity's machine",
        ),
        (
            "spawn = { entity = \"shell\", slots = 3, field = \"word0\", at = [8, 0] }",
            "spawn = { entity = \"shell\", slots = 0, field = \"word0\", at = [8, 0] }",
            "at least one slot",
        ),
        (
            "past = { right = \"tracks.end\", row = \"word0\", margin = \"word2\" }",
            "past = { right = \"rails.end\", row = \"word0\", margin = \"word2\" }",
            "isn't SLOT.COLUMN of a `table` asset slot",
        ),
        (
            "after_from = { field = \"word1\", of = \"card\", by = \"word0\" }",
            "after_from = { field = \"word1\", of = \"tank\", by = \"word0\" }",
            "a body related by slot is of an entity with `slot_order`",
        ),
        (
            "{ field = \"y\", equals = { value = 40 } }",
            "{ field = \"y\" }",
            "counters.logs_on_row.count_of.where[0]",
        ),
        (
            "speed = { value = 256 }, add = 128",
            "speed = { value = 256, counter = \"logs_on_row\" }, add = 128",
            "one of `counter`, `field` and `value`",
        ),
        (
            "[scenes.drop.actors.bee]\nentity = \"bee\"\nbind = { caller = true }",
            "[scenes.drop.actors.bee]\nentity = \"bee\"\nbind = { caller = true, other = true }",
            "scenes.drop.actors.bee.bind",
        ),
    ];
    for (from, to, want) in cases {
        assert!(MODEL.contains(from), "{from}");
        let bad = problems(&MODEL.replacen(from, to, 1));
        assert!(
            bad.iter().any(|p| p.contains(want)),
            "{want} not among {bad:?}"
        );
    }
    // A game's machine has no body to reach with.
    let rule = MODEL.replace(
        "[rules.game.states.play]\n",
        "[[rules.game.states.play.transition]]\nreach = { other = \"ball\", within = [4, 4] }\nto = \"play\"\n",
    );
    let bad = problems(&rule);
    assert!(
        bad.iter()
            .any(|p| p.contains("rules.game.states.play.transition[0].reach")),
        "{bad:?}"
    );
}

/// bodies.slot_order: two bees reach one flower on a frame; the bee in
/// slot 2 takes it before the one in slot 5, though slot 5 spawned first.
#[test]
fn the_bee_in_the_lower_slot_takes_the_flower() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    let five = put(&spec, &mut w, "bee", 100, 50, [5, 0, 0, 0]);
    let two = put(&spec, &mut w, "bee", 104, 50, [2, 0, 0, 0]);
    put(&spec, &mut w, "flower", 102, 50, [0; 4]);
    step(&spec, &mut w, 0);
    assert_eq!(state(&spec, &w, two), "full");
    assert_eq!(state(&spec, &w, five), "fly");
    assert!(alive(&spec, &w, "flower").is_empty());
}

/// contact.reach: a goalie stops the first ball by slot within 15 px; a
/// second ball in reach on that frame is stopped the frame after.
#[test]
fn the_goalie_stops_one_ball_a_frame_by_slot() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    put(&spec, &mut w, "goalie", 100, 100, [0; 4]);
    let second = put(&spec, &mut w, "ball", 110, 100, [2, 0, 0, 0]);
    let first = put(&spec, &mut w, "ball", 90, 100, [1, 0, 0, 0]);
    let far = put(&spec, &mut w, "ball", 116, 100, [3, 0, 0, 0]);
    step(&spec, &mut w, 0);
    assert_eq!(state(&spec, &w, first), "stopped");
    assert_eq!(state(&spec, &w, second), "roll");
    step(&spec, &mut w, 0);
    assert_eq!(state(&spec, &w, second), "stopped");
    for _ in 0..3 {
        step(&spec, &mut w, 0);
    }
    assert_eq!(state(&spec, &w, far), "roll", "16 px off is out of reach");
}

/// spawn.first_free_slot: a tank with shells in slots 1 and 3 fires into
/// slot 2; with all 3 out it fires none.
#[test]
fn the_tank_fires_into_the_first_free_slot() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    let tank = put(&spec, &mut w, "tank", 50, 80, [0, 9, 0, 0]);
    put(&spec, &mut w, "shell", 0, 0, [1, 0, 0, 0]);
    put(&spec, &mut w, "shell", 0, 0, [3, 0, 0, 0]);
    step(&spec, &mut w, 0);
    let shells = alive(&spec, &w, "shell");
    assert_eq!(shells.len(), 3);
    let new = *shells.last().unwrap();
    assert_eq!(w.bodies[new].ext[0], 2);
    assert_eq!((w.bodies[new].x.floor(), w.bodies[new].y.floor()), (58, 80));
    assert_eq!(w.bodies[tank].ext[1], 8, "one round used");
    for _ in 0..3 {
        step(&spec, &mut w, 0);
    }
    assert_eq!(alive(&spec, &w, "shell").len(), 3, "all 3 out: none fired");
    // With none left, the tank holds its fire though a slot is free.
    let one = alive(&spec, &w, "shell")[0];
    w.bodies[one].alive = false;
    w.bodies[tank].ext[1] = 0;
    step(&spec, &mut w, 0);
    assert_eq!(alive(&spec, &w, "shell").len(), 2);
}

/// transition.past_bound: carts on 3 tracks, each track's end from a
/// table, fall on the frame they pass it; a long cart 4 px later.
#[test]
fn carts_fall_past_their_tracks_end() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    let carts = [
        put(&spec, &mut w, "cart", 30, 20, [0, 0, 0, 0]),
        put(&spec, &mut w, "cart", 30, 40, [1, 0, 0, 0]),
        put(&spec, &mut w, "cart", 30, 60, [2, 0, 0, 0]),
        put(&spec, &mut w, "cart", 30, 80, [1, 0, 4, 0]),
    ];
    let mut fell = [0u32; 4];
    for frame in 1..=60 {
        step(&spec, &mut w, 0);
        for (c, i) in carts.iter().enumerate() {
            if fell[c] == 0 && state(&spec, &w, *i) == "fallen" {
                fell[c] = frame;
            }
        }
    }
    // A pixel a frame from 30: past 40 at x 41 on frame 11, past 60 on
    // frame 31, past 80 on frame 51, and the long cart past 64 on 35.
    assert_eq!(fell, [11, 31, 51, 35]);
}

/// machine.after_from_word: diners each wait the frames on their own
/// table's card: 20 leaves at frame 20, 35 at 35.
#[test]
fn diners_wait_the_frames_on_their_tables_card() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    put(&spec, &mut w, "card", 0, 0, [2, 35, 0, 0]);
    put(&spec, &mut w, "card", 0, 0, [1, 20, 0, 0]);
    let at_one = put(&spec, &mut w, "diner", 10, 10, [1, 0, 0, 0]);
    let at_two = put(&spec, &mut w, "diner", 20, 10, [2, 0, 0, 0]);
    let mut left = [0u32; 2];
    for frame in 1..=40 {
        step(&spec, &mut w, 0);
        for (d, i) in [at_one, at_two].iter().enumerate() {
            if left[d] == 0 && state(&spec, &w, *i) == "gone" {
                left[d] = frame;
            }
        }
    }
    assert_eq!(left, [20, 35]);
}

/// test.any_body: a frog crosses only when no log on its row is within
/// 8 px: one run waits, one goes. A counter counts the logs on a row.
#[test]
fn the_frog_crosses_only_with_no_log_near() {
    let spec = spec_of(MODEL);
    let run = |log_x: i64| {
        let mut w = fresh(&spec);
        let frog = put(&spec, &mut w, "frog", 100, 40, [0; 4]);
        put(&spec, &mut w, "log", log_x, 40, [0; 4]);
        put(&spec, &mut w, "log", 100, 60, [0; 4]);
        for _ in 0..4 {
            step(&spec, &mut w, 0);
        }
        let logs = spec
            .counters
            .iter()
            .position(|c| c.name == "logs_on_row")
            .unwrap();
        (state(&spec, &w, frog), w.counters[logs])
    };
    assert_eq!(run(104), ("sit".to_owned(), 1), "a log 4 px off: it waits");
    assert_eq!(run(120), ("cross".to_owned(), 1), "20 px off: it goes");
}

/// move.byte_wrap: a puck at 1.5 px a frame from x 254 shows 255, 1, 2;
/// at 50% it moves 0.75 (a profile's switch scales it).
#[test]
fn the_puck_wraps_its_byte_and_a_profile_slows_it() {
    let xs = |spec: &Spec| {
        let mut w = fresh(spec);
        let puck = put(spec, &mut w, "puck", 254, 30, [0; 4]);
        (0..4)
            .map(|_| {
                step(spec, &mut w, 0);
                w.bodies[puck].x.floor()
            })
            .collect::<Vec<i64>>()
    };
    assert_eq!(xs(&spec_of(MODEL)), vec![255, 1, 2, 4]);
    let profiles = gp_model::profile::Profiles::parse(
        r#"
format = "0.2.0"

[[groups]]
name = "assist"

[[groups.switches]]
name = "slow_puck"
description = "The puck at half speed."
set = { "entities.puck.byte_move.percent" = 50 }
"#,
    )
    .unwrap();
    let m = model(MODEL);
    let bad: Vec<String> = profiles
        .check(&m)
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(bad, Vec::<String>::new());
    let slow = profiles.apply(&m, "slow_puck").unwrap();
    let spec = crate::compile::compile(&slow, &lifted()).unwrap();
    // 0.75 a frame from 254: 254.75, 255.5, 256.25 (0), 257 (1).
    assert_eq!(xs(&spec), vec![254, 255, 0, 1]);
}

/// scene.caller_actor: a bat that reaches "drop" puts a coin 8 above that
/// bat, not the first bat: here a bee and its seed, the seed in the first
/// free seed slot.
#[test]
fn the_seed_drops_above_the_bee_that_took_the_flower() {
    let spec = spec_of(MODEL);
    let mut w = fresh(&spec);
    put(&spec, &mut w, "bee", 20, 50, [1, 0, 0, 0]);
    let taker = put(&spec, &mut w, "bee", 150, 70, [2, 0, 0, 0]);
    put(&spec, &mut w, "flower", 152, 70, [0; 4]);
    put(&spec, &mut w, "seed", 0, 0, [1, 0, 0, 0]);
    step(&spec, &mut w, 0);
    assert_eq!(state(&spec, &w, taker), "full");
    let seeds = alive(&spec, &w, "seed");
    assert_eq!(seeds.len(), 2);
    let seed = &w.bodies[*seeds.last().unwrap()];
    assert_eq!((seed.x.floor(), seed.y.floor()), (150, 62));
    assert_eq!(seed.ext[0], 2, "the first free slot");
}

/// A game with none of these parts runs as before: bodies in body order.
#[test]
fn without_slot_order_bodies_go_in_body_order() {
    let spec = spec_of(&MODEL.replace(
        "slot_order = { field = \"word0\" }\n\n[entities.bee.machine]",
        "[entities.bee.machine]",
    ));
    let mut w = fresh(&spec);
    let five = put(&spec, &mut w, "bee", 100, 50, [5, 0, 0, 0]);
    let two = put(&spec, &mut w, "bee", 104, 50, [2, 0, 0, 0]);
    put(&spec, &mut w, "flower", 102, 50, [0; 4]);
    step(&spec, &mut w, 0);
    assert_eq!(state(&spec, &w, five), "full");
    assert_eq!(state(&spec, &w, two), "fly");
}
