//! An actor, a thing of its own a theme draws from sprites (GitHub issue
//! 169): a guest, the server, a mug, a tap. Its record,
//! `GAME/themes/THEME-src/actors/NAME.toml` (`format = "gp-actor 1"`),
//! says which of the board's sprites are it, its pictures, its depth and
//! its figures (sprites of its own with nested parts, the `#+ sprite`
//! lines of art.txt).
//!
//! - `identity`: the prompt layers' character whose face and look stay the
//!   same in every pose (a guest has one, a mug none).
//! - `sprites`: the board's sprites that are it, each `NAME@BANK` by the
//!   kit's names. Each fact is held once: the sprites its pictures draw
//!   (a pose's `[draws]`, an element's `pic` lines) and its figures'
//!   anchors are its own without being listed, and [`resolve`] adds them
//!   to what the record lists. A sprite in a bank is one actor's: no two
//!   actors have the same one ([`problems`]).
//! - `shares`: sprites several actors draw (a drinking arm): resolved per
//!   instance by the actor whose body is drawing it, so each actor that
//!   draws one lists it here and none in `sprites`.
//! - `like`: a bank sibling that differs from another actor only in
//!   colour is a recolour of that actor's pictures (the owner's decision,
//!   2026-12-05), with no call of its own.
//! - `pictures`: its picture records (the poses' cells, the elements).
//! - `palette`: the colours its pictures are snapped to, when narrower
//!   than the theme's (GitHub issue 181).
//! - `depth`: one number for the actor. A figure's own `depth` (a
//!   behaviour such as drinking) adds to it, and ties fall to the board's
//!   order. A room's planes later sort with it by the same number.
//! - `[[figure]]`: a sprite of its own, drawn in its anchors' place, with
//!   its inputs, frames and nested slots: art.txt's `#+ sprite` lines for
//!   it are made from here ([`art_lines`]).
//!
//! [`art_lines`] is the one function that makes art.txt's sprite lines
//! from a theme's actors. [`figures_from_art`] reads them back, so a theme
//! written by hand can be taken onto actors and held to the same lines.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

/// An actor's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    /// Its name, the file's too: lower-case letters, digits, `-`, `_`.
    pub name: String,
    /// The prompt layers' character it is, when it has a face and look
    /// that stay the same in every pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// The board's sprites that are it, `NAME@BANK`, besides those its
    /// pictures and figures name: [`resolve`] adds those, so a record
    /// lists here only a sprite no picture of it draws.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprites: Vec<String>,
    /// Sprites several actors draw, each drawn by the actor whose body
    /// draws it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<String>,
    /// The actor it is a recolour of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    /// With `like`: the recolour, each pair a colour of the other actor's
    /// pictures and its own in its place (`#rrggbb`); pixels near one take
    /// its own, keeping their shading ([`recolour_pixel`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recolour: Vec<[String; 2]>,
    /// Its pictures' records, by id (a pose's cell, an element's name).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
    /// The colours its pictures are held to after an image call, each
    /// `RRGGBB`, narrower than the theme's palette (GitHub issue 181).
    /// Empty: the theme's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<String>,
    /// Its depth against the others; ties fall to the board's order.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: i64,
    /// Its own sprites with nested parts.
    #[serde(default, rename = "figure", skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<Figure>,
    /// Its lines of art.txt no field above makes (its sprites' `pic`,
    /// `timed`, `also` and `#+` lines, with their notes), in chunks the
    /// theme's build plan places (crate::build).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub art: Vec<crate::build::Chunk>,
    /// Its lines of the made-from facts: where its pictures came from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_from: Vec<crate::build::Chunk>,
    /// Its lines of the frame checks the fit ran on its pictures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frame_checks: Vec<crate::build::Chunk>,
    /// Version 2 (GitHub issue 296): the game's body it is, by the name
    /// the game's data layer gives it (crate::data). The record names no
    /// sprite of the board: the data layer does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Version 2: how its place in the game's terms is read (a lane, a
    /// distance along it, a height over it). Its screen place stays the
    /// body's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::place::Place>,
    /// Version 2: its poses, each the picture it shows in that pose.
    #[serde(default, rename = "pose", skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<Shown>,
    /// Written as note lines above the lines its poses make (GitHub issue
    /// 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
    /// Written above the `#+ mask_sprite` line its poses that mask make
    /// (GitHub issue 306).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_note: crate::shown::Note,
    /// Version 2: cycles of the stage's pictures drawn under its body
    /// (GitHub issue 306).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under: Vec<crate::shown::Under>,
    /// Whether the record was read as version 2. A record is written as
    /// version 2 when this is set or it holds a version 2 field
    /// ([`Actor::version`]).
    #[serde(skip)]
    pub v2: bool,
}

