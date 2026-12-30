//! A game's data layer (GitHub issue 296, decision 6 of the format issue
//! 278): everything a port takes from one set of its ROMs by the board's
//! own names, in one file beside the model, `GAME/data/SET.toml`
//! (`format = "gp-data 1"`), named for the set.
//!
//! A theme never reads it. A theme's actors say what they are in the
//! game's terms: a body, its poses, its place. The data layer says which
//! of the board's pictures each pose of each body is. So one check lists
//! exactly what a port takes from a ROM, and the same actors play on
//! another set (or another board) with another data layer and no change
//! to any actor's record.
//!
//! - `[[body]]`: a body of the game by the name actors give it, with its
//!   poses, each the board's pictures that show it.
//! - `[[room]]`: a room by the name room records give it, with the
//!   board's name for its screen.
//!
//! [`pic_lines`] makes art.txt's `pic` lines from a theme's version 2
//! actors and a data layer. [`board_names`] lists what a theme's version 2
//! actors and rooms hold that belongs here instead.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::actor::Actor;
use crate::room::Room;

/// A game's data layer for one set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    /// The set it is for, the file's name too.
    pub set: String,
    #[serde(default, rename = "body", skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Body>,
    #[serde(default, rename = "room", skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomData>,
    /// Version 2 (GitHub issue 310): the board's own lanes, each where the
    /// game puts the top left of the picture of a body at distance 0 and
    /// height 0 of it and a step along and up. A view that places holds
    /// the places it reads to them (`gp theme view check`).
    #[serde(default, rename = "lane", skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<crate::place::Lane>,
}

/// A body of the game: the board's pictures of each of its poses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// The name actors give it.
    pub name: String,
    #[serde(default, rename = "pose", skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<BodyPose>,
    /// The board's sprites that are it, and those it draws with others:
    /// a version 1 actor's `sprites` and `shares` ([`lift`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprites: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<String>,
    /// The board's names its actor's figures read, by the figure's name.
    #[serde(default, rename = "figure", skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<BodyFigure>,
    /// The board's entity it is, as an `#+ under` line names it (its
    /// pictures are `sprite-ENTITY-CODE`; GitHub issue 306).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entity: String,
    /// Version 2 (GitHub issue 310): how the place of every body of this
    /// kind is read. An actor that says none takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::place::Place>,
    /// Version 2: it has no place on purpose, and a view that places
    /// leaves it where the game draws it, over what has one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drawn_over: bool,
}

impl Data {
    /// The version its record is written as: 2 when it says a place, a
    /// body drawn over or a lane, else 1, so a data layer from before them
    /// reads and writes as it did.
    pub fn version(&self) -> u32 {
        let new = !self.lanes.is_empty()
            || self
                .bodies
                .iter()
                .any(|b| b.place.is_some() || b.drawn_over);
        if new { 2 } else { 1 }
    }
}

/// The board's names of one figure of a body's actor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyFigure {
    /// The figure's name on the actor.
    pub name: String,
    /// The board's sprites it is drawn in place of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<String>,
    #[serde(default, rename = "input", skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<FigureInput>,
}

/// The board's sprites one input of a figure looks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FigureInput {
    /// The input's name on the figure.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub build: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds: Vec<String>,
}

/// A pose of a body: the board's pictures that show it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyPose {
    /// The name actors give it.
    pub name: String,
    /// Which picture of the body's entity in the model it is, by the name
    /// the kit and the sprite tools give it (GitHub issue 390): `base`,
    /// `clipC.F`, `state.NAME` or `state.NAME.clipC.F`. gp fills `builds`
    /// from it, so a clip or a state added to the model moves no pose.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub of: String,
    /// The board's pictures, by the names the game's kit gives them. May
    /// be left out with `of`; given with it, the two must agree.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds: Vec<String>,
}

/// A room of the game: the board's name for its screen, and what a piece
/// laid by cells needs of the board (GitHub issue 305): the classes of the
/// screen's cells and the tests of their pixels. A room may be listed once
/// for each group of ROM sets whose screens differ in their tile codes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomData {
    /// The name room records give it.
    pub name: String,
    /// The board's name for the screen.
    pub screen: String,
    /// More screens it is, which the same classes of cells skin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
    /// The ROM sets these cells are of. Left out: every set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
    /// The classes of its cells, in order: a class's `not` names one
    /// before it.
    #[serde(default, rename = "cells", skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<crate::room_lines::CellClass>,
    /// The tests of its cells' pixels a mask names.
    #[serde(default, rename = "mask", skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<crate::room_lines::PixelMask>,
    /// More of the board's pictures the room's picture is placed whole on,
    /// which are not on its `#+ room` line (GitHub issue 307). A room
    /// record with `placed = true` writes them on its `placed` fact, after
    /// the listing's screens.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placed_screens: Vec<String>,
}

/// The data folder of a game's folder.
pub fn dir(game: &Path) -> PathBuf {
    game.join("data")
}

/// A set's data file in a game's folder.
pub fn path(game: &Path, set: &str) -> PathBuf {
    dir(game).join(format!("{set}.toml"))
}

/// A data layer from its text.
pub fn from_text(text: &str) -> Result<Data, String> {
    let d: Data = record_format::read_toml(Kind::Data, text)?;
    let mut bodies = BTreeSet::new();
    for b in &d.bodies {
        if !bodies.insert(&b.name) {
            return Err(format!("body {} is there twice", b.name));
        }
        let mut poses = BTreeSet::new();
        for p in &b.poses {
            if !poses.insert(&p.name) {
                return Err(format!("body {}: pose {} is there twice", b.name, p.name));
            }
        }
    }
    Ok(d)
}

/// A data layer as its file's text.
pub fn to_text(d: &Data) -> Result<String, String> {
    record_format::toml_text_of(Kind::Data, d.version(), d)
}

/// Reads a game's data layer for a set.
pub fn read(game: &Path, set: &str) -> Result<Data, String> {
    let p = path(game, set);
    let d = fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e}", p.display()))
        .and_then(|t| from_text(&t).map_err(|e| format!("{}: {e}", p.display())))?;
    if d.set != set {
        return Err(format!(
            "{}: it is for the set {:?}, not {set:?}",
            p.display(),
            d.set
        ));
    }
    Ok(d)
}

/// Writes a game's data layer.
pub fn write(game: &Path, d: &Data) -> Result<PathBuf, String> {
    if !crate::actor::name_ok(&d.set) {
        return Err(format!(
            "{:?} can't name a set: lower-case letters, digits, `-` and `_`",
            d.set
        ));
    }
    let p = path(game, &d.set);
    fs::create_dir_all(dir(game)).map_err(|e| e.to_string())?;
    fs::write(&p, to_text(d)?).map_err(|e| e.to_string())?;
    Ok(p)
}

/// art.txt's `pic` lines for a theme's version 2 actors on one data
/// layer: for each pose of each actor, a line for each of the board's
/// pictures the data layer gives that pose of its body, with the lines of
/// its entries (crate::shown) and the notes above them. The second list
/// is what does not join: an actor with no body in the data layer, or a
/// pose the body has not got there.
pub fn pic_lines(actors: &[Actor], data: &Data) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for a in actors {
        let Some(body) = &a.body else {
            continue;
        };
        let Some(b) = data.bodies.iter().find(|b| &b.name == body) else {
            problems.push(format!(
                "actor {}: the set {} has no body {body}",
                a.name, data.set
            ));
            continue;
        };
        let resolve = |other: Option<&str>, pose: &str| resolve(data, other.unwrap_or(body), pose);
        lines.extend(crate::shown::note_lines(&a.note));
        for p in &a.poses {
            let Some(bp) = b.poses.iter().find(|x| x.name == p.name) else {
                problems.push(format!(
                    "actor {}: the set {} has no pose {} of the body {body}",
                    a.name, data.set, p.name
                ));
                continue;
            };
            lines.extend(crate::shown::note_lines(&p.note));
            match pose_lines(a, p, &bp.builds, &resolve, data) {
                Ok(l) => lines.extend(l),
                Err(e) => problems.push(format!("actor {}: pose {}: {e}", a.name, p.name)),
            }
        }
        match mask_lines(a, b) {
            Ok(l) => lines.extend(l),
            Err(e) => problems.push(format!("actor {}: {e}", a.name)),
        }
    }
    (lines, problems)
}

