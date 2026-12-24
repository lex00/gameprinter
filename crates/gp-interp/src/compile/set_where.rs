//! Feature `bodies.set_where` on the made-up fairground of
//! [`super::object_table`], with a skittle alley added: a sweeper (moved by
//! its own byte move, its machine writing the pins) and a broom (moved by a
//! scene, which writes the pins) cross rows of pins, and every pin on the
//! sweeper's row whose x it has passed by 4 falls. A scene's bound actor
//! picks a pin by a range of x.

use gp_sim::{Spec, World, step};

use super::object_table::{MODEL, fresh, kind, model, problems, put, spec_of};

/// The skittle alley's entities, put before the fairground's level.
const ALLEY: &str = r#"
[entities.sweeper]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }
byte_move = { speed = { value = 1024 }, fraction = "word2.b0" }

[entities.sweeper.machine]
initial = "sweep"

[[entities.sweeper.machine.states.sweep.transition]]
after = 1
to = "sweep"
set_where = [{ entity = "pin", where = [{ field = "word0", equals = { actor = "caller", field = "word0" } }, { field = "word1", bits = 1, equals = { value = 0 } }, { field = "x", below = { actor = "caller", field = "x", minus = [{ value = 3 }] } }], field = "word1.b0", or = { value = 1 } }]

[entities.broom]
role = "enemy"
size = [8, 8]
hitbox = { x = 0, y = 0, w = 8, h = 8 }

[entities.pin]
role = "enemy"
size = [4, 8]
hitbox = { x = 0, y = 0, w = 4, h = 8 }
slot_order = { field = "word3" }

"#;

/// The broom's scene, which moves it 4 px a frame and fells the pins on
/// its row it has passed by 4; and the scene that marks the pin between x
/// 50 and 70.
const SCENES: &str = r#"
[scenes.brush]
routine = "$C020"
while = "game.play"
code = ["code"]

[scenes.brush.actors.broom]
entity = "broom"
bind = { where = { field = "word0", equals = { value = 0 } } }

[[scenes.brush.steps]]
pc = "$C020"
label = "again"
goto = { to = "move" }

[[scenes.brush.steps]]
pc = "$C022"
label = "move"
set = { actor = "broom", field = "x", add = { value = 4 } }

[[scenes.brush.steps]]
pc = "$C024"
set_where = { entity = "pin", where = [{ field = "word0", equals = { actor = "broom", field = "word0" } }, { field = "word1.b0", not_equals = { value = 1 } }, { field = "x", below = { actor = "broom", field = "x", minus = [{ value = 3 }] } }], field = "word1.b0", from = { value = 1 } }

[[scenes.brush.steps]]
pc = "$C026"
wait = { frames = { value = 0 } }

[[scenes.brush.steps]]
pc = "$C028"
goto = { to = "move" }

[scenes.pick]
routine = "$C030"
while = "game.play"
code = ["code"]

[scenes.pick.actors.pin]
entity = "pin"
bind = { where = [{ field = "x", at_least = { value = 50 } }, { field = "x", below = { value = 70 } }] }

[[scenes.pick.steps]]
pc = "$C030"
set = { actor = "pin", field = "word2", from = { value = 7 } }

"#;

fn alley() -> String {
    MODEL
        .replacen("[levels.one]", &format!("{ALLEY}[levels.one]"), 1)
        .replacen(
            "[evidence.assets]",
            &format!("{SCENES}[evidence.assets]"),
            1,
        )
}

/// The pins of the test: six on row 0, at x 10, 20, 30, 61, 62 and 90
/// (their slots out of body order), and one on row 1 at x 10.
fn pins(spec: &Spec, w: &mut World) -> (Vec<usize>, usize) {
    let row = [(10, 6), (20, 2), (30, 5), (61, 1), (62, 4), (90, 3)]
        .map(|(x, slot)| put(spec, w, "pin", x, 100, [0, 0, 0, slot]))
        .to_vec();
    let other = put(spec, w, "pin", 10, 120, [1, 0, 0, 7]);
    (row, other)
}

/// The frame each pin fell on (0 for one standing) over 30 frames.
fn falls(spec: &Spec, w: &mut World, row: &[usize], other: usize) -> (Vec<u32>, u32) {
    let mut fell = vec![0u32; row.len() + 1];
    let all: Vec<usize> = row.iter().copied().chain([other]).collect();
    for frame in 1..=30 {
        step(spec, w, 0);
        for (n, i) in all.iter().enumerate() {
            if fell[n] == 0 && w.bodies[*i].ext[1] & 0xff == 1 {
                fell[n] = frame;
            }
        }
    }
    let last = fell.pop().unwrap();
    (fell, last)
}