/// A pose of a version 2 actor: the picture drawn for it, by the pose's
/// name in the game's data layer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shown {
    /// The pose's name, the data layer's too (`stand`, `walk-1`).
    pub name: String,
    /// The theme's picture file. Left out: the pose draws no picture of
    /// its own, only its entries below (GitHub issue 305).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art: String,
    /// Its size in game pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub size: [i64; 2],
    /// Where its top left is from the body's, in game pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    /// A transform on the draw. Left out: the identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<crate::place::Transform>,
    /// Its pictures by the angle a camera sees it from (GitHub issue 326),
    /// each in the place of `art` when it is the nearest.
    #[serde(default, rename = "angle", skip_serializing_if = "Vec::is_empty")]
    pub angles: Vec<Angle>,
    /// Its picture only in some rooms (GitHub issue 306). Left out: in
    /// every room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<crate::shown::On>,
    /// The board's sprite of this pose masks: where the board draws it,
    /// the room is drawn again over the bodies drawn before it (GitHub
    /// issue 306; `#+ mask_sprite`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask: bool,
    /// `art`: with `mask`, the room's top piece alone near the mask's edge,
    /// so its own clear pixels make the edge.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mask_edge: String,
    /// Written as note lines above the pose's lines (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
    /// The picture record its picture came from, by id (a pose's cell or
    /// an element's name). The build writes its made-from facts from that
    /// record (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// How the fit placed its picture (`model` or `outline`), written as
    /// a made-from fact.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<String>,
    /// Made for its pictures of the board's some other way than from a
    /// picture record: a `placed` made-from fact.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    /// The frame check the fit ran on its picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// Written above its `cell` or `placed` made-from line (GitHub issue
    /// 307).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_note: crate::shown::Note,
    /// Written above its `fit` made-from line (GitHub issue 307).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_note: crate::shown::Note,
    /// `kept NAME (WHY)` facts the fit wrote (GitHub issue 307).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<crate::shown::Said>,
    /// `placed NAME with NAMES` facts (GitHub issue 307).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placed_with: Vec<crate::shown::PlacedWith>,
    /// `not placed NAME (WHY)` facts the fit wrote (GitHub issue 307).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_placed: Vec<crate::shown::Said>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timed: Vec<crate::shown::Draw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<crate::shown::Draw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<crate::shown::With>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<crate::shown::When>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recolor: Vec<crate::shown::Recolor>,
    /// What `picture` is, found when the theme is read
    /// ([`fill_pictures`]); never written.
    #[serde(skip)]
    pub from: Option<PictureFrom>,
}

/// A pose's picture from one side of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Angle {
    /// How far round it, 0 to 359: 0 its front, 90 its right side, 180 its
    /// back.
    pub degrees: i64,
    /// The theme's picture file.
    pub art: String,
    /// Its size in game pixels.
    pub size: [i64; 2],
    /// Where its top left is from the body's, in game pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    /// Drawn mirrored, so one picture does for both sides.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

/// A frame check's result: the picture file's sha256 when it was checked,
/// and what it found (`ok` when nothing).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The picture record it was checked against, where that is not the
    /// pose's own (a part another pose's cell holds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub sha256: String,
    pub says: String,
    /// Written above its lines in the frame checks (GitHub issue 307).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

/// The picture record a pose names, as a build reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureFrom {
    /// A pose's record, laid out in this sheet.
    Cell { sheet: String },
    /// An element's record, or a pose's with no cell.
    Whole,
}

fn is_origin(v: &[i64; 2]) -> bool {
    *v == [0, 0]
}

/// Finds what each picture record the poses of `actors` name is, in the
/// theme whose source folder is `src`: a pose's record with its sheet, or
/// an element's. A record that is not there leaves `from` empty, and the
/// build names it.
pub fn fill_pictures(actors: &mut [Actor], src: &Path) {
    for a in actors.iter_mut() {
        for p in &mut a.poses {
            let Some(id) = &p.picture else { continue };
            p.from = picture_from(src, id);
        }
    }
}

/// What the picture record `id` of the theme whose source folder is `src`
/// is: a pose's record with its sheet, or an element's. None when it is
/// not there.
pub fn picture_from(src: &Path, id: &str) -> Option<PictureFrom> {
    let pose = src
        .join("pose-run")
        .join("poses")
        .join(format!("{id}.toml"));
    if let Ok(t) = fs::read_to_string(&pose) {
        Some(
            crate::picture::read_pose_text(&t)
                .ok()
                .and_then(|r| r.draws)
                .map_or(PictureFrom::Whole, |d| PictureFrom::Cell { sheet: d.sheet }),
        )
    } else if crate::element::read(src, id).is_ok() {
        Some(PictureFrom::Whole)
    } else {
        None
    }
}

impl Actor {
    /// Whether the build makes lines of its own from its poses: a version
    /// 2 actor with a pose or a note.
    pub fn has_pose_lines(&self) -> bool {
        !self.poses.is_empty() || (self.body.is_some() && self.note.is_some())
    }

    /// The version its record is written as: 2 when it was read as 2 or
    /// holds a body, a place or a pose, else 1, so a record from before
    /// the format reads and writes as it did.
    pub fn version(&self) -> u32 {
        if self.v2
            || self.body.is_some()
            || self.place.is_some()
            || !self.poses.is_empty()
            || !self.under.is_empty()
        {
            2
        } else {
            1
        }
    }

    /// What a version 2 record holds that only the game's data layer may:
    /// a name of the board's (a sprite code, a tile code) or a pixel test.
    /// Empty for a version 1 record, which is held to nothing here.
    pub fn board_names(&self) -> Vec<String> {
        if self.version() < 2 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let n = &self.name;
        for s in &self.sprites {
            out.push(format!("actor {n}: `sprites` names the board's sprite {s}"));
        }
        for s in &self.shares {
            out.push(format!("actor {n}: `shares` names the board's sprite {s}"));
        }
        for f in &self.figures {
            for a in &f.anchors {
                out.push(format!(
                    "actor {n}: figure {} is anchored on the board's sprite {a}",
                    f.name
                ));
            }
            for i in &f.inputs {
                for b in i
                    .builds
                    .iter()
                    .chain(Some(&i.build).filter(|b| !b.is_empty()))
                {
                    out.push(format!(
                        "actor {n}: figure {}'s input {} looks for the board's sprite {b}",
                        f.name, i.name
                    ));
                }
            }
        }
        for (what, chunks) in [
            ("art", &self.art),
            ("made_from", &self.made_from),
            ("frame_checks", &self.frame_checks),
        ] {
            if !chunks.is_empty() {
                out.push(format!(
                    "actor {n}: {} `[[{what}]]` block(s) of copied lines, which name the board's sprites, tiles and pixel tests",
                    chunks.len()
                ));
            }
        }
        out
    }
}