/// An actor's `#+ mask_sprite` lines (GitHub issue 306): the board's
/// pictures of its poses that mask, in the order of its poses, on one
/// line, and those that mask with `edge = "art"` on a second, with the
/// actor's `mask_note` above the first. `body` is its body in the data
/// layer.
pub fn mask_lines(a: &Actor, body: &Body) -> Result<Vec<String>, String> {
    let mut plain: Vec<String> = Vec::new();
    let mut edged: Vec<String> = Vec::new();
    for p in a.poses.iter().filter(|p| p.mask) {
        let Some(bp) = body.poses.iter().find(|x| x.name == p.name) else {
            continue;
        };
        match p.mask_edge.as_str() {
            "" => plain.extend(bp.builds.iter().cloned()),
            "art" => edged.extend(bp.builds.iter().cloned()),
            e => return Err(format!("pose {}: `mask_edge` is `art`, not {e:?}", p.name)),
        }
    }
    if let Some(p) = a.poses.iter().find(|p| !p.mask && !p.mask_edge.is_empty()) {
        return Err(format!(
            "pose {}: `mask_edge` is for a pose that masks",
            p.name
        ));
    }
    let mut out = Vec::new();
    if plain.is_empty() && edged.is_empty() {
        if a.mask_note.is_some() {
            return Err("it has a `mask_note` and no pose that masks".to_owned());
        }
        return Ok(out);
    }
    out.extend(crate::shown::note_lines(&a.mask_note));
    if !plain.is_empty() {
        out.push(format!("#+ mask_sprite {}", plain.join(" ")));
    }
    if !edged.is_empty() {
        out.push(format!("#+ mask_sprite {} edge=art", edged.join(" ")));
    }
    Ok(out)
}

