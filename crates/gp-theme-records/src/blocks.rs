//! A version 1 actor's copied lines read into version 2 records (GitHub
//! issue 305): what `gp theme migrate --data SET` keeps of an actor's
//! `[[art]]`, `[[made_from]]` and `[[frame_checks]]` blocks.
//!
//! Each structured line becomes a pose or an entry of one:
//!
//! - `pic NAME ART W H DX DY`: a pose, its picture the board's `NAME` in
//!   the data layer;
//! - `timed`, `also`, `#+ with`, `#+ when` and `#+ recolor`: an entry of
//!   the pose that shows `NAME` (crate::shown), another body's picture
//!   named by its body and pose;
//! - `cell SHEET ID NAME...`, `fit HOW NAME...`, `placed NAME...`: the
//!   pose's picture record, fit and `placed`;
//! - `kept NAME (WHY)`, `not placed NAME (WHY)`, `placed NAME with
//!   NAMES...`: an entry of the pose that shows `NAME` (GitHub issue 307);
//! - `NAME ID SHA256 SAYS`: the pose's frame check;
//! - the note lines above a line: its record's note, in every block.
//!
//! A line is converted only when the records make it again word for word.
//! Every other line is listed by its record, its block and the reason
//! ([`Left`]); nothing is dropped unsaid.
//!
//! [`rewrite_plan`] rewrites the theme's build plan for the moved actors:
//! the data layer named, each `actor NAME` entry the actor's `poses NAME`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::actor::{Actor, Check, Shown};
use crate::build::Plan;
use crate::data::{self, Body, BodyPose, Data};
use crate::shown::{
    self, Draw, Kind, Note, On, PoseRef, Recolor, Shows, Step, Test, Under, When, With,
};

/// A line of a block no record says, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Left {
    /// `actors/NAME`.
    pub record: String,
    /// `art`, `made_from` or `frame_checks`.
    pub block: &'static str,
    pub line: String,
    pub why: String,
}

/// One version 1 actor moved to version 2 with its blocks read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub actor: Actor,
    pub body: Body,
    /// How many names of the board's moved from the record to the body.
    pub names: usize,
    /// How many lines of its blocks the records now make: rules, facts
    /// and notes.
    pub converted: usize,
    pub left: Vec<Left>,
}

/// A rank of an entry's kind in the order a pose's lines are written:
/// its picture, then `timed`, `also`, `with`, `when`, `recolor`.
fn rank(k: &Item) -> u8 {
    match k {
        Item::Pic(..) | Item::On(..) | Item::Mask(..) | Item::Under(..) => 0,
        Item::Timed(..) => 1,
        Item::Also(..) => 2,
        Item::With(..) => 3,
        Item::When(..) => 4,
        Item::Recolor(..) => 5,
    }
}

/// A structured line of an `[[art]]` block, with the board's picture it is
/// for. Names of other pictures are kept as they are until
/// [`move_actors`] gives them a body and pose.
enum Item {
    Pic(String, Draw),
    /// `#+ on SCREEN... [x=A-B] pic ...` (GitHub issue 306): a pose of its
    /// own, its rooms the screens as read.
    On(String, On, Draw),
    Timed(String, Draw),
    Also(String, Draw),
    With(String, With),
    When(String, When),
    Recolor(String, Recolor),
    /// `#+ mask_sprite NAME... [edge=art]`: the board's pictures and
    /// whether `edge=art` was on the line.
    Mask(Vec<String>, bool),
    /// `#+ [on SCREEN...] under ENTITY DX DY NAME:HOLD...`: the board's
    /// entity and the entry.
    Under(String, Under),
}

impl Item {
    /// The board's picture a pose's line is for; None for the actor's own
    /// lines (`mask_sprite`, `under`).
    fn build(&self) -> Option<&str> {
        match self {
            Item::Pic(b, _)
            | Item::On(b, ..)
            | Item::Timed(b, _)
            | Item::Also(b, _)
            | Item::With(b, _)
            | Item::When(b, _)
            | Item::Recolor(b, _) => Some(b),
            Item::Mask(..) | Item::Under(..) => None,
        }
    }
}

fn int<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("{s:?} is not a number"))
}

/// A `pic`, `also` or `timed` rule's words.
fn rule(w: &[&str]) -> Result<(Kind, String, Draw), String> {
    let sized = |a: &str, ww: &str, h: &str, dx: &str, dy: &str| -> Result<Draw, String> {
        Ok(Draw {
            art: a.to_owned(),
            size: [int(ww)?, int(h)?],
            at: [int(dx)?, int(dy)?],
            ..Draw::default()
        })
    };
    match w {
        ["pic", b, a, ww, h, dx, dy] => Ok((Kind::Pic, (*b).to_owned(), sized(a, ww, h, dx, dy)?)),
        ["also", b, a, ww, h, dx, dy, rest @ ..] => {
            let mut d = sized(a, ww, h, dx, dy)?;
            d.kind = Kind::Also;
            for x in rest {
                match x.split_once('=') {
                    Some(("from", v)) => d.from = Some(int(v)?),
                    Some(("to", v)) => d.to = Some(int(v)?),
                    Some(("every", v)) => d.every = Some(int(v)?),
                    _ => return Err(format!("an `also` word it can't read: {x}")),
                }
            }
            Ok((Kind::Also, (*b).to_owned(), d))
        }
        ["timed", b, from, to, a, ww, h, dx, dy, rest @ ..] => {
            let mut d = sized(a, ww, h, dx, dy)?;
            d.kind = Kind::Timed;
            d.from = Some(int(from)?);
            d.to = Some(int(to)?);
            for x in rest {
                match x.split_once('=') {
                    Some(("every", v)) => d.every = Some(int(v)?),
                    Some(("after", v)) => {
                        d.after = Some(PoseRef {
                            body: None,
                            pose: v.to_owned(),
                        });
                    }
                    Some(("wait", v)) => d.wait = Some(int(v)?),
                    None if *x == "hide" => d.hide = true,
                    _ => return Err(format!("a `timed` word it can't read: {x}")),
                }
            }
            Ok((Kind::Timed, (*b).to_owned(), d))
        }
        [k @ ("pic" | "also" | "timed"), ..] => Err(format!("a `{k}` line it can't read")),
        _ => Err("no `pic`, `also` or `timed` rule".to_owned()),
    }
}

/// One `NAME`, `NAME*N`, `NAME*N+DX` or `NAME*N+DX+DY` of a `#+ with`
/// line, the name kept as the pose for now.
fn shows(p: &str) -> Result<Shows, String> {
    let Some((name, n)) = p.rsplit_once('*') else {
        return Ok(Shows {
            pose: p.to_owned(),
            ..Shows::default()
        });
    };
    let mut minus_zero = Vec::new();
    let mut offset = |w: &str, k: &str| -> Result<i64, String> {
        if w == "-0" {
            minus_zero.push(k.to_owned());
        }
        int(w)
    };
    let (count, dx, dy) = match n.find(['+', '-']) {
        None => (n, None, None),
        Some(k) => {
            let off = &n[k..];
            match off[1..].find(['+', '-']) {
                Some(j) => (
                    &n[..k],
                    Some(offset(&off[..=j], "dx")?),
                    Some(offset(&off[j + 1..], "dy")?),
                ),
                None => (&n[..k], Some(offset(off, "dx")?), None),
            }
        }
    };
    Ok(Shows {
        body: None,
        pose: name.to_owned(),
        count: Some(int(count)?),
        dx,
        dy,
        minus_zero,
    })
}

