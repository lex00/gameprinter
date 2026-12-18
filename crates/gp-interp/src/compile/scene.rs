//! A model's scenes (feature `scene`, docs/scripted-scenes.md) as the
//! simulation plays them: names become indexes, each actor gets a kind of
//! its own, and every value read from the ROM is read here from the lift.
//!
//! An actor's kind is a copy of its entity's. Without `free` it carries
//! none of the entity's components, hooks or machine and isn't a player,
//! so no other system moves it: the scene puts it where it is. With
//! `free` it keeps them all. Either way it takes no spawn slot.
//!
//! An `imm` value is the byte at that CPU address of the scene's `code`
//! slots. A code slot is a lifted table (one column) or byte rows, and the
//! address is found in it as the CPU sees the program: at the address
//! itself (an arcade board's program from 0), from $8000 (an NES PRG of
//! 32 KB, or the bank there) or from $C000 (an NES PRG of 16 KB), the
//! first that falls in a span.

use gp_assets::map::{Asset, AssetMap, Region};
use gp_model::Model;
use gp_model::scene as ms;
use gp_sim::scenes::{Cmp, Field, Scene, Set, Step, Test, Value, Wait};
use gp_sim::spec::{EventKind, Kind, Machine};

use crate::lifted::Lifted;

/// The program's bytes a scene's `code` slots lift: each span's PRG
/// offset and its bytes.
struct Code(Vec<(u32, Vec<u8>)>);

impl Code {
    fn read(
        model: &Model,
        assets: &Lifted,
        map: &AssetMap,
        at: &str,
        slots: &[String],
    ) -> Result<Self, String> {
        let mut spans = Vec::new();
        for slot in slots {
            let here = format!("{at}.code");
            let asset = super::slot_asset(model, map, &here, slot)?;
            match asset {
                Asset::Table { name, columns, .. } => {
                    let parts = assets.decode(map, name)?;
                    for c in columns {
                        if c.region != Region::Prg {
                            return Err(format!("{here}: `{slot}` isn't of the program (prg)"));
                        }
                        let bytes = parts.get(&format!("{name}.{}", c.name)).ok_or(format!(
                            "{here}: `{slot}`'s column `{}` decoded to nothing",
                            c.name
                        ))?;
                        spans.push((c.offset, bytes.clone()));
                    }
                }
                Asset::ByteRows(r) => {
                    let rows = super::slot_rows(&here, model, assets, map, slot)?;
                    let bytes = rows
                        .into_iter()
                        .flatten()
                        .map(|v| {
                            u8::try_from(v)
                                .map_err(|_| format!("{here}: `{slot}` holds {v}, not a byte"))
                        })
                        .collect::<Result<Vec<u8>, String>>()?;
                    spans.push((r.offset, bytes));
                }
                _ => {
                    return Err(format!(
                        "{here}: `{slot}` is a {}, not a table or byte rows",
                        asset.format()
                    ));
                }
            }
        }
        Ok(Self(spans))
    }

    /// The byte at CPU address `addr`.
    fn at(&self, addr: u32) -> Option<u8> {
        [
            Some(addr),
            addr.checked_sub(0x8000),
            addr.checked_sub(0xC000),
        ]
        .into_iter()
        .flatten()
        .find_map(|o| {
            self.0.iter().find_map(|(start, bytes)| {
                o.checked_sub(*start)
                    .and_then(|i| bytes.get(i as usize))
                    .copied()
            })
        })
    }
}

/// An address as a step writes it (`$C40B`).
fn address(at: &str, a: &str) -> Result<u32, String> {
    a.strip_prefix('$')
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .ok_or(format!("{at}: `{a}` isn't an address"))
}

/// Everything a scene's names resolve against.
pub(super) struct Names<'a> {
    pub model: &'a Model,
    pub assets: &'a Lifted,
    pub machines: &'a [Machine],
    pub events: &'a [String],
}