/// The screens of `rooms` (GitHub issue 306): each room's screens in the
/// data layer, else the screen of the room's own name, each once.
pub fn screens_of_rooms(rooms: &[String], data: &Data) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rooms {
        let listed: Vec<&RoomData> = data.rooms.iter().filter(|x| &x.name == r).collect();
        let screens: Vec<String> = if listed.is_empty() {
            vec![r.clone()]
        } else {
            listed
                .iter()
                .flat_map(|x| std::iter::once(&x.screen).chain(&x.screens))
                .cloned()
                .collect()
        };
        for s in screens {
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// art.txt's `#+ under` lines of a theme's version 2 actors (GitHub issue
/// 306): each actor's `[[under]]` entries, with their notes, the board's
/// entity its body is in the data layer, on its rooms' screens.
pub fn under_lines(actors: &[Actor], data: &Data) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for a in actors.iter().filter(|a| !a.under.is_empty()) {
        let Some(body) = &a.body else {
            problems.push(format!(
                "actor {}: an `[[under]]` is for a version 2 actor with a body",
                a.name
            ));
            continue;
        };
        let Some(b) = data.bodies.iter().find(|b| &b.name == body) else {
            problems.push(format!(
                "actor {}: the set {} has no body {body}",
                a.name, data.set
            ));
            continue;
        };
        if b.entity.is_empty() {
            problems.push(format!(
                "actor {}: it has an `[[under]]`, and the body {body} names no `entity` in the set {}",
                a.name, data.set
            ));
            continue;
        }
        for u in &a.under {
            if u.frames.is_empty() || u.frames.iter().any(|f| f.hold == 0) {
                problems.push(format!(
                    "actor {}: an `[[under]]` has frames, each held 1 game frame or more",
                    a.name
                ));
                continue;
            }
            lines.extend(crate::shown::note_lines(&u.note));
            let steps: Vec<String> = u
                .frames
                .iter()
                .map(|f| format!("{}:{}", f.name, f.hold))
                .collect();
            let rule = format!(
                "under {} {} {} {}",
                b.entity,
                u.at[0],
                u.at[1],
                steps.join(" ")
            );
            lines.push(if u.rooms.is_empty() {
                format!("#+ {rule}")
            } else {
                format!(
                    "#+ on {} {rule}",
                    screens_of_rooms(&u.rooms, data).join(" ")
                )
            });
        }
    }
    (lines, problems)
}

/// The board's pictures of a body's pose in a data layer.
fn resolve(data: &Data, body: &str, pose: &str) -> Result<Vec<String>, String> {
    data.bodies
        .iter()
        .find(|b| b.name == body)
        .ok_or_else(|| format!("the set {} has no body {body}", data.set))?
        .poses
        .iter()
        .find(|p| p.name == pose)
        .map(|p| p.builds.clone())
        .ok_or_else(|| format!("the set {} has no pose {pose} of the body {body}", data.set))
}

/// One pose's lines, for each of its pictures of the board's: its own
/// `pic`, `#+ place` and `#+ transform`, then its entries', each with its
/// note above it.
fn pose_lines(
    a: &Actor,
    p: &crate::actor::Shown,
    builds: &[String],
    resolve: crate::shown::Resolve,
    data: &Data,
) -> Result<Vec<String>, String> {
    use crate::shown::{self as s, Kind, note_lines};
    let mut out = Vec::new();
    // A pose limited to some rooms (GitHub issue 306): `#+ on SCREEN...
    // [x=A-B]` before its picture's rule.
    let on = match &p.on {
        None => String::new(),
        Some(o) => {
            if o.rooms.is_empty() {
                return Err("its `on` names no room".to_owned());
            }
            let mut w = format!("#+ on {}", screens_of_rooms(&o.rooms, data).join(" "));
            if let Some([x0, x1]) = o.x {
                if x0 > x1 {
                    return Err(format!(
                        "its `on` takes columns {x0} to {x1}, the first past the last"
                    ));
                }
                w.push_str(&format!(" x={x0}-{x1}"));
            }
            w.push(' ');
            w
        }
    };
    if !on.is_empty() && p.art.is_empty() {
        return Err("its `on` is for its own picture, and it draws none".to_owned());
    }
    for build in builds {
        if !p.art.is_empty() {
            out.push(format!(
                "{on}pic {build} {} {} {} {} {}",
                p.art, p.size[0], p.size[1], p.at[0], p.at[1]
            ));
            if let Some(place) = &a.place {
                if matches!(place.lane, Some(crate::place::Source::Band { .. })) {
                    return Err(
                        "its place reads a band of the board's; the data layer's body says that place"
                            .to_owned(),
                    );
                }
                out.push(format!("#+ place {build} {}", place_words(place)?));
                if place.turned {
                    out.push(format!("#+ turned {build}"));
                }
            }
            out.extend(angle_lines(a, p, build)?);
            if let Some(t) = p.transform.filter(|t| !t.is_identity()) {
                out.push(format!("#+ transform {build} {}", six(t)));
            }
        }
        for d in &p.timed {
            out.extend(note_lines(&d.note));
            out.push(s::draw_line(d, Kind::Timed, build, resolve)?);
        }
        for d in &p.also {
            out.extend(note_lines(&d.note));
            out.push(s::draw_line(d, Kind::Also, build, resolve)?);
        }
        for w in &p.with {
            out.extend(note_lines(&w.note));
            out.push(format!(
                "#+ with {} {}",
                s::shows_words(&w.shows, resolve)?,
                s::draw_line(&w.draw, w.draw.kind, build, resolve)?
            ));
        }
        for w in &p.when {
            out.extend(note_lines(&w.note));
            out.push(format!(
                "#+ when {} {}",
                s::test_words(&w.test)?,
                s::draw_line(&w.draw, w.draw.kind, build, resolve)?
            ));
        }
        for r in &p.recolor {
            out.extend(note_lines(&r.note));
            out.push(s::recolor_line(r, build)?);
        }
    }
    Ok(out)
}

/// The made-from facts of a theme's version 2 actors' poses on one data
/// layer (GitHub issue 305): for each picture record the poses of an
/// actor name, in the order first named, `cell SHEET ID NAME...` (a
/// pose's record) or `placed NAME...` (an element's), and `fit HOW
/// NAME...` for the poses that say how they were fitted; then `placed
/// NAME...` for the poses made another way, and `fit HOW NAME...` for
/// the poses with no picture record that say how they were fitted. Then
/// each pose's facts in the fit's own words (GitHub issue 307): `kept
/// NAME (WHY)`, `not placed NAME (WHY)` and `placed NAME with NAMES`, one
/// for each of its pictures. Each line has its notes above it: a pose's
/// `picture_note` above its `cell` or `placed` line, its `fit_note` above
/// its `fit` line, an entry's own note above the entry's lines.
pub fn made_from_lines(actors: &[Actor], data: &Data) -> (Vec<String>, Vec<String>) {
    use crate::actor::PictureFrom;
    use crate::shown::note_lines;
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    // The notes of `poses` a line names, each once, in their order.
    let notes = |poses: &[&crate::actor::Shown], fit: bool| -> Vec<String> {
        poses
            .iter()
            .flat_map(|p| note_lines(if fit { &p.fit_note } else { &p.picture_note }))
            .collect()
    };
    for a in actors {
        let Some(body) = &a.body else { continue };
        let mut groups: Vec<(&str, Vec<&crate::actor::Shown>)> = Vec::new();
        let mut placed: Vec<String> = Vec::new();
        let mut placed_poses: Vec<&crate::actor::Shown> = Vec::new();
        for p in &a.poses {
            match &p.picture {
                Some(id) => match groups.iter_mut().find(|(g, _)| g == id) {
                    Some((_, v)) => v.push(p),
                    None => groups.push((id, vec![p])),
                },
                None if p.placed => match resolve(data, body, &p.name) {
                    Ok(b) => {
                        placed.extend(b);
                        placed_poses.push(p);
                    }
                    Err(e) => problems.push(format!("actor {}: {e}", a.name)),
                },
                None => {}
            }
        }
        for (id, poses) in groups {
            let (mut names, mut fitted, mut how) = (Vec::new(), Vec::new(), None);
            let mut fit_poses: Vec<&crate::actor::Shown> = Vec::new();
            for p in &poses {
                match resolve(data, body, &p.name) {
                    Ok(b) => {
                        if let Some(f) = &p.fit {
                            how.get_or_insert(f.as_str());
                            fitted.extend(b.iter().cloned());
                            fit_poses.push(p);
                        }
                        names.extend(b);
                    }
                    Err(e) => problems.push(format!("actor {}: {e}", a.name)),
                }
            }
            match &poses[0].from {
                Some(PictureFrom::Cell { sheet }) => {
                    lines.extend(notes(&poses, false));
                    lines.push(format!("cell {sheet} {id} {}", names.join(" ")));
                }
                Some(PictureFrom::Whole) => {
                    lines.extend(notes(&poses, false));
                    lines.push(format!("placed {}", names.join(" ")));
                }
                None => {
                    problems.push(format!(
                        "actor {}: pose {} names the picture record {id}, which the theme has not got",
                        a.name, poses[0].name
                    ));
                    continue;
                }
            }
            if let Some(h) = how {
                lines.extend(notes(&fit_poses, true));
                lines.push(format!("fit {h} {}", fitted.join(" ")));
            }
        }
        if !placed.is_empty() {
            lines.extend(notes(&placed_poses, false));
            lines.push(format!("placed {}", placed.join(" ")));
        }
        // How the poses with no picture record were fitted (a part a pose
        // of another cell holds), by how, in the order first said.
        let mut fits: Vec<(&str, Vec<String>, Vec<&crate::actor::Shown>)> = Vec::new();
        for p in a.poses.iter().filter(|p| p.picture.is_none()) {
            let Some(how) = &p.fit else { continue };
            match resolve(data, body, &p.name) {
                Ok(b) => match fits.iter_mut().find(|(h, ..)| h == how) {
                    Some((_, v, ps)) => {
                        v.extend(b);
                        ps.push(p);
                    }
                    None => fits.push((how, b, vec![p])),
                },
                Err(e) => problems.push(format!("actor {}: {e}", a.name)),
            }
        }
        for (how, names, poses) in fits {
            lines.extend(notes(&poses, true));
            lines.push(format!("fit {how} {}", names.join(" ")));
        }
        // The fit's facts in its own words (GitHub issue 307).
        for p in &a.poses {
            if p.kept.is_empty() && p.not_placed.is_empty() && p.placed_with.is_empty() {
                continue;
            }
            let builds = match resolve(data, body, &p.name) {
                Ok(b) => b,
                Err(e) => {
                    problems.push(format!("actor {}: {e}", a.name));
                    continue;
                }
            };
            for (word, said) in [("kept", &p.kept), ("not placed", &p.not_placed)] {
                for s in said {
                    if s.why.contains('\n') {
                        problems.push(format!(
                            "actor {}: pose {}: the words of a `{word}` fact are on one line",
                            a.name, p.name
                        ));
                        continue;
                    }
                    lines.extend(note_lines(&s.note));
                    for b in &builds {
                        lines.push(format!("{word} {b} ({})", s.why));
                    }
                }
            }
            for w in &p.placed_with {
                let mut with: Vec<String> = Vec::new();
                for r in &w.with {
                    match resolve(data, r.body.as_deref().unwrap_or(body), &r.pose) {
                        Ok(b) => with.extend(b),
                        Err(e) => problems.push(format!("actor {}: pose {}: {e}", a.name, p.name)),
                    }
                }
                lines.extend(note_lines(&w.note));
                for b in &builds {
                    let mut l = format!("placed {b} with");
                    for n in &with {
                        l.push(' ');
                        l.push_str(n);
                    }
                    lines.push(l);
                }
            }
        }
    }
    (lines, problems)
}

/// The frame checks of a theme's version 2 actors' poses on one data
/// layer (GitHub issue 305): `NAME ID SHA256 SAYS` for each picture of
/// the board's of each pose with a check, the picture record's id its
/// cell: the check's own, else the pose's. A check's note is above its
/// lines (GitHub issue 307).
pub fn frame_check_lines(actors: &[Actor], data: &Data) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for a in actors {
        let Some(body) = &a.body else { continue };
        for p in &a.poses {
            let Some(c) = &p.check else { continue };
            let Some(id) = c.picture.as_ref().or(p.picture.as_ref()) else {
                problems.push(format!(
                    "actor {}: pose {} has a frame check and names no picture record",
                    a.name, p.name
                ));
                continue;
            };
            match resolve(data, body, &p.name) {
                Ok(b) => {
                    lines.extend(crate::shown::note_lines(&c.note));
                    for n in b {
                        lines.push(format!("{n} {id} {} {}", c.sha256, c.says));
                    }
                }
                Err(e) => problems.push(format!("actor {}: {e}", a.name)),
            }
        }
    }
    (lines, problems)
}

fn six(t: crate::place::Transform) -> String {
    let w: Vec<String> = t.0.iter().map(i64::to_string).collect();
    w.join(" ")
}