/// A line of an `[[art]]` block as an item; the error says why it is not
/// one.
fn item(l: &str) -> Result<Item, String> {
    let w: Vec<&str> = l.split_whitespace().collect();
    let it = match w.as_slice() {
        ["pic", ..] | ["also", ..] | ["timed", ..] => match rule(&w)? {
            (Kind::Pic, b, d) => Item::Pic(b, d),
            (Kind::Also, b, d) => Item::Also(b, d),
            (Kind::Timed, b, d) => Item::Timed(b, d),
        },
        ["#+", "with", rest @ ..] => {
            let k = rest
                .iter()
                .position(|x| matches!(*x, "pic" | "timed" | "also"))
                .filter(|k| *k > 0)
                .ok_or("a `with` line with no rule")?;
            let (words, r) = rest.split_at(k);
            let (_, b, draw) = rule(r)?;
            let groups = words
                .iter()
                .map(|g| g.split('&').map(shows).collect::<Result<Vec<_>, _>>())
                .collect::<Result<Vec<_>, _>>()?;
            Item::With(
                b,
                With {
                    shows: groups,
                    draw,
                    note: None,
                },
            )
        }
        ["#+", "when", rest @ ..] => {
            let k = (3..rest.len())
                .step_by(3)
                .find(|k| matches!(rest[*k], "pic" | "timed" | "also"))
                .ok_or("a `when` line with no rule")?;
            let (tests, r) = rest.split_at(k);
            let (_, b, draw) = rule(r)?;
            let test = tests
                .chunks(3)
                .map(|t| {
                    Ok(Test {
                        counter: t[0].to_owned(),
                        cmp: t[1].to_owned(),
                        value: int(t[2])?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Item::When(
                b,
                When {
                    test,
                    draw,
                    note: None,
                },
            )
        }
        ["#+", "recolor", b, rest @ ..] if !rest.is_empty() => {
            let mut r = Recolor::default();
            let mut rest = rest;
            if let [first, more @ ..] = rest
                && let Some(v) = first.strip_prefix("box=")
            {
                let v: Vec<u8> = v.split(',').map(int).collect::<Result<_, _>>()?;
                let [x0, y0, x1, y1] = v[..] else {
                    return Err(format!("a box it can't read: {first}"));
                };
                r.area = Some([x0, y0, x1, y1]);
                rest = more;
            }
            for p in rest {
                let (n, c) = p
                    .split_once('=')
                    .ok_or_else(|| format!("a pen it can't read: {p}"))?;
                let n: u8 = int(n)?;
                if c == "-" {
                    r.clear.push(n);
                } else {
                    r.pens.push(shown::Pen {
                        pen: n,
                        colour: c.to_owned(),
                    });
                }
            }
            Item::Recolor((*b).to_owned(), r)
        }
        ["#+", "mask_sprite", rest @ ..] => {
            let names: Vec<String> = rest
                .iter()
                .filter(|n| **n != "edge=art")
                .map(|n| (*n).to_owned())
                .collect();
            let edge = names.len() < rest.len();
            if names.is_empty() || rest.len() - names.len() > 1 {
                return Err("a `mask_sprite` line it can't read".to_owned());
            }
            Item::Mask(names, edge)
        }
        ["#+", "under", rest @ ..] => {
            let (entity, u) = under(&[], rest)?;
            Item::Under(entity, u)
        }
        ["#+", "on", rest @ ..] => {
            let k = rest
                .iter()
                .position(|x| matches!(*x, "pic" | "timed" | "also" | "under"))
                .filter(|k| *k > 0)
                .ok_or("an `on` line with no rule")?;
            let (words, r) = rest.split_at(k);
            let mut x = None;
            let mut rooms = Vec::new();
            for w in words {
                match w.strip_prefix("x=") {
                    Some(v) => {
                        let (a, b) = v
                            .split_once('-')
                            .ok_or_else(|| format!("columns it can't read: {w}"))?;
                        x = Some([int(a)?, int(b)?]);
                    }
                    None => rooms.push((*w).to_owned()),
                }
            }
            if rooms.is_empty() {
                return Err("an `on` line with no screen".to_owned());
            }
            match r[0] {
                "under" if x.is_none() => {
                    let (entity, u) = under(&rooms, &r[1..])?;
                    Item::Under(entity, u)
                }
                "pic" => {
                    let (_, b, draw) = rule(r)?;
                    Item::On(b, On { rooms, x }, draw)
                }
                k => return Err(format!("no actor record says an `on` line of `{k}` yet")),
            }
        }
        ["#+", kind, ..] => return Err(format!("no actor record says `#+ {kind}` lines yet")),
        [kind, ..] => return Err(format!("no actor record says `{kind}` lines yet")),
        [] => return Err("an empty line".to_owned()),
    };
    // The line the records make of it, its names as they are, must be the
    // line itself.
    let same = |_: Option<&str>, p: &str| Ok(vec![p.to_owned()]);
    let made = match &it {
        Item::Pic(b, d) => shown::draw_line(d, Kind::Pic, b, &same)?,
        Item::On(b, on, d) => format!(
            "#+ on {}{} {}",
            on.rooms.join(" "),
            on.x.map_or_else(String::new, |[a, z]| format!(" x={a}-{z}")),
            shown::draw_line(d, Kind::Pic, b, &same)?
        ),
        Item::Mask(names, edge) => format!(
            "#+ mask_sprite {}{}",
            names.join(" "),
            if *edge { " edge=art" } else { "" }
        ),
        Item::Under(entity, u) => under_line(entity, u),
        Item::Timed(b, d) => shown::draw_line(d, Kind::Timed, b, &same)?,
        Item::Also(b, d) => shown::draw_line(d, Kind::Also, b, &same)?,
        Item::With(b, x) => format!(
            "#+ with {} {}",
            shown::shows_words(&x.shows, &same)?,
            shown::draw_line(&x.draw, x.draw.kind, b, &same)?
        ),
        Item::When(b, x) => format!(
            "#+ when {} {}",
            shown::test_words(&x.test)?,
            shown::draw_line(&x.draw, x.draw.kind, b, &same)?
        ),
        Item::Recolor(b, r) => shown::recolor_line(r, b)?,
    };
    // A `#+ with` offset of `-0` keeps its sign (GitHub issue 306).
    if made != l {
        return Err(format!("the records would write it as {made:?}"));
    }
    Ok(it)
}

/// An `under` rule's words after `under`, on the screens `rooms` (none:
/// every screen): the board's entity and the entry.
fn under(rooms: &[String], w: &[&str]) -> Result<(String, Under), String> {
    let [entity, dx, dy, steps @ ..] = w else {
        return Err("an `under` line it can't read".to_owned());
    };
    if steps.is_empty() {
        return Err("an `under` line with no frame".to_owned());
    }
    let frames = steps
        .iter()
        .map(|s| {
            let (name, hold) = s
                .split_once(':')
                .ok_or_else(|| format!("a frame it can't read: {s}"))?;
            Ok(Step {
                name: name.to_owned(),
                hold: int(hold)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((
        (*entity).to_owned(),
        Under {
            rooms: rooms.to_vec(),
            at: [int(dx)?, int(dy)?],
            frames,
            note: None,
        },
    ))
}

/// The line an `under` entry makes, its rooms the screens as they are.
fn under_line(entity: &str, u: &Under) -> String {
    let steps: Vec<String> = u
        .frames
        .iter()
        .map(|f| format!("{}:{}", f.name, f.hold))
        .collect();
    let rule = format!("under {entity} {} {} {}", u.at[0], u.at[1], steps.join(" "));
    if u.rooms.is_empty() {
        format!("#+ {rule}")
    } else {
        format!("#+ on {} {rule}", u.rooms.join(" "))
    }
}

/// A pose's name made from `words` (the theme's picture file it draws,
/// or for a pose of the data layer alone the board's picture): lower-case
/// letters, digits and `-`, unique among `taken`.
fn pose_name(words: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let stem = words.rsplit('/').next().unwrap_or(words);
    let stem = stem.strip_suffix(".png").unwrap_or(stem);
    let base: String = stem
        .strip_prefix("sprite-")
        .unwrap_or(stem)
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = if base.is_empty() {
        "pose".to_owned()
    } else {
        base
    };
    let mut name = base.clone();
    let mut n = 2;
    while taken(&name) {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

/// Reads an actor's `[[art]]` blocks into poses (a fresh version 2 actor
/// `a` and its body `body`), and lists each line it can't.
fn read_art(was: &Actor, a: &mut Actor, body: &mut Body, left: &mut Vec<Left>) -> usize {
    let record = format!("actors/{}", was.name);
    let mut notes: Vec<&str> = Vec::new();
    let mut converted = 0usize;
    // The rank of the last entry each pose has.
    let mut last: Vec<u8> = Vec::new();
    // The actor's own lines (`mask_sprite`, `under`), with their notes:
    // the records write them after every pose's, so they are kept only
    // while no pose's line follows them (GitHub issue 306).
    let mut own: Vec<(Vec<&str>, &str, Item)> = Vec::new();
    let leave_own = |own: &mut Vec<(Vec<&str>, &str, Item)>, left: &mut Vec<Left>, why: &str| {
        for (ns, l, _) in own.drain(..) {
            for n in ns {
                left.push(Left {
                    record: record.clone(),
                    block: "art",
                    line: n.to_owned(),
                    why: "the note of a line not moved".to_owned(),
                });
            }
            left.push(Left {
                record: record.clone(),
                block: "art",
                line: l.to_owned(),
                why: why.to_owned(),
            });
        }
    };
    for l in was.art.iter().flat_map(|c| c.lines.split('\n')) {
        if crate::build::is_note(l) {
            notes.push(l);
            continue;
        }
        let it = match item(l) {
            Ok(it) => it,
            Err(why) => {
                for n in notes.drain(..) {
                    left.push(Left {
                        record: record.clone(),
                        block: "art",
                        line: n.to_owned(),
                        why: "the note of a line not moved".to_owned(),
                    });
                }
                left.push(Left {
                    record: record.clone(),
                    block: "art",
                    line: l.to_owned(),
                    why,
                });
                continue;
            }
        };
        let Some(build) = it.build().map(str::to_owned) else {
            own.push((std::mem::take(&mut notes), l, it));
            continue;
        };
        if !own.is_empty() {
            leave_own(
                &mut own,
                left,
                "the records write the actor's `mask_sprite` and `under` lines after its poses' lines, and a pose's line follows it",
            );
        }
        let note: Note = shown::note_of(&notes);
        converted += notes.len() + 1;
        notes.clear();
        let r = rank(&it);
        // The pose it goes on: the last one, while it shows the same
        // picture and its lines would come in this order; else a pose of
        // its own with no picture, so the lines stay in their order.
        let fits = r > 0
            && a.poses.last().is_some_and(|p| {
                p.on.is_none()
                    && body
                        .poses
                        .iter()
                        .find(|x| x.name == p.name)
                        .is_some_and(|x| x.builds == [build.clone()])
            })
            && last.last().is_some_and(|k| *k <= r);
        if !fits {
            let words = match &it {
                Item::Pic(_, d) | Item::On(_, _, d) | Item::Timed(_, d) | Item::Also(_, d) => {
                    d.art.clone()
                }
                Item::With(_, w) => w.draw.art.clone(),
                Item::When(_, w) => w.draw.art.clone(),
                Item::Recolor(..) | Item::Mask(..) | Item::Under(..) => "recolor".to_owned(),
            };
            let name = pose_name(&words, &|n| a.poses.iter().any(|p| p.name == n));
            a.poses.push(Shown {
                name: name.clone(),
                ..Shown::default()
            });
            body.poses.retain(|p| p.name != name);
            body.poses.push(BodyPose {
                of: String::new(),
                name,
                builds: vec![build],
            });
            last.push(r);
        }
        let k = last.len() - 1;
        last[k] = r;
        let p = a.poses.last_mut().expect("a pose");
        match it {
            Item::Pic(_, d) => {
                p.art = d.art;
                p.size = d.size;
                p.at = d.at;
                p.note = note;
            }
            Item::On(_, on, d) => {
                p.art = d.art;
                p.size = d.size;
                p.at = d.at;
                p.note = note;
                p.on = Some(on);
            }
            Item::Timed(_, mut d) => {
                d.kind = Kind::Pic;
                d.note = note;
                p.timed.push(d);
            }
            Item::Also(_, mut d) => {
                d.kind = Kind::Pic;
                d.note = note;
                p.also.push(d);
            }
            Item::With(_, mut w) => {
                w.note = note;
                p.with.push(w);
            }
            Item::When(_, mut w) => {
                w.note = note;
                p.when.push(w);
            }
            Item::Recolor(_, mut x) => {
                x.note = note;
                p.recolor.push(x);
            }
            Item::Mask(..) | Item::Under(..) => {}
        }
    }
    // The actor's own lines: at most one `mask_sprite` line, then its
    // `under` lines.
    let masks = own
        .iter()
        .filter(|(_, _, i)| matches!(i, Item::Mask(..)))
        .count();
    let mask_first = own
        .iter()
        .position(|(_, _, i)| matches!(i, Item::Under(..)))
        .is_none_or(|u| own[..u].iter().all(|(_, _, i)| matches!(i, Item::Mask(..))));
    if masks > 1 || !mask_first {
        leave_own(
            &mut own,
            left,
            "the records write one `mask_sprite` line of an actor, before its `under` lines",
        );
    }
    for (ns, l, it) in std::mem::take(&mut own) {
        let moved = match &it {
            Item::Mask(names, edge) => mask_onto(a, body, names, *edge, &ns, l),
            Item::Under(entity, u) => {
                if body.entity.is_empty() || body.entity == *entity {
                    body.entity.clone_from(entity);
                    let mut u = u.clone();
                    u.note = shown::note_of(&ns);
                    a.under.push(u);
                    Ok(())
                } else {
                    Err(format!(
                        "its body is the board's entity {}, and the line draws under {entity}",
                        body.entity
                    ))
                }
            }
            _ => Ok(()),
        };
        match moved {
            Ok(()) => converted += ns.len() + 1,
            Err(why) => {
                let mut one = vec![(ns, l, it)];
                leave_own(&mut one, left, &why);
            }
        }
    }
    // Notes after the last line: the actor's own, written above its poses.
    if !notes.is_empty() {
        converted += notes.len();
        let mut all: Vec<&str> = Vec::new();
        let had = shown::note_lines(&a.note);
        all.extend(had.iter().map(String::as_str));
        all.extend(notes.iter().copied());
        a.note = shown::note_of(&all);
    }
    converted
}

/// Puts a `#+ mask_sprite` line on the poses of `a` that show its pictures
/// (GitHub issue 306), with its notes `ns`, and holds the line the records
/// make to `l`. The error says why it is not moved; nothing is changed
/// then.
fn mask_onto(
    a: &mut Actor,
    body: &mut Body,
    names: &[String],
    edge: bool,
    ns: &[&str],
    l: &str,
) -> Result<(), String> {
    let had = (a.clone(), body.clone());
    for n in names {
        let k = pose_of(a, body, n);
        a.poses[k].mask = true;
        a.poses[k].mask_edge = if edge {
            "art".to_owned()
        } else {
            String::new()
        };
    }
    a.mask_note = shown::note_of(ns);
    let mut want: Vec<String> = ns.iter().map(|n| (*n).to_owned()).collect();
    want.push(l.to_owned());
    match crate::data::mask_lines(a, body) {
        Ok(made) if made == want => Ok(()),
        made => {
            (*a, *body) = had;
            Err(match made {
                Ok(m) => format!(
                    "the records would write it as {:?}",
                    m.last().cloned().unwrap_or_default()
                ),
                Err(e) => e,
            })
        }
    }
}

/// The pose of `a` that shows the board's picture `build` alone in
/// `body`: the first with a picture of its own, else the first with none.
/// With no such pose, a pose with no picture of its own is added for it,
/// to hold its facts.
fn pose_of(a: &mut Actor, body: &mut Body, build: &str) -> usize {
    let alone = |p: &Shown| {
        body.poses
            .iter()
            .any(|x| x.name == p.name && x.builds.len() == 1 && x.builds[0] == build)
    };
    if let Some(i) = a
        .poses
        .iter()
        .position(|p| !p.art.is_empty() && alone(p))
        .or_else(|| a.poses.iter().position(alone))
    {
        return i;
    }
    let name = pose_name(build, &|n| a.poses.iter().any(|p| p.name == n));
    a.poses.push(Shown {
        name: name.clone(),
        ..Shown::default()
    });
    body.poses.retain(|p| p.name != name);
    body.poses.push(BodyPose {
        of: String::new(),
        name,
        builds: vec![build.to_owned()],
    });
    a.poses.len() - 1
}

/// Where a note of the made-from facts goes: the note of the line after
/// it (GitHub issue 307).
enum NoteOf {
    /// A pose's `picture_note` or `fit_note`, by the pose's number.
    Picture(usize),
    Fit(usize),
    /// The last `kept`, `not placed` or `placed ... with` entry of a pose.
    Kept(usize),
    NotPlaced(usize),
    PlacedWith(usize),
}

/// The words in the brackets of a `kept NAME (WHY)` or `not placed NAME
/// (WHY)` line, with the name; None for a line not of that shape.
fn said(rest: &str) -> Option<(&str, &str)> {
    let (name, why) = rest.split_once(' ')?;
    let why = why.strip_prefix('(')?.strip_suffix(')')?;
    (!name.is_empty() && !name.contains(char::is_whitespace)).then_some((name, why))
}

/// What [`read_facts`] took: the made-from lines and the frame checks read
/// onto poses, and the note lines put on them, which the records are then
/// held to.
#[derive(Default)]
struct Took {
    made: Vec<String>,
    checks: Vec<String>,
    notes: Vec<(&'static str, String)>,
}

/// Reads an actor's `[[made_from]]` and `[[frame_checks]]` blocks onto its
/// poses, and lists each line it can't. A note goes with the line after
/// it (GitHub issue 307).
fn read_facts(was: &Actor, a: &mut Actor, body: &mut Body, left: &mut Vec<Left>) -> Took {
    let record = format!("actors/{}", was.name);
    let mut took = Took::default();
    let mut leave = |block: &'static str, line: &str, why: &str| {
        left.push(Left {
            record: record.clone(),
            block,
            line: line.to_owned(),
            why: why.to_owned(),
        });
    };
    let mut notes: Vec<&str> = Vec::new();
    for l in was.made_from.iter().flat_map(|c| c.lines.split('\n')) {
        if crate::build::is_note(l) {
            notes.push(l);
            continue;
        }
        let w: Vec<&str> = l.split_whitespace().collect();
        let slot = match w.as_slice() {
            ["cell", _, cell, names @ ..] if !names.is_empty() => {
                let i: Vec<usize> = names.iter().map(|n| pose_of(a, body, n)).collect();
                if i.iter().any(|k| a.poses[*k].picture.is_some()) {
                    Err("a pose it names has a picture record from another line")
                } else {
                    for k in &i {
                        a.poses[*k].picture = Some((*cell).to_owned());
                    }
                    Ok(NoteOf::Picture(i[0]))
                }
            }
            ["fit", how, names @ ..] if !names.is_empty() => {
                let i: Vec<usize> = names.iter().map(|n| pose_of(a, body, n)).collect();
                for k in &i {
                    a.poses[*k].fit = Some((*how).to_owned());
                }
                Ok(NoteOf::Fit(i[0]))
            }
            ["placed", x, "with", with @ ..] => {
                let k = pose_of(a, body, x);
                a.poses[k].placed_with.push(shown::PlacedWith {
                    with: with
                        .iter()
                        .map(|n| PoseRef {
                            body: None,
                            pose: (*n).to_owned(),
                        })
                        .collect(),
                    note: None,
                });
                Ok(NoteOf::PlacedWith(k))
            }
            ["placed", names @ ..] if !names.is_empty() && !names.contains(&"with") => {
                let i: Vec<usize> = names.iter().map(|n| pose_of(a, body, n)).collect();
                for k in &i {
                    a.poses[*k].placed = true;
                }
                Ok(NoteOf::Picture(i[0]))
            }
            ["kept", ..] => match l.strip_prefix("kept ").and_then(said) {
                Some((name, why)) => {
                    let k = pose_of(a, body, name);
                    a.poses[k].kept.push(shown::Said {
                        why: why.to_owned(),
                        note: None,
                    });
                    Ok(NoteOf::Kept(k))
                }
                None => Err("a `kept` fact it can't read"),
            },
            ["not", "placed", ..] => match l.strip_prefix("not placed ").and_then(said) {
                Some((name, why)) => {
                    let k = pose_of(a, body, name);
                    a.poses[k].not_placed.push(shown::Said {
                        why: why.to_owned(),
                        note: None,
                    });
                    Ok(NoteOf::NotPlaced(k))
                }
                None => Err("a `not placed` fact it can't read"),
            },
            _ => Err("no record says this made-from fact"),
        };
        let slot = match slot {
            Ok(s) => s,
            Err(why) => {
                for n in notes.drain(..) {
                    leave("made_from", n, "the note of a fact not moved");
                }
                leave("made_from", l, why);
                continue;
            }
        };
        if !notes.is_empty() {
            let note = shown::note_of(&notes);
            let p = &mut a.poses;
            let at: &mut Note = match slot {
                NoteOf::Picture(k) => &mut p[k].picture_note,
                NoteOf::Fit(k) => &mut p[k].fit_note,
                NoteOf::Kept(k) => &mut p[k].kept.last_mut().expect("just put").note,
                NoteOf::NotPlaced(k) => &mut p[k].not_placed.last_mut().expect("just put").note,
                NoteOf::PlacedWith(k) => &mut p[k].placed_with.last_mut().expect("just put").note,
            };
            if at.is_some() {
                for n in notes.drain(..) {
                    leave(
                        "made_from",
                        n,
                        "the fact after it is on a pose that has a note there from another line",
                    );
                }
            } else {
                *at = note;
                took.notes
                    .extend(notes.drain(..).map(|n| ("made_from", n.to_owned())));
            }
        }
        took.made.push(l.to_owned());
    }
    for n in notes.drain(..) {
        leave("made_from", n, "a note with no fact after it");
    }
    for l in was.frame_checks.iter().flat_map(|c| c.lines.split('\n')) {
        if crate::build::is_note(l) {
            notes.push(l);
            continue;
        }
        let mut w = l.splitn(4, ' ');
        let (Some(name), Some(cell), Some(sha), Some(says)) =
            (w.next(), w.next(), w.next(), w.next())
        else {
            for n in notes.drain(..) {
                leave("frame_checks", n, "the note of a check not moved");
            }
            leave("frame_checks", l, "a frame check it can't read");
            continue;
        };
        let k = pose_of(a, body, name);
        let p = &mut a.poses[k];
        if p.check.is_some() {
            for n in notes.drain(..) {
                leave("frame_checks", n, "the note of a check not moved");
            }
            leave(
                "frame_checks",
                l,
                "the pose that draws it has a check from another line",
            );
            continue;
        }
        // Checked against another picture record than the pose's own (a
        // part another pose owns): the check names it.
        let picture = (p.picture.as_deref() != Some(cell)).then(|| cell.to_owned());
        p.check = Some(Check {
            picture,
            sha256: sha.to_owned(),
            says: says.to_owned(),
            note: shown::note_of(&notes),
        });
        took.notes
            .extend(notes.drain(..).map(|n| ("frame_checks", n.to_owned())));
        took.checks.push(l.to_owned());
    }
    for n in notes.drain(..) {
        leave("frame_checks", n, "a note with no check after it");
    }
    took
}

/// Each made-from fact a line says, one for each name: `cell SHEET ID`,
/// `fit HOW` or `placed`, with the name; a `kept`, `not placed` or `placed
/// ... with` line is one fact (GitHub issue 307).
fn facts_of(l: &str) -> Vec<(String, String)> {
    let w: Vec<&str> = l.split_whitespace().collect();
    match w.as_slice() {
        ["placed", x, "with", rest @ ..] => {
            return vec![(format!("placed with {}", rest.join(" ")), (*x).to_owned())];
        }
        ["kept", ..] => {
            return l
                .strip_prefix("kept ")
                .and_then(said)
                .map(|(n, why)| vec![(format!("kept ({why})"), n.to_owned())])
                .unwrap_or_default();
        }
        ["not", "placed", ..] => {
            return l
                .strip_prefix("not placed ")
                .and_then(said)
                .map(|(n, why)| vec![(format!("not placed ({why})"), n.to_owned())])
                .unwrap_or_default();
        }
        _ => {}
    }
    let (what, names): (String, &[&str]) = match w.as_slice() {
        ["cell", sheet, cell, names @ ..] => (format!("cell {sheet} {cell}"), names),
        ["fit", how, names @ ..] => (format!("fit {how}"), names),
        ["placed", names @ ..] => ("placed".to_owned(), names),
        _ => return Vec::new(),
    };
    names
        .iter()
        .map(|n| (what.clone(), (*n).to_owned()))
        .collect()
}

/// Gives each name of the board's an entry of `a` holds (another body's
/// picture in a `with`, the picture before in `after`) its body and pose
/// in the data layer, adding a pose to the body that draws it where none
/// shows it alone.
fn name_poses(a: &mut Actor, own: &str, layer: &mut Data) {
    let fix = |r_body: &mut Option<String>, r_pose: &mut String, layer: &mut Data| {
        let build = r_pose.clone();
        let alone = |b: &BodyPose| b.builds.len() == 1 && b.builds[0] == build;
        // Its own body first, then any body.
        let found = layer
            .bodies
            .iter()
            .find(|b| b.name == own && b.poses.iter().any(alone))
            .or_else(|| layer.bodies.iter().find(|b| b.poses.iter().any(alone)))
            .map(|b| {
                (
                    b.name.clone(),
                    b.poses.iter().find(|p| alone(p)).map(|p| p.name.clone()),
                )
            });
        let (body, pose) = match found {
            Some((b, Some(p))) => (b, p),
            _ => {
                let (base, _) = crate::actor::bank_of(&build);
                let draws = |b: &Body, exact: bool| {
                    b.sprites.iter().chain(&b.shares).any(|s| {
                        if exact {
                            *s == build
                        } else {
                            crate::actor::bank_of(s).0 == base
                        }
                    })
                };
                let at = layer
                    .bodies
                    .iter()
                    .position(|b| draws(b, true))
                    .or_else(|| layer.bodies.iter().position(|b| draws(b, false)))
                    .or_else(|| layer.bodies.iter().position(|b| b.name == own));
                let Some(i) = at else { return };
                let b = &mut layer.bodies[i];
                let name = pose_name(&build, &|n| b.poses.iter().any(|p| p.name == n));
                b.poses.push(BodyPose {
                    of: String::new(),
                    name: name.clone(),
                    builds: vec![build.clone()],
                });
                (b.name.clone(), name)
            }
        };
        *r_body = (body != own).then_some(body);
        *r_pose = pose;
    };
    for p in &mut a.poses {
        let draws = p
            .timed
            .iter_mut()
            .chain(p.with.iter_mut().map(|w| &mut w.draw))
            .chain(p.when.iter_mut().map(|w| &mut w.draw));
        for d in draws {
            if let Some(r) = &mut d.after {
                fix(&mut r.body, &mut r.pose, layer);
            }
        }
        for w in &mut p.with {
            for s in w.shows.iter_mut().flatten() {
                fix(&mut s.body, &mut s.pose, layer);
            }
        }
        // The pictures a picture was placed with (GitHub issue 307).
        for w in &mut p.placed_with {
            for r in &mut w.with {
                fix(&mut r.body, &mut r.pose, layer);
            }
        }
    }
}

/// Holds the rooms of a moved actor's `on` poses and `under` entries,
/// read as the screens of their lines, to the screens the data layer
/// gives them (GitHub issue 306): a room the layer lists with other
/// screens would build another line, so its pose or entry is not moved.
fn rooms_of_screens(m: &mut Moved, layer: &mut Data) {
    let record = format!("actors/{}", m.actor.name);
    let rooms_only = Data {
        rooms: layer.rooms.clone(),
        ..Data::default()
    };
    let same = |rooms: &[String]| crate::data::screens_of_rooms(rooms, &rooms_only) == rooms;
    let why = "the data layer gives a room of this name other screens, so the records would write other screens";
    let mut gone: Vec<String> = Vec::new();
    for p in &m.actor.poses {
        if let Some(on) = &p.on
            && !same(&on.rooms)
        {
            m.left.push(Left {
                record: record.clone(),
                block: "art",
                line: format!(
                    "#+ on {}{} pic ... {}",
                    on.rooms.join(" "),
                    on.x.map_or_else(String::new, |[a, z]| format!(" x={a}-{z}")),
                    p.art
                ),
                why: why.to_owned(),
            });
            gone.push(p.name.clone());
        }
    }
    m.converted -= gone.len();
    m.actor.poses.retain(|p| !gone.contains(&p.name));
    m.body.poses.retain(|p| !gone.contains(&p.name));
    if let Some(b) = layer.bodies.iter_mut().find(|b| b.name == m.body.name) {
        b.poses.retain(|p| !gone.contains(&p.name));
    }
    let entity = m.body.entity.clone();
    let before = m.actor.under.len();
    m.actor.under.retain(|u| {
        let ok = same(&u.rooms);
        if !ok {
            m.left.push(Left {
                record: record.clone(),
                block: "art",
                line: under_line(&entity, u),
                why: why.to_owned(),
            });
        }
        ok
    });
    m.converted -= before - m.actor.under.len();
}

/// Every version 1 actor of `actors` moved to version 2 with its blocks
/// read into poses (GitHub issue 305), its body put in `layer` with its
/// poses. The picture records the facts name are found in the theme whose
/// source folder is `src`. A version 2 actor is not moved.
pub fn move_actors(actors: &[Actor], layer: &mut Data, src: &Path) -> Vec<Moved> {
    let mut out: Vec<(Moved, Took)> = Vec::new();
    for was in actors {
        let Some(l) = data::lift(was) else { continue };
        let (mut a, mut body) = (l.actor, l.body);
        let mut left = Vec::new();
        let converted = read_art(was, &mut a, &mut body, &mut left);
        let took = read_facts(was, &mut a, &mut body, &mut left);
        data::put_body(layer, body.clone());
        out.push((
            Moved {
                actor: a,
                body,
                names: l.names,
                converted,
                left,
            },
            took,
        ));
    }
    // The names of other pictures, once every body has its poses.
    for (m, _) in &mut out {
        let own = m.body.name.clone();
        name_poses(&mut m.actor, &own, layer);
        rooms_of_screens(m, layer);
    }
    // The facts the records make, held to the lines they came from.
    for (m, took) in &mut out {
        if let Some(b) = layer.bodies.iter().find(|b| b.name == m.body.name) {
            m.body = b.clone();
        }
        crate::actor::fill_pictures(std::slice::from_mut(&mut m.actor), src);
        let (made, problems) = data::made_from_lines(std::slice::from_ref(&m.actor), layer);
        let record = format!("actors/{}", m.actor.name);
        // Held fact by fact: a line may be split or joined another way.
        let mut have: BTreeMap<(String, String), usize> = BTreeMap::new();
        for f in made.iter().flat_map(|l| facts_of(l)) {
            *have.entry(f).or_default() += 1;
        }
        let mut wrong: Vec<&String> = Vec::new();
        for l in took.made.iter() {
            let mut all = true;
            for f in facts_of(l) {
                match have.get_mut(&f) {
                    Some(n) if *n > 0 => *n -= 1,
                    _ => all = false,
                }
            }
            if all {
                m.converted += 1;
            } else {
                wrong.push(l);
            }
        }
        for l in wrong {
            m.left.push(Left {
                record: record.clone(),
                block: "made_from",
                line: l.clone(),
                why: "the records make the facts of its pictures another way".to_owned(),
            });
        }
        for ((what, name), n) in have {
            for _ in 0..n {
                m.left.push(Left {
                    record: record.clone(),
                    block: "made_from",
                    line: format!("{what} {name}"),
                    why: "the records make this fact, which the block had not".to_owned(),
                });
            }
        }
        for p in problems {
            m.left.push(Left {
                record: record.clone(),
                block: "made_from",
                line: String::new(),
                why: p,
            });
        }
        // The frame checks, line for line.
        let (checks, problems) = data::frame_check_lines(std::slice::from_ref(&m.actor), layer);
        let mut have: BTreeMap<&str, usize> = BTreeMap::new();
        for l in &checks {
            *have.entry(l.as_str()).or_default() += 1;
        }
        for l in took.checks.iter() {
            match have.get_mut(l.as_str()) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    m.converted += 1;
                }
                _ => m.left.push(Left {
                    record: record.clone(),
                    block: "frame_checks",
                    line: l.clone(),
                    why: "the records make this check another way".to_owned(),
                }),
            }
        }
        for p in problems {
            m.left.push(Left {
                record: record.clone(),
                block: "frame_checks",
                line: String::new(),
                why: p,
            });
        }
        // The notes, line for line, each in the lines its block's facts
        // build (GitHub issue 307).
        let mut have: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        for (block, lines) in [("made_from", &made), ("frame_checks", &checks)] {
            for l in lines.iter().filter(|l| crate::build::is_note(l)) {
                *have.entry((block, l.as_str())).or_default() += 1;
            }
        }
        for (block, l) in &took.notes {
            match have.get_mut(&(*block, l.as_str())) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    m.converted += 1;
                }
                _ => m.left.push(Left {
                    record: record.clone(),
                    block,
                    line: l.clone(),
                    why: "the records write this note another way".to_owned(),
                }),
            }
        }
    }
    out.into_iter().map(|(m, _)| m).collect()
}

/// Rewrites the theme's build plan for the moved actors (GitHub issue
/// 305): the data layer `set` named, and in each order the first `actor
/// NAME` entry of a moved actor becomes `poses NAME` (dropped for an
/// actor with no pose and no note), its later entries dropped. Returns the entries
/// dropped, each with its order and number.
pub fn rewrite_plan(plan: &mut Plan, set: &str, moved: &[Moved]) -> Vec<String> {
    plan.data = set.to_owned();
    let mut dropped = Vec::new();
    for (what, order) in [
        ("art_order", &mut plan.art_order),
        ("made_from_order", &mut plan.made_from_order),
        ("frame_checks_order", &mut plan.frame_checks_order),
    ] {
        let mut seen: Vec<&str> = Vec::new();
        let mut out = String::new();
        for (i, e) in order.lines().enumerate() {
            let m = e
                .trim()
                .strip_prefix("actor ")
                .and_then(|n| moved.iter().find(|m| m.actor.name == n));
            let line = match m {
                None => Some(e.to_owned()),
                Some(m) if m.actor.has_pose_lines() && !seen.contains(&m.actor.name.as_str()) => {
                    seen.push(&m.actor.name);
                    Some(format!("poses {}", m.actor.name))
                }
                Some(_) => None,
            };
            match line {
                Some(l) => {
                    out.push_str(&l);
                    out.push('\n');
                }
                None => dropped.push(format!("{what} entry {}: {}", i + 1, e.trim())),
            }
        }
        *order = out;
    }
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{self, Chunk, Records, Stream};

    /// A made-up theme's two actors at version 1: a server whose arm
    /// reaches over a tap, and the tap, with every kind of line.
    const SERVER: &str = r##"format = "gp-actor 1"
name = "server"
sprites = ["arm-03", "arm-06", "mug-11", "mug-13"]

[[art]]
lines = """
# the server, in his own pictures
pic arm-03 art/reach.png 32 32 0 0
pic arm-06 art/pour.png 32 32 0 -2
timed arm-06 0 4 art/pour-2.png 32 32 0 -2 every=8
also arm-06 art/foam.png 16 8 4 -6 from=2
#+ recolor arm-06 box=2,0,31,31 9=- 12=- 3=#ff8800
#+ when stage == 2 pic arm-03 art/reach-night.png 32 32 0 0
pic mug-13 art/shatter.png 44 44 -6 -12
timed mug-11 0 2 art/burst.png 68 68 -18 -36 after=mug-13
#+ on hall pic arm-03 art/reach-hall.png 32 32 0 0
# The broken mug hides who stands behind it.
#+ mask_sprite mug-13 edge=art"""

[[made_from]]
lines = """
cell sheet-01 A01 arm-03 arm-06
# The fit held the arm to its outline.
fit model arm-03 arm-06
placed mug-13
placed mug-13 with arm-03 tap-09
# The burst keeps the first cell's picture.
kept mug-11 (A02's; A03 shares it)
placed mug-11 with
not placed mug-15 (not the burst's figure)"""

[[frame_checks]]
lines = """
# What the fit's checks saw.
arm-03 A01 abc ok
arm-06 A01 def pens: 3 drawn unlike the rest"""
"##;

    const TAP: &str = r##"format = "gp-actor 1"
name = "tap"
sprites = ["tap-09"]

[[art]]
lines = """
pic tap-09 art/tap.png 32 32 0 0
# The tap draws nothing while his arm is at it.
#+ with arm-03*1+0 pic tap-09 art/blank.png 32 32 0 0
#+ with arm-06*1-4+2&tap-09 arm-07 pic tap-09 art/blank.png 32 32 0 0
#+ with arm-03*1-0 pic tap-09 art/blank.png 32 32 0 0"""
"##;

    fn theme() -> (tempfile::TempDir, Vec<Actor>) {
        let d = tempfile::tempdir().unwrap();
        let poses = d.path().join("pose-run/poses");
        std::fs::create_dir_all(&poses).unwrap();
        let cell = serde_json::json!({"cell": "A01", "pictures": ["arm-03", "arm-06"]});
        let p = crate::picture::draws_only(
            "A01",
            crate::picture::Draws::from_cell("sheet-01", &cell).unwrap(),
        );
        std::fs::write(
            poses.join("A01.toml"),
            crate::picture::text(gp_theme::record_format::Kind::Pose, &p).unwrap(),
        )
        .unwrap();
        let actors = vec![
            crate::actor::from_text(SERVER).unwrap(),
            crate::actor::from_text(TAP).unwrap(),
        ];
        (d, actors)
    }

    fn rules(a: &Actor) -> Vec<String> {
        a.art
            .iter()
            .flat_map(|c| c.lines.split('\n'))
            .map(str::to_owned)
            .collect()
    }

    /// GitHub issue 305, item 2: every structured line of an actor's blocks
    /// becomes a pose or an entry of one, and the build makes the same
    /// lines from them; what no record says is listed by name.
    #[test]
    fn an_actor_s_blocks_become_poses_and_the_build_makes_the_same_lines() {
        let (d, actors) = theme();
        let mut layer = Data {
            set: "first".into(),
            ..Data::default()
        };
        let moved = move_actors(&actors, &mut layer, d.path());
        let (server, tap) = (&moved[0], &moved[1]);
        // No name of the board's on a moved actor.
        for m in &moved {
            assert!(
                m.actor.board_names().is_empty(),
                "{:?}",
                m.actor.board_names()
            );
        }
        // A pose is named by the theme's picture it draws.
        let names: Vec<&str> = tap.actor.poses.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["tap"]);
        let names: Vec<&str> = server.actor.poses.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "reach",
                "pour",
                "reach-night",
                "shatter",
                "burst",
                "reach-hall",
                "mug-15"
            ],
            "{names:?}"
        );
        // GitHub issue 306: the `#+ on` line is a pose limited to a room,
        // and the mask is on the pose that shows its picture.
        let on = server.actor.poses[5].on.as_ref().unwrap();
        assert_eq!(
            (on.rooms.as_slice(), on.x),
            (["hall".to_owned()].as_slice(), None)
        );
        let masks: Vec<(&str, &str)> = server
            .actor
            .poses
            .iter()
            .filter(|p| p.mask)
            .map(|p| (p.name.as_str(), p.mask_edge.as_str()))
            .collect();
        assert_eq!(masks, [("shatter", "art")]);
        assert!(server.actor.mask_note.is_some());
        // Nothing is left: the fit's own words and the notes of the facts
        // are on the poses too (GitHub issue 307).
        assert!(server.left.is_empty(), "{:?}", server.left);
        assert!(tap.left.is_empty(), "{:?}", tap.left);
        let burst = &server.actor.poses[4];
        assert_eq!(burst.kept[0].why, "A02's; A03 shares it");
        assert!(burst.kept[0].note.is_some());
        assert_eq!(burst.placed_with.len(), 1);
        assert!(burst.placed_with[0].with.is_empty());
        let with = &server.actor.poses[3].placed_with[0].with;
        assert_eq!(
            (with[0].body.as_deref(), with[1].body.as_deref()),
            (None, Some("tap")),
            "{with:?}"
        );
        assert!(server.actor.poses[0].fit_note.is_some());
        assert!(server.actor.poses[0].check.as_ref().unwrap().note.is_some());
        assert_eq!(
            server.actor.poses[6].not_placed[0].why,
            "not the burst's figure"
        );
        // The tap's `with` names the server's poses, by body and pose; a
        // picture no pose shows alone got a pose on the body that draws it.
        let w = &tap.actor.poses[0].with[1];
        assert_eq!(w.shows[0][0].body.as_deref(), Some("server"));
        assert_eq!(w.shows[0][1].body, None);
        assert!(
            layer
                .bodies
                .iter()
                .any(|b| b.name == "tap" && b.poses.iter().any(|p| p.builds == ["arm-07"])),
            "{layer:?}"
        );

        // Built, each actor's lines are its blocks' less what is left.
        let mut acts: Vec<Actor> = moved.iter().map(|m| m.actor.clone()).collect();
        crate::actor::fill_pictures(&mut acts, d.path());
        let plan = Plan {
            art_order: "poses server\nposes tap\n".into(),
            made_from_order: "poses server\n".into(),
            frame_checks_order: "poses server\n".into(),
            data: "first".into(),
            ..Plan::default()
        };
        let made = |s| {
            build::assemble(
                s,
                &Records {
                    plan: &plan,
                    actors: &acts,
                    rooms: &[],
                    behaviours: &[],
                    data: Some(&layer),
                    view: None,
                    layers: &[],
                },
            )
            .unwrap()
            .unwrap()
        };
        let mut want: Vec<String> = rules(&actors[0]);
        want.extend(rules(&actors[1]));
        assert_eq!(made(Stream::Art), want.join("\n") + "\n");
        assert_eq!(
            made(Stream::MadeFrom),
            "cell sheet-01 A01 arm-03 arm-06\n# The fit held the arm to its outline.\n\
             fit model arm-03 arm-06\nplaced mug-13\nplaced mug-13 with arm-03 tap-09\n\
             # The burst keeps the first cell's picture.\nkept mug-11 (A02's; A03 shares it)\n\
             placed mug-11 with\nnot placed mug-15 (not the burst's figure)\n"
        );
        assert_eq!(
            made(Stream::FrameChecks),
            "# What the fit's checks saw.\narm-03 A01 abc ok\n\
             arm-06 A01 def pens: 3 drawn unlike the rest\n"
        );
        // The moved records read back the same.
        for m in &moved {
            let text = crate::actor::to_text(&m.actor).unwrap();
            let mut back = crate::actor::from_text(&text).unwrap();
            back.poses.iter_mut().for_each(|p| p.from = None);
            let mut a = m.actor.clone();
            a.poses.iter_mut().for_each(|p| p.from = None);
            assert_eq!(back, a, "{text}");
        }
        let text = data::to_text(&layer).unwrap();
        assert_eq!(data::from_text(&text).unwrap(), layer);
    }

    /// GitHub issue 305, item 1: the build plan names the data layer, an
    /// actor's first entry is its poses' and its later ones go.
    #[test]
    fn the_plan_names_the_data_layer_and_each_actor_s_poses() {
        let (d, actors) = theme();
        let mut layer = Data {
            set: "first".into(),
            ..Data::default()
        };
        let moved = move_actors(&actors, &mut layer, d.path());
        let mut plan = Plan {
            art_order: "theme\nactor server\nroom hall\nactor server\nfigure x\nactor tap\n".into(),
            made_from_order: "theme\nactor server\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1".into(),
            }],
            ..Plan::default()
        };
        let dropped = rewrite_plan(&mut plan, "first", &moved);
        assert_eq!(plan.data, "first");
        assert_eq!(
            plan.art_order,
            "theme\nposes server\nroom hall\nfigure x\nposes tap\n"
        );
        assert_eq!(plan.made_from_order, "theme\nposes server\n");
        assert_eq!(dropped, ["art_order entry 4: actor server"]);
    }

    /// GitHub issue 306, item 2: a cycle drawn under a body moves to an
    /// `[[under]]` entry of its actor, the body names its board's entity,
    /// and the build writes the line after the stage line. A room the data
    /// layer gives other screens is not moved.
    #[test]
    fn a_cycle_under_a_body_moves_to_its_actor_and_builds_the_same_line() {
        const HERO: &str = r##"format = "gp-actor 1"
name = "hero"
sprites = ["sprite-hero-01"]

[[art]]
lines = """
pic sprite-hero-01 art/hero.png 16 16 0 0
# Dust under his feet in the yard.
#+ on yard under hero 0 26 dust-a:4 dust-b:4
#+ under hero 0 -2 glow:8"""
"##;
        let d = tempfile::tempdir().unwrap();
        let actors = vec![crate::actor::from_text(HERO).unwrap()];
        let mut layer = Data {
            set: "first".into(),
            ..Data::default()
        };
        let moved = move_actors(&actors, &mut layer, d.path());
        let m = &moved[0];
        assert!(m.left.is_empty(), "{:?}", m.left);
        assert_eq!(m.body.entity, "hero");
        assert_eq!(m.actor.under.len(), 2);
        let u = &m.actor.under[0];
        assert_eq!(
            (u.rooms.as_slice(), u.at),
            (["yard".to_owned()].as_slice(), [0, 26])
        );
        let text = crate::actor::to_text(&m.actor).unwrap();
        assert!(
            text.contains("[[under]]") && text.contains("[[under.frame]]"),
            "{text}"
        );
        assert_eq!(crate::actor::from_text(&text).unwrap(), m.actor);

        let plan = Plan {
            art_order: "theme\nposes hero\n".into(),
            art: vec![Chunk {
                lines: "gp-art 1\nstage 2 0 0 0 0 0 0".into(),
            }],
            data: "first".into(),
            ..Plan::default()
        };
        let acts = vec![m.actor.clone()];
        let built = |plan: &Plan| {
            build::assemble(
                Stream::Art,
                &Records {
                    plan,
                    actors: &acts,
                    rooms: &[],
                    behaviours: &[],
                    data: Some(&layer),
                    view: None,
                    layers: &[],
                },
            )
            .unwrap()
        };
        let want = "gp-art 1\nstage 2 0 0 0 0 0 0\npic sprite-hero-01 art/hero.png 16 16 0 0\n\
                    # Dust under his feet in the yard.\n\
                    #+ on yard under hero 0 26 dust-a:4 dust-b:4\n#+ under hero 0 -2 glow:8\n";
        assert_eq!(built(&plan).unwrap(), want);
        // With no stage line before it, the build names the problem.
        let bare = Plan {
            art: vec![Chunk {
                lines: "gp-art 1".into(),
            }],
            ..plan.clone()
        };
        let e = build::assemble(
            Stream::Art,
            &Records {
                plan: &bare,
                actors: &acts,
                rooms: &[],
                behaviours: &[],
                data: Some(&layer),
                view: None,
                layers: &[],
            },
        )
        .unwrap_err();
        assert!(e.iter().any(|p| p.contains("no `stage` line")), "{e:?}");

        // A room the data layer lists with other screens stays a line.
        let mut layer = Data {
            set: "first".into(),
            rooms: vec![data::RoomData {
                name: "yard".into(),
                screen: "yard-1".into(),
                ..data::RoomData::default()
            }],
            ..Data::default()
        };
        let moved = move_actors(&actors, &mut layer, d.path());
        assert_eq!(moved[0].actor.under.len(), 1);
        assert_eq!(
            moved[0]
                .left
                .iter()
                .map(|l| l.line.as_str())
                .collect::<Vec<_>>(),
            ["#+ on yard under hero 0 26 dust-a:4 dust-b:4"]
        );
    }

    #[test]
    fn a_line_the_records_would_write_otherwise_is_not_moved() {
        assert!(item("pic a art/a.png 8 8 0 0").is_ok());
        let e = item("pic a  art/a.png 8 8 0 0").err().unwrap();
        assert!(e.contains("would write it as"), "{e}");
        // GitHub issue 306: the lines an actor's records now say.
        assert!(item("#+ mask_sprite a b edge=art").is_ok());
        assert!(item("#+ mask_sprite a b").is_ok());
        assert!(item("#+ mask_sprite edge=art a").is_err());
        assert!(item("#+ on hall x=0-255 pic b art/b.png 8 8 0 0").is_ok());
        assert!(item("#+ on hall yard under hero 0 26 a:4 b:4").is_ok());
        assert!(item("#+ under hero 0 26 a:4").is_ok());
        assert!(item("#+ on hall timed b 0 4 art/b.png 8 8 0 0").is_err());
        // An offset of `-0` keeps its sign (GitHub issue 306, item 7).
        assert!(item("#+ with a*1+0 pic b art/b.png 8 8 0 0").is_ok());
        assert!(item("#+ with a*1-0&c*1+2-0 pic b art/b.png 8 8 0 -0").is_err());
        assert!(item("#+ with a*1-0&c*1+2-0 pic b art/b.png 8 8 0 0").is_ok());
        assert!(item("#+ with a*1-0 pic b art/b0-0.png 8 8 0 0").is_ok());
        let Ok(Item::With(_, w)) = item("#+ with a*1-0+2 pic b art/b.png 8 8 0 0") else {
            panic!("a `with` line");
        };
        assert_eq!(w.shows[0][0].minus_zero, ["dx"]);
        assert!(item("#+ when shown == 2 also b art/b.png 8 8 0 0 to=4").is_ok());
        assert!(item("#+ recolor b 1=- 2=#00ff00").is_ok());
    }
}