#[test]
fn the_alley_is_accepted_used_and_written_back() {
    let text = alley();
    assert_eq!(problems(&text), Vec::<String>::new());
    let m = model(&text);
    assert!(m.features_used().contains("bodies.set_where"));
    let again = model(&m.to_toml());
    assert_eq!(again, m, "gp model fmt reads back the same model");
    spec_of(&text);
    // The fairground alone doesn't use it.
    assert!(!model(MODEL).features_used().contains("bodies.set_where"));
}

/// Accepted when: the sweeper, 4 px a frame from x 0, passes each pin of
/// its row by 4 on frames 4, 6, 9, 17 (two pins, 61 and 62, on the one
/// frame) and 24; the pin on row 1 stands. Its machine's transition
/// writes them, comparing each pin with its own body (`caller`) less 3.
#[test]
fn the_sweeper_fells_every_pin_it_has_passed_by_4() {
    let spec = spec_of(&alley());
    let mut w = fresh(&spec);
    let (row, other) = pins(&spec, &mut w);
    put(&spec, &mut w, "sweeper", 0, 100, [0; 4]);
    let (fell, stood) = falls(&spec, &mut w, &row, other);
    assert_eq!(fell, vec![4, 6, 9, 17, 17, 24]);
    assert_eq!(stood, 0, "a pin on another row stands");
}

/// The same from a scene's step: the broom the scene moves fells the pins
/// of its row on the same frames.
#[test]
fn the_broom_scene_fells_every_pin_it_has_passed_by_4() {
    let spec = spec_of(&alley());
    let mut w = fresh(&spec);
    let (row, other) = pins(&spec, &mut w);
    put(&spec, &mut w, "broom", 0, 100, [0; 4]);
    let (fell, stood) = falls(&spec, &mut w, &row, other);
    assert_eq!(fell, vec![4, 6, 9, 17, 17, 24]);
    assert_eq!(stood, 0, "a pin on another row stands");
}

/// The bodies are taken in slot order, each tested after the one before
/// it was written: a scene moves back by 40 every pin of row 0 left of
/// the pin in slot 4 (x 62, itself included), so once that pin has moved
/// (fourth by slot) the pin at x 30 (slot 5) is no longer left of it. In
/// body order it would have moved before.
#[test]
fn bodies_are_taken_in_slot_order_each_written_before_the_next() {
    let lean = r#"
[scenes.lean]
routine = "$C040"
while = "game.play"
code = ["code"]

[scenes.lean.actors.lead]
entity = "pin"
bind = { where = { field = "word3", equals = { value = 4 } } }

[[scenes.lean.steps]]
pc = "$C040"
set_where = { entity = "pin", where = [{ field = "word0", equals = { value = 0 } }, { field = "x", below = { actor = "lead", field = "x", plus = [{ value = 1 }] } }], field = "x", sub = { value = 40 } }

"#;
    let text = alley().replacen("[evidence.assets]", &format!("{lean}[evidence.assets]"), 1);
    assert_eq!(problems(&text), Vec::<String>::new());
    let spec = spec_of(&text);
    let mut w = fresh(&spec);
    let (row, other) = pins(&spec, &mut w);
    step(&spec, &mut w, 0);
    let xs: Vec<i64> = row.iter().map(|i| w.bodies[*i].x.floor()).collect();
    // Bodies by x 10, 20, 30, 61, 62, 90; slots 6, 2, 5, 1, 4, 3.
    assert_eq!(xs, vec![-30, -20, 30, 21, 22, 90]);
    assert_eq!(w.bodies[other].x.floor(), 10, "row 1 stays");
}

/// A bound actor's `where` with a range picks the pin whose x is in it,
/// not the first pin.
#[test]
fn a_bound_actor_picks_the_body_in_its_range() {
    let spec = spec_of(&alley());
    let mut w = fresh(&spec);
    let (row, other) = pins(&spec, &mut w);
    step(&spec, &mut w, 0);
    let marked: Vec<i64> = row
        .iter()
        .chain([&other])
        .filter(|i| w.bodies[**i].ext[2] == 7)
        .map(|i| w.bodies[*i].x.floor())
        .collect();
    assert_eq!(marked, vec![61], "the first pin with x in 50 to 70");
    assert_eq!(w.bodies[row[3]].kind, kind(&spec, "pin"));
}