/// A sprite of an actor's own: drawn in place of its anchors (or as a part
/// another figure's slot holds), with its inputs, frames and slots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    /// The sprite's name in art.txt.
    pub name: String,
    /// What it adds to its actor's depth.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: i64,
    /// The board's sprites it is drawn in place of. None: it is a part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<String>,
    #[serde(default, rename = "input", skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    /// A depth that holds in place of its own while an input does (added
    /// to the actor's).
    #[serde(default, rename = "depth_on", skip_serializing_if = "Vec::is_empty")]
    pub depths_on: Vec<DepthOn>,
    #[serde(default, rename = "frame", skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<Frame>,
    #[serde(default, rename = "slot", skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<Slot>,
}

/// `#+ sprite_input`: a value read from the board each frame.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub name: String,
    /// `pose`, `claim`, `count` or `counter`.
    pub kind: String,
    /// `pose`: the anchor's pictures that make it 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds: Vec<String>,
    /// `claim` and `count`: the sprite looked for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub build: String,
    /// `claim` and `count`: how far right of the anchor, and the heights.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<[i64; 2]>,
    /// The offset while the anchor faces left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<i64>,
    /// `counter`: the model's counter.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub counter: String,
}

/// `#+ sprite_depth NAME N on IN|IN...`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepthOn {
    pub depth: i64,
    pub on: Vec<String>,
}

/// `#+ sprite_frame NAME K [left] ART W H DX DY`: a frame of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub k: u32,
    /// Its picture while the anchor faces left.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    pub art: String,
    pub size: [i64; 2],
    pub at: [i64; 2],
}

/// `#+ sprite_slot PATH SLOT CHILD ...`: a part it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// The slot it is on below the figure (`mug`), or empty for the
    /// figure's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub on_slot: String,
    pub name: String,
    pub child: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub under: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    /// A frame number, an input's name, `board`, `every N` or `age`
    /// (`age N`): the words after `frame` on its line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub frame: String,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// The actors folder of a theme's source folder.
pub fn dir(src: &Path) -> PathBuf {
    src.join("actors")
}

/// An actor's record file.
pub fn path(src: &Path, name: &str) -> PathBuf {
    dir(src).join(format!("{name}.toml"))
}

/// Whether `name` can name an actor.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// An actor's record from its text.
pub fn from_text(text: &str) -> Result<Actor, String> {
    let (n, t) = record_format::toml_table(Kind::Actor, text)?;
    let mut a: Actor = t
        .try_into()
        .map_err(|e: toml::de::Error| e.to_string().trim_end().to_owned())?;
    a.v2 = n >= 2;
    Ok(a)
}

/// An actor's record as its file's text.
pub fn to_text(a: &Actor) -> Result<String, String> {
    record_format::toml_text_of(Kind::Actor, a.version(), a)
}

/// Every actor of the theme whose source folder is `src`, by name, and a
/// line for each file that can't be read as one.
pub fn read_all(src: &Path) -> (Vec<Actor>, Vec<String>) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir(src))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for f in files {
        match fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| from_text(&t))
        {
            Ok(a) => out.push(a),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    (out, bad)
}