/// The model's scenes, each actor's kind pushed onto `kinds`. `stripped`
/// compiles an entity with its components taken away.
pub(super) fn compile(
    n: &Names<'_>,
    kinds: &mut Vec<Kind>,
    stripped: &dyn Fn(&str, &str, &gp_model::model::Entity) -> Result<Kind, String>,
) -> Result<Vec<Scene>, String> {
    let model = n.model;
    if model.scenes.is_empty() {
        return Ok(Vec::new());
    }
    let map = n.assets.map()?;
    let mut out = Vec::new();
    for (name, s) in &model.scenes {
        let at = format!("scenes.{name}");
        let (mname, sname) = s.while_state.split_once('.').ok_or(format!(
            "{at}.while: `{}` isn't MACHINE.STATE",
            s.while_state
        ))?;
        let machine = n
            .machines
            .iter()
            .position(|m| m.name == mname)
            .ok_or(format!("{at}.while: no rule machine `{mname}`"))?;
        let state = n.machines[machine]
            .states
            .iter()
            .position(|st| st.name == sname)
            .ok_or(format!("{at}.while: `{mname}` has no state `{sname}`"))?;
        let then = s
            .then
            .as_ref()
            .map(|t| {
                n.events
                    .iter()
                    .position(|e| e == t)
                    .map(EventKind)
                    .ok_or(format!("{at}.then: the interpreter has no event `{t}`"))
            })
            .transpose()?;
        let actor_names: Vec<&String> = s.actors.keys().collect();
        let mut actors = Vec::new();
        for (aname, a) in &s.actors {
            let aat = format!("{at}.actors.{aname}");
            let ei = model
                .entities
                .keys()
                .position(|k| *k == a.entity)
                .ok_or(format!("{aat}.entity: there's no entity `{}`", a.entity))?;
            let mut kind = if a.free {
                kinds[ei].clone()
            } else {
                let mut e = model.entities[&a.entity].clone();
                e.platformer = Default::default();
                e.topdown = Default::default();
                e.core.role = "scene".into();
                e.core.tile_collision = false;
                e.core.machine = None;
                e.core.ext = None;
                e.core.ext_params.clear();
                e.core.ext_tables.clear();
                e.core.ext_rows.clear();
                e.core.hook_through_stops = false;
                e.core.hook_frame_start = false;
                e.core.hook_first = false;
                e.core.hook_last = false;
                e.core.extra_slots = 0;
                e.core.despawn_behind = None;
                e.core.despawn_behind_wrap = None;
                e.core.despawn_ahead = None;
                stripped(&aat, &a.entity, &e)?
            };
            kind.no_slot = true;
            kind.extra_slots = 0;
            actors.push(kinds.len());
            kinds.push(kind);
        }
        let code = Code::read(model, n.assets, &map, &at, &s.code)?;
        let cx = Cx {
            n,
            map: &map,
            code: &code,
            actors: &actor_names,
        };
        let mut steps = Vec::new();
        for (i, st) in s.steps.iter().enumerate() {
            let sat = format!("{at}.steps[{i}]");
            steps.push(match (&st.set, &st.wait) {
                (Some(set), None) => Step::Set(cx.set(&format!("{sat}.set"), set)?),
                (None, Some(w)) => {
                    let wat = format!("{sat}.wait");
                    Step::Wait(Wait {
                        frames: w
                            .frames
                            .as_ref()
                            .map(|v| cx.value(&format!("{wat}.frames"), v))
                            .transpose()?,
                        until: w
                            .until
                            .as_ref()
                            .map(|t| cx.test(&format!("{wat}.until"), t))
                            .transpose()?,
                        each: w
                            .each
                            .iter()
                            .enumerate()
                            .map(|(j, e)| cx.set(&format!("{wat}.each[{j}]"), e))
                            .collect::<Result<_, _>>()?,
                        same_frame: w.same_frame,
                    })
                }
                _ => return Err(format!("{sat}: a step is a `set` or a `wait`, one of them")),
            });
        }
        out.push(Scene {
            name: name.clone(),
            machine,
            state,
            then,
            actors,
            steps,
        });
    }
    Ok(out)
}