/// Misuse refused by `gp model check`, by path, with what's wrong.
#[test]
fn set_where_misuse_is_refused_by_path() {
    let text = alley();
    let cases = [
        (
            "field = \"word1.b0\", or = { value = 1 }",
            "field = \"wing\", or = { value = 1 }",
            "transition[0].set_where[0].field",
        ),
        (
            "field = \"word1.b0\", or = { value = 1 }",
            "field = \"word1.b0\"",
            "a write has one of `from`, `add`, `sub`, `xor`, `and` and `or`",
        ),
        (
            "{ field = \"word1\", bits = 1, equals = { value = 0 } }",
            "{ field = \"word1\", bits = 1, equals = { value = 0 }, below = { value = 3 } }",
            "set_where[0].where[1]",
        ),
        (
            "equals = { actor = \"caller\", field = \"word0\" }",
            "equals = { actor = \"other\", field = \"word0\" }",
            "a transition's write reads the actors `caller`",
        ),
        (
            "set_where = { entity = \"pin\",",
            "set_where = { entity = \"skittle\",",
            "scenes.brush.steps[2].set_where.entity",
        ),
        (
            "equals = { actor = \"broom\", field = \"word0\" }",
            "equals = { actor = \"mop\", field = \"word0\" }",
            "scenes.brush.steps[2].set_where.where[0].equals.actor",
        ),
        (
            "bind = { where = [{ field = \"x\", at_least = { value = 50 } }",
            "bind = { make = true, where = [{ field = \"x\", at_least = { value = 50 } }",
            "a bound actor with `make` is made with its `where` fields",
        ),
        (
            "{ field = \"x\", below = { value = 70 } }",
            "{ field = \"x\" }",
            "scenes.pick.actors.pin.bind.where[1]",
        ),
    ];
    for (from, to, want) in cases {
        assert!(text.contains(from), "{from}");
        let bad = problems(&text.replacen(from, to, 1));
        assert!(
            bad.iter().any(|p| p.contains(want)),
            "{want} not among {bad:?}"
        );
    }
    // A game's machine has no body: its write reads no actor.
    let rule = text.replace(
        "[rules.game.states.play]\n",
        "[[rules.game.states.play.transition]]\nafter = 1\nto = \"play\"\nset_where = [{ entity = \"pin\", field = \"word2\", from = { actor = \"caller\", field = \"x\" } }]\n",
    );
    let bad = problems(&rule);
    assert!(
        bad.iter()
            .any(|p| p.contains("rules.game.states.play.transition[0].set_where[0]")),
        "{bad:?}"
    );
}

/// A game's machine writes bodies too, its values counters and numbers:
/// every pin of row 1 is marked on the frame its transition is taken.
#[test]
fn a_games_machine_writes_every_body_that_passes() {
    let text = alley().replace(
        "[rules.game.states.play]\n",
        "[[rules.game.states.play.transition]]\nafter = 2\nto = \"play\"\nset_where = [{ entity = \"pin\", where = [{ field = \"word0\", equals = { value = 1 } }], field = \"word2.b1\", add = { value = 1 } }]\n",
    );
    assert_eq!(problems(&text), Vec::<String>::new());
    let spec = spec_of(&text);
    let mut w = fresh(&spec);
    let (row, other) = pins(&spec, &mut w);
    let second = put(&spec, &mut w, "pin", 40, 120, [1, 0, 0, 8]);
    for _ in 0..2 {
        step(&spec, &mut w, 0);
    }
    assert_eq!(w.bodies[other].ext[2] >> 8, 1);
    assert_eq!(w.bodies[second].ext[2] >> 8, 1);
    assert!(row.iter().all(|i| w.bodies[*i].ext[2] >> 8 == 0));
}