/// art.txt's lines for a pose's pictures by the angle it is seen from
/// (GitHub issue 326): `#+ faces` for which way the actor faces, and an
/// `#+ angle` for each.
fn angle_lines(a: &Actor, p: &crate::actor::Shown, build: &str) -> Result<Vec<String>, String> {
    if p.angles.is_empty() {
        return Ok(Vec::new());
    }
    let Some(place) = &a.place else {
        return Err("it has an `[[angle]]`, and the actor has no `[place]`".to_owned());
    };
    let mut out = Vec::new();
    if let Some(f) = &place.faces {
        let by = source_word(&f.by).filter(|_| (1..=gp_present::place::MOST).contains(&f.circle));
        let Some(by) = by else {
            return Err(
                "its place's `faces` is `by` a number, a field or a counter, with a `circle` of 1 or more"
                    .to_owned(),
            );
        };
        out.push(format!("#+ faces {build} {by} {}", f.circle));
    }
    for (i, x) in p.angles.iter().enumerate() {
        if !(0..360).contains(&x.degrees) || x.size.iter().any(|n| *n <= 0) || x.art.is_empty() {
            return Err(format!(
                "its `[[angle]]` at {} takes 0 to 359 degrees, an `art` and its `size`",
                x.degrees
            ));
        }
        if p.angles[..i].iter().any(|y| y.degrees == x.degrees) {
            return Err(format!("its `[[angle]]` at {} is there twice", x.degrees));
        }
        out.push(format!(
            "#+ angle {build} {} {} {} {} {} {}{}",
            x.degrees,
            x.art,
            x.size[0],
            x.size[1],
            x.at[0],
            x.at[1],
            if x.flip { " flip" } else { "" }
        ));
    }
    Ok(out)
}

/// The word of a number, a field or a counter. None for a band.
fn source_word(s: &crate::place::Source) -> Option<String> {
    use crate::place::Source;
    match s {
        Source::Fixed(n) => Some(n.to_string()),
        Source::Field(f) if f == "x" || f == "y" => Some(f.clone()),
        Source::Field(f) => Some(format!("field:{f}")),
        Source::Counter { counter } => Some(format!("counter:{counter}")),
        Source::Band { .. } => None,
    }
}

/// A place's three words on a `#+ place` line: a whole number, `x` or
/// `y` (the body's own place), `field:NAME` (another field of the body)
/// or `counter:NAME` (a counter of the model, for the lane only). For a
/// place so far across, the first is `across:` with one of these, and a
/// counter is a number of any of the three.
fn place_words(p: &crate::place::Place) -> Result<String, String> {
    use crate::place::Source;
    // On no lane a counter is its own number.
    let side = p.side()?;
    let free = matches!(side, crate::place::Side::Across(_));
    let word = |s: &Source, lane: bool| match s {
        Source::Fixed(n) => Ok(n.to_string()),
        Source::Field(f) if f == "x" || f == "y" => Ok(f.clone()),
        Source::Field(f) => Ok(format!("field:{f}")),
        Source::Counter { counter } if lane || free => Ok(format!("counter:{counter}")),
        Source::Band {
            band,
            start,
            step,
            lanes,
        } if lane => {
            if *step <= 0 || lanes.is_empty() {
                return Err(format!(
                    "its lane's bands of {band:?} need a `step` over 0 and their `lanes`"
                ));
            }
            let of = if band == "x" || band == "y" {
                band.clone()
            } else {
                format!("field:{band}")
            };
            let lanes: Vec<String> = lanes.iter().map(i64::to_string).collect();
            Ok(format!("band:{of}:{start}:{step}:{}", lanes.join(",")))
        }
        Source::Band { band, .. } => Err(format!(
            "its place reads a band of {band:?} for a distance or height; a band gives a lane only"
        )),
        Source::Counter { counter } => Err(format!(
            "its place reads the counter {counter:?} for a distance or height; a counter gives a lane only"
        )),
    };
    let side = match side {
        crate::place::Side::Lane(l) => word(l, true)?,
        crate::place::Side::Across(a) => format!("across:{}", word(a, false)?),
    };
    Ok(format!(
        "{side} {} {}",
        word(&p.distance, false)?,
        match &p.height {
            Some(h) => word(h, false)?,
            None => "0".to_owned(),
        }
    ))
}

/// art.txt's lines for what a data layer says of the bodies' places
/// (GitHub issue 310): a `#+ place` for each picture of a body with a
/// `place`, but those an actor's own place is on already; and for a view
/// that places, `#+ drawn_over` and the board's own lanes.
pub fn place_lines(actors: &[Actor], data: &Data, placing: bool) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for a in actors.iter().filter(|a| a.place.is_some()) {
        for b in data
            .bodies
            .iter()
            .filter(|b| Some(&b.name) == a.body.as_ref())
        {
            let drawn = |n: &str| a.poses.iter().any(|p| p.name == n && !p.art.is_empty());
            for p in b.poses.iter().filter(|p| drawn(&p.name)) {
                said.extend(p.builds.iter().map(String::as_str));
            }
        }
    }
    for b in &data.bodies {
        let builds = || b.poses.iter().flat_map(|p| &p.builds);
        if let Some(place) = &b.place {
            match place_words(place) {
                Ok(w) => {
                    for build in builds() {
                        if said.insert(build) {
                            lines.push(format!("#+ place {build} {w}"));
                            if place.turned {
                                lines.push(format!("#+ turned {build}"));
                            }
                        }
                    }
                }
                Err(e) => problems.push(format!("the set {}, body {}: {e}", data.set, b.name)),
            }
        }
        if placing && b.drawn_over && builds().next().is_some() {
            let w: Vec<&str> = builds().map(String::as_str).collect();
            lines.push(format!("#+ drawn_over {}", w.join(" ")));
        }
    }
    if placing {
        for l in &data.lanes {
            lines.push(format!(
                "#+ board_lane {} {} {} {} {} {} {}",
                l.lane, l.origin[0], l.origin[1], l.along[0], l.along[1], l.up[0], l.up[1]
            ));
        }
    }
    (lines, problems)
}

/// art.txt's lines for a view: `#+ view flat` and a `#+ lane` line for
/// each lane, back to front, or a view that places in its own words.
pub fn view_lines(v: &crate::place::View) -> Vec<String> {
    use gp_present::place::{Nearer, Placing};
    let mut out = crate::shown::note_lines(&v.note);
    match v.placing() {
        Some(Placing::Oblique(o)) => {
            let lanes: Vec<String> = o.lanes.iter().map(i64::to_string).collect();
            let steps: Vec<String> = [o.origin, o.along, o.across, o.up]
                .iter()
                .flatten()
                .map(i64::to_string)
                .collect();
            out.push(format!(
                "#+ view oblique {} {} {}",
                steps.join(" "),
                match o.nearer {
                    Nearer::More => "more",
                    Nearer::Less => "less",
                    Nearer::Board => "board",
                },
                lanes.join(" ")
            ));
            return out;
        }
        Some(Placing::Perspective(p)) => {
            out.push(format!(
                "#+ view perspective {} {} {} {} {} {}{}",
                p.vanish[0],
                p.vanish[1],
                p.focal,
                p.height,
                p.eye,
                if p.less { "less" } else { "more" },
                // Said only when it is not 0, so a view without it is the
                // line an older gp reads.
                if p.centre == 0 {
                    String::new()
                } else {
                    format!(" {}", p.centre)
                }
            ));
            out.extend(
                p.tracks
                    .iter()
                    .map(|[lane, across]| format!("#+ track {lane} {across}")),
            );
            return out;
        }
        Some(Placing::Camera(c)) => {
            // A record is held to words a painter reads when it is read.
            let words = v.camera.clone().unwrap_or_default().words();
            out.push(format!(
                "#+ view camera {} {} {} {}",
                c.vanish[0],
                c.vanish[1],
                c.focal,
                words.unwrap_or_default()
            ));
            out.extend(
                c.tracks
                    .iter()
                    .map(|[lane, across]| format!("#+ track {lane} {across}")),
            );
            return out;
        }
        Some(Placing::Radial(r)) => {
            out.push(format!(
                "#+ view radial {} {} {} {} {} {} {} {}",
                r.origin[0],
                r.origin[1],
                r.start,
                r.along[0],
                r.along[1],
                r.up[0],
                r.up[1],
                r.circle
            ));
            out.extend(
                v.rays
                    .iter()
                    .map(|r| format!("#+ ray {} {}", r.lane, r.angle)),
            );
            return out;
        }
        None => {}
    }
    out.push(format!("#+ view {}", v.kind));
    for l in v.lanes() {
        out.push(format!(
            "#+ lane {} {} {} {} {} {} {} {}",
            l.lane,
            l.origin[0],
            l.origin[1],
            l.along[0],
            l.along[1],
            l.up[0],
            l.up[1],
            if l.nearer_less { "less" } else { "more" }
        ));
    }
    out
}