/// The board's sprites picture `id` of the theme whose source folder is
/// `src` draws: a pose's `[draws]`, else an element's `pic` lines.
pub fn picture_sprites(src: &Path, id: &str) -> Vec<String> {
    let pose = src
        .join("pose-run")
        .join("poses")
        .join(format!("{id}.toml"));
    if let Ok(t) = fs::read_to_string(&pose) {
        return crate::picture::read_pose_text(&t)
            .ok()
            .and_then(|p| p.draws)
            .map(|d| d.sprites().into_iter().map(str::to_owned).collect())
            .unwrap_or_default();
    }
    crate::element::read(src, id)
        .map(|e| {
            e.outputs
                .iter()
                .flat_map(|o| o.feeds.iter())
                .filter_map(|f| f.strip_prefix("pic "))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Each actor's sprites made whole: what its record lists, the sprites
/// its pictures draw and its figures' anchors, less those it shares, each
/// once in the order found.
pub fn resolve(actors: &mut [Actor], src: &Path) {
    for a in actors.iter_mut() {
        let mut all: Vec<String> = a.sprites.clone();
        for id in &a.pictures {
            all.extend(picture_sprites(src, id));
        }
        for f in &a.figures {
            all.extend(f.anchors.iter().cloned());
        }
        let mut seen = BTreeSet::new();
        a.sprites = all
            .into_iter()
            .filter(|s| !a.shares.contains(s) && seen.insert(s.clone()))
            .collect();
    }
}

/// Every actor of the theme with its sprites made whole ([`resolve`]),
/// and a line for each file that can't be read as one.
pub fn read_resolved(src: &Path) -> (Vec<Actor>, Vec<String>) {
    let (mut actors, bad) = read_all(src);
    resolve(&mut actors, src);
    (actors, bad)
}

/// Writes an actor's record.
pub fn write(src: &Path, a: &Actor) -> Result<PathBuf, String> {
    if !name_ok(&a.name) {
        return Err(format!(
            "{:?} can't name an actor: lower-case letters, digits, `-` and `_`",
            a.name
        ));
    }
    let d = dir(src);
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let f = path(src, &a.name);
    fs::write(&f, to_text(a)?).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(f)
}

/// The sprite name with its bank (`NAME@BANK`) split, the bank None for a
/// name with none.
pub fn bank_of(sprite: &str) -> (&str, Option<&str>) {
    match sprite.rsplit_once('@') {
        Some((n, b)) => (n, Some(b)),
        None => (sprite, None),
    }
}

impl Actor {
    /// Whether the board's sprite `sprite` is this actor's, or one it
    /// shares.
    pub fn draws(&self, sprite: &str) -> bool {
        self.sprites.iter().chain(&self.shares).any(|s| s == sprite)
    }

    /// Whether a picture that draws `sprites` (a cell's `[draws]`) can be
    /// this actor's: every sprite is its own or one it shares. The error
    /// names the first that is not, and whose it is among `all`.
    pub fn holds(&self, sprites: &[&str], all: &[Actor]) -> Result<(), String> {
        for s in sprites {
            if !self.draws(s) {
                let whose = all
                    .iter()
                    .find(|a| a.sprites.iter().any(|x| x == s))
                    .map_or_else(
                        || "no actor's".to_owned(),
                        |a| format!("actor {}'s", a.name),
                    );
                return Err(format!(
                    "it draws {s}, which is {whose}, not actor {}'s",
                    self.name
                ));
            }
        }
        Ok(())
    }
}

/// What is wrong across a theme's actors: a sprite in a bank two actors
/// list as theirs, a figure's anchor its actor does not draw, two figures
/// of one name, a slot holding a figure no actor has, an actor `like` one
/// that is not there.
pub fn problems(actors: &[Actor]) -> Vec<String> {
    let mut out = Vec::new();
    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for a in actors {
        if !name_ok(&a.name) {
            out.push(format!("{:?} can't name an actor", a.name));
        }
        for s in &a.sprites {
            if let Some(o) = owner.insert(s, &a.name)
                && o != a.name
            {
                out.push(format!(
                    "{s} is actor {o}'s and actor {}'s: a sprite in a bank is one actor's (list it in shares of each that draws it)",
                    a.name
                ));
            }
        }
    }
    let figures: BTreeSet<&str> = actors
        .iter()
        .flat_map(|a| a.figures.iter().map(|f| f.name.as_str()))
        .collect();
    let count: usize = actors.iter().map(|a| a.figures.len()).sum();
    if figures.len() != count {
        out.push("two figures have one name".to_owned());
    }
    for a in actors {
        if let Some(l) = &a.like
            && !actors.iter().any(|x| &x.name == l)
        {
            out.push(format!(
                "actor {} is like {l}, and there is no actor {l}",
                a.name
            ));
        }
        if !a.recolour.is_empty() && a.like.is_none() {
            out.push(format!(
                "actor {} has a recolour and is like no actor",
                a.name
            ));
        }
        for c in a.recolour.iter().flatten() {
            if let Err(e) = colour(c) {
                out.push(format!("actor {}'s recolour: {e}", a.name));
            }
        }
        for f in &a.figures {
            for an in &f.anchors {
                if !a.draws(an) {
                    out.push(format!(
                        "figure {} of actor {} is drawn for {an}, which the actor does not draw",
                        f.name, a.name
                    ));
                }
            }
            for s in &f.slots {
                if !figures.contains(s.child.as_str()) {
                    out.push(format!(
                        "figure {}'s slot {} holds {}, which no actor has",
                        f.name, s.name, s.child
                    ));
                }
            }
        }
    }
    out
}

/// Whether two of the board's sprite names are one sprite: the same name,
/// in the same bank or with no bank named on either.
fn same_sprite(a: &str, b: &str) -> bool {
    let (an, ab) = bank_of(a);
    let (bn, bb) = bank_of(b);
    an == bn && (ab == bb || ab.is_none() || bb.is_none())
}

/// A figure anchored on another actor's sprite (GitHub issue 276), from
/// the records as their files hold them (`raw`, not [`resolve`]d, since
/// resolving makes every anchor its figure's actor's own): a sprite the
/// other actor lists or its pictures draw, less what it shares, or the
/// anchor of a figure of the other actor's too. A figure is drawn in
/// place of its own actor's sprites, so another actor's body would be
/// drawn as it.
pub fn anchor_problems(raw: &[Actor], src: &Path) -> Vec<String> {
    let own: Vec<Vec<String>> = raw
        .iter()
        .map(|a| {
            let mut v = a.sprites.clone();
            for id in &a.pictures {
                v.extend(picture_sprites(src, id));
            }
            v.retain(|s| !a.shares.iter().any(|x| x == s));
            v
        })
        .collect();
    let mut out = Vec::new();
    for (i, a) in raw.iter().enumerate() {
        for f in &a.figures {
            for an in &f.anchors {
                for (j, b) in raw.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    if let Some(s) = own[j].iter().find(|s| same_sprite(s, an)) {
                        out.push(format!(
                            "figure {} of actor {} is anchored on {an}, which is actor {}'s sprite ({s}): a figure is drawn in place of its own actor's sprites, so anchor it on one of actor {}'s or make it actor {}'s figure",
                            f.name, a.name, b.name, a.name, b.name
                        ));
                    }
                    // Two figures on one anchor: the first given takes it.
                    if j > i
                        && let Some(g) = b
                            .figures
                            .iter()
                            .find(|g| g.anchors.iter().any(|x| same_sprite(x, an)))
                    {
                        out.push(format!(
                            "figure {} of actor {} and figure {} of actor {} are both anchored on {an}: one body is one figure's, and the first given takes it",
                            f.name, a.name, g.name, b.name
                        ));
                    }
                }
            }
        }
    }
    out
}

/// A slot that holds a figure art.txt gives after the figure the slot is
/// on (GitHub issue 276): a slot names an inner sprite given before it.
/// `order` is the figures' names in the order art.txt gives them
/// (crate::build::figure_order).
pub fn slot_order_problems(actors: &[Actor], order: &[String]) -> Vec<String> {
    let at = |name: &str| order.iter().position(|n| n == name);
    let mut out = Vec::new();
    for a in actors {
        for f in &a.figures {
            let Some(me) = at(&f.name) else { continue };
            for s in &f.slots {
                if let Some(c) = at(&s.child)
                    && c > me
                {
                    out.push(format!(
                        "figure {}'s slot {} holds {}, which art.txt gives after it: a slot names a sprite given before it, so the line is refused once art.txt is built. Place figure {} before figure {} in the theme's plan (`figure NAME` entries of its [build] art_order)",
                        f.name, s.name, s.child, s.child, f.name
                    ));
                }
            }
        }
    }
    out
}

/// The folder a recoloured actor's pictures are written to, in the
/// theme's `theme/` folder: `art/skins/ACTOR`.
pub fn skin_dir(actor: &str) -> String {
    format!("art/skins/{actor}")
}

/// A colour `#rrggbb` as its three channels.
pub fn colour(s: &str) -> Result<[u8; 3], String> {
    let h = s
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{s:?} is not a colour #rrggbb"))?;
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|e| e.to_string());
    Ok([c(0)?, c(2)?, c(4)?])
}

/// How far a pixel can be from a recolour's colour and still take it, in
/// the sum of its channels' differences.
pub const RECOLOUR_NEAR: u32 = 96;

/// A pixel of the liked actor's picture in the recolour `map` (each pair
/// a colour and the one in its place): the pair whose first colour is
/// nearest, within [`RECOLOUR_NEAR`], scales each channel by its second
/// over its first, so the shading of a shaded colour keeps its steps;
/// any other pixel, and a clear one, stays.
pub fn recolour_pixel(c: [u8; 4], map: &[([u8; 3], [u8; 3])]) -> [u8; 4] {
    if c[3] == 0 {
        return c;
    }
    let far = |a: [u8; 3]| -> u32 { (0..3).map(|i| u32::from(c[i].abs_diff(a[i]))).sum() };
    let Some((from, to)) = map
        .iter()
        .filter(|(f, _)| far(*f) <= RECOLOUR_NEAR)
        .min_by_key(|(f, _)| far(*f))
    else {
        return c;
    };
    let mut out = c;
    for i in 0..3 {
        let v = u32::from(c[i]) * u32::from(to[i]) / u32::from(from[i].max(1));
        out[i] = u8::try_from(v.min(255)).unwrap_or(255);
    }
    out
}

/// One picture of a recoloured actor (`like`): the line drawing its
/// sprite, and the liked actor's picture it is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skin {
    /// Its `pic` line: its own sprite, the recoloured picture.
    pub line: String,
    /// The liked actor's picture, in the theme's `theme/` folder.
    pub from: String,
    /// The recoloured picture, in the theme's `theme/` folder.
    pub to: String,
}