/// GitHub issue 375: a table nothing but a transition's `set_where` reads is
/// among the files a lifted folder is read for, in a game's machine, in an
/// entity's and in a counter's `count_of`, and the field holds its value.
#[test]
fn a_table_only_a_transitions_write_reads_is_loaded() {
    let slot = "[assets.prizes]\nkind = \"table\"\nrole = \"behavior\"\n\n[assets.prizes.from]\nsource = \"fairground\"\nasset = \"prizes\"\n\n[entities.visitor]\n";
    let base = alley().replacen("[entities.visitor]\n", slot, 1);
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in super::object_table::lifted().files {
        let text = if name == "assets.toml" {
            text + "\n[[asset]]\nname = \"prizes\"\nformat = \"table\"\ncount = 3\ncolumn = [{ name = \"worth\", region = \"prg\", offset = 0x6000 }]\n"
        } else {
            text
        };
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    std::fs::write(
        dir.path().join("prizes.toml"),
        "schema = 1\nasset = \"prizes\"\n[[row]]\nworth = 11\n[[row]]\nworth = 22\n[[row]]\nworth = 33\n",
    )
    .unwrap();
    let read = |text: &str| crate::Lifted::read_dir(dir.path(), &model(text)).unwrap();
    // Nothing reads it: it isn't loaded.
    assert!(!read(&base).files.contains_key("prizes.toml"));

    let write = "set_where = [{ entity = \"pin\", field = \"word2\", from = { table = \"prizes.worth\", row_from = { counter = \"row\" } } }]\n";
    let game = base
        .replace(
            "[rules.game.states.play]\n",
            &format!("[[rules.game.states.play.transition]]\nafter = 2\nto = \"play\"\n{write}"),
        )
        .replacen(
            "[levels.one]\n",
            "[counters.row]\nstart = 1\n\n[levels.one]\n",
            1,
        );
    assert_eq!(problems(&game), Vec::<String>::new());
    let lifted = read(&game);
    assert!(lifted.files.contains_key("prizes.toml"));
    let spec = crate::compile::compile(&model(&game), &lifted).unwrap();
    let mut w = fresh(&spec);
    let (_, pin) = pins(&spec, &mut w);
    for _ in 0..2 {
        step(&spec, &mut w, 0);
    }
    assert_eq!(w.bodies[pin].ext[2], 22, "row 1 of the table");

    let entity = base.replacen(
        "or = { value = 1 } }]",
        "from = { table = \"prizes.worth\", row = 2 } }]",
        1,
    );
    assert!(read(&entity).files.contains_key("prizes.toml"));
    let counted = base.replacen(
        "[levels.one]\n",
        "[counters.dear]\ncount_of = { entity = \"pin\", where = [{ field = \"word2\", at_least = { table = \"prizes.worth\", row = 1 } }] }\n\n[levels.one]\n",
        1,
    );
    assert!(read(&counted).files.contains_key("prizes.toml"));
}

/// GitHub issue 376: a body with no hook lists its words in the state by
/// model path when a part of the model uses them, so a baseline can expect
/// one; a body whose words nothing uses doesn't, and the spec's digest is
/// what it was before the state could.
#[test]
fn a_body_with_no_hook_lists_the_words_the_rules_use() {
    let text = alley().replace(
        "[rules.game.states.play]\n",
        "[[rules.game.states.play.transition]]\nafter = 2\nto = \"play\"\nset_where = [{ entity = \"flower\", field = \"word1\", from = { value = 7 } }]\n",
    ).replacen(
        "[levels.one]\n",
        "[entities.stone]\nrole = \"npc\"\nsize = [8, 8]\nhitbox = { x = 0, y = 0, w = 8, h = 8 }\n\n[levels.one]\n",
        1,
    );
    assert_eq!(problems(&text), Vec::<String>::new());
    let m = model(&text);
    assert!(m.entities["flower"].core.ext.is_none());
    let used = gp_model::words::used(&m);
    // By their own parts, by another's machine, by a scene and by a rule.
    for name in ["bee", "sweeper", "pin", "broom", "flower"] {
        assert!(used.contains(name), "{name} not among {used:?}");
    }
    for name in ["stone", "visitor"] {
        assert!(!used.contains(name), "{name} among {used:?}");
    }

    // Nothing but the rule uses the flower's words.
    assert!(!gp_model::words::used(&model(&alley())).contains("flower"));

    let mut spec = spec_of(&text);
    let mut w = fresh(&spec);
    for name in ["flower", "stone"] {
        put(&spec, &mut w, name, 200, 200, [0; 4]);
    }
    let mut rt =
        crate::Interp::from_bundle(&crate::Bundle::new(&m, super::object_table::lifted())).unwrap();
    gp_runtime::Runtime::restore(&mut rt, &w.canonical()).unwrap();
    let input = gp_evidence::input_log::generate(3, &[]).unwrap();
    let expect = |path: &str| crate::baseline::Expect {
        frame: 3,
        path: path.into(),
        equals: "7".into(),
    };
    let run = crate::baseline::run_on(
        &mut rt,
        &input,
        &[
            expect("entities.flower[0].ext[1]"),
            expect("entities.stone[0].ext[1]"),
        ],
    )
    .unwrap();
    assert_eq!(run.got, [Some("7".to_owned()), None]);

    let digest = gp_sim::save::spec_digest(&spec);
    let mut kinds = spec.kinds.to_vec();
    for k in &mut kinds {
        k.objects.words = false;
    }
    spec.kinds = kinds.into();
    assert_eq!(gp_sim::save::spec_digest(&spec), digest);
}