fn lane_word(l: Option<i64>) -> String {
    l.map_or_else(|| "-".to_owned(), |n| n.to_string())
}

/// art.txt's `#+ piece` lines for a theme's version 2 rooms, each piece
/// placed on each screen the data layer gives its room
/// ([`crate::room_lines::placed_lines`]).
pub fn piece_lines(rooms: &[Room], data: &Data) -> (Vec<String>, Vec<String>) {
    crate::room_lines::placed_lines(rooms, data)
}

/// art.txt's `#+ line_layer` and `#+ line_key` lines for a theme's
/// per-line layers, each on every screen the data layer gives its room
/// (GitHub issue 380), or on every screen when it names none.
pub fn layer_lines(
    layers: &[crate::line_layer::LineLayer],
    data: Option<&Data>,
) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for l in layers {
        let screens = match (&l.room, data) {
            (None, _) => vec!["-".to_owned()],
            (Some(room), Some(d)) => {
                let screens = crate::room_lines::screens_of(&crate::room_lines::entries(d, room));
                if screens.is_empty() {
                    problems.push(format!(
                        "line layer {}: the set {} has no room {room}",
                        l.name, d.set
                    ));
                    continue;
                }
                screens
            }
            (Some(room), None) => {
                problems.push(format!(
                    "line layer {}: it is in the room {room}, and the theme's build plan names no data layer",
                    l.name
                ));
                continue;
            }
        };
        lines.extend(crate::shown::note_lines(&l.note));
        for screen in screens {
            if let Some(p) = &l.plane {
                let turn = p.turn.as_ref().and_then(crate::line_layer::Turn::words);
                lines.push(format!(
                    "#+ plane {screen} {} {} {} {} {} {} {}{}",
                    l.name,
                    l.art,
                    p.size[0],
                    p.size[1],
                    p.height,
                    p.along,
                    p.across,
                    turn.map_or_else(String::new, |t| format!(" {t}"))
                ));
                continue;
            }
            lines.push(format!(
                "#+ line_layer {screen} {} {} {} {}",
                l.name,
                l.art,
                lane_word(l.lane),
                l.distance
            ));
            // A key is the layer's of that name in the lines before it.
            for k in &l.keys {
                lines.push(format!(
                    "#+ line_key {} {} {} {} {}",
                    l.name, k.row, k.src, k.scale, k.shift
                ));
            }
        }
    }
    (lines, problems)
}

/// A block of copied lines a move to version 2 leaves behind (decision
/// 7 of the format issue 278): which record, which of its blocks, and how
/// many lines. Nothing of it is written anywhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Left {
    /// `actors/NAME` or `rooms/NAME`.
    pub record: String,
    /// `art`, `made_from` or `frame_checks`.
    pub block: &'static str,
    /// Which of the record's blocks of that kind, from 1.
    pub index: usize,
    pub lines: usize,
}

