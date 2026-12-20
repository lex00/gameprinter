//! Compiles what an arcade board's picture plays (`gp_sim::board`): a
//! board sprite's clips and its extra sprites' keys, the pools of sprite
//! entries, the groups, the screen a counter picks and the colour cycles
//! that are played. Every name becomes an index and every byte of a table
//! or of the code is read from the lift here.

use std::collections::BTreeMap;

use gp_assets::map::{Asset, AssetMap};
use gp_model::Model;
use gp_model::model as mm;
use gp_sim::board::{
    Anchor, Board, ByteOf, ByteTest, Clip, ClipClock, Cond, Cycle, Extra, Frame, Group, KindBoard,
    Offset, Op, Pool, Repeat, ScreenBy, Source, Turn,
};
use gp_sim::spec::Guard;

use crate::lifted::Lifted;

/// The lift's tables, read once each.
struct Tables<'a> {
    model: &'a Model,
    assets: &'a Lifted,
    map: Option<AssetMap>,
    rows: BTreeMap<String, Vec<Vec<i64>>>,
}

impl Tables<'_> {
    fn map(&mut self) -> Result<&AssetMap, String> {
        if self.map.is_none() {
            self.map = Some(self.assets.map()?);
        }
        Ok(self.map.as_ref().expect("just set"))
    }

    fn rows(&mut self, at: &str, slot: &str) -> Result<&Vec<Vec<i64>>, String> {
        if !self.rows.contains_key(slot) {
            let (model, assets) = (self.model, self.assets);
            let map = self.map()?;
            let rows = super::slot_rows(at, model, assets, map, slot)?;
            self.rows.insert(slot.to_owned(), rows);
        }
        Ok(&self.rows[slot])
    }

    /// A rows slot's address and its row's width.
    fn placed(&mut self, at: &str, slot: &str) -> Result<(u32, u32), String> {
        let model = self.model;
        let map = self.map()?;
        match super::slot_asset(model, map, at, slot)? {
            Asset::ByteRows(r) => Ok((r.offset, r.width.max(1))),
            _ => Err(format!("{at}: slot `{slot}` isn't a table of byte rows")),
        }
    }

    /// The address each row of `w` holds, low byte first.
    fn words(&mut self, at: &str, w: &mm::RowWord) -> Result<Vec<u32>, String> {
        let c = w.column as usize;
        self.rows(at, &w.slot)?
            .iter()
            .enumerate()
            .map(|(r, row)| match (row.get(c), row.get(c + 1)) {
                (Some(lo), Some(hi)) => Ok((*lo as u32 & 0xff) | ((*hi as u32 & 0xff) << 8)),
                _ => Err(format!(
                    "{at}: row {r} of `{}` has no two bytes at {c}",
                    w.slot
                )),
            })
            .collect()
    }

    /// A byte source, and (feature `sprite.board.arithmetic`) its steps.
    fn source(&mut self, at: &str, s: &mm::BoardSource) -> Result<Source, String> {
        let base = self.place(at, s)?;
        let mut steps = Vec::new();
        for (k, o) in s.ops() {
            let op = match k {
                "times" => Op::Times,
                "plus" => Op::Plus,
                "minus" => Op::Minus,
                "and" => Op::And,
                "or" => Op::Or,
                _ => Op::Xor,
            };
            let v = match o {
                mm::BoardOperand::Number(n) => Source::Number(*n),
                mm::BoardOperand::From(f) => self.source(&format!("{at}.{k}"), f)?,
            };
            steps.push((op, v));
        }
        Ok(if steps.is_empty() {
            base
        } else {
            Source::Calc(Box::new(base), steps)
        })
    }

    /// Where a byte source reads its byte, before its arithmetic.
    fn place(&mut self, at: &str, s: &mm::BoardSource) -> Result<Source, String> {
        if let Some(n) = s.number {
            return Ok(Source::Const(n as u8));
        }
        let n = Names { model: self.model };
        if s.word.is_some() || s.counter.is_some() {
            return Ok(Source::Byte(n.byte_of(
                at,
                s.word,
                s.byte,
                s.entity.as_deref(),
                s.counter.as_deref(),
            )?));
        }
        if let Some(i) = &s.imm {
            let (model, assets) = (self.model, self.assets);
            let map = self.map()?;
            let v = super::scene::imm(model, assets, map, at, &s.code, i)?;
            return Ok(Source::Const(v as u8));
        }
        let slot = s.slot.as_deref().ok_or(format!(
            "{at}: one of `number`, `word`, `slot`, `imm` and `counter`"
        ))?;
        self.table(at, slot, s.row, s.column, s.row_from.as_deref())
    }

    /// A byte of a `rows` slot, at `row` plus what `row_from` reads.
    fn table(
        &mut self,
        at: &str,
        slot: &str,
        row: u32,
        column: u32,
        row_from: Option<&mm::BoardSource>,
    ) -> Result<Source, String> {
        let c = column as usize;
        let column = self
            .rows(at, slot)?
            .iter()
            .map(|r| r.get(c).map_or(0, |v| *v as u8))
            .collect();
        Ok(Source::Table {
            column,
            row: row as usize,
            row_from: row_from
                .map(|b| self.source(&format!("{at}.row_from"), b).map(Box::new))
                .transpose()?,
        })
    }

    fn cond(&mut self, at: &str, entity: &str, w: &mm::BoardWhen) -> Result<Cond, String> {
        let n = Names { model: self.model };
        let mut rules = Vec::new();
        for (machine, names) in &w.rules {
            let mi = self
                .model
                .rules
                .keys()
                .position(|k| k == machine)
                .ok_or(format!("{at}.rules: no rule machine `{machine}`"))?;
            let states = &n.model.rules[machine].states;
            let of = names
                .iter()
                .map(|n| {
                    states
                        .keys()
                        .position(|k| k == n)
                        .ok_or(format!("{at}.rules.{machine}: no state `{n}`"))
                })
                .collect::<Result<_, _>>()?;
            rules.push((mi, of));
        }
        Ok(Cond {
            rules,
            states: n.states(&format!("{at}.states"), entity, &w.states)?,
            bytes: w
                .bytes
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let bat = format!("{at}.bytes[{i}]");
                    Ok(ByteTest {
                        of: match &b.slot {
                            // Feature `sprite.board.when_slot`.
                            Some(slot) => {
                                self.table(&bat, slot, b.row, b.column, b.row_from.as_deref())?
                            }
                            None => Source::Byte(n.byte_of(
                                &bat,
                                b.word,
                                b.byte,
                                b.entity.as_deref(),
                                b.counter.as_deref(),
                            )?),
                        },
                        mask: b.mask.map(|v| v as u8),
                        clear: b.clear.map(|v| v as u8),
                        at_least: b.at_least.map(|v| v as u8),
                        below: b.below.map(|v| v as u8),
                        equals: b.equals.map(|v| v as u8),
                    })
                })
                .collect::<Result<_, String>>()?,
            counters: n.guards(&format!("{at}.counters"), &w.counters)?,
        })
    }

    fn offset(&mut self, at: &str, o: &mm::BoardOffset) -> Result<Offset, String> {
        Ok(match o {
            mm::BoardOffset::Number(n) => Offset::Fixed(*n),
            mm::BoardOffset::From(s) => Offset::From(self.source(at, s)?),
        })
    }

    fn offsets(&mut self, at: &str, p: &[mm::BoardOffset; 2]) -> Result<[Offset; 2], String> {
        Ok([
            self.offset(&format!("{at}[0]"), &p[0])?,
            self.offset(&format!("{at}[1]"), &p[1])?,
        ])
    }
}