/// What a scene's steps resolve against.
struct Cx<'a> {
    n: &'a Names<'a>,
    map: &'a AssetMap,
    code: &'a Code,
    actors: &'a [&'a String],
}

impl Cx<'_> {
    fn actor(&self, at: &str, name: &str) -> Result<usize, String> {
        self.actors
            .iter()
            .position(|a| *a == name)
            .ok_or(format!("{at}.actor: the scene has no actor `{name}`"))
    }

    fn field(at: &str, name: &str) -> Result<Field, String> {
        Field::from_name(name).ok_or(format!(
            "{at}.field: `{name}` isn't a field a scene writes: one of {}",
            ms::FIELDS.join(", ")
        ))
    }

    fn set(&self, at: &str, s: &ms::Set) -> Result<Set, String> {
        let (value, add) = match (&s.from, &s.add) {
            (Some(v), None) => (self.value(&format!("{at}.from"), v)?, false),
            (None, Some(v)) => (self.value(&format!("{at}.add"), v)?, true),
            _ => return Err(format!("{at}: a set has `from` or `add`, one of them")),
        };
        Ok(Set {
            actor: self.actor(at, &s.actor)?,
            field: Self::field(at, &s.field)?,
            value,
            add,
        })
    }

    fn test(&self, at: &str, t: &ms::Test) -> Result<Test, String> {
        let on = match (&t.actor, &t.field, &t.counter) {
            (Some(a), Some(f), None) => Value::Actor(self.actor(at, a)?, Self::field(at, f)?),
            (None, None, Some(c)) => Value::Counter(self.counter(at, c)?),
            _ => {
                return Err(format!(
                    "{at}: a test reads an actor's field (`actor` and `field`) or a `counter`"
                ));
            }
        };
        let (cmp, v) = match (&t.at_least, &t.below, &t.equals) {
            (Some(v), None, None) => (Cmp::AtLeast, ("at_least", v)),
            (None, Some(v), None) => (Cmp::Below, ("below", v)),
            (None, None, Some(v)) => (Cmp::Equals, ("equals", v)),
            _ => {
                return Err(format!(
                    "{at}: a test has one of `at_least`, `below` and `equals`"
                ));
            }
        };
        Ok(Test {
            on,
            cmp,
            value: self.value(&format!("{at}.{}", v.0), v.1)?,
        })
    }

    fn counter(&self, at: &str, name: &str) -> Result<usize, String> {
        self.n
            .model
            .counters
            .keys()
            .position(|k| k == name)
            .ok_or(format!("{at}.counter: there's no counter `{name}`"))
    }

    fn value(&self, at: &str, v: &ms::Value) -> Result<Value, String> {
        if let Some(a) = &v.imm {
            let addr = address(&format!("{at}.imm"), a)?;
            return self
                .code
                .at(addr)
                .map(|b| Value::Const(i64::from(b)))
                .ok_or(format!(
                    "{at}.imm: {a} is in no span of the scene's `code` slots"
                ));
        }
        if let Some(t) = &v.table {
            let column = super::table_column(
                &format!("{at}.table"),
                self.n.model,
                self.n.assets,
                self.map,
                t,
            )?;
            let row = match (&v.row, &v.row_from) {
                (Some(r), None) => Value::Const(i64::from(*r)),
                (None, Some(r)) => self.value(&format!("{at}.row_from"), r)?,
                _ => {
                    return Err(format!(
                        "{at}: a table value has `row` or `row_from`, one of them"
                    ));
                }
            };
            return Ok(Value::Table(column, Box::new(row)));
        }
        if let Some(a) = &v.actor {
            let f = v
                .field
                .as_deref()
                .ok_or(format!("{at}: an actor's value names its `field`"))?;
            return Ok(Value::Actor(self.actor(at, a)?, Self::field(at, f)?));
        }
        if let Some(c) = &v.counter {
            return Ok(Value::Counter(self.counter(at, c)?));
        }
        v.value.map(Value::Const).ok_or(format!(
            "{at}: a value is one of `imm`, `table`, `actor` with `field`, `counter` and `value`"
        ))
    }
}