fn left(record: &str, blocks: [(&'static str, &[crate::build::Chunk]); 3]) -> Vec<Left> {
    let mut out = Vec::new();
    for (block, chunks) in blocks {
        for (i, c) in chunks.iter().enumerate() {
            out.push(Left {
                record: record.to_owned(),
                block,
                index: i + 1,
                lines: c.lines.lines().count(),
            });
        }
    }
    out
}

/// The copied blocks of a room, which no move takes: a room is written
/// anew as pieces.
pub fn left_of_room(r: &Room) -> Vec<Left> {
    left(
        &format!("rooms/{}", r.name),
        [
            ("art", &r.art),
            ("made_from", &r.made_from),
            ("frame_checks", &r.frame_checks),
        ],
    )
}

/// What moving one actor to version 2 makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lifted {
    /// The actor in the game's terms: its body named, no name of the
    /// board's, no copied block.
    pub actor: Actor,
    /// Its body for the data layer, with every name of the board's the
    /// actor held.
    pub body: Body,
    /// How many names of the board's moved.
    pub names: usize,
    /// The copied blocks left behind.
    pub left: Vec<Left>,
}

/// A version 1 actor moved to version 2: what is structured goes with
/// it, the board's names to its body in the data layer, and its copied
/// blocks nowhere. None for an actor at version 2 already.
pub fn lift(a: &Actor) -> Option<Lifted> {
    if a.version() >= 2 {
        return None;
    }
    let mut actor = a.clone();
    let name = a.name.clone();
    let mut body = Body {
        name: name.clone(),
        sprites: std::mem::take(&mut actor.sprites),
        shares: std::mem::take(&mut actor.shares),
        ..Body::default()
    };
    let mut names = body.sprites.len() + body.shares.len();
    for f in &mut actor.figures {
        let mut bf = BodyFigure {
            name: f.name.clone(),
            anchors: std::mem::take(&mut f.anchors),
            inputs: Vec::new(),
        };
        names += bf.anchors.len();
        for i in &mut f.inputs {
            if i.build.is_empty() && i.builds.is_empty() {
                continue;
            }
            let fi = FigureInput {
                name: i.name.clone(),
                build: std::mem::take(&mut i.build),
                builds: std::mem::take(&mut i.builds),
            };
            names += fi.builds.len() + usize::from(!fi.build.is_empty());
            bf.inputs.push(fi);
        }
        if !bf.anchors.is_empty() || !bf.inputs.is_empty() {
            body.figures.push(bf);
        }
    }
    let left = left(
        &format!("actors/{name}"),
        [
            ("art", &a.art),
            ("made_from", &a.made_from),
            ("frame_checks", &a.frame_checks),
        ],
    );
    actor.art.clear();
    actor.made_from.clear();
    actor.frame_checks.clear();
    actor.body = Some(name);
    actor.v2 = true;
    Some(Lifted {
        actor,
        body,
        names,
        left,
    })
}

/// Puts a body in a data layer: in place of the one of its name, else
/// last. A body with no poses keeps the poses the layer had for it.
pub fn put_body(d: &mut Data, mut body: Body) {
    match d.bodies.iter_mut().find(|b| b.name == body.name) {
        Some(b) => {
            if body.poses.is_empty() {
                body.poses = std::mem::take(&mut b.poses);
            }
            *b = body;
        }
        None => d.bodies.push(body),
    }
}

/// Gives each version 2 actor the board's names its body has in the data
/// layer, so the lines made from an actor's data (`actor::art_lines`,
/// `actor::resolve`) are what they were before the move. A name the
/// record still holds is kept.
pub fn join(actors: &mut [Actor], data: &Data) {
    for a in actors.iter_mut().filter(|a| a.version() >= 2) {
        let Some(b) = a
            .body
            .as_ref()
            .and_then(|n| data.bodies.iter().find(|b| &b.name == n))
        else {
            continue;
        };
        if a.sprites.is_empty() {
            a.sprites.clone_from(&b.sprites);
        }
        if a.shares.is_empty() {
            a.shares.clone_from(&b.shares);
        }
        for f in &mut a.figures {
            let Some(bf) = b.figures.iter().find(|x| x.name == f.name) else {
                continue;
            };
            if f.anchors.is_empty() {
                f.anchors.clone_from(&bf.anchors);
            }
            for i in &mut f.inputs {
                if let Some(bi) = bf.inputs.iter().find(|x| x.name == i.name)
                    && i.build.is_empty()
                    && i.builds.is_empty()
                {
                    i.build.clone_from(&bi.build);
                    i.builds.clone_from(&bi.builds);
                }
            }
        }
    }
}

/// What a theme's version 2 actors and rooms hold that belongs in the
/// game's data layer: a name of the board's (a sprite code, a tile code)
/// or a pixel test. A version 1 record is held to nothing.
pub fn board_names(actors: &[Actor], rooms: &[Room]) -> Vec<String> {
    actors
        .iter()
        .flat_map(Actor::board_names)
        .chain(rooms.iter().flat_map(Room::board_names))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor;

    const HOPPER: &str = "format = \"gp-actor 2\"\nname = \"hopper\"\nidentity = \"hopper\"\nbody = \"player\"\n\n\
        [place]\nlane = 0\ndistance = \"x\"\nheight = \"y\"\n\n\
        [[pose]]\nname = \"stand\"\nart = \"art/hopper-stand.png\"\nsize = [16, 16]\n\n\
        [[pose]]\nname = \"fall\"\nart = \"art/hopper-fall.png\"\nsize = [16, 20]\nat = [0, -4]\n";

    fn set(name: &str, stand: &[&str], fall: &[&str]) -> Data {
        let pose = |n: &str, b: &[&str]| BodyPose {
            of: String::new(),
            name: n.into(),
            builds: b.iter().map(|s| (*s).to_owned()).collect(),
        };
        Data {
            set: name.into(),
            bodies: vec![Body {
                name: "player".into(),
                poses: vec![pose("stand", stand), pose("fall", fall)],
                ..Body::default()
            }],
            rooms: vec![RoomData {
                name: "start".into(),
                screen: "level-0".into(),
                ..RoomData::default()
            }],
            lanes: Vec::new(),
        }
    }

    #[test]
    fn a_data_layer_reads_and_writes_whole() {
        let d = set("first", &["frame-1-0.png"], &["frame-0-0.png"]);
        let text = to_text(&d).unwrap();
        assert!(text.starts_with("format = \"gp-data 1\"\n"), "{text}");
        assert_eq!(from_text(&text).unwrap(), d);
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &d).unwrap();
        assert_eq!(read(dir.path(), "first").unwrap(), d);
        assert!(read(dir.path(), "second").is_err());
        let e =
            from_text("set = \"s\"\n[[body]]\nname = \"a\"\n[[body]]\nname = \"a\"\n").unwrap_err();
        assert!(e.contains("twice"), "{e}");
    }

    #[test]
    fn an_actor_s_record_reads_and_writes_whole_with_its_place() {
        let a = actor::from_text(HOPPER).unwrap();
        assert_eq!(a.version(), 2);
        assert_eq!(a.body.as_deref(), Some("player"));
        assert_eq!(a.poses.len(), 2);
        assert!(a.place.is_some());
        assert_eq!(actor::to_text(&a).unwrap(), HOPPER);
        // A record from before the format still reads and writes as
        // version 1.
        let old = actor::from_text("name = \"mug\"\nsprites = [\"mug@0\"]\n").unwrap();
        assert_eq!(old.version(), 1);
        assert!(
            actor::to_text(&old)
                .unwrap()
                .starts_with("format = \"gp-actor 1\"\n")
        );
    }

    /// GitHub issue 305, item 8: a place reads its lane from a counter or
    /// another field, and the record reads and writes whole.
    #[test]
    fn a_place_reads_its_lane_from_a_counter_or_a_field() {
        for lane in ["{ counter = \"bar\" }", "\"row\""] {
            let text = HOPPER.replace("lane = 0", &format!("lane = {lane}"));
            let a = actor::from_text(&text).unwrap();
            assert_eq!(actor::from_text(&actor::to_text(&a).unwrap()).unwrap(), a);
            let (lines, problems) = pic_lines(std::slice::from_ref(&a), &set("s", &["a"], &["b"]));
            assert!(problems.is_empty(), "{problems:?}");
            let want = if lane.contains("counter") {
                "#+ place a counter:bar x y"
            } else {
                "#+ place a field:row x y"
            };
            assert_eq!(lines[1], want);
        }
    }

    #[test]
    fn the_same_actor_plays_on_two_data_layers() {
        let actors = [actor::from_text(HOPPER).unwrap()];
        let before = actor::to_text(&actors[0]).unwrap();
        let first = set("first", &["frame-1-0.png"], &["frame-0-0.png"]);
        let second = set(
            "second",
            &["sprite-hero-04", "sprite-hero-05"],
            &["sprite-hero-11"],
        );
        let (a, pa) = pic_lines(&actors, &first);
        let (b, pb) = pic_lines(&actors, &second);
        assert!(pa.is_empty() && pb.is_empty(), "{pa:?} {pb:?}");
        assert_eq!(
            a,
            [
                "pic frame-1-0.png art/hopper-stand.png 16 16 0 0",
                "#+ place frame-1-0.png 0 x y",
                "pic frame-0-0.png art/hopper-fall.png 16 20 0 -4",
                "#+ place frame-0-0.png 0 x y",
            ]
        );
        assert_eq!(
            b,
            [
                "pic sprite-hero-04 art/hopper-stand.png 16 16 0 0",
                "#+ place sprite-hero-04 0 x y",
                "pic sprite-hero-05 art/hopper-stand.png 16 16 0 0",
                "#+ place sprite-hero-05 0 x y",
                "pic sprite-hero-11 art/hopper-fall.png 16 20 0 -4",
                "#+ place sprite-hero-11 0 x y",
            ]
        );
        assert_eq!(actor::to_text(&actors[0]).unwrap(), before);
    }

    #[test]
    fn a_body_or_pose_the_set_has_not_got_is_named() {
        let mut actors = [actor::from_text(HOPPER).unwrap()];
        let mut d = set("first", &["a"], &["b"]);
        d.bodies[0].poses.pop();
        let (lines, problems) = pic_lines(&actors, &d);
        assert_eq!(lines.len(), 2);
        assert!(problems[0].contains("no pose fall"), "{problems:?}");
        // A transform is a line of its own; the identity is none.
        actors[0].poses[0].transform = Some(crate::place::Transform([512, 0, 0, 512, 0, 0]));
        let (lines, _) = pic_lines(&actors, &d);
        assert_eq!(lines[2], "#+ transform a 512 0 0 512 0 0");
        actors[0].poses[0].transform = Some(crate::place::Transform::IDENTITY);
        let (lines, _) = pic_lines(&actors, &d);
        assert_eq!(lines.len(), 2);
        // A place reads another field of the body, or a counter for its
        // lane (GitHub issue 305); a counter for a distance is named.
        actors[0].place.as_mut().unwrap().lane = Some(crate::place::Source::Field("row".into()));
        let (lines, _) = pic_lines(&actors, &d);
        assert_eq!(lines[1], "#+ place a field:row x y");
        actors[0].place.as_mut().unwrap().lane = Some(crate::place::Source::Counter {
            counter: "bar".into(),
        });
        let (lines, _) = pic_lines(&actors, &d);
        assert_eq!(lines[1], "#+ place a counter:bar x y");
        actors[0].place.as_mut().unwrap().distance = crate::place::Source::Counter {
            counter: "bar".into(),
        };
        let (_, problems) = pic_lines(&actors, &d);
        assert!(
            problems
                .iter()
                .any(|p| p.contains("a counter gives a lane only")),
            "{problems:?}"
        );
        actors[0].place.as_mut().unwrap().distance = crate::place::Source::Field("x".into());
        actors[0].body = Some("slug".into());
        let (lines, problems) = pic_lines(&actors, &d);
        assert!(lines.is_empty());
        assert!(problems[0].contains("no body slug"), "{problems:?}");
    }

    #[test]
    fn a_version_2_record_that_names_the_board_is_refused() {
        let clean = actor::from_text(HOPPER).unwrap();
        assert!(board_names(std::slice::from_ref(&clean), &[]).is_empty());

        let mut a = clean.clone();
        a.sprites = vec!["sprite-hero-04@0".into()];
        a.shares = vec!["arm@1".into()];
        a.figures = vec![actor::Figure {
            name: "hopper-sip".into(),
            anchors: vec!["sprite-hero-1f@0".into()],
            inputs: vec![actor::Input {
                name: "full".into(),
                kind: "claim".into(),
                build: "sprite-mug-02".into(),
                ..actor::Input::default()
            }],
            ..actor::Figure::default()
        }];
        a.art = vec![crate::build::Chunk::default()];
        let p = board_names(&[a.clone()], &[]);
        for want in [
            "`sprites` names the board's sprite sprite-hero-04@0",
            "`shares` names the board's sprite arm@1",
            "anchored on the board's sprite sprite-hero-1f@0",
            "looks for the board's sprite sprite-mug-02",
            "`[[art]]` block(s) of copied lines",
        ] {
            assert!(p.iter().any(|l| l.contains(want)), "{want}: {p:?}");
        }

        // The same fields on a version 1 record are what version 1 is.
        a.body = None;
        a.place = None;
        a.poses.clear();
        a.v2 = false;
        assert!(board_names(&[a], &[]).is_empty());

        let room = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"start\"\n\n[[piece]]\nname = \"door-end\"\n\
             art = \"pieces/door-end.png\"\nsize = [16, 48]\nat = [200, 96]\nlane = 0\n\
             distance = 50\nover_actors = true\n",
        )
        .unwrap();
        assert_eq!(room.version(), 2);
        assert!(board_names(&[], std::slice::from_ref(&room)).is_empty());
        assert_eq!(
            crate::room::from_text(&crate::room::to_text(&room).unwrap()).unwrap(),
            room
        );
        let mut bad = room;
        bad.art = vec![crate::build::Chunk::default()];
        let p = board_names(&[], &[bad]);
        assert!(
            p[0].contains("room start") && p[0].contains("pixel tests"),
            "{p:?}"
        );
    }

    /// GitHub issue 297: the view, the rooms' pieces and the per-line
    /// layers as art.txt's lines, each piece on its room's screen.
    #[test]
    fn a_view_pieces_and_layers_are_lines_of_art_txt() {
        let view = crate::place::from_text(
            "name = \"flat\"\nkind = \"flat\"\n[[lane]]\nlane = 0\norigin = [0, 0]\n\
             along = [1, 0]\nup = [0, 1]\n[[lane]]\nlane = 1\norigin = [8, 140]\n\
             along = [2, 0]\nnearer = \"less\"\n",
        )
        .unwrap();
        assert_eq!(
            view_lines(&view),
            [
                "#+ view flat",
                "#+ lane 0 0 0 1 0 0 1 more",
                "#+ lane 1 8 140 2 0 0 -1 less",
            ]
        );
        let room = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"start\"\n\n[[piece]]\nname = \"door-end\"\n\
             art = \"pieces/door.png\"\nsize = [16, 48]\nat = [200, 96]\nlane = 0\n\
             distance = 50\nover_actors = true\n\n[[piece]]\nname = \"wall\"\n\
             art = \"pieces/wall.png\"\nsize = [256, 100]\nat = [0, 0]\n\
             transform = [512, 0, 0, 512, 0, 0]\n",
        )
        .unwrap();
        let d = set("first", &["a"], &["b"]);
        let (lines, problems) = piece_lines(std::slice::from_ref(&room), &d);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            lines,
            [
                "#+ piece level-0 door-end pieces/door.png 16 48 200 96 0 50 over",
                "#+ piece level-0 wall pieces/wall.png 256 100 0 0 - 0 under 512 0 0 512 0 0",
            ]
        );
        let mut other = room;
        other.name = "cellar".into();
        let (lines, problems) = piece_lines(&[other], &d);
        assert!(lines.is_empty());
        assert!(problems[0].contains("no room cellar"), "{problems:?}");

        let mut floor = crate::line_layer::from_text(
            "name = \"floor\"\nart = \"pieces/floor.png\"\nlane = 0\n\
             [[key]]\nrow = 120\nsrc = 0\nscale = 256\n\
             [[key]]\nrow = 124\nsrc = 64\nscale = 1024\nshift = -32\n",
        )
        .unwrap();
        let want_keys = [
            "#+ line_key floor 120 0 256 0",
            "#+ line_key floor 124 64 1024 -32",
        ];
        let (lines, _) = layer_lines(std::slice::from_ref(&floor), None);
        assert_eq!(lines[0], "#+ line_layer - floor pieces/floor.png 0 0");
        assert_eq!(lines[1..], want_keys);
        floor.room = Some("start".into());
        let (lines, _) = layer_lines(std::slice::from_ref(&floor), Some(&d));
        assert_eq!(lines[0], "#+ line_layer level-0 floor pieces/floor.png 0 0");
        // A plane is one line, its lines the view's (GitHub issue 329).
        let sky = crate::line_layer::from_text(
            "name = \"sky\"\nart = \"pieces/sky.png\"\nroom = \"start\"\n\
             [plane]\nsize = [256, 128]\nheight = 110\nalong = 64\nacross = 128\n",
        )
        .unwrap();
        // One that turns says so on it (GitHub issue 341).
        let mut turned = sky.clone();
        turned.plane.as_mut().unwrap().turn = Some(crate::line_layer::Turn {
            by: crate::place::Source::Field("heading".into()),
            circle: 360,
        });
        let (lines, _) = layer_lines(&[turned], Some(&d));
        assert_eq!(
            lines,
            ["#+ plane level-0 sky pieces/sky.png 256 128 110 64 128 turn field:heading 360"]
        );
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines[0])).unwrap();
        assert!(rules.depth.planes[0].turn.is_some());
        let (lines, _) = layer_lines(&[sky], Some(&d));
        assert_eq!(
            lines,
            ["#+ plane level-0 sky pieces/sky.png 256 128 110 64 128"]
        );
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines[0])).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.depth.planes.len(), 1);
        let (_, problems) = layer_lines(std::slice::from_ref(&floor), None);
        assert!(problems[0].contains("names no data layer"), "{problems:?}");
    }

    /// GitHub issue 310: the data layer says a kind's place once, for
    /// every picture of it but those an actor's own place is on.
    #[test]
    fn a_kind_s_place_is_said_once_in_the_data_layer() {
        let text = "format = \"gp-data 2\"\nset = \"s\"\n\n\
            [[body]]\nname = \"player\"\n\n\
            [[body.pose]]\nname = \"stand\"\nbuilds = [\"a\"]\n\n\
            [[body.pose]]\nname = \"swim\"\nbuilds = [\"c\"]\n\n\
            [body.place]\ndistance = \"x\"\n\n\
            [body.place.lane]\nband = \"y\"\nstart = 40\nstep = 48\nlanes = [0, 1]\n\n\
            [[body]]\nname = \"spark\"\ndrawn_over = true\n\n\
            [[body.pose]]\nname = \"lit\"\nbuilds = [\"d\", \"e\"]\n\n\
            [[lane]]\nlane = 0\norigin = [0, 40]\nalong = [1, 0]\n";
        let d = from_text(text).unwrap();
        assert_eq!(from_text(&to_text(&d).unwrap()).unwrap(), d);
        assert!(to_text(&d).unwrap().starts_with("format = \"gp-data 2\"\n"));
        assert!(
            to_text(&set("s", &["a"], &["b"]))
                .unwrap()
                .starts_with("format = \"gp-data 1\"\n")
        );
        let band = "#+ place a band:y:40:48:0,1 x 0";
        let (lines, problems) = place_lines(&[], &d, true);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            lines,
            [
                band,
                "#+ place c band:y:40:48:0,1 x 0",
                "#+ drawn_over d e",
                "#+ board_lane 0 0 40 1 0 0 -1",
            ]
        );
        let rules =
            gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        // An actor's own place on its pose's picture is not said again.
        let mut hopper = actor::from_text(HOPPER).unwrap();
        let (lines, _) = place_lines(std::slice::from_ref(&hopper), &d, false);
        assert_eq!(lines, ["#+ place c band:y:40:48:0,1 x 0"]);
        // The band's numbers are the board's: no actor says them.
        hopper.place = d.bodies[0].place.clone();
        let (_, problems) = pic_lines(&[hopper], &set("s", &["a"], &["b"]));
        assert!(
            problems[0].contains("the data layer's body"),
            "{problems:?}"
        );
        let mut bad = d;
        bad.bodies[0].place.as_mut().unwrap().distance =
            bad.bodies[0].place.as_ref().unwrap().lane.clone().unwrap();
        let (_, problems) = place_lines(&[], &bad, true);
        assert!(problems[0].contains("a lane only"), "{problems:?}");
    }

    /// GitHub issue 305, item 7: every record takes a note, written as
    /// note lines above what it builds.
    #[test]
    fn a_record_s_note_is_written_above_its_lines() {
        let mut hopper = actor::from_text(HOPPER).unwrap();
        hopper.note = Some("the hopper".into());
        hopper.poses[1].note = Some("\nfalling".into());
        let d = set("first", &["a"], &["b"]);
        let (lines, _) = pic_lines(std::slice::from_ref(&hopper), &d);
        assert_eq!(
            lines,
            [
                "# the hopper",
                "pic a art/hopper-stand.png 16 16 0 0",
                "#+ place a 0 x y",
                "",
                "# falling",
                "pic b art/hopper-fall.png 16 20 0 -4",
                "#+ place b 0 x y",
            ]
        );
        let mut view = crate::place::from_text(
            "name = \"flat\"\nkind = \"flat\"\n[[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n",
        )
        .unwrap();
        view.note = Some("one lane".into());
        assert_eq!(view_lines(&view)[..2], ["# one lane", "#+ view flat"]);
        let mut room = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"start\"\nnote = \"the start\"\n\n[[piece]]\n\
             name = \"door\"\nart = \"pieces/door.png\"\nsize = [16, 48]\nat = [0, 0]\n\
             picture = \"door\"\nnote = \"the door\"\n",
        )
        .unwrap();
        assert_eq!(room.pieces[0].picture.as_deref(), Some("door"));
        let (lines, _) = piece_lines(std::slice::from_ref(&room), &d);
        assert_eq!(lines[..2], ["# the start", "# the door"]);
        room.note = None;
        let mut layer = crate::line_layer::from_text(
            "name = \"floor\"\nart = \"pieces/floor.png\"\nnote = \"the floor\"\n\
             [[key]]\nrow = 120\nsrc = 0\nscale = 256\n[[key]]\nrow = 124\nsrc = 64\nscale = 1024\n",
        )
        .unwrap();
        let (lines, _) = layer_lines(std::slice::from_ref(&layer), None);
        assert_eq!(lines[0], "# the floor");
        layer.note = None;
        let (lines, _) = layer_lines(std::slice::from_ref(&layer), None);
        assert!(lines[0].starts_with("#+ line_layer"));
    }

    /// GitHub issue 298: a version 1 actor moved to version 2. Its
    /// structured data goes with it, the board's names go to the data
    /// layer, each copied block is listed with its line count and written
    /// nowhere, and the lines made from the actor's data are the same
    /// after the move as before it.
    #[test]
    fn a_version_1_actor_moves_to_version_2_and_its_lines_stay() {
        let old = crate::actor::from_text(
            "format = \"gp-actor 1\"\nname = \"porter\"\nidentity = \"porter\"\n\
             sprites = [\"walk-1@0\", \"walk-2@0\"]\nshares = [\"arm@0\"]\n\
             pictures = [\"porter-walk\"]\ndepth = 3\n\n\
             [[figure]]\nname = \"porter-body\"\ndepth = 1\nanchors = [\"walk-1@0\"]\n\n\
             [[figure.input]]\nname = \"lifting\"\nkind = \"pose\"\nbuilds = [\"lift-1@0\", \"lift-2@0\"]\n\n\
             [[figure.input]]\nname = \"crate\"\nkind = \"claim\"\nbuild = \"crate@1\"\nat = 12\n\n\
             [[figure.input]]\nname = \"score\"\nkind = \"counter\"\ncounter = \"score\"\n\n\
             [[figure.frame]]\nk = 0\nart = \"art/porter.png\"\nsize = [16, 24]\nat = [0, 0]\n\n\
             [[art]]\nlines = \"\"\"\npic walk-1@0 art/porter.png 16 24 0 0\n\
             pic walk-2@0 art/porter-2.png 16 24 0 0\"\"\"\n\n\
             [[art]]\nlines = \"timed walk-1@0 4\"\n\n\
             [[made_from]]\nlines = \"\"\"\na\nb\nc\"\"\"\n",
        )
        .unwrap();
        assert_eq!(old.version(), 1);
        let before = crate::actor::art_lines(std::slice::from_ref(&old));
        assert!(before.iter().any(|l| l.contains("walk-1@0")), "{before:?}");

        let l = lift(&old).unwrap();
        // The actor: in the game's terms, and what is structured kept.
        assert_eq!(l.actor.version(), 2);
        assert_eq!(l.actor.body.as_deref(), Some("porter"));
        assert!(
            l.actor.board_names().is_empty(),
            "{:?}",
            l.actor.board_names()
        );
        assert_eq!(l.actor.identity, old.identity);
        assert_eq!(l.actor.pictures, old.pictures);
        assert_eq!(l.actor.depth, 3);
        assert_eq!(l.actor.figures[0].frames, old.figures[0].frames);
        assert_eq!(l.actor.figures[0].inputs.len(), 3);
        assert_eq!(l.actor.figures[0].inputs[1].at, Some(12));
        // The board's names: 2 sprites, 1 share, 1 anchor, 2 builds, 1 build.
        assert_eq!(l.names, 7);
        assert_eq!(l.body.sprites, ["walk-1@0", "walk-2@0"]);
        assert_eq!(l.body.shares, ["arm@0"]);
        assert_eq!(l.body.figures[0].anchors, ["walk-1@0"]);
        assert_eq!(l.body.figures[0].inputs.len(), 2);
        assert_eq!(l.body.figures[0].inputs[1].build, "crate@1");
        // Every copied block, with its record and line count.
        let listed: Vec<(&str, &str, usize, usize)> = l
            .left
            .iter()
            .map(|x| (x.record.as_str(), x.block, x.index, x.lines))
            .collect();
        assert_eq!(
            listed,
            [
                ("actors/porter", "art", 1, 2),
                ("actors/porter", "art", 2, 1),
                ("actors/porter", "made_from", 1, 3),
            ]
        );
        // Nothing of a block is written: not in the record, not in the
        // data layer.
        let text = crate::actor::to_text(&l.actor).unwrap();
        assert!(text.starts_with("format = \"gp-actor 2\""), "{text}");
        let mut d = set("first", &["a"], &["b"]);
        d.bodies[0].name = "porter".into();
        put_body(&mut d, l.body.clone());
        let data_text = to_text(&d).unwrap();
        for gone in [
            "pic walk",
            "timed",
            "art/porter-2.png",
            "[[art]]",
            "made_from",
        ] {
            assert!(!text.contains(gone), "{gone} in {text}");
            assert!(!data_text.contains(gone), "{gone} in {data_text}");
        }
        for name in ["walk-1@0", "arm@0", "lift-2@0", "crate@1"] {
            assert!(!text.contains(name), "{name} in {text}");
            assert!(data_text.contains(name), "{name} not in {data_text}");
        }
        // The body's poses in the layer stay, and it reads back the same.
        assert_eq!(d.bodies[0].poses.len(), 2);
        assert_eq!(from_text(&data_text).unwrap(), d);
        // Read back and joined to the layer, its lines are what they were.
        let mut back = vec![crate::actor::from_text(&text).unwrap()];
        assert!(crate::actor::art_lines(&back) != before);
        join(&mut back, &d);
        assert_eq!(crate::actor::art_lines(&back), before);
        // A version 2 actor is moved no further.
        assert!(lift(&l.actor).is_none());

        // A room's blocks are listed too, and a room is not moved.
        let room = crate::room::from_text(
            "name = \"hall\"\n\n[[art]]\nlines = \"\"\"\n#+ room hall sets=a\n\
             #+ room_at hall door 0 0\n#+ room_front hall 0 0 8 8\"\"\"\n",
        )
        .unwrap();
        let left = left_of_room(&room);
        assert_eq!(
            (left[0].record.as_str(), left[0].block, left[0].lines),
            ("rooms/hall", "art", 3)
        );
    }
}
