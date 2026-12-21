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
use gp_sim::scenes::{
    Actor, Bodies, BodyCmp, BodyTest, Calc, Call, Cmp, Does, Enter, Field, Op, Scene, Set,
    SetWhere, Step, Target, Test, Value, Wait, Who,
};
use gp_sim::spec::{EventKind, Kind, Machine};

use crate::lifted::Lifted;

/// The program's bytes a scene's `code` slots lift: each span's PRG
/// offset and its bytes.
pub(super) struct Code(Vec<(u32, Vec<u8>)>);

impl Code {
    pub(super) fn read(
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

/// The byte at an address of the code these slots lift, for a value read
/// outside a scene (a transition's `after_from`).
pub(super) fn imm(
    model: &Model,
    assets: &Lifted,
    map: &AssetMap,
    at: &str,
    slots: &[String],
    addr: &str,
) -> Result<i64, String> {
    let code = Code::read(model, assets, map, at, slots)?;
    let a = address(&format!("{at}.imm"), addr)?;
    code.at(a).map(i64::from).ok_or(format!(
        "{at}.imm: {addr} is in no span of its `code` slots"
    ))
}

/// Everything a scene's names resolve against.
pub(super) struct Names<'a> {
    pub model: &'a Model,
    pub assets: &'a Lifted,
    pub machines: &'a [Machine],
    pub events: &'a [String],
}

/// The model's scenes, each own actor's kind pushed onto `kinds`.
/// `stripped` compiles an entity with its components taken away.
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
    let scene_names: Vec<&String> = model.scenes.keys().collect();
    let entity = |at: &str, name: &str| {
        model
            .entities
            .keys()
            .position(|k| k == name)
            .ok_or(format!("{at}: there's no entity `{name}`"))
    };
    let mut out = Vec::new();
    for (name, s) in &model.scenes {
        let at = format!("scenes.{name}");
        let when = match &s.while_state {
            None => None,
            Some(w) => {
                let (mname, sname) = w
                    .split_once('.')
                    .ok_or(format!("{at}.while: `{w}` isn't MACHINE.STATE"))?;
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
                Some((machine, state))
            }
        };
        let then = s
            .then
            .as_ref()
            .map(|t| event(n, &format!("{at}.then"), t))
            .transpose()?;
        let actor_names: Vec<&String> = s.actors.keys().collect();
        let code = Code::read(model, n.assets, &map, &at, &s.code)?;
        let labels: Vec<(&str, usize)> = s
            .steps
            .iter()
            .enumerate()
            .filter_map(|(i, st)| st.label.as_deref().map(|l| (l, i)))
            .collect();
        let cx = Cx {
            n,
            map: &map,
            code: &code,
            actors: &actor_names,
        };
        let counters = s
            .while_counters
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let tat = format!("{at}.while_counters[{i}]");
                if t.counter.is_none() {
                    return Err(format!(
                        "{tat}: a `while_counters` test reads a `counter`, not an actor's field"
                    ));
                }
                cx.test(&tat, t)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut actors = Vec::new();
        for (aname, a) in &s.actors {
            let aat = format!("{at}.actors.{aname}");
            let ei = entity(&format!("{aat}.entity"), &a.entity)?;
            if let Some(b) = a.bind.as_ref().filter(|b| b.caller || b.other) {
                // Feature `scene.caller_actor`.
                if !s.callable() || b.make || b.nth.is_some() || b.filter.is_some() {
                    return Err(format!(
                        "{aat}.bind: `caller` and `other` bind a callable scene's actor, without `where`, `nth` or `make`"
                    ));
                }
                actors.push(if b.caller {
                    Actor::Caller
                } else {
                    Actor::Other
                });
                continue;
            }
            if let Some(b) = &a.bind {
                let wat = format!("{aat}.bind.where");
                let tests = b.filter.as_ref().map_or(&[][..], ms::BindWhere::tests);
                if b.make && tests.iter().any(|t| t.equals.is_none() || t.bits.is_some()) {
                    return Err(format!(
                        "{wat}: a bound actor with `make` is made with its `where` fields: each test is `equals`, with no `bits`"
                    ));
                }
                actors.push(Actor::Bound {
                    kind: ei,
                    filter: tests
                        .iter()
                        .enumerate()
                        .map(|(i, t)| cx.body_test(&format!("{wat}[{i}]"), t))
                        .collect::<Result<_, _>>()?,
                    nth: b
                        .nth
                        .as_ref()
                        .map(|v| cx.value(&format!("{aat}.bind.nth"), v))
                        .transpose()?,
                    make: b.make,
                });
                continue;
            }
            if s.callable() {
                return Err(format!(
                    "{aat}: a callable scene's actors are bound (`bind`)"
                ));
            }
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
            actors.push(Actor::Own {
                kind: kinds.len(),
                count: a.count.map_or(1, |c| c as usize),
                lazy: a.lazy,
            });
            kinds.push(kind);
        }
        let mut steps = Vec::new();
        for (i, st) in s.steps.iter().enumerate() {
            let sat = format!("{at}.steps[{i}]");
            let when = st
                .when
                .as_ref()
                .map(|t| cx.test(&format!("{sat}.when"), t))
                .transpose()?;
            let kinds_given = [
                st.set.is_some(),
                st.wait.is_some(),
                st.goto.is_some(),
                st.emit.is_some(),
                st.make.is_some(),
                st.clear.is_some(),
                st.call.is_some(),
                st.timer.is_some(),
                st.sound.is_some(),
                st.spawn.is_some(),
                st.set_where.is_some(),
            ];
            if kinds_given.iter().filter(|k| **k).count() != 1 {
                return Err(format!(
                    "{sat}: a step is one of `set`, `wait`, `goto`, `emit`, `make`, `clear`, `call`, `timer`, `sound`, `spawn` and `set_where`"
                ));
            }
            let does = if let Some(sw) = &st.set_where {
                // Feature `bodies.set_where`.
                Does::SetWhere(cx.set_where(&format!("{sat}.set_where"), sw)?)
            } else if let Some(sp) = &st.spawn {
                // Feature `spawn.first_free_slot`.
                let spat = format!("{sat}.spawn");
                let from = sp
                    .from
                    .as_deref()
                    .ok_or(format!("{spat}.from: the actor whose body it is made from"))?;
                let kind_of = |at: &str, name: &str| entity(at, name);
                Does::Spawn(
                    cx.who(&format!("{spat}.from"), from, None, false)?,
                    super::objects::slot_spawn(&spat, sp, &kind_of)?,
                )
            } else if let Some(set) = &st.set {
                Does::Set(cx.set(&format!("{sat}.set"), set)?)
            } else if let Some(w) = &st.wait {
                let wat = format!("{sat}.wait");
                if w.frames.is_none() && w.until.is_none() {
                    return Err(format!("{wat}: a wait has `frames`, `until` or both"));
                }
                Does::Wait(Wait {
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
            } else if let Some(g) = &st.goto {
                let to = labels
                    .iter()
                    .find(|l| l.0 == g.to)
                    .map(|l| l.1)
                    .ok_or(format!(
                        "{sat}.goto.to: the scene has no step labelled `{}`",
                        g.to
                    ))?;
                Does::Goto {
                    to,
                    when: g
                        .when
                        .as_ref()
                        .map(|t| cx.test(&format!("{sat}.goto.when"), t))
                        .transpose()?,
                }
            } else if let Some(e) = &st.emit {
                Does::Emit(event(n, &format!("{sat}.emit"), e)?)
            } else if let Some(a) = &st.make {
                let ai = cx.actor(&format!("{sat}.make"), a)?;
                if !matches!(actors.get(ai), Some(Actor::Own { lazy: true, .. })) {
                    return Err(format!("{sat}.make: `{a}` isn't a `lazy` actor"));
                }
                Does::Make(ai)
            } else if let Some(c) = &st.clear {
                let kind = match (&c.entity, &c.actor) {
                    (Some(e), None) => entity(&format!("{sat}.clear.entity"), e)?,
                    (None, Some(a)) => match actors.get(cx.actor(&format!("{sat}.clear"), a)?) {
                        Some(Actor::Own { kind, .. }) => *kind,
                        _ => {
                            return Err(format!(
                                "{sat}.clear.actor: `{a}` is bound: clear its `entity`"
                            ));
                        }
                    },
                    _ => {
                        return Err(format!(
                            "{sat}.clear: a clear names an `entity` or one of the scene's own actors (`actor`)"
                        ));
                    }
                };
                Does::Clear {
                    kind,
                    filter: c
                        .filter
                        .as_ref()
                        .map(|w| cx.filter(&format!("{sat}.clear.where"), w))
                        .transpose()?,
                }
            } else if let Some(does) = super::work::step(&cx, &sat, st)? {
                does
            } else {
                let c = st.call.as_ref().expect("one of the ten");
                let cat = format!("{sat}.call");
                let callable = |at: &str, name: &str| match ms::not_runnable(model, name) {
                    Some(why) => Err(format!("{at}: {why}")),
                    None => Ok(scene_names
                        .iter()
                        .position(|k| *k == name)
                        .expect("a scene of the model")),
                };
                Does::Call(match (&c.scene, &c.by) {
                    (Some(sc), None) => Call::Scene(callable(&format!("{cat}.scene"), sc)?),
                    (None, Some(v)) => {
                        let mut cases = Vec::new();
                        for (k, sc) in &c.cases {
                            let at = format!("{cat}.cases");
                            let k = ms::case_number(k)
                                .ok_or(format!("{at}: `{k}` isn't an address or a number"))?;
                            cases.push((k, callable(&at, sc)?));
                        }
                        Call::By(cx.value(&format!("{cat}.by"), v)?, cases)
                    }
                    _ => return Err(format!("{cat}: a call has `scene`, or `by` with `cases`")),
                })
            };
            steps.push(Step { when, does });
        }
        if !s.enter.is_empty() && s.callable() {
            return Err(format!(
                "{at}.enter: a callable scene keeps no place to enter"
            ));
        }
        let enter = s
            .enter
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let eat = format!("{at}.enter[{i}]");
                let when = e
                    .when
                    .iter()
                    .enumerate()
                    .map(|(j, t)| {
                        let tat = format!("{eat}.when[{j}]");
                        if t.counter.is_none() {
                            return Err(format!(
                                "{tat}: an `enter` test reads a `counter`, not an actor's field"
                            ));
                        }
                        cx.test(&tat, t)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let step = labels
                    .iter()
                    .find(|l| l.0 == e.at)
                    .map(|l| l.1)
                    .ok_or(format!(
                        "{eat}.at: the scene has no step labelled `{}`",
                        e.at
                    ))?;
                Ok(Enter { when, step })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let pcs = s
            .steps
            .iter()
            .enumerate()
            .map(|(i, st)| address(&format!("{at}.steps[{i}].pc"), &st.pc))
            .collect::<Result<_, _>>()?;
        out.push(Scene {
            name: name.clone(),
            when,
            counters,
            then,
            actors,
            steps,
            pcs,
            enter,
        });
    }
    Ok(out)
}

/// Feature `bodies.set_where`, a transition's writes: their values read
/// the actors `caller` and `other` in an entity's machine (`entity`), none
/// in a game's, and no `imm`.
pub(super) fn transition_set_where(
    n: &Names<'_>,
    at: &str,
    list: &[gp_model::objects::SetWhere],
    entity: bool,
) -> Result<Vec<SetWhere>, String> {
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let map = n.assets.map()?;
    let code = Code(Vec::new());
    let caller = "caller".to_owned();
    let other = "other".to_owned();
    let both = [&caller, &other];
    let actors: &[&String] = if entity { &both } else { &[] };
    let cx = Cx {
        n,
        map: &map,
        code: &code,
        actors,
    };
    list.iter()
        .enumerate()
        .map(|(i, sw)| cx.set_where(&format!("{at}.set_where[{i}]"), sw))
        .collect()
}

/// Feature `test.any_body`, a counter's `count_of`: the bodies it counts,
/// its values read outside any scene.
pub(super) fn count_of(
    n: &Names<'_>,
    at: &str,
    k: &gp_model::objects::CountOf,
) -> Result<Bodies, String> {
    let map = n.assets.map()?;
    let code = Code(Vec::new());
    let cx = Cx {
        n,
        map: &map,
        code: &code,
        actors: &[],
    };
    let any = gp_model::objects::AnyBody {
        entity: k.entity.clone(),
        filter: k.filter.clone(),
    };
    cx.bodies(at, &any, false)
}

/// How a write combines, by its key.
fn op_of(key: &str) -> Op {
    match key {
        "from" => Op::Put,
        "add" => Op::Add,
        "sub" => Op::Sub,
        "xor" => Op::Xor,
        "and" => Op::And,
        _ => Op::Or,
    }
}

fn event(n: &Names<'_>, at: &str, name: &str) -> Result<EventKind, String> {
    n.events
        .iter()
        .position(|e| e == name)
        .map(EventKind)
        .ok_or(format!("{at}: the interpreter has no event `{name}`"))
}

/// What a scene's steps resolve against.
pub(super) struct Cx<'a> {
    pub(super) n: &'a Names<'a>,
    pub(super) map: &'a AssetMap,
    pub(super) code: &'a Code,
    pub(super) actors: &'a [&'a String],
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
            "{at}.field: `{name}` isn't a field a scene writes: one of {}, or a word's byte (word0.b0)",
            ms::FIELDS.join(", ")
        ))
    }

    fn who(
        &self,
        at: &str,
        actor: &str,
        index: Option<&ms::Value>,
        all: bool,
    ) -> Result<Who, String> {
        Ok(Who {
            actor: self.actor(at, actor)?,
            index: index
                .map(|v| self.value(&format!("{at}.index"), v).map(Box::new))
                .transpose()?,
            all,
        })
    }

    fn filter(&self, at: &str, w: &ms::Where) -> Result<(Field, Value), String> {
        Ok((
            Self::field(at, &w.field)?,
            self.value(&format!("{at}.equals"), &w.equals)?,
        ))
    }

    fn set(&self, at: &str, s: &ms::Set) -> Result<Set, String> {
        let (key, v) = s.op().ok_or(format!(
            "{at}: a set has one of `from`, `add`, `sub`, `xor`, `and` and `or`"
        ))?;
        let op = op_of(key);
        let value = self.value(&format!("{at}.{key}"), v)?;
        let to = match (&s.actor, &s.field, &s.counter) {
            (Some(a), Some(f), None) => Target::Field(
                self.who(at, a, s.index.as_ref(), s.all)?,
                Self::field(at, f)?,
            ),
            (None, None, Some(c)) => match &s.index {
                None => Target::Counter(self.counter(at, c)?),
                Some(i) => {
                    Target::CounterAt(self.family(at, c)?, self.value(&format!("{at}.index"), i)?)
                }
            },
            _ => {
                return Err(format!(
                    "{at}: a set writes an actor's field (`actor` and `field`) or a `counter`"
                ));
            }
        };
        Ok(Set { to, op, value })
    }

    fn test(&self, at: &str, t: &ms::Test) -> Result<Test, String> {
        if let Some((any, none)) = t.bodies() {
            let key = if none { "none" } else { "any" };
            return Ok(Test {
                on: Value::Const(0),
                cmp: Cmp::Equals,
                value: Value::Const(0),
                bits: None,
                bodies: Some(Box::new(self.bodies(&format!("{at}.{key}"), any, none)?)),
            });
        }
        let on = match (&t.actor, &t.field, &t.counter) {
            (Some(a), Some(f), None) => Value::Actor(
                self.who(at, a, t.index.as_ref(), false)?,
                Self::field(at, f)?,
            ),
            (None, None, Some(c)) => match &t.index {
                None => Value::Counter(self.counter(at, c)?),
                Some(i) => Value::CounterAt(
                    self.family(at, c)?,
                    Box::new(self.value(&format!("{at}.index"), i)?),
                ),
            },
            _ => {
                return Err(format!(
                    "{at}: a test reads an actor's field (`actor` and `field`) or a `counter`"
                ));
            }
        };
        let (key, v) = t.cmp().ok_or(format!(
            "{at}: a test has one of `at_least`, `below`, `equals` and `not_equals`"
        ))?;
        let cmp = match key {
            "at_least" => Cmp::AtLeast,
            "below" => Cmp::Below,
            "equals" => Cmp::Equals,
            _ => Cmp::NotEquals,
        };
        Ok(Test {
            on,
            cmp,
            value: self.value(&format!("{at}.{key}"), v)?,
            bits: t.bits,
            bodies: None,
        })
    }

    /// Feature `test.any_body`: the bodies of an entity that pass tests.
    fn bodies(
        &self,
        at: &str,
        any: &gp_model::objects::AnyBody,
        none: bool,
    ) -> Result<Bodies, String> {
        let kind = self
            .n
            .model
            .entities
            .keys()
            .position(|k| *k == any.entity)
            .ok_or(format!("{at}.entity: there's no entity `{}`", any.entity))?;
        let tests = any
            .filter
            .iter()
            .enumerate()
            .map(|(i, t)| self.body_test(&format!("{at}.where[{i}]"), t))
            .collect::<Result<_, String>>()?;
        Ok(Bodies { kind, tests, none })
    }

    /// One test on a body's field (features `test.any_body` and
    /// `bodies.set_where`).
    fn body_test(&self, tat: &str, t: &gp_model::objects::BodyTest) -> Result<BodyTest, String> {
        let (key, v) = t.cmp().ok_or(format!(
            "{tat}: one of `at_least`, `below`, `equals`, `not_equals` and `near`"
        ))?;
        let cmp = match key {
            "at_least" => BodyCmp::AtLeast,
            "below" => BodyCmp::Below,
            "equals" => BodyCmp::Equals,
            "not_equals" => BodyCmp::NotEquals,
            _ => BodyCmp::Within(
                t.within
                    .ok_or(format!("{tat}.within: a `near` test says how near"))?,
            ),
        };
        Ok(BodyTest {
            field: Self::field(tat, &t.field)?,
            bits: t.bits,
            cmp,
            value: self.value(&format!("{tat}.{key}"), v)?,
        })
    }

    /// Feature `bodies.set_where`: a write to every body that passes.
    fn set_where(&self, at: &str, sw: &gp_model::objects::SetWhere) -> Result<SetWhere, String> {
        let kind = self
            .n
            .model
            .entities
            .keys()
            .position(|k| *k == sw.entity)
            .ok_or(format!("{at}.entity: there's no entity `{}`", sw.entity))?;
        let (key, v) = sw.op().ok_or(format!(
            "{at}: a write has one of `from`, `add`, `sub`, `xor`, `and` and `or`"
        ))?;
        Ok(SetWhere {
            kind,
            tests: sw
                .filter
                .iter()
                .enumerate()
                .map(|(i, t)| self.body_test(&format!("{at}.where[{i}]"), t))
                .collect::<Result<_, _>>()?,
            field: Self::field(at, &sw.field)?,
            op: op_of(key),
            value: self.value(&format!("{at}.{key}"), v)?,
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

    /// The counters of a family (`row_{}`), in the index's order.
    fn family(&self, at: &str, name: &str) -> Result<Vec<usize>, String> {
        let names = ms::counters(self.n.model, name);
        if names.is_empty() || !name.contains("{}") {
            return Err(format!(
                "{at}.counter: `{name}` isn't a family of counters (`{{}}` in the name, from 0)"
            ));
        }
        names.into_iter().map(|c| self.counter(at, c)).collect()
    }

    pub(super) fn value(&self, at: &str, v: &ms::Value) -> Result<Value, String> {
        let base = self.base(at, v)?;
        if !v.signed
            && v.times.is_none()
            && v.div.is_none()
            && v.rem.is_none()
            && v.plus.is_empty()
            && v.minus.is_empty()
            && v.and.is_none()
        {
            return Ok(base);
        }
        let one = |key: &str, x: &Option<Box<ms::Value>>| {
            x.as_ref()
                .map(|x| self.value(&format!("{at}.{key}"), x))
                .transpose()
        };
        let list = |key: &str, vs: &[ms::Value]| {
            vs.iter()
                .enumerate()
                .map(|(j, x)| self.value(&format!("{at}.{key}[{j}]"), x))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(Value::Calc(Box::new(Calc {
            base,
            signed: v.signed,
            times: one("times", &v.times)?,
            div: one("div", &v.div)?,
            rem: one("rem", &v.rem)?,
            plus: list("plus", &v.plus)?,
            minus: list("minus", &v.minus)?,
            and: one("and", &v.and)?,
        })))
    }

    fn base(&self, at: &str, v: &ms::Value) -> Result<Value, String> {
        if let Some(a) = &v.imm {
            let addr = address(&format!("{at}.imm"), a)?;
            let byte = |addr: u32| {
                self.code.at(addr).map(i64::from).ok_or(format!(
                    "{at}.imm: ${addr:04X} is in no span of the scene's `code` slots"
                ))
            };
            let lo = byte(addr)?;
            return Ok(Value::Const(if v.word {
                lo | (byte(addr + 1)? << 8)
            } else {
                lo
            }));
        }
        if let Some(t) = &v.table {
            let tat = format!("{at}.table");
            let column = if t.contains('.') {
                super::table_column(&tat, self.n.model, self.n.assets, self.map, t)?
            } else {
                // Feature `scene.from_rows`: a `rows` slot's bytes in row
                // order, as a hook's flat table.
                super::slot_rows(&tat, self.n.model, self.n.assets, self.map, t)?
                    .into_iter()
                    .flatten()
                    .collect()
            };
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
            return Ok(Value::Actor(
                self.who(at, a, v.index.as_deref(), false)?,
                Self::field(at, f)?,
            ));
        }
        if let Some(c) = &v.counter {
            return Ok(match &v.index {
                None => Value::Counter(self.counter(at, c)?),
                Some(i) => Value::CounterAt(
                    self.family(at, c)?,
                    Box::new(self.value(&format!("{at}.index"), i)?),
                ),
            });
        }
        v.value.map(Value::Const).ok_or(format!(
            "{at}: a value is one of `imm`, `table`, `actor` with `field`, `counter` and `value`"
        ))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use gp_sim::spec::Role;
    use gp_sim::{World, step};

    use crate::Lifted;

    /// A made-up game whose title runs a demo: a cat is put at x 16 and a
    /// row of a table's y, waits 3 frames, walks right a pixel a frame
    /// until x 20, then a pigeon is put at the cat's x and y 50, and the
    /// demo ends. Every number of the ROM's is read from a made-up lift.
    pub(in crate::compile) const MODEL: &str = r#"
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

[assets.perches]
kind = "rows"
role = "behavior"

[assets.perches.from]
source = "rooftop"
asset = "perches"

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

[[asset]]
name = "perches"
format = "byte-rows"
region = "prg"
offset = 0x5100
count = 2
width = 4
"#;

    /// The made-up lift: the code from $C400 (PRG 0x4400 from $8000),
    /// with 16 at $C40B, 1 at $C421, 20 at $C427 and 3 at $C44D.
    pub(in crate::compile) fn lifted() -> Lifted {
        let mut code = [0u8; 96];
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
        l.files.insert(
            "perches.toml".into(),
            "rows = [[1, 2, 3, 4], [5, 66, 7, 8]]\n".into(),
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
        let own: Vec<usize> = s
            .actors
            .iter()
            .filter_map(|a| match a {
                gp_sim::scenes::Actor::Own { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect();
        assert_eq!(own, vec![2, 3]);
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

    /// The made-up game with other scenes in the demo's place: counters
    /// `c`, `d`, `k`, `n` and the family `row_0` to `row_2`, and a pigeon
    /// the level places at 10, 20.
    fn game(rules: &str, scenes: &str) -> gp_sim::Spec {
        let i = MODEL.find("[rules.game]").unwrap();
        let text = format!(
            "{}\n[[levels.one.spawn]]\nentity = \"pigeon\"\nx = 10\ny = 20\n\n[counters.c]\n[counters.d]\n[counters.k]\n[counters.n]\n[counters.row_0]\n[counters.row_1]\n[counters.row_2]\n\n[rules.game]\ninitial = \"demo\"\n\n[[rules.game.states.demo.transition]]\non = \"demo.over\"\nto = \"over\"\n{rules}\n[rules.game.states.over]\n\n{scenes}",
            &MODEL[..i]
        );
        let m = gp_model::Model::parse(&text).unwrap();
        let bad: Vec<String> = gp_model::scene::check(&m)
            .into_iter()
            .map(|(at, why)| format!("{at}: {why}"))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        crate::compile::compile(&m, &lifted()).unwrap()
    }

    const HEAD: &str =
        "[scenes.demo]\nroutine = \"$C400\"\nwhile = \"game.demo\"\ncode = [\"code_c400\"]\n";
    const CAT: &str = "[scenes.demo.actors.cat]\nentity = \"cat\"\n";

    fn counter(spec: &gp_sim::Spec, w: &World, name: &str) -> i64 {
        let i = spec.counters.iter().position(|c| c.name == name).unwrap();
        w.counters[i]
    }

    fn kind_named(spec: &gp_sim::Spec, name: &str, nth: usize) -> usize {
        (0..spec.kinds.len())
            .filter(|k| spec.kinds[*k].name == name)
            .nth(nth)
            .unwrap()
    }

    fn alive(w: &World, kind: usize) -> Vec<usize> {
        (0..w.bodies.len())
            .filter(|i| w.bodies[*i].kind == kind && w.bodies[*i].alive)
            .collect()
    }

    #[test]
    fn scene_byte_field_keeps_other_bytes() {
        let spec = game(
            "",
            &format!(
                "{HEAD}{CAT}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ actor = \"cat\", field = \"word2\", from = {{ value = 0xAABBCCDD }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ actor = \"cat\", field = \"word2.b1\", from = {{ value = 0x11 }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ actor = \"cat\", field = \"word3\", from = {{ actor = \"cat\", field = \"word2.b3\" }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        let cat = alive(&w, kind_named(&spec, "cat", 1))[0];
        assert_eq!(w.bodies[cat].ext[2], 0xAABB_11DD);
        assert_eq!(w.bodies[cat].ext[3], 0xAA);
        assert!(gp_sim::scenes::Field::from_name("word2.b8").is_none());
        assert!(gp_sim::scenes::Field::from_name("word4.b0").is_none());
    }

    #[test]
    fn scene_ops_xor_and_signed() {
        let spec = game(
            "",
            &format!(
                "{HEAD}{CAT}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ actor = \"cat\", field = \"x\", from = {{ value = 10 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ actor = \"cat\", field = \"x\", add = {{ value = 0xFB, signed = true }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ actor = \"cat\", field = \"y\", from = {{ imm = \"$C426\", word = true }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
set = {{ actor = \"cat\", field = \"word0\", from = {{ value = 3, times = {{ value = 4 }}, plus = [{{ value = 5 }}], minus = [{{ value = 1 }}], and = {{ value = 0xFF }} }} }}

[[scenes.demo.steps]]
pc = \"$C408\"
wait = {{ frames = {{ value = 100 }}, each = [{{ counter = \"c\", xor = {{ value = 4 }} }}] }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        let mut flags = Vec::new();
        for _ in 0..4 {
            step(&spec, &mut w, 0);
            flags.push(counter(&spec, &w, "c"));
        }
        assert_eq!(flags, vec![4, 0, 4, 0]);
        let cat = &w.bodies[alive(&w, kind_named(&spec, "cat", 1))[0]];
        assert_eq!(cat.x.floor(), 5);
        // $C426 holds 0 and $C427 holds 20: a word read low byte first.
        assert_eq!(cat.y.floor(), 20 << 8);
        assert_eq!(cat.ext[0], 16);
    }

    #[test]
    fn scene_goto_loops_and_when_skips() {
        let spec = game(
            "",
            &format!(
                "{HEAD}then = \"demo.over\"

[[scenes.demo.steps]]
pc = \"$C400\"
label = \"top\"
set = {{ counter = \"n\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
when = {{ counter = \"k\", below = {{ value = 2 }} }}
wait = {{ frames = {{ value = 1 }}, same_frame = true }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ counter = \"k\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
goto = {{ to = \"top\", when = {{ counter = \"k\", not_equals = {{ value = 4 }} }} }}
"
            ),
        );
        let over = spec.events.iter().position(|e| e == "demo.over").unwrap();
        let mut w = World::power_on(&spec);
        let mut writes = Vec::new();
        let mut fired = Vec::new();
        for frame in 1..=4 {
            if step(&spec, &mut w, 0).iter().any(|e| e.kind.0 == over) {
                fired.push(frame);
            }
            writes.push(counter(&spec, &w, "n"));
        }
        // Two passes wait a frame each; the last two take none.
        assert_eq!(writes, vec![1, 2, 4, 4]);
        assert_eq!(fired, vec![3]);
    }

    #[test]
    fn scene_sets_counter_and_emits() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"c\", from = {{ value = 7 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"row_{{}}\", index = {{ value = 2 }}, from = {{ counter = \"c\", plus = [{{ value = 2 }}] }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ counter = \"d\", from = {{ counter = \"row_{{}}\", index = {{ value = 2 }} }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
emit = \"demo.over\"
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        assert_eq!(counter(&spec, &w, "c"), 7);
        assert_eq!(counter(&spec, &w, "row_2"), 9);
        assert_eq!(counter(&spec, &w, "row_1"), 0);
        assert_eq!(counter(&spec, &w, "d"), 9);
        // The rule moved on the event that frame.
        assert_eq!(w.machines[0].state, 1);
    }

    #[test]
    fn scene_bind_moves_existing_body() {
        let spec = game(
            "",
            &format!(
                "{HEAD}then = \"demo.over\"

[scenes.demo.actors.bird]
entity = \"pigeon\"
bind = {{ where = {{ field = \"y\", equals = {{ value = 20 }} }} }}

[[scenes.demo.steps]]
pc = \"$C400\"
wait = {{ frames = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ actor = \"bird\", field = \"x\", from = {{ value = 40 }} }}
"
            ),
        );
        let pigeon = kind_named(&spec, "pigeon", 0);
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        let id = alive(&w, pigeon)[0];
        assert_eq!(w.bodies[id].x.floor(), 10);
        // The wait ends on the second frame and the write is on the third.
        step(&spec, &mut w, 0);
        step(&spec, &mut w, 0);
        assert_eq!(w.bodies[id].x.floor(), 40);
        assert_eq!(w.machines[0].state, 1);
        // The state left, the body stays: the scene never made it.
        step(&spec, &mut w, 0);
        assert_eq!(alive(&w, pigeon), vec![id]);
        assert_eq!(w.bodies[id].x.floor(), 40);
    }

    #[test]
    fn scene_actor_group_index_from() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[scenes.demo.actors.cats]
entity = \"cat\"
count = 3

[[scenes.demo.steps]]
pc = \"$C400\"
label = \"top\"
set = {{ actor = \"cats\", index = {{ counter = \"k\" }}, field = \"y\", from = {{ value = 10, plus = [{{ counter = \"k\" }}, {{ counter = \"k\" }}] }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"k\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
goto = {{ to = \"top\", when = {{ counter = \"k\", below = {{ value = 3 }} }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
set = {{ actor = \"cats\", all = true, field = \"x\", from = {{ actor = \"cats\", index = {{ value = 2 }}, field = \"y\" }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        let cats = alive(&w, kind_named(&spec, "cat", 1));
        let ys: Vec<i64> = cats.iter().map(|i| w.bodies[*i].y.floor()).collect();
        let xs: Vec<i64> = cats.iter().map(|i| w.bodies[*i].x.floor()).collect();
        assert_eq!(ys, vec![10, 12, 14]);
        assert_eq!(xs, vec![14, 14, 14]);
    }

    #[test]
    fn scene_make_wait_clear() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[scenes.demo.actors.drops]
entity = \"pigeon\"
lazy = true

[[scenes.demo.steps]]
pc = \"$C400\"
make = \"drops\"

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ actor = \"drops\", field = \"x\", from = {{ value = 5 }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
make = \"drops\"

[[scenes.demo.steps]]
pc = \"$C406\"
set = {{ actor = \"drops\", field = \"x\", from = {{ value = 6 }} }}

[[scenes.demo.steps]]
pc = \"$C408\"
wait = {{ frames = {{ value = 3 }}, same_frame = true }}

[[scenes.demo.steps]]
pc = \"$C40A\"
clear = {{ actor = \"drops\", where = {{ field = \"x\", equals = {{ value = 5 }} }} }}
"
            ),
        );
        let drops = kind_named(&spec, "pigeon", 1);
        let mut w = World::power_on(&spec);
        let mut seen = Vec::new();
        for _ in 0..4 {
            step(&spec, &mut w, 0);
            let xs: Vec<i64> = alive(&w, drops)
                .iter()
                .map(|i| w.bodies[*i].x.floor())
                .collect();
            seen.push(xs);
        }
        // Made in order at the world's end, alive for the wait's three
        // frames, and the one the clear names gone on the fourth.
        assert_eq!(seen, vec![vec![5, 6], vec![5, 6], vec![5, 6], vec![6]]);
        let ids = alive(&w, drops);
        assert!(ids[0] > alive(&w, kind_named(&spec, "pigeon", 0))[0]);
    }

    const SUB: &str = "
[scenes.sub]
routine = \"$C480\"

[scenes.sub.actors.bird]
entity = \"pigeon\"
bind = {}

[[scenes.sub.steps]]
pc = \"$C480\"
wait = { frames = { value = 2 } }

[[scenes.sub.steps]]
pc = \"$C482\"
set = { actor = \"bird\", field = \"x\", from = { value = 77 } }

[scenes.setc]
routine = \"$C4A0\"

[[scenes.setc.steps]]
pc = \"$C4A0\"
set = { counter = \"d\", from = { value = 5 } }
";

    #[test]
    fn scene_call_returns_after_callee_waits() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"c\", from = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
call = {{ by = {{ counter = \"c\" }}, cases = {{ \"$0001\" = \"sub\", \"2\" = \"setc\" }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ counter = \"c\", from = {{ value = 2 }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
call = {{ scene = \"setc\" }}
{SUB}"
            ),
        );
        let pigeon = kind_named(&spec, "pigeon", 0);
        let mut w = World::power_on(&spec);
        let mut cs = Vec::new();
        for frame in 1..=4 {
            step(&spec, &mut w, 0);
            cs.push(counter(&spec, &w, "c"));
            if frame == 2 {
                // Inside the call, the canonical state holds it and reads
                // back.
                let demo = spec.scenes.iter().position(|s| s.name == "demo").unwrap();
                assert_eq!(w.scenes[demo].calls.len(), 1);
                let again = World::from_canonical(&spec, &w.canonical()).unwrap();
                assert_eq!(again.scenes, w.scenes);
            }
        }
        // The callee waits two frames and ends its wait on the third; the
        // caller goes on the frame after, on the callee's last step.
        assert_eq!(cs, vec![1, 1, 1, 2]);
        assert_eq!(w.bodies[alive(&w, pigeon)[0]].x.floor(), 77);
        assert_eq!(counter(&spec, &w, "d"), 5);
    }

    #[test]
    fn rule_action_runs_a_scene_at_once() {
        let spec = game(
            "\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\ndo = [\"run:setc\"]\n",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
wait = {{ frames = {{ value = 50 }} }}
{SUB}"
            ),
        );
        let mut w = World::power_on(&spec);
        let mut ds = Vec::new();
        for _ in 0..3 {
            step(&spec, &mut w, 0);
            ds.push(counter(&spec, &w, "d"));
        }
        assert_eq!(ds, vec![0, 5, 5]);
    }

    #[test]
    fn scene_wait_either_ends_first() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
wait = {{ frames = {{ value = 10 }}, until = {{ counter = \"c\", at_least = {{ value = 1 }} }}, each = [{{ counter = \"c\", add = {{ value = 1 }} }}] }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"d\", from = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
wait = {{ frames = {{ value = 2 }}, until = {{ counter = \"c\", at_least = {{ value = 100 }} }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
set = {{ counter = \"k\", from = {{ value = 1 }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        let mut seen = Vec::new();
        for _ in 0..6 {
            step(&spec, &mut w, 0);
            seen.push((counter(&spec, &w, "d"), counter(&spec, &w, "k")));
        }
        // The test ends the first wait on frame 2, long before its ten
        // frames; the frames end the second, whose test never holds.
        assert_eq!(seen, vec![(0, 0), (0, 0), (1, 0), (1, 0), (1, 0), (1, 1)]);
    }

    const IDLE: &str = "[scenes.demo]\nroutine = \"$C400\"\nwhile = \"game.demo\"\n\n[[scenes.demo.steps]]\npc = \"$C400\"\nwait = { frames = { value = 500 } }\n";

    #[test]
    fn set_all_writes_every_body() {
        let spec = game(
            "\n[[levels.one.spawn]]\nentity = \"pigeon\"\nx = 30\ny = 20\n\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\ndo = [\"set-all:pigeon:x:33\", \"set-all:pigeon:word1.b1:7\"]\n",
            IDLE,
        );
        let pigeon = kind_named(&spec, "pigeon", 0);
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        let ids = alive(&w, pigeon);
        assert_eq!(ids.len(), 2);
        assert_eq!(w.bodies[ids[1]].x.floor(), 30);
        step(&spec, &mut w, 0);
        for id in ids {
            assert_eq!(w.bodies[id].x.floor(), 33);
            assert_eq!(w.bodies[id].ext[1], 7 << 8);
        }
    }

    #[test]
    fn copy_sets_without_events() {
        let spec = game(
            "\n[counters.low]\nstart = 3\nmin = 0\n\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\ndo = [\"set:c:-4\", \"copy:low:c\", \"copy:d:low\"]\n",
            IDLE,
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        let events = step(&spec, &mut w, 0);
        // The copy is held to the counter's bounds and fires no event of
        // its own, not even the one reaching the bottom would.
        assert_eq!(counter(&spec, &w, "low"), 0);
        assert_eq!(counter(&spec, &w, "d"), 0);
        let reached = spec
            .events
            .iter()
            .position(|e| e == "low.reached_min")
            .unwrap();
        assert!(events.iter().all(|e| e.kind.0 != reached));
    }

    #[test]
    fn after_from_reads_lift() {
        // $C44D holds 3 in the made-up lift, and row 1 of the table 100.
        for (from, frame) in [
            ("{ imm = \"$C44D\", code = [\"code_c400\"] }", 3),
            ("{ table = \"demo_places.y\", row = 1 }", 100),
            ("{ counter = \"wait\" }", 5),
        ] {
            let spec = game(
                &format!(
                    "\n[counters.wait]\nstart = 5\n\n[[rules.game.states.demo.transition]]\nafter_from = {from}\nto = \"over\"\n"
                ),
                IDLE,
            );
            let mut w = World::power_on(&spec);
            let mut moved = None;
            for f in 1..=120 {
                step(&spec, &mut w, 0);
                if w.machines[0].state == 1 {
                    moved = Some(f);
                    break;
                }
            }
            assert_eq!(moved, Some(frame), "{from}");
        }
    }

    #[test]
    fn of_state_follows_machine_at_end() {
        let spec = game(
            "\n[counters.at_end]\nof_state = { machine = \"game\", values = { over = 5 }, at = \"end\" }\n\n[counters.at_start]\nof_state = { machine = \"game\", values = { over = 5, demo = 1 } }\n\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\n",
            IDLE,
        );
        let mut w = World::power_on(&spec);
        let mut seen = Vec::new();
        for _ in 0..3 {
            step(&spec, &mut w, 0);
            seen.push((counter(&spec, &w, "at_end"), counter(&spec, &w, "at_start")));
        }
        // The state is entered on frame 2: the counter read at the end
        // has it that frame, the one read at the start a frame on.
        assert_eq!(seen, vec![(0, 1), (5, 1), (5, 5)]);
    }

    #[test]
    fn time_of_keeps_time_across_states() {
        let spec = game(
            "\n[counters.t]\ntime_of = { machine = \"game\", at = \"end\" }\n\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"mid\"\n\n[rules.game.states.mid]\nkeep_time = true\n\n[[rules.game.states.mid.transition]]\nafter = 4\nto = \"over\"\n",
            IDLE,
        );
        let mut w = World::power_on(&spec);
        let mut seen = Vec::new();
        for _ in 0..6 {
            step(&spec, &mut w, 0);
            seen.push(counter(&spec, &w, "t"));
        }
        // `mid` keeps the time counted in `demo`, so the counter goes on
        // through the change; `over` starts it again.
        assert_eq!(seen, vec![1, 2, 3, 0, 1, 2]);
    }

    /// A scene that waits 5 frames at $C452, then calls one that waits 2
    /// at $C480.
    fn waits() -> gp_sim::Spec {
        game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"c\", from = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C452\"
wait = {{ frames = {{ value = 5 }} }}

[[scenes.demo.steps]]
pc = \"$C460\"
call = {{ scene = \"sub\" }}

[[scenes.demo.steps]]
pc = \"$C470\"
set = {{ counter = \"c\", from = {{ value = 2 }} }}
{SUB}"
            ),
        )
    }

    /// The made-up original's RAM: the wait's return address at $40 and
    /// $41, its frames left at $42.
    fn ram(place: u16, left: u8) -> impl Fn(u16) -> Result<u8, String> {
        move |a| match a {
            0x40 => Ok(place as u8),
            0x41 => Ok((place >> 8) as u8),
            0x42 => Ok(left),
            _ => Err(format!("no RAM at {a:#x}")),
        }
    }

    fn entry() -> crate::mapping::SceneAt {
        crate::mapping::SceneAt {
            name: "demo".into(),
            place: vec![0x40, 0x41],
            wait: vec![0x42],
            note: None,
        }
    }

    #[test]
    fn a_start_mid_scene_loads_its_step() {
        let spec = waits();
        let demo = spec.scenes.iter().position(|s| s.name == "demo").unwrap();
        let mut w = World::power_on(&spec);
        // The machine is elsewhere: the entry puts it in the scene's state.
        w.machines[0].state = 1;
        let how = crate::translate::place_scene(&spec, &mut w, &entry(), &ram(0xC452, 2)).unwrap();
        assert!(how.contains("step 1"), "{how}");
        assert_eq!(w.machines[0].state, 0);
        assert_eq!((w.scenes[demo].step, w.scenes[demo].wait), (1, 3));
        // Two frames of the wait are left: the write after the call's
        // scene comes as it would have.
        let mut cs = Vec::new();
        for _ in 0..8 {
            step(&spec, &mut w, 0);
            cs.push(counter(&spec, &w, "c"));
        }
        assert_eq!(cs, vec![0, 0, 0, 0, 0, 0, 2, 2]);
        // An address no wait cites leaves the scene as it was.
        let mut w = World::power_on(&spec);
        let how = crate::translate::place_scene(&spec, &mut w, &entry(), &ram(0xD000, 0)).unwrap();
        assert!(how.contains("no wait"), "{how}");
        assert_eq!(w.scenes[demo].phase, 0);
    }

    #[test]
    fn a_start_mid_call_loads_its_stack() {
        let spec = waits();
        let demo = spec.scenes.iter().position(|s| s.name == "demo").unwrap();
        let sub = spec.scenes.iter().position(|s| s.name == "sub").unwrap();
        let mut w = World::power_on(&spec);
        crate::translate::place_scene(&spec, &mut w, &entry(), &ram(0xC480, 1)).unwrap();
        assert_eq!(w.scenes[demo].calls, vec![(sub as u32, 3)]);
        assert_eq!((w.scenes[demo].step, w.scenes[demo].wait), (0, 1));
        let mut cs = Vec::new();
        for _ in 0..4 {
            step(&spec, &mut w, 0);
            cs.push(counter(&spec, &w, "c"));
        }
        // A frame of the callee's wait left, its end, its write, and the
        // caller goes on with its own.
        assert_eq!(cs, vec![0, 0, 2, 2]);
        let pigeon = kind_named(&spec, "pigeon", 0);
        assert_eq!(w.bodies[alive(&w, pigeon)[0]].x.floor(), 77);
    }

    #[test]
    fn scene_reads_rows_slot_flat() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"c\", from = {{ table = \"perches\", row = 5 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"d\", from = {{ table = \"perches\", row_from = {{ counter = \"c\", plus = [{{ value = -59 }}] }} }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ counter = \"k\", from = {{ table = \"perches\", row = 8 }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        // Byte 5 is the second row's byte 1; byte 66 - 59 = 7 its last;
        // past the end reads 0.
        assert_eq!(counter(&spec, &w, "c"), 66);
        assert_eq!(counter(&spec, &w, "d"), 8);
        assert_eq!(counter(&spec, &w, "k"), 0);
        // A table with no column that isn't a rows slot is refused.
        let text = MODEL.replace(
            "from = { table = \"demo_places.y\", row = 1 }",
            "from = { table = \"demo_places\", row = 1 }",
        );
        let m = gp_model::Model::parse(&text).unwrap();
        assert!(
            gp_model::scene::check(&m)
                .iter()
                .any(|(at, why)| at.ends_with(".table") && why.contains("rows slot")),
        );
    }

    /// A scene with no `while` state that plays while counter tests hold,
    /// counting its starts in `n` and its waited frames in `k`.
    fn on_counters(tests: &str) -> gp_sim::Spec {
        game(
            "",
            &format!(
                "[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{tests}]\n
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"n\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
wait = {{ frames = {{ value = 500 }}, each = [{{ counter = \"k\", add = {{ value = 1 }} }}] }}
"
            ),
        )
    }

    fn put(spec: &gp_sim::Spec, w: &mut World, name: &str, v: i64) {
        let i = spec.counters.iter().position(|c| c.name == name).unwrap();
        w.counters[i] = v;
    }

    #[test]
    fn scene_while_counters_starts_keeps_place_and_stops() {
        let spec = on_counters("{ counter = \"c\", equals = { value = 2 } }");
        assert!(!spec.scenes[0].callable());
        let mut w = World::power_on(&spec);
        let mut seen = Vec::new();
        for frame in 1..=9 {
            match frame {
                3 | 8 => put(&spec, &mut w, "c", 2),
                6 => put(&spec, &mut w, "c", 0),
                _ => {}
            }
            step(&spec, &mut w, 0);
            seen.push((counter(&spec, &w, "n"), counter(&spec, &w, "k")));
        }
        // Off for two frames; it starts on frame 3 and waits on through
        // frame 5; the test fails on frame 6 and holds again on frame 8,
        // and the scene starts again from its first step.
        assert_eq!(
            seen,
            vec![
                (0, 0),
                (0, 0),
                (1, 1),
                (1, 2),
                (1, 3),
                (1, 3),
                (1, 3),
                (2, 4),
                (2, 5)
            ]
        );
    }

    #[test]
    fn scene_while_counters_tests() {
        // Each test, with the values of `c` it holds for and those it
        // doesn't.
        let cases: &[(&str, &[i64], &[i64])] = &[
            ("{ counter = \"c\", equals = { value = 2 } }", &[2], &[0, 3]),
            (
                "{ counter = \"c\", not_equals = { value = 2 } }",
                &[0, 3],
                &[2],
            ),
            (
                "{ counter = \"c\", below = { value = 2 } }",
                &[0, 1],
                &[2, 9],
            ),
            (
                "{ counter = \"c\", at_least = { value = 2 } }",
                &[2, 9],
                &[0, 1],
            ),
            (
                "{ counter = \"c\", bits = 4, not_equals = { value = 0 } }",
                &[4, 5, 12],
                &[0, 3, 8],
            ),
            (
                "{ counter = \"c\", bits = 4, equals = { value = 0 } }",
                &[0, 3, 8],
                &[4, 5, 12],
            ),
            (
                "{ counter = \"c\", at_least = { value = 1 } }, { counter = \"c\", below = { value = 8 } }, { counter = \"c\", bits = 1, equals = { value = 0 } }",
                &[2, 4, 6],
                &[0, 1, 3, 8, 10],
            ),
            (
                "{ counter = \"c\", equals = { counter = \"d\", plus = [{ value = 1 }] } }",
                &[1],
                &[0, 2],
            ),
        ];
        for (tests, on, off) in cases {
            let spec = on_counters(tests);
            for (v, want) in on
                .iter()
                .map(|v| (*v, true))
                .chain(off.iter().map(|v| (*v, false)))
            {
                let mut w = World::power_on(&spec);
                put(&spec, &mut w, "c", v);
                step(&spec, &mut w, 0);
                assert_eq!(w.scenes[0].phase != 0, want, "{tests} with c = {v}");
            }
        }
        // `gp scene check` plays a scene on counters alone: the tests are
        // made to hold where a number can.
        for (tests, _, _) in &cases[..7] {
            let spec = on_counters(tests);
            let mut w = World::power_on(&spec);
            let got = gp_sim::scenes::timeline(&spec, &mut w, 0, 5);
            assert_eq!(got, vec![Some(0), Some(0)], "{tests}");
        }
    }

    #[test]
    fn scene_while_counters_with_a_state() {
        let spec = game(
            "",
            &format!(
                "{HEAD}while_counters = [{{ counter = \"c\", at_least = {{ value = 1 }} }}]\n
[[scenes.demo.steps]]
pc = \"$C400\"
wait = {{ frames = {{ value = 500 }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        assert_eq!(w.scenes[0].phase, 0, "the counter test fails");
        put(&spec, &mut w, "c", 1);
        step(&spec, &mut w, 0);
        assert_eq!(w.scenes[0].phase, 1, "both hold");
        w.machines[0].state = 1;
        step(&spec, &mut w, 0);
        assert_eq!(w.scenes[0].phase, 0, "the state is left");
    }

    #[test]
    fn scene_while_counters_misuse_is_refused() {
        let text = |tests: &str| {
            let i = MODEL.find("[scenes.demo]").unwrap();
            format!(
                "{}\n[counters.c]\n\n[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{tests}]\n\n[scenes.demo.actors.cat]\nentity = \"cat\"\n\n[[scenes.demo.steps]]\npc = \"$C400\"\nwait = {{ frames = {{ value = 5 }} }}\n",
                &MODEL[..i]
            )
        };
        let problems = |tests: &str| {
            let m = gp_model::Model::parse(&text(tests)).unwrap();
            gp_model::scene::check(&m)
        };
        // A scene on counters may have actors of its own, as one in a
        // state does.
        assert_eq!(
            problems("{ counter = \"c\", equals = { value = 1 } }"),
            Vec::new()
        );
        for (tests, at, why) in [
            (
                "{ counter = \"ghost\", equals = { value = 1 } }",
                "scenes.demo.while_counters[0].counter",
                "no counter `ghost`",
            ),
            (
                "{ actor = \"cat\", field = \"x\", equals = { value = 1 } }",
                "scenes.demo.while_counters[0]",
                "reads a `counter`",
            ),
            (
                "{ counter = \"c\", equals = { actor = \"cat\", field = \"x\" } }",
                "scenes.demo.while_counters[0]",
                "not an actor's field",
            ),
            (
                "{ counter = \"c\" }",
                "scenes.demo.while_counters[0]",
                "one of `at_least`",
            ),
        ] {
            let got = problems(tests);
            assert!(
                got.iter().any(|(a, w)| a == at && w.contains(why)),
                "{tests}: {got:?}"
            );
        }
        // A scene on counters with an actor of its own isn't run at once:
        // a call to it is refused.
        let m = gp_model::Model::parse(&format!(
            "{}\n[scenes.caller]\nroutine = \"$C480\"\n\n[[scenes.caller.steps]]\npc = \"$C480\"\ncall = {{ scene = \"demo\" }}\n",
            text("{ counter = \"c\", equals = { value = 1 } }")
        ))
        .unwrap();
        assert!(
            gp_model::scene::check(&m)
                .iter()
                .any(|(a, w)| a.ends_with("call.scene") && w.contains("actors of its own")),
        );
    }

    #[test]
    fn scene_divide_quotient_and_remainder() {
        let spec = game(
            "",
            &format!(
                "{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"c\", from = {{ value = 47, div = {{ value = 10 }} }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"d\", from = {{ value = 47, rem = {{ value = 10 }} }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
set = {{ counter = \"k\", from = {{ value = 347, div = {{ value = 10 }}, rem = {{ counter = \"c\", plus = [{{ value = 6 }}] }}, plus = [{{ value = 100 }}] }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
set = {{ counter = \"n\", from = {{ value = 47, div = {{ counter = \"row_0\" }} }} }}

[[scenes.demo.steps]]
pc = \"$C408\"
set = {{ counter = \"row_1\", from = {{ value = 47, rem = {{ value = 0 }} }} }}
"
            ),
        );
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        assert_eq!(counter(&spec, &w, "c"), 4);
        assert_eq!(counter(&spec, &w, "d"), 7);
        // 347 / 10 = 34, then 34 % (4 + 6) = 4, then 100 more.
        assert_eq!(counter(&spec, &w, "k"), 104);
        // A divisor of 0 gives 0, for the quotient and the remainder.
        assert_eq!(counter(&spec, &w, "n"), 0);
        assert_eq!(counter(&spec, &w, "row_1"), 0);
        // A divisor that isn't a value is refused by its path.
        let m = gp_model::Model::parse(&MODEL.replace(
            "from = { value = 50 }",
            "from = { value = 50, div = { value = 2, imm = \"$C401\" } }",
        ))
        .unwrap();
        assert!(
            gp_model::scene::check(&m)
                .iter()
                .any(|(a, _)| a.ends_with("from.div")),
        );
    }

    /// A hook on the level's pigeon that keeps what `cx.scene` says each
    /// frame.
    struct Reader(std::sync::Mutex<Vec<Option<gp_sim::scenes::SceneState>>>);

    impl gp_sim::Ext for Reader {
        fn step(&self, cx: &mut gp_sim::ExtCx<'_>) {
            let mut seen = self.0.lock().unwrap();
            seen.push(cx.scene("demo"));
            assert_eq!(cx.scene("nothing"), None);
        }
    }

    #[test]
    fn a_hook_reads_where_a_scene_is() {
        use gp_sim::scenes::SceneState::{At, Done, Off};
        let mut spec = game(
            "",
            &format!(
                "[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{{ counter = \"c\", equals = {{ value = 1 }} }}]\n
[[scenes.demo.steps]]
pc = \"$C400\"
wait = {{ frames = {{ value = 2 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
call = {{ scene = \"sub\" }}
{SUB}"
            ),
        );
        let pigeon = kind_named(&spec, "pigeon", 0);
        spec.kinds[pigeon].ext = Some("reader".into());
        let reader = std::sync::Arc::new(Reader(Default::default()));
        struct Shared(std::sync::Arc<Reader>);
        impl gp_sim::Ext for Shared {
            fn step(&self, cx: &mut gp_sim::ExtCx<'_>) {
                self.0.step(cx);
            }
        }
        let mut exts = gp_sim::Exts::new();
        exts.insert("reader".into(), Box::new(Shared(reader.clone())));
        let sub = spec.scenes.iter().position(|s| s.name == "sub").unwrap();
        let mut w = World::power_on(&spec);
        for frame in 1..=9 {
            if frame == 2 {
                put(&spec, &mut w, "c", 1);
            }
            if frame == 9 {
                put(&spec, &mut w, "c", 0);
            }
            gp_sim::step_with_ext(&spec, &mut w, 0, &exts);
        }
        let seen = reader.0.lock().unwrap().clone();
        // The hook runs before the scenes: each frame it reads where the
        // scene ended the frame before. The wait of 2 ends on frame 4, the
        // call step runs on frame 5, and the called wait holds from there.
        let at = |step, frames, called| {
            Some(At {
                step,
                frames,
                called,
            })
        };
        assert_eq!(
            seen,
            vec![
                Some(Off),
                Some(Off),
                at(0, 1, None),
                at(0, 2, None),
                at(1, 0, None),
                at(1, 1, Some((sub, 0))),
                at(1, 2, Some((sub, 0))),
                at(1, 0, Some((sub, 1))),
                Some(Done),
            ]
        );
        // The test fails on frame 9: the scene is off again.
        assert_eq!(gp_sim::scenes::SceneState::of(&w.scenes[0]), Off);
    }

    /// Two pigeons with one hook: the one at x 10 steps the scene on
    /// counters in its own turn when `step` says so, and the one at x 30,
    /// later in the same system, keeps what counter `k` reads.
    struct Stepper {
        step: bool,
        k: usize,
        seen: std::sync::Mutex<Vec<i64>>,
    }

    impl gp_sim::Ext for Stepper {
        fn step(&self, cx: &mut gp_sim::ExtCx<'_>) {
            match cx.me.x.floor() {
                10 if self.step => {
                    assert!(cx.step_scene("demo"));
                    assert!(!cx.step_scene("nothing"));
                }
                30 => self.seen.lock().unwrap().push(cx.world.counters[self.k]),
                _ => {}
            }
        }
    }

    /// The scene on counters played for 3 frames with the hook, from
    /// frame 1 with `c` at 2. Gives what the later pigeon read each frame,
    /// and `n` and `k` at the end.
    fn stepped(step: bool, scenes_first: bool) -> (Vec<i64>, i64, i64) {
        let text = "\n[[levels.one.spawn]]\nentity = \"pigeon\"\nx = 30\ny = 20\n";
        let mut spec = {
            let i = MODEL.find("[rules.game]").unwrap();
            let body = format!(
                "{}\n[[levels.one.spawn]]\nentity = \"pigeon\"\nx = 10\ny = 20\n{text}\n[counters.c]\n[counters.k]\n[counters.n]\n\n[rules.game]\ninitial = \"demo\"\n\n[rules.game.states.demo]\n\n[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{{ counter = \"c\", equals = {{ value = 2 }} }}]\n
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"n\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
wait = {{ frames = {{ value = 500 }}, each = [{{ counter = \"k\", add = {{ value = 1 }} }}] }}
",
                MODEL[..i].replace("events = [\"demo.over\"]\n", "")
            );
            let m = gp_model::Model::parse(&body).unwrap();
            crate::compile::compile(&m, &lifted()).unwrap()
        };
        if scenes_first {
            let at = |spec: &gp_sim::Spec, s| spec.order.iter().position(|x| *x == s).unwrap();
            let scenes = spec.order.remove(at(&spec, gp_sim::spec::System::Scenes));
            let enemies = at(&spec, gp_sim::spec::System::Enemies);
            spec.order.insert(enemies, scenes);
        }
        let pigeon = kind_named(&spec, "pigeon", 0);
        spec.kinds[pigeon].ext = Some("stepper".into());
        let k = spec.counters.iter().position(|c| c.name == "k").unwrap();
        let hook = std::sync::Arc::new(Stepper {
            step,
            k,
            seen: Default::default(),
        });
        struct Shared(std::sync::Arc<Stepper>);
        impl gp_sim::Ext for Shared {
            fn step(&self, cx: &mut gp_sim::ExtCx<'_>) {
                self.0.step(cx);
            }
        }
        let mut exts = gp_sim::Exts::new();
        exts.insert("stepper".into(), Box::new(Shared(hook.clone())));
        let mut w = World::power_on(&spec);
        put(&spec, &mut w, "c", 2);
        for _ in 0..3 {
            gp_sim::step_with_ext(&spec, &mut w, 0, &exts);
        }
        assert_eq!(
            (w.scenes[0].phase, w.scenes[0].step, w.scenes[0].wait),
            (1, 1, 3)
        );
        let seen = hook.seen.lock().unwrap().clone();
        (seen, counter(&spec, &w, "n"), counter(&spec, &w, "k"))
    }

    #[test]
    fn a_hook_steps_a_scene_in_its_own_turn() {
        // Without the call the scene steps in its own turn, after the
        // pigeons: the later one reads the frame before's count.
        assert_eq!(stepped(false, false), (vec![0, 1, 2], 1, 3));
        // With it the scene steps in the first pigeon's turn: the later one
        // reads this frame's count. The scenes system passes it over, so it
        // still steps once a frame and keeps its place.
        assert_eq!(stepped(true, false), (vec![1, 2, 3], 1, 3));
        // A hook that asks after the system has stepped the scene changes
        // nothing.
        assert_eq!(stepped(true, true), (vec![1, 2, 3], 1, 3));
        assert_eq!(stepped(false, true), (vec![1, 2, 3], 1, 3));
    }

    /// A scene on counters that a rule's `run:` action and another scene's
    /// `call` run at once, with a bound actor: it counts its runs from the
    /// first step in `n`, and its waited frames in `k`.
    fn shown(rules: &str, more: &str) -> gp_sim::Spec {
        game(
            rules,
            &format!(
                "[scenes.show]\nroutine = \"$C4C0\"\nwhile_counters = [{{ counter = \"c\", equals = {{ value = 2 }} }}]\n
[scenes.show.actors.bird]
entity = \"pigeon\"
bind = {{}}

[[scenes.show.steps]]
pc = \"$C4C0\"
set = {{ counter = \"n\", add = {{ value = 1 }} }}

[[scenes.show.steps]]
pc = \"$C4C2\"
set = {{ actor = \"bird\", field = \"x\", from = {{ value = 60 }} }}

[[scenes.show.steps]]
pc = \"$C4C4\"
wait = {{ frames = {{ value = 500 }}, each = [{{ counter = \"k\", add = {{ value = 1 }} }}] }}
{more}"
            ),
        )
    }

    #[test]
    fn a_scene_on_counters_runs_at_once_and_keeps_its_place() {
        let spec = shown(
            "\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\ndo = [\"run:show\"]\n",
            "",
        );
        let show = spec.scenes.iter().position(|s| s.name == "show").unwrap();
        assert!(!spec.scenes[show].callable());
        let pigeon = kind_named(&spec, "pigeon", 0);
        // Its tests fail: the run plays from step 0 to its wait and the
        // scene is still off.
        let mut w = World::power_on(&spec);
        step(&spec, &mut w, 0);
        step(&spec, &mut w, 0);
        assert_eq!((counter(&spec, &w, "n"), counter(&spec, &w, "k")), (1, 0));
        assert_eq!(w.bodies[alive(&w, pigeon)[0]].x.floor(), 60);
        assert_eq!(w.scenes[show], gp_sim::scenes::SceneRun::default());
        // Its tests hold: it plays on frame 1 and keeps its place; the run
        // on frame 2 plays from step 0 again and leaves that place alone.
        let mut w = World::power_on(&spec);
        put(&spec, &mut w, "c", 2);
        step(&spec, &mut w, 0);
        step(&spec, &mut w, 0);
        assert_eq!((counter(&spec, &w, "n"), counter(&spec, &w, "k")), (2, 2));
        assert_eq!((w.scenes[show].step, w.scenes[show].wait), (2, 2));
    }

    #[test]
    fn a_call_runs_a_scene_on_counters() {
        let spec = shown(
            "",
            &format!(
                "\n{HEAD}
[[scenes.demo.steps]]
pc = \"$C400\"
call = {{ scene = \"show\" }}

[[scenes.demo.steps]]
pc = \"$C402\"
set = {{ counter = \"d\", from = {{ value = 1 }} }}
"
            ),
        );
        let show = spec.scenes.iter().position(|s| s.name == "show").unwrap();
        let demo = spec.scenes.iter().position(|s| s.name == "demo").unwrap();
        let mut w = World::power_on(&spec);
        for _ in 0..3 {
            step(&spec, &mut w, 0);
        }
        // The call counts the called wait as the caller's own; the called
        // scene's own place is untouched.
        assert_eq!(w.scenes[demo].calls, vec![(show as u32, 1)]);
        assert_eq!((counter(&spec, &w, "n"), counter(&spec, &w, "k")), (1, 3));
        assert_eq!(counter(&spec, &w, "d"), 0);
        assert_eq!(w.scenes[show], gp_sim::scenes::SceneRun::default());
    }

    #[test]
    fn a_scene_in_a_state_or_with_own_actors_is_not_run_at_once() {
        let text = |scene: &str| {
            let i = MODEL.find("[rules.game]").unwrap();
            format!(
                "{}\n[counters.c]\n\n[rules.game]\ninitial = \"demo\"\n\n[[rules.game.states.demo.transition]]\nafter = 2\nto = \"over\"\ndo = [\"run:show\"]\n\n[rules.game.states.over]\n\n{scene}\n[[scenes.show.steps]]\npc = \"$C4C0\"\nwait = {{ frames = {{ value = 5 }} }}\n",
                &MODEL[..i]
            )
        };
        for (scene, why) in [
            (
                "[scenes.show]\nroutine = \"$C4C0\"\nwhile = \"game.demo\"\n",
                "plays in a rule state",
            ),
            (
                "[scenes.show]\nroutine = \"$C4C0\"\nwhile_counters = [{ counter = \"c\", equals = { value = 1 } }]\n\n[scenes.show.actors.cat]\nentity = \"cat\"\n",
                "actors of its own",
            ),
        ] {
            let m = gp_model::Model::parse(&text(scene)).unwrap();
            let got: Vec<_> = gp_model::validate::validate(&m)
                .into_iter()
                .map(|p| (p.path, p.message))
                .collect();
            assert!(
                got.iter()
                    .any(|(at, m)| at.ends_with(".do") && m.contains(why)),
                "{scene}: {got:?}"
            );
            let e = crate::compile::compile(&m, &lifted()).unwrap_err();
            assert!(e.contains("to run at once"), "{e}");
        }
    }

    /// A scene on counters with two labelled steps, which a start enters
    /// by counter `d`: at `late` when it is 2, else at `early`.
    fn entering(enter: &str) -> gp_sim::Spec {
        game(
            "",
            &format!(
                "[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{{ counter = \"c\", equals = {{ value = 1 }} }}]\nenter = [{enter}]\n
[[scenes.demo.steps]]
pc = \"$C400\"
set = {{ counter = \"n\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C402\"
label = \"early\"
wait = {{ frames = {{ value = 2 }} }}

[[scenes.demo.steps]]
pc = \"$C404\"
label = \"late\"
set = {{ counter = \"k\", add = {{ value = 1 }} }}

[[scenes.demo.steps]]
pc = \"$C406\"
wait = {{ frames = {{ value = 500 }} }}
"
            ),
        )
    }

    const WAYS: &str = "{ when = [{ counter = \"d\", equals = { value = 2 } }], at = \"late\" }, { at = \"early\" }";

    fn by_counters() -> crate::mapping::SceneAt {
        crate::mapping::SceneAt {
            name: "demo".into(),
            place: Vec::new(),
            wait: Vec::new(),
            note: None,
        }
    }

    #[test]
    fn a_start_enters_a_scene_by_its_counters() {
        let spec = entering(WAYS);
        let none = |a: u16| Err(format!("no RAM read at {a:#x}"));
        let mut seen = Vec::new();
        for d in [2, 0] {
            let mut w = World::power_on(&spec);
            put(&spec, &mut w, "c", 1);
            put(&spec, &mut w, "d", d);
            let how = crate::translate::place_scene(&spec, &mut w, &by_counters(), &none).unwrap();
            assert!(how.contains("entered at step"), "{how}");
            let at = (w.scenes[0].phase, w.scenes[0].step, w.scenes[0].wait);
            let mut ks = Vec::new();
            for _ in 0..4 {
                step(&spec, &mut w, 0);
                ks.push((counter(&spec, &w, "n"), counter(&spec, &w, "k")));
            }
            seen.push((at, ks));
        }
        // With `d` at 2 it is at `late`, whose write comes on the first
        // frame; else at `early`, whose wait of 2 ends on the third frame
        // and the write after it on the fourth. Neither runs step 0.
        assert_eq!(
            seen,
            vec![
                ((1, 2, 0), vec![(0, 1), (0, 1), (0, 1), (0, 1)]),
                ((1, 1, 0), vec![(0, 0), (0, 0), (0, 0), (0, 1)]),
            ]
        );
        // No way holds: the scene is left as it was.
        let spec =
            entering("{ when = [{ counter = \"d\", equals = { value = 2 } }], at = \"late\" }");
        let mut w = World::power_on(&spec);
        let how = crate::translate::place_scene(&spec, &mut w, &by_counters(), &none).unwrap();
        assert!(how.contains("no `enter` way"), "{how}");
        assert_eq!(w.scenes[0].phase, 0);
        // A scene with no `enter` needs the mapping's `place`.
        let spec = on_counters("{ counter = \"c\", equals = { value = 1 } }");
        let mut w = World::power_on(&spec);
        let e = crate::translate::place_scene(&spec, &mut w, &by_counters(), &none).unwrap_err();
        assert!(e.contains("no `enter`"), "{e}");
    }

    #[test]
    fn an_enter_misused_is_refused() {
        let problems = |scene: &str| {
            let i = MODEL.find("[scenes.demo]").unwrap();
            let m = gp_model::Model::parse(&format!(
                "{}\n[counters.c]\n\n{scene}\n[scenes.demo.actors.cat]\nentity = \"cat\"\n\n[[scenes.demo.steps]]\npc = \"$C400\"\nlabel = \"top\"\nwait = {{ frames = {{ value = 5 }} }}\n",
                &MODEL[..i]
            ))
            .unwrap();
            gp_model::scene::check(&m)
        };
        let on = "[scenes.demo]\nroutine = \"$C400\"\nwhile_counters = [{ counter = \"c\", equals = { value = 1 } }]\n";
        assert_eq!(
            problems(&format!("{on}enter = [{{ at = \"top\" }}]\n")),
            Vec::new()
        );
        for (scene, at, why) in [
            (
                format!("{on}enter = [{{ at = \"middle\" }}]\n"),
                "scenes.demo.enter[0].at",
                "no step labelled `middle`",
            ),
            (
                format!(
                    "{on}enter = [{{ when = [{{ actor = \"cat\", field = \"x\", equals = {{ value = 1 }} }}], at = \"top\" }}]\n"
                ),
                "scenes.demo.enter[0].when[0]",
                "an `enter` test reads a `counter`",
            ),
            (
                format!(
                    "{on}enter = [{{ when = [{{ counter = \"ghost\", equals = {{ value = 1 }} }}], at = \"top\" }}]\n"
                ),
                "scenes.demo.enter[0].when[0].counter",
                "no counter `ghost`",
            ),
            (
                "[scenes.demo]\nroutine = \"$C400\"\nenter = [{ at = \"top\" }]\n".to_owned(),
                "scenes.demo.enter",
                "keeps no place",
            ),
        ] {
            let got = problems(&scene);
            assert!(
                got.iter().any(|(a, w)| a == at && w.contains(why)),
                "{scene}: {got:?}"
            );
        }
        // A mapping's entry with no `place` gives no `wait`.
        let e = crate::mapping::Mapping::parse(
            "schema = 1\nmodel = \"rooftop\"\nsource = \"rooftop\"\nalign = \"polled\"\n\n[[field]]\npath = \"counters.c\"\nram = [0x40]\n\n[[scenes]]\nname = \"demo\"\nwait = [0x42]\n",
        )
        .unwrap_err();
        assert!(e.contains("with no `place`"), "{e}");
    }
}