#[cfg(test)]
mod tests {
    use gp_sim::spec::Role;
    use gp_sim::{World, step};

    use crate::Lifted;

    /// A made-up game whose title runs a demo: a cat is put at x 16 and a
    /// row of a table's y, waits 3 frames, walks right a pixel a frame
    /// until x 20, then a pigeon is put at the cat's x and y 50, and the
    /// demo ends. Every number of the ROM's is read from a made-up lift.
    const MODEL: &str = r#"
[model]
schema = "0.4.0"
name = "rooftop"
title = "Rooftop"
view = "side"
frame_rate = "60"
events = ["demo.over"]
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
source = "rooftop"
asset = "grid"

[assets.blocks]
kind = "metatiles"
role = "tileset"
item_roles = ["sky", "terrain"]

[assets.blocks.from]
source = "rooftop"
asset = "blocks"

[assets.code_c400]
kind = "table"
role = "behavior"

[assets.code_c400.from]
source = "rooftop"
asset = "code_c400"

[assets.demo_places]
kind = "table"
role = "behavior"

[assets.demo_places.from]
source = "rooftop"
asset = "demo_places"

[entities.cat]
role = "player"
size = [16, 16]
tile_collision = true

[entities.cat.hitbox]
x = 0
y = 0
w = 16
h = 16

[entities.cat.run]
walk_speed = 1
air_control = true

[entities.pigeon]
role = "enemy"
size = [8, 8]

[entities.pigeon.hitbox]
x = 0
y = 0
w = 8
h = 8

[levels.one]
size = [16, 15]
tile_size = 16
grid = "area"
tileset = "blocks"
solid_property = "solid"

[rules.game]
initial = "demo"

[[rules.game.states.demo.transition]]
on = "demo.over"
to = "over"

[rules.game.states.over]

[scenes.demo]
routine = "$C400"
while = "game.demo"
then = "demo.over"
code = ["code_c400"]

[scenes.demo.actors.cat]
entity = "cat"
slot = 0

[scenes.demo.actors.pigeon]
entity = "pigeon"
slot = 1

[[scenes.demo.steps]]
pc = "$C40C"
set = { actor = "cat", field = "x", from = { imm = "$C40B" } }

[[scenes.demo.steps]]
pc = "$C412"
set = { actor = "cat", field = "y", from = { table = "demo_places.y", row = 1 } }

[[scenes.demo.steps]]
pc = "$C452"
wait = { frames = { imm = "$C44D" } }

[[scenes.demo.steps]]
pc = "$C42A"
wait = { until = { actor = "cat", field = "x", at_least = { imm = "$C427" } }, each = [{ actor = "cat", field = "x", add = { imm = "$C421" } }] }

[[scenes.demo.steps]]
pc = "$C440"
set = { actor = "pigeon", field = "x", from = { actor = "cat", field = "x" } }

[[scenes.demo.steps]]
pc = "$C446"
set = { actor = "pigeon", field = "y", from = { value = 50 } }
"#;

    const MAP: &str = r#"
schema = 1
source = "rooftop"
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
name = "code_c400"
format = "table"
count = 96
column = [{ name = "byte", region = "prg", offset = 0x4400 }]

[[asset]]
name = "demo_places"
format = "table"
count = 2
column = [{ name = "y", region = "prg", offset = 0x5000 }]
"#;