/// The pictures of actor `a`, a recolour of actor `liked` (both with
/// their sprites made whole, [`resolve`]), from art.txt's text `art`: for
/// each `pic` line of a sprite of `liked` whose name less its bank is
/// one of `a`'s sprites and that `a` draws no `pic` line of its own for,
/// the same line for `a`'s sprite, its picture the liked one recoloured
/// into [`skin_dir`]. A sprite of `a` with its own poses keeps them: a
/// recolour the person refused is drawn as its own.
pub fn skins(a: &Actor, liked: &Actor, art: &str) -> Vec<Skin> {
    let pic_of = |l: &str| -> Option<(String, String, String)> {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            ["pic", s, f, rest @ ..] if rest.len() == 4 => {
                Some(((*s).to_owned(), (*f).to_owned(), rest.join(" ")))
            }
            _ => None,
        }
    };
    let pics: Vec<(String, String, String)> = art.lines().filter_map(pic_of).collect();
    let own: BTreeSet<&str> = pics
        .iter()
        .filter(|(s, ..)| a.draws(s))
        .map(|(s, ..)| s.as_str())
        .collect();
    let dir = skin_dir(&a.name);
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (s, f, rest) in &pics {
        if !liked.sprites.iter().any(|x| x == s) {
            continue;
        }
        let base = bank_of(s).0;
        for mine in a.sprites.iter().filter(|m| bank_of(m).0 == base) {
            if own.contains(mine.as_str()) || !seen.insert(mine.clone()) {
                continue;
            }
            let file = f.rsplit('/').next().unwrap_or(f);
            let to = format!("{dir}/{file}");
            out.push(Skin {
                line: format!("pic {mine} {to} {rest}"),
                from: f.clone(),
                to,
            });
        }
    }
    out
}

/// A figure's `#+` lines, its depths added to `base` (its actor's).
pub fn figure_lines(f: &Figure, base: i64) -> Vec<String> {
    figure_lines_with(f, base, &[])
}

