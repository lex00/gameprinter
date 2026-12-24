//! Compiles an object table worked in slot order (`gp_model::objects`,
//! `gp_sim::objects`): an entity's slot order and byte move, a
//! transition's reach, bound, frames from a field, count and spawn, and a
//! counter that counts bodies.

use gp_model::Model;
use gp_model::model::{Entity, Transition};
use gp_model::objects as mo;
use gp_sim::objects::{AfterField, ByteMove, Order, Parts, Past, Reach, Spawn, Speed, Trigger};
use gp_sim::scenes::Field;

use super::{Resolve, table_column};
use crate::lifted::Lifted;

fn field(at: &str, name: &str) -> Result<Field, String> {
    Field::from_name(name).ok_or(format!("{at}: `{name}` isn't a field of a body"))
}

/// An entity's (or one of its states') slot order and byte move.
pub(super) fn parts(at: &str, e: &Entity, counter_of: Resolve<'_, usize>) -> Result<Parts, String> {
    let order = e
        .core
        .slot_order
        .as_ref()
        .map(|o| {
            Ok::<_, String>(Order {
                field: field(&format!("{at}.slot_order.field"), &o.field)?,
                empty: o.empty,
            })
        })
        .transpose()?;
    let byte_move = match &e.core.byte_move {
        None => None,
        Some(b) => {
            let bat = format!("{at}.byte_move");
            let speed = match (&b.speed.counter, &b.speed.field, b.speed.value) {
                (Some(c), None, None) => Speed::Counter(counter_of(&format!("{bat}.speed"), c)?),
                (None, Some(f), None) => Speed::Field(field(&format!("{bat}.speed"), f)?),
                (None, None, Some(v)) => Speed::Value(v),
                _ => {
                    return Err(format!(
                        "{bat}.speed: one of `counter`, `field` and `value`"
                    ));
                }
            };
            Some(ByteMove {
                speed,
                add: b.add,
                fraction: field(&format!("{bat}.fraction"), &b.fraction)?,
                percent: b.percent.unwrap_or(100),
            })
        }
    };
    Ok(Parts {
        order,
        byte_move,
        words: false,
    })
}

/// A transition's object table parts, in an entity's machine (`entity`
/// true) or a game's, which has none.
pub(super) fn trigger(
    tat: &str,
    model: &Model,
    assets: &Lifted,
    t: &Transition,
    entity: bool,
    kind_of: Resolve<'_, usize>,
) -> Result<Option<Box<Trigger>>, String> {
    let af = t.after_from.as_ref().filter(|a| a.field.is_some());
    let any = t.reach.is_some()
        || t.past.is_some()
        || t.count_down.is_some()
        || t.spawn.is_some()
        || af.is_some();
    if !any {
        return Ok(None);
    }
    if !entity {
        return Err(format!(
            "{tat}: `reach`, `past`, `count_down`, `spawn` and `after_from.field` belong to an entity's machine"
        ));
    }
    let reach = match &t.reach {
        None => None,
        Some(r) => {
            let rat = format!("{tat}.reach");
            let other = kind_of(&format!("{rat}.other"), &r.other)?;
            let names: Vec<&String> = model
                .entities
                .get(&r.other)
                .and_then(|e| e.core.machine.as_ref())
                .map(|m| m.states.keys().collect())
                .unwrap_or_default();
            let state = |key: &str, s: &str| {
                names
                    .iter()
                    .position(|n| *n == s)
                    .ok_or(format!("{rat}.{key}: `{}` has no state `{s}`", r.other))
            };
            if r.within.is_some() == r.ahead.is_some() {
                return Err(format!("{rat}: one of `within` and `ahead`"));
            }
            Some(Reach {
                other,
                within: r.within,
                ahead: r.ahead.as_ref().map(|a| (a.below, a.plus)),
                states: r
                    .states
                    .iter()
                    .map(|s| state("states", s))
                    .collect::<Result<_, _>>()?,
                same: r
                    .same
                    .iter()
                    .map(|s| {
                        Ok::<_, String>((
                            field(&format!("{rat}.same"), &s.field)?,
                            s.bits.unwrap_or(-1),
                        ))
                    })
                    .collect::<Result<_, _>>()?,
                remove: r.remove,
                other_to: r
                    .other_to
                    .as_deref()
                    .map(|s| state("other_to", s))
                    .transpose()?,
            })
        }
    };
    let past = match &t.past {
        None => None,
        Some(p) => {
            let pat = format!("{tat}.past");
            let column = |key: &str, c: &Option<String>| -> Result<Option<Vec<i64>>, String> {
                match c {
                    None => Ok(None),
                    Some(c) => {
                        let map = assets.map()?;
                        table_column(&format!("{pat}.{key}"), model, assets, &map, c).map(Some)
                    }
                }
            };
            Some(Past {
                right: column("right", &p.right)?,
                left: column("left", &p.left)?,
                row: field(&format!("{pat}.row"), &p.row)?,
                margin: p
                    .margin
                    .as_deref()
                    .map(|m| field(&format!("{pat}.margin"), m))
                    .transpose()?,
            })
        }
    };
    let after = match af {
        None => None,
        Some(a) => {
            let fat = format!("{tat}.after_from");
            let f = field(
                &format!("{fat}.field"),
                a.field.as_deref().unwrap_or_default(),
            )?;
            let of = match (&a.of, &a.by) {
                (None, None) => None,
                (Some(of), Some(by)) => Some((
                    kind_of(&format!("{fat}.of"), of)?,
                    field(&format!("{fat}.by"), by)?,
                )),
                _ => return Err(format!("{fat}: `of` and `by` go together")),
            };
            Some(AfterField { field: f, of })
        }
    };
    let spawn = t
        .spawn
        .as_ref()
        .map(|s| slot_spawn(&format!("{tat}.spawn"), s, kind_of))
        .transpose()?;
    Ok(Some(Box::new(Trigger {
        reach,
        past,
        after,
        count_down: t
            .count_down
            .as_deref()
            .map(|f| field(&format!("{tat}.count_down"), f))
            .transpose()?,
        spawn,
        set_where: Vec::new(),
    })))
}

/// A spawn into the first free slot.
pub(super) fn slot_spawn(
    at: &str,
    s: &mo::SlotSpawn,
    kind_of: Resolve<'_, usize>,
) -> Result<Spawn, String> {
    if s.slots == 0 {
        return Err(format!("{at}.slots: at least one slot"));
    }
    Ok(Spawn {
        kind: kind_of(&format!("{at}.entity"), &s.entity)?,
        slots: s.slots,
        field: field(&format!("{at}.field"), &s.field)?,
        at: s.at,
    })
}