    /// The made-up lift: the code from $C400 (PRG 0x4400 from $8000),
    /// with 16 at $C40B, 1 at $C421, 20 at $C427 and 3 at $C44D.
    fn lifted() -> Lifted {
        let mut code = vec![0u8; 96];
        code[0x0B] = 16;
        code[0x21] = 1;
        code[0x27] = 20;
        code[0x4D] = 3;
        let rows: String = code
            .iter()
            .map(|b| format!("[[row]]\nbyte = {b}\n"))
            .collect();
        let grid: Vec<String> = (0..15)
            .map(|r| format!("  \"{}\",", if r >= 13 { "#" } else { "." }.repeat(16)))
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
            "code_c400.toml".into(),
            format!("schema = 1\nasset = \"code_c400\"\n{rows}"),
        );
        l.files.insert(
            "demo_places.toml".into(),
            "schema = 1\nasset = \"demo_places\"\n[[row]]\ny = 90\n[[row]]\ny = 100\n".into(),
        );
        l
    }

    #[test]
    fn a_scene_plays_its_sets_and_waits_frame_by_frame() {
        let m = gp_model::Model::parse(MODEL).unwrap();
        let spec = crate::compile::compile(&m, &lifted()).unwrap();
        assert_eq!(spec.scenes.len(), 1);
        let s = &spec.scenes[0];
        // Each actor has a kind of its own after the entities', which no
        // other system moves.
        assert_eq!(s.actors, vec![2, 3]);
        assert_eq!(spec.kinds[2].name, "cat");
        assert_eq!(spec.kinds[2].role, Role::Other);
        assert!(spec.kinds[2].run.is_none() && spec.kinds[2].no_slot);
        let mut w = World::power_on(&spec);
        let at = |w: &World, k: usize| {
            w.bodies
                .iter()
                .find(|b| b.kind == k && b.alive)
                .map(|b| (b.x.floor(), b.y.floor()))
        };
        let over = spec.events.iter().position(|e| e == "demo.over").unwrap();
        let mut cat = Vec::new();
        let mut fired = Vec::new();
        for frame in 1..=10 {
            let events = step(&spec, &mut w, 0);
            if events.iter().any(|e| e.kind.0 == over) {
                fired.push(frame);
            }
            cat.push(at(&w, 2).unwrap());
        }
        let xs: Vec<i64> = cat.iter().map(|c| c.0).collect();
        // Set on frame 1, 3 frames held, the wait's end on frame 4, a pixel
        // a frame from frame 5 until x 20, and the pigeon on frame 10.
        assert_eq!(xs, vec![16, 16, 16, 16, 17, 18, 19, 20, 20, 20]);
        assert!(cat.iter().all(|c| c.1 == 100), "{cat:?}");
        assert_eq!(at(&w, 3), Some((20, 50)));
        assert_eq!(fired, vec![10]);
        assert_eq!(w.machines[0].state, 1);
        // The state left, the actors go.
        step(&spec, &mut w, 0);
        assert_eq!(at(&w, 2), None);
        assert_eq!(at(&w, 3), None);
        // The canonical state holds the scene's place and reads back.
        let again = World::from_canonical(&spec, &w.canonical()).unwrap();
        assert_eq!(again.scenes, w.scenes);
    }

    /// `gp scene check`'s side of the model: the frame each step first
    /// ran on, from the scene's first, played alone.
    #[test]
    fn a_scene_played_alone_gives_each_steps_frame() {
        let m = gp_model::Model::parse(MODEL).unwrap();
        let spec = crate::compile::compile(&m, &lifted()).unwrap();
        let mut w = World::power_on(&spec);
        let got = gp_sim::scenes::timeline(&spec, &mut w, 0, 100);
        let want: Vec<Option<u32>> = [0, 0, 0, 4, 9, 9].into_iter().map(Some).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn an_imm_outside_the_code_is_refused_by_path() {
        let m = gp_model::Model::parse(&MODEL.replace("$C44D", "$D44D")).unwrap();
        let e = crate::compile::compile(&m, &lifted()).unwrap_err();
        assert!(e.starts_with("scenes.demo.steps[2].wait.frames.imm"), "{e}");
    }

    #[test]
    fn scenes_in_the_order_of_a_model_with_none_is_refused() {
        let i = MODEL.find("[scenes.demo]").unwrap();
        let m = gp_model::Model::parse(&MODEL[..i]).unwrap();
        let e = crate::compile::compile(&m, &lifted()).unwrap_err();
        assert!(e.contains("`scenes`"), "{e}");
    }
}