/// A figure's `#+` lines with the depths its actor's behaviours add
/// (crate::behaviour::depths_of) after its own `sprite_depth` lines.
pub fn figure_lines_with(f: &Figure, base: i64, behaviours: &[DepthOn]) -> Vec<String> {
    let n = &f.name;
    let mut out = Vec::new();
    let depth = base + f.depth;
    out.push(if depth == 0 {
        format!("#+ sprite {n}")
    } else {
        format!("#+ sprite {n} depth {depth}")
    });
    if !f.anchors.is_empty() {
        out.push(format!("#+ sprite_anchor {n} {}", f.anchors.join(" ")));
    }
    for i in &f.inputs {
        let found = |i: &Input| {
            let y = i.y.unwrap_or([0, 0]);
            let mut s = format!("{} at {} {}..{}", i.build, i.at.unwrap_or(0), y[0], y[1]);
            if let Some(l) = i.left {
                s.push_str(&format!(" left {l}"));
            }
            s
        };
        let rest = match i.kind.as_str() {
            "pose" => format!("pose {}", i.builds.join(" ")),
            "claim" => format!("claim {}", found(i)),
            "count" => format!("count {}", found(i)),
            _ => format!("counter {}", i.counter),
        };
        out.push(format!("#+ sprite_input {n} {} {rest}", i.name));
    }
    for d in f.depths_on.iter().chain(behaviours) {
        out.push(format!(
            "#+ sprite_depth {n} {} on {}",
            base + d.depth,
            d.on.join("|")
        ));
    }
    for fr in &f.frames {
        out.push(format!(
            "#+ sprite_frame {n} {}{} {} {} {} {} {}",
            fr.k,
            if fr.left { " left" } else { "" },
            fr.art,
            fr.size[0],
            fr.size[1],
            fr.at[0],
            fr.at[1]
        ));
    }
    for s in &f.slots {
        let path = if s.on_slot.is_empty() {
            n.clone()
        } else {
            format!("{n}/{}", s.on_slot)
        };
        let mut l = format!("#+ sprite_slot {path} {} {}", s.name, s.child);
        if s.under {
            l.push_str(" under");
        }
        if let Some([x, y]) = s.at {
            l.push_str(&format!(" at {x} {y}"));
        }
        if !s.on.is_empty() {
            l.push_str(&format!(" on {}", s.on.join("|")));
        }
        if !s.frame.is_empty() {
            l.push_str(&format!(" frame {}", s.frame));
        }
        out.push(l);
    }
    out
}

/// art.txt's sprite lines made from a theme's actors: every part (a figure
/// with no anchors) first, as a slot comes after the sprite it holds, then
/// every anchored figure; each in its actor's order, the actors in theirs.
pub fn art_lines(actors: &[Actor]) -> Vec<String> {
    let mut parts = Vec::new();
    let mut anchored = Vec::new();
    for a in actors {
        for f in &a.figures {
            let lines = figure_lines(f, a.depth);
            if f.anchors.is_empty() {
                parts.extend(lines);
            } else {
                anchored.extend(lines);
            }
        }
    }
    parts.extend(anchored);
    parts
}

/// Each figure's lines in art.txt's text, by its name, in the order the
/// text gives them: the `#+ sprite*` lines of the sprite and of the slots
/// on it, their words joined by one space.
pub fn sprite_blocks(art: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in art.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(&"#+"), Some(kind), Some(name)) = (w.first(), w.get(1), w.get(2)) else {
            continue;
        };
        if !kind.starts_with("sprite") {
            continue;
        }
        let owner = name.split('/').next().unwrap_or(name);
        out.entry(owner.to_owned()).or_default().push(w.join(" "));
    }
    out
}

fn int(s: &str) -> Result<i64, String> {
    s.parse().map_err(|_| format!("{s:?} is not a number"))
}

fn span(s: &str) -> Result<[i64; 2], String> {
    let (a, b) = s
        .split_once("..")
        .ok_or_else(|| format!("{s:?} is not Y0..Y1"))?;
    Ok([int(a)?, int(b)?])
}