/// The names the board's tables resolve against.
struct Names<'a> {
    model: &'a Model,
}

impl Names<'_> {
    /// A byte of the drawn body's words, of a word of another entity's
    /// first live body, or of a counter's value.
    fn byte_of(
        &self,
        at: &str,
        word: Option<u32>,
        byte: u32,
        entity: Option<&str>,
        counter: Option<&str>,
    ) -> Result<ByteOf, String> {
        match (word, entity, counter) {
            (Some(w), None, None) => Ok(ByteOf::Own(w as usize, byte)),
            (Some(w), Some(e), None) => Ok(ByteOf::Body(
                self.kind(&format!("{at}.entity"), e)?,
                w as usize,
                byte,
            )),
            (None, None, Some(c)) => Ok(ByteOf::Counter(
                self.counter(&format!("{at}.counter"), c)?,
                byte,
            )),
            _ => Err(format!(
                "{at}: one of `word` (with `entity` or not) and `counter`"
            )),
        }
    }

    fn counter(&self, at: &str, name: &str) -> Result<usize, String> {
        self.model
            .counters
            .keys()
            .position(|k| k == name)
            .ok_or(format!("{at}: no counter named `{name}`"))
    }

    fn guards(&self, at: &str, tests: &[mm::Guard]) -> Result<Vec<Guard>, String> {
        tests
            .iter()
            .map(|g| super::guard(at, g, &|at, name| self.counter(at, name)))
            .collect()
    }

    fn kind(&self, at: &str, name: &str) -> Result<usize, String> {
        self.model
            .entities
            .keys()
            .position(|k| k == name)
            .ok_or(format!("{at}: no entity type `{name}`"))
    }

    fn states(&self, at: &str, entity: &str, names: &[String]) -> Result<Vec<usize>, String> {
        let m = self
            .model
            .entities
            .get(entity)
            .and_then(|e| e.core.machine.as_ref());
        names
            .iter()
            .map(|n| {
                m.and_then(|m| m.states.keys().position(|k| k == n))
                    .ok_or(format!("{at}: `{entity}`'s machine has no state `{n}`"))
            })
            .collect()
    }
}