/// The figures art.txt's sprite lines say, in the order of their `#+
/// sprite` lines, their depths as written. An error names a line that
/// can't be read.
pub fn figures_from_art(art: &str) -> Result<Vec<Figure>, String> {
    let mut figs: Vec<Figure> = Vec::new();
    let find = |figs: &mut Vec<Figure>, name: &str| -> Result<usize, String> {
        figs.iter()
            .position(|f| f.name == name)
            .ok_or_else(|| format!("no `#+ sprite {name}` before its lines"))
    };
    for (n, l) in art.lines().enumerate() {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.first() != Some(&"#+") {
            continue;
        }
        let bad = |why: String| format!("line {}: {why}", n + 1);
        match &w[1..] {
            ["sprite", name, rest @ ..] => {
                let depth = match rest {
                    [] => 0,
                    ["depth", d] => int(d).map_err(bad)?,
                    _ => return Err(bad("a sprite line is `#+ sprite NAME [depth N]`".into())),
                };
                figs.push(Figure {
                    name: (*name).to_owned(),
                    depth,
                    ..Figure::default()
                });
            }
            ["sprite_anchor", name, builds @ ..] => {
                let k = find(&mut figs, name).map_err(bad)?;
                figs[k]
                    .anchors
                    .extend(builds.iter().map(|b| (*b).to_owned()));
            }
            ["sprite_input", name, input, kind, rest @ ..] => {
                let k = find(&mut figs, name).map_err(bad)?;
                let mut i = Input {
                    name: (*input).to_owned(),
                    kind: (*kind).to_owned(),
                    ..Input::default()
                };
                match (*kind, rest) {
                    ("pose", b) => i.builds = b.iter().map(|x| (*x).to_owned()).collect(),
                    ("claim" | "count", [b, "at", dx, y, more @ ..]) => {
                        i.build = (*b).to_owned();
                        i.at = Some(int(dx).map_err(bad)?);
                        i.y = Some(span(y).map_err(bad)?);
                        match more {
                            [] => {}
                            ["left", l] => i.left = Some(int(l).map_err(bad)?),
                            _ => return Err(bad("words after the input".into())),
                        }
                    }
                    ("counter", [c]) => i.counter = (*c).to_owned(),
                    _ => return Err(bad(format!("an input of kind {kind} it can't read"))),
                }
                figs[k].inputs.push(i);
            }
            ["sprite_depth", name, d, "on", ins] => {
                let k = find(&mut figs, name).map_err(bad)?;
                figs[k].depths_on.push(DepthOn {
                    depth: int(d).map_err(bad)?,
                    on: ins.split('|').map(str::to_owned).collect(),
                });
            }
            ["sprite_frame", name, k, rest @ ..] => {
                let s = find(&mut figs, name).map_err(bad)?;
                let (left, rest) = match rest {
                    ["left", more @ ..] => (true, more),
                    more => (false, more),
                };
                let [art, ww, h, dx, dy] = rest else {
                    return Err(bad("a frame is `K [left] ART W H DX DY`".into()));
                };
                figs[s].frames.push(Frame {
                    k: k.parse().map_err(|_| bad(format!("{k:?} is no frame")))?,
                    left,
                    art: (*art).to_owned(),
                    size: [int(ww).map_err(bad)?, int(h).map_err(bad)?],
                    at: [int(dx).map_err(bad)?, int(dy).map_err(bad)?],
                });
            }
            ["sprite_slot", path, name, child, rest @ ..] => {
                let (top, on_slot) = match path.split_once('/') {
                    Some((t, s)) => (t, s.to_owned()),
                    None => (*path, String::new()),
                };
                let k = find(&mut figs, top).map_err(bad)?;
                let mut s = Slot {
                    on_slot,
                    name: (*name).to_owned(),
                    child: (*child).to_owned(),
                    ..Slot::default()
                };
                let mut rest = rest;
                while let [word, more @ ..] = rest {
                    rest = match (*word, more) {
                        ("under", more) => {
                            s.under = true;
                            more
                        }
                        ("at", [x, y, more @ ..]) => {
                            s.at = Some([int(x).map_err(bad)?, int(y).map_err(bad)?]);
                            more
                        }
                        ("on", [ins, more @ ..]) => {
                            s.on = ins.split('|').map(str::to_owned).collect();
                            more
                        }
                        ("frame", [k @ ("every" | "age"), n, more @ ..])
                            if n.parse::<u64>().is_ok() =>
                        {
                            s.frame = format!("{k} {n}");
                            more
                        }
                        ("frame", [f, more @ ..]) => {
                            s.frame = (*f).to_owned();
                            more
                        }
                        _ => return Err(bad(format!("a slot word it can't read: {word}"))),
                    };
                }
                figs[k].slots.push(s);
            }
            _ => {}
        }
    }
    Ok(figs)
}

/// Where the lines `actors` make differ from art.txt's (`art`), sprite by
/// sprite: each sprite whose lines differ, one the actors make that art.txt
/// has not, and one art.txt has that no actor makes. Empty when every
/// sprite's lines are the same, in the same order.
pub fn differs(actors: &[Actor], art: &str) -> Vec<String> {
    let made = sprite_blocks(&art_lines(actors).join("\n"));
    let have = sprite_blocks(art);
    let mut out = Vec::new();
    for (name, lines) in &made {
        match have.get(name) {
            None => out.push(format!(
                "sprite {name}: made from the actors, not in art.txt"
            )),
            Some(h) if h != lines => out.push(format!(
                "sprite {name}: its lines differ from art.txt's (first made: {:?})",
                lines
                    .iter()
                    .zip(h)
                    .find(|(a, b)| a != b)
                    .map_or_else(|| lines.len().to_string(), |(a, _)| a.clone())
            )),
            Some(_) => {}
        }
    }
    for name in have.keys() {
        if !made.contains_key(name) {
            out.push(format!("sprite {name}: in art.txt, and no actor makes it"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ART: &str = "\
gp-art 1
#+ sprite glass
#+ sprite_frame glass 1 art/glass.png 16 16 -16 0
#+ sprite fizz
#+ sprite_frame fizz 1 art/fizz-1.png 16 16 0 0
#+ sprite_frame fizz 2 art/fizz-2.png 16 16 0 0
#+ sprite_frame fizz 1 left art/fizz-1-left.png 16 16 0 0
# the frog sipping
#+ sprite frog-sip depth 1
#+ sprite_anchor frog-sip sprite-frog-1f@0
#+ sprite_input frog-sip cup claim sprite-frog-24 at 16 0..0 left -16
#+ sprite_input frog-sip level count sprite-drop-15 at 6 -8..0 left -11
#+ sprite_input frog-sip sipping pose sprite-frog-1f@0
#+ sprite_depth frog-sip 3 on sipping
#+ sprite_slot frog-sip mug glass at 16 0 on cup
#+ sprite_slot frog-sip/mug drink fizz under at -16 0 frame level
#+ sprite_slot frog-sip bubbles fizz on sipping frame every 4
#+ sprite_slot frog-sip/mug foam fizz frame age
pic sprite-frog-1f@0 art/frog-1f.png 16 16 0 0
";

    fn frog() -> Vec<Actor> {
        let figs = figures_from_art(ART).unwrap();
        let mut frog = Actor {
            name: "frog".into(),
            identity: Some("frog".into()),
            sprites: vec!["sprite-frog-1f@0".into(), "sprite-frog-1e@0".into()],
            pictures: vec!["R01".into()],
            ..Actor::default()
        };
        let mut cup = Actor {
            name: "cup".into(),
            ..Actor::default()
        };
        for f in figs {
            if f.anchors.is_empty() {
                cup.figures.push(f);
            } else {
                frog.figures.push(f);
            }
        }
        vec![cup, frog]
    }

    #[test]
    fn the_lines_made_from_actors_are_art_txts_sprite_by_sprite() {
        let actors = frog();
        assert_eq!(differs(&actors, ART), Vec::<String>::new());
        let lines = art_lines(&actors);
        assert_eq!(lines[0], "#+ sprite glass");
        assert!(
            lines.contains(&"#+ sprite frog-sip depth 1".to_owned()),
            "{lines:?}"
        );
        // The records read and write the same.
        for a in &actors {
            assert_eq!(&from_text(&to_text(a).unwrap()).unwrap(), a);
        }
    }

    #[test]
    fn an_actors_depth_moves_its_figures_and_a_behaviour_adds_to_it() {
        let mut actors = frog();
        actors[1].depth = 2;
        let lines = art_lines(&actors);
        assert!(
            lines.contains(&"#+ sprite frog-sip depth 3".to_owned()),
            "{lines:?}"
        );
        assert!(
            lines.contains(&"#+ sprite_depth frog-sip 5 on sipping".to_owned()),
            "{lines:?}"
        );
        assert!(!differs(&actors, ART).is_empty());
    }

    #[test]
    fn a_pose_made_for_an_actor_cant_land_in_another_actors_bank() {
        let mut actors = frog();
        actors.push(Actor {
            name: "toad".into(),
            identity: Some("toad".into()),
            sprites: vec!["sprite-frog-1f@1".into()],
            ..Actor::default()
        });
        let (frog, toad) = (&actors[1], &actors[2]);
        assert!(frog.holds(&["sprite-frog-1f@0"], &actors).is_ok());
        let e = frog.holds(&["sprite-frog-1f@1"], &actors).unwrap_err();
        assert!(e.contains("actor toad's"), "{e}");
        assert!(toad.holds(&["sprite-frog-1f@0"], &actors).is_err());
        assert!(problems(&actors).is_empty(), "{:?}", problems(&actors));
    }

    #[test]
    fn a_sprite_two_actors_list_as_theirs_is_a_problem() {
        let mut actors = frog();
        actors[0].sprites.push("sprite-frog-1f@0".into());
        let p = problems(&actors);
        assert!(p.iter().any(|x| x.contains("one actor's")), "{p:?}");
        // Listed in shares by each that draws it, it is none.
        actors[0].sprites.clear();
        actors[0].shares.push("sprite-frog-1f@0".into());
        assert!(problems(&actors).is_empty(), "{:?}", problems(&actors));
    }

    #[test]
    fn an_actors_sprites_are_its_pictures_and_figures_less_what_it_shares() {
        let d = tempfile::tempdir().unwrap();
        let poses = d.path().join("pose-run/poses");
        fs::create_dir_all(&poses).unwrap();
        let cell =
            serde_json::json!({"cell": "R01", "pictures": ["sprite-frog-1e@0", "sprite-arm-24@0"]});
        let p = crate::picture::draws_only(
            "R01",
            crate::picture::Draws::from_cell("sheet-01", &cell).unwrap(),
        );
        fs::write(
            poses.join("R01.toml"),
            crate::picture::text(Kind::Pose, &p).unwrap(),
        )
        .unwrap();
        let mut actors = frog();
        actors[1].sprites.clear();
        actors[1].shares = vec!["sprite-arm-24@0".into()];
        write(d.path(), &actors[1]).unwrap();
        let (got, bad) = read_resolved(d.path());
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(got[0].sprites, ["sprite-frog-1e@0", "sprite-frog-1f@0"]);
    }

    #[test]
    fn a_recolour_draws_the_liked_actors_pictures_for_its_own_bank() {
        let frog = Actor {
            name: "frog".into(),
            sprites: vec!["sprite-frog-1f@0".into(), "sprite-frog-1e@0".into()],
            ..Actor::default()
        };
        let toad = Actor {
            name: "toad".into(),
            like: Some("frog".into()),
            recolour: vec![["#20a020".into(), "#a08020".into()]],
            sprites: vec!["sprite-frog-1f@1".into(), "sprite-frog-1e@1".into()],
            ..Actor::default()
        };
        let art = "gp-art 1\npic sprite-frog-1f@0 art/frog-1f.png 32 32 0 0\npic sprite-frog-1e@0 art/frog-1e.png 32 32 0 -2\npic sprite-frog-1e@1 art/toad-1e.png 32 32 0 0\n";
        let s = skins(&toad, &frog, art);
        // 1e@1 has its own picture: kept as it is.
        assert_eq!(
            s,
            [Skin {
                line: "pic sprite-frog-1f@1 art/skins/toad/frog-1f.png 32 32 0 0".into(),
                from: "art/frog-1f.png".into(),
                to: "art/skins/toad/frog-1f.png".into(),
            }]
        );
        let map = [(colour("#20a020").unwrap(), colour("#a08020").unwrap())];
        // The colour itself, a darker step of it, and one far from it.
        assert_eq!(
            recolour_pixel([0x20, 0xa0, 0x20, 255], &map),
            [0xa0, 0x80, 0x20, 255]
        );
        assert_eq!(
            recolour_pixel([0x18, 0x80, 0x18, 255], &map),
            [0x78, 0x66, 0x18, 255]
        );
        assert_eq!(
            recolour_pixel([0xff, 0xff, 0xff, 255], &map),
            [0xff, 0xff, 0xff, 255]
        );
        assert_eq!(
            recolour_pixel([0x20, 0xa0, 0x20, 0], &map),
            [0x20, 0xa0, 0x20, 0]
        );
        assert!(colour("20a020").is_err());
    }

    #[test]
    fn a_line_art_txt_has_and_no_actor_makes_is_named() {
        let mut actors = frog();
        actors[0].figures.retain(|f| f.name != "fizz");
        let d = differs(&actors, ART);
        assert!(
            d.iter().any(|x| x.contains("sprite fizz: in art.txt")),
            "{d:?}"
        );
    }
}