/// The model's board play. A model that plays none of it compiles to the
/// empty [`Board`], and reads nothing of the lift.
pub(super) fn compile(model: &Model, assets: &Lifted) -> Result<Board, String> {
    let present = mm::PresentBoard::of(model);
    let plays = model.entities.values().any(|e| {
        e.core.board_sprite.as_ref().is_some_and(|b| {
            !b.clips.is_empty()
                || !b.extra.is_empty()
                || b.turn_on.is_some()
                || !b.picture.is_plain()
                || b.flags.as_ref().is_some_and(|f| !f.is_plain())
        })
    }) || present.is_some_and(|b| {
        !b.groups.is_empty() || b.screen_by.is_some() || !b.entry_pools.is_empty()
    }) || model.levels.values().any(|l| {
        l.core
            .present
            .as_ref()
            .and_then(|p| p.board.as_ref())
            .is_some_and(|b| b.cycles.iter().any(|c| c.when.is_some()))
    });
    if !plays {
        return Ok(Board::default());
    }
    let n = Names { model };
    let mut t = Tables {
        model,
        assets,
        map: None,
        rows: BTreeMap::new(),
    };
    let pool_names: Vec<&String> = present
        .map(|b| b.entry_pools.keys().collect())
        .unwrap_or_default();
    let mut kinds = Vec::new();
    for (name, e) in &model.entities {
        let Some(b) = &e.core.board_sprite else {
            kinds.push(KindBoard::default());
            continue;
        };
        let bat = format!("entities.{name}.board_sprite");
        let mut clips = Vec::new();
        for (i, c) in b.clips.iter().enumerate() {
            let cat = format!("{bat}.clips[{i}]");
            let mut frames = Vec::new();
            for (k, f) in c.frames.iter().enumerate() {
                let fat = format!("{cat}.frames[{k}]");
                frames.push(Frame {
                    picture: t.source(&format!("{fat}.picture"), &f.picture)?,
                    flags: f
                        .flags
                        .as_ref()
                        .map(|s| t.source(&format!("{fat}.flags"), s))
                        .transpose()?,
                    flip: f.flip,
                });
            }
            if frames.is_empty() {
                return Err(format!("{cat}.frames: a clip needs a frame at least"));
            }
            clips.push(Clip {
                when: t.cond(&format!("{cat}.when"), name, &c.when)?,
                frames,
                every: match (&c.every, &c.every_from) {
                    (Some(e), None) => Source::Const((*e).min(255) as u8),
                    (None, Some(s)) => t.source(&format!("{cat}.every_from"), s)?,
                    _ => {
                        return Err(format!(
                            "{cat}: give exactly one of `every` and `every_from`"
                        ));
                    }
                },
                clock: match c.clock.as_deref() {
                    Some("slot") => ClipClock::Slot,
                    Some("turns") => ClipClock::Turns,
                    _ => ClipClock::Body,
                },
                first: c
                    .first_from
                    .as_ref()
                    .map(|s| t.source(&format!("{cat}.first_from"), s))
                    .transpose()?,
                count: c
                    .count_from
                    .as_ref()
                    .map(|s| t.source(&format!("{cat}.count_from"), s))
                    .transpose()?,
            });
        }
        let mut extras = Vec::new();
        for (i, x) in b.extra.iter().enumerate() {
            let xat = format!("{bat}.extra[{i}]");
            extras.push(Extra {
                picture: t.source(&format!("{xat}.picture"), &x.picture)?,
                flags: x
                    .flags
                    .as_ref()
                    .map(|s| t.source(&format!("{xat}.flags"), s))
                    .transpose()?,
                offset: t.offsets(&format!("{xat}.offset"), &x.offset)?,
                offset_facing_left: x
                    .offset_facing_left
                    .as_ref()
                    .map(|p| t.offsets(&format!("{xat}.offset_facing_left"), p))
                    .transpose()?,
                when: t.cond(&format!("{xat}.when"), name, &x.when)?,
                hidden_states: n.states(&format!("{xat}.hidden_states"), name, &x.hidden_states)?,
                y: x.y
                    .as_ref()
                    .map(|s| t.source(&format!("{xat}.y"), s))
                    .transpose()?,
                nudge: x
                    .nudge
                    .iter()
                    .enumerate()
                    .map(|(k, g)| {
                        Ok((
                            n.states(&format!("{xat}.nudge[{k}].states"), name, &g.states)?,
                            g.offset,
                        ))
                    })
                    .collect::<Result<_, String>>()?,
                repeat: x
                    .repeat
                    .as_ref()
                    .map(|r| {
                        Ok::<_, String>(Repeat {
                            count: t.source(&format!("{xat}.repeat.count"), &r.count)?,
                            max: r.max,
                            step: r.step,
                        })
                    })
                    .transpose()?,
                anchor: x
                    .anchor
                    .as_ref()
                    .map(|a| {
                        Ok::<_, String>(Anchor {
                            kind: n.kind(&format!("{xat}.anchor.entity"), &a.entity)?,
                            index_from: t
                                .source(&format!("{xat}.anchor.index_from"), &a.index_from)?,
                        })
                    })
                    .transpose()?,
                pool: x
                    .entry
                    .as_ref()
                    .map(|en| {
                        pool_names
                            .iter()
                            .position(|p| **p == en.pool)
                            .ok_or(format!(
                                "{xat}.entry.pool: `{}` is no pool of present.board.entry_pools",
                                en.pool
                            ))
                    })
                    .transpose()?,
            });
        }
        kinds.push(KindBoard {
            picture: Some(t.source(&format!("{bat}.picture"), &b.picture)?),
            flags: b
                .flags
                .as_ref()
                .map(|s| t.source(&format!("{bat}.flags"), s))
                .transpose()?,
            clips,
            extras,
            turn: b
                .turn_on
                .as_ref()
                .map(|on| {
                    Ok::<_, String>(Turn {
                        on: t.source(&format!("{bat}.turn_on"), on)?,
                        from: b
                            .turn_from
                            .as_ref()
                            .map(|s| t.source(&format!("{bat}.turn_from"), s))
                            .transpose()?,
                    })
                })
                .transpose()?,
        });
    }
    let mut cycles = Vec::new();
    for (name, l) in &model.levels {
        let mut played = Vec::new();
        let list = l
            .core
            .present
            .as_ref()
            .and_then(|p| p.board.as_ref())
            .map_or(&[][..], |b| &b.cycles[..]);
        for (i, c) in list.iter().enumerate() {
            let Some(when) = &c.when else { continue };
            let cat = format!("levels.{name}.present.board.cycles[{i}]");
            let row = t
                .rows(&cat, &c.steps.slot)?
                .get(c.steps.row as usize)
                .ok_or(format!(
                    "{cat}.steps: `{}` has no row {}",
                    c.steps.slot, c.steps.row
                ))?;
            // Three bytes a step, up to a zero frames byte or the row's
            // end, as a theme kit lists them.
            let steps = row
                .get(c.steps.column as usize..)
                .unwrap_or_default()
                .as_chunks::<3>()
                .0
                .iter()
                .take_while(|s| s[0] != 0)
                .map(|s| [s[0] as u32, s[1] as u32, s[2] as u32])
                .collect();
            played.push(Cycle {
                when: n.guards(&format!("{cat}.when"), when)?,
                steps,
            });
        }
        cycles.push(played);
    }
    let mut groups = Vec::new();
    let mut screen_by = None;
    if let Some(b) = present {
        for (i, g) in b.groups.iter().enumerate() {
            let gat = format!("present.board.groups[{i}]");
            let (base, width) = t.placed(&format!("{gat}.rows"), &g.rows)?;
            let (column, count) = (g.column as usize, g.count as usize);
            let objects: Vec<Option<Vec<[u8; 4]>>> = t
                .rows(&format!("{gat}.rows"), &g.rows)?
                .iter()
                .map(|row| {
                    let bytes = row.get(column..column + 4 * count)?;
                    Some(
                        bytes
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|o| [o[0] as u8, o[1] as u8, o[2] as u8, o[3] as u8])
                            .collect(),
                    )
                })
                .collect();
            // The row an address is: one of the table's, or none.
            let row_at = |addr: u32, base: u32, width: u32, len: usize| {
                let off = addr.checked_sub(base)?;
                (off % width == 0 && ((off / width) as usize) < len)
                    .then_some((off / width) as usize)
            };
            let (counter, rows) = match &g.row_via {
                None => (
                    None,
                    vec![
                        objects
                            .get(g.row as usize)
                            .cloned()
                            .ok_or(format!("{gat}.row: `{}` has no row {}", g.rows, g.row))?,
                    ],
                ),
                Some(v) => {
                    let vat = format!("{gat}.row_via");
                    // Each table of addresses, with where its own rows are.
                    let mut hops = Vec::new();
                    for (k, w) in v.words.iter().enumerate() {
                        let wat = format!("{vat}.words[{k}]");
                        let (wbase, wwidth) = t.placed(&wat, &w.slot)?;
                        hops.push((t.words(&wat, w)?, wbase, wwidth));
                    }
                    let first = hops.first().map_or(0, |h| h.0.len());
                    let rows = (0..first)
                        .map(|value| {
                            let mut row = Some(value);
                            for (k, (words, _, _)) in hops.iter().enumerate() {
                                let addr = *words.get(row?)?;
                                row = match hops.get(k + 1) {
                                    Some((next, nbase, nwidth)) => {
                                        row_at(addr, *nbase, *nwidth, next.len())
                                    }
                                    None => row_at(addr, base, width, objects.len()),
                                };
                            }
                            objects.get(row?)?.clone()
                        })
                        .collect();
                    (
                        Some(n.counter(&format!("{vat}.counter"), &v.counter)?),
                        rows,
                    )
                }
            };
            groups.push(Group {
                kind: n.kind(&format!("{gat}.entity"), &g.entity)?,
                entry: g.entry as usize,
                when: n.guards(&format!("{gat}.while"), &g.while_)?,
                counter,
                rows,
            });
        }
        if let Some(sb) = &b.screen_by {
            let at = "present.board.screen_by";
            screen_by = Some(ScreenBy {
                counter: n.counter(&format!("{at}.counter"), &sb.counter)?,
                words: t.words(&format!("{at}.words"), &sb.words)?,
                when: n.guards(&format!("{at}.when"), &sb.when)?,
            });
        }
    }
    Ok(Board {
        kinds,
        pools: present
            .map(|b| {
                b.entry_pools
                    .values()
                    .map(|p| Pool {
                        first: p.first as usize,
                        size: p.size as usize,
                        blocks: p.blocks as usize,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        cycles,
        groups,
        screen_by,
    })
}
