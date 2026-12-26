//! A room, the background layer a theme draws (GitHub issue 207): a
//! screen's tiles and pieces, the stage's pieces, and the letters and
//! digits (the room named `text`, decision 15 of issue 170). Its record,
//! `GAME/themes/THEME-src/rooms/NAME.toml` (`format = "gp-room 1"`), holds
//! the room's lines of art.txt and of the theme's side records, which
//! `gp theme build` puts in their places (crate::build), and the planes
//! the room is split in.
//!
//! - `[[plane]]`: the room's planes, in order, each with a name, a depth
//!   and the pieces on it. An actor's depth sorts against a plane's by the
//!   same number (research report 274: a figure stands between the bar
//!   and the back wall because the bar is a plane in front of it). Nothing
//!   draws by them yet: the room is drawn whole as its lines say.
//! - `[[art]]`: its lines of art.txt, in chunks the theme's build plan
//!   places: the `#+ room` line that opens it and every `#+ room_*`,
//!   `stage` and `stage_piece` line after it, with the notes above them.
//!   For `text`, the letters' and digits' `pic` lines and the `#+ text_*`
//!   and `#+ counter_*` lines.
//! - `[[made_from]]`, `[[frame_checks]]`: its lines of the theme's
//!   made-from and frame-check facts (where its pictures came from, what
//!   the fit's checks saw), in the same way.
//!
//! [`Room::pictures`] and [`Room::behaviours`] read the room's pieces and
//! behaviours from its lines.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::build::Chunk;

/// The room of the letters and digits.
pub const TEXT: &str = "text";

/// The room of the stage's pieces laid before any screen's room.
pub const STAGE: &str = "stage";

/// A room's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Its name, the file's too: the screen's (`screen_saloon`), `text` or
    /// `stage`.
    pub name: String,
    /// Its planes, back to front.
    #[serde(default, rename = "plane", skip_serializing_if = "Vec::is_empty")]
    pub planes: Vec<Plane>,
    /// Its lines of art.txt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub art: Vec<Chunk>,
    /// Its lines of the made-from facts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_from: Vec<Chunk>,
    /// Its lines of the frame checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frame_checks: Vec<Chunk>,
    /// Version 2 (GitHub issue 296): its pieces, each a picture with a
    /// place of its own. An actor is in front of a piece or behind it by
    /// their places (crate::place::order), not by a depth typed on either.
    #[serde(default, rename = "piece", skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// Written as note lines above its pieces' lines (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
    /// Its screens' pictures are placed whole (GitHub issue 306): a
    /// `placed SCREEN...` made-from fact for each listing of the room in
    /// the data layer, each screen once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    /// The room `stage`: the stage's scale and backdrop, its `stage` line
    /// (GitHub issue 306).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<StageLine>,
    /// The room `stage`: pictures of the stage no piece names, each a
    /// `stage_piece` line.
    #[serde(default, rename = "stage_piece", skip_serializing_if = "Vec::is_empty")]
    pub stage_pieces: Vec<StagePiece>,
    /// The room `text`: its letters' and digits' pictures and its text
    /// rules, in parts. Each `room text` entry of the build plan places the
    /// next part (GitHub issue 306).
    #[serde(default, rename = "part", skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<TextPart>,
    /// Whether the record was read as version 2 ([`Room::version`]).
    #[serde(skip)]
    pub v2: bool,
}

/// A piece of a version 2 room: one picture, where it is drawn and where
/// it stands in the game's terms.
///
/// A piece is placed on the room at `at`, or laid by cells (`cells`, GitHub
/// issue 305): over a class of the screen's cells the game's data layer
/// gives, as a fill, a mask, a box or at each cell. A piece laid by cells is
/// drawn with the room, behind every lane. It may take a behaviour and
/// alternatives ([`crate::room_lines`] makes its lines). With a lane, its
/// cells stand at its place too: the room is drawn again over them in
/// depth order with the bodies (GitHub issue 307). A piece laid by cells
/// with a lane and no picture lays nothing and stands its cells there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub name: String,
    /// The theme's picture file. Left out only by a piece laid by cells
    /// with a lane, which stands its cells at a place and lays nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art: String,
    /// Its size in game pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub size: [i64; 2],
    /// Where its top left is on the room, in game pixels. Laid at each of
    /// its cells (`lay = "at"`), its top left from each cell's.
    #[serde(default)]
    pub at: [i64; 2],
    /// The lane it stands on. Left out: behind every lane (a back wall).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<i64>,
    /// How far along the lane it stands.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub distance: i64,
    /// Whether an actor at its very place is behind it. Left out: in
    /// front of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over_actors: bool,
    /// Laid by cells with a lane: the bodies with no place are drawn
    /// before its cells, so they hide them too (GitHub issue 307). Left
    /// out: those bodies are drawn after every placed thing, as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over_unplaced: bool,
    /// A transform on the draw. Left out: the identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<crate::place::Transform>,
    /// Drawn for a lane that runs straight down the window, and turned with
    /// its own about its place (GitHub issue 342). For a `radial` view.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turned: bool,
    /// The line it stands on, `[[X1, Y1], [X2, Y2]]` in game pixels from its
    /// own top left: a counter along a lane, or from one lane to the next
    /// (GitHub issue 342). It is cut there between what stands before it and
    /// behind it. Left out: it stands on one spot, its place. For a `radial`
    /// view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<[[i64; 2]; 2]>,
    /// With a `base`: how tall it is over that line, in game pixels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tall: i64,
    /// The ROM sets it is drawn on. Left out: every set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<String>,
    /// Laid by cells: the class of the screen's cells it is laid over, by
    /// the name the data layer's room gives it. Left out: placed at `at`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cells: String,
    /// How it is laid over its cells. Left out: a fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lay: Option<Lay>,
    /// Laid only on its cells' pixels that pass this test of the data
    /// layer's room, by name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mask: String,
    /// `art`: with a mask, its own picture's clear pixels give the edge.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub edge: String,
    /// Its size in the stage's pixels, when that is not `size` times the
    /// stage's scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_size: Option<[i64; 2]>,
    /// The game frames its own picture shows before the next of its
    /// frames, as a cycle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<u64>,
    /// The cycle's other pictures, in turn after its own.
    #[serde(default, rename = "frame", skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<PieceArt>,
    /// Pictures drawn in its place while every test of the model's
    /// counters holds; the first that holds wins.
    #[serde(default, rename = "when", skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<PieceArt>,
    /// `[VX, VY, PER]`: it moves VX, VY game pixels every PER game frames
    /// and wraps round the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<[i64; 3]>,
    /// Each placement shows the cycle this many game frames on from the
    /// one before.
    #[serde(default, skip_serializing_if = "is_zero_u")]
    pub stagger: u64,
    /// The stagger goes by the row of cells, not by the placement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stagger_rows: bool,
    /// `[DX, EVERY]`: every draw of it slides DX stage pixels every EVERY
    /// game frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<[i64; 2]>,
    /// Other pictures it may be, each as likely: one is picked by the
    /// room's seed, the same on every screen.
    #[serde(default, rename = "alt", skip_serializing_if = "Vec::is_empty")]
    pub alts: Vec<PieceArt>,
    /// The pick's key: alternatives of the same count and key pick the
    /// same place in their lists. Left out: by the pictures' names.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pick: String,
    /// The picture record its picture came from, by id (GitHub issue
    /// 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Written as note lines above its line (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
    /// What `picture` is, found when the theme is read
    /// ([`fill_pictures`]); never written.
    #[serde(skip)]
    pub from: Option<crate::actor::PictureFrom>,
}

/// The stage's `stage SCALE R G B R G B` line, in the room `stage`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageLine {
    /// Stage pixels to a game pixel, 1 to 16.
    pub scale: i64,
    /// The backdrop's gradient: the colour at the top and at the bottom,
    /// each `[R, G, B]`.
    pub backdrop: [[u8; 3]; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

/// A picture of the stage, `stage_piece NAME ART W H`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StagePiece {
    pub name: String,
    pub art: String,
    /// Its size in the stage's pixels.
    pub size: [i64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

/// A part of the room `text`: lines placed together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextPart {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
    #[serde(default, rename = "text", skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<TextLine>,
}

/// One line of the room `text`. It is one of these:
///
/// - a letter's picture: `letter` (`A`, `x33c`), `art`, `size`, `at`;
/// - a counter's digit's picture: `counter`, `digit`, `art`, `size`, `at`;
///   with no `digit`, the counter's tile that is no digit (`pic
///   counter-NAME`; GitHub issue 307);
/// - `center = [X0, X1]` or `[X0, X1, Y0, Y1]`: the text lines in that box
///   drawn centred (`#+ text_center`);
/// - `say` (a text's slot) and `words`: the text in the theme's words
///   (`#+ text_say`);
/// - `off` (a counter) and an optional `when` test: the counter left out
///   (`#+ counter_off`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextLine {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub letter: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub counter: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digit: Option<u8>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art: String,
    #[serde(default, skip_serializing_if = "is_origin")]
    pub size: [i64; 2],
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    /// A letter's or digit's picture placed whole: a `placed` made-from
    /// fact.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Vec<i64>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub say: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub off: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

fn is_origin(v: &[i64; 2]) -> bool {
    *v == [0, 0]
}

/// Finds what each picture record the pieces of `rooms` name is, in the
/// theme whose source folder is `src` (GitHub issue 306), as
/// [`crate::actor::fill_pictures`] does for poses.
pub fn fill_pictures(rooms: &mut [Room], src: &Path) {
    for r in rooms.iter_mut() {
        for p in &mut r.pieces {
            let Some(id) = &p.picture else { continue };
            p.from = crate::actor::picture_from(src, id);
        }
    }
}

/// How a piece is laid over its cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lay {
    /// Repeated over the cells at its own size from the screen's top left.
    Fill,
    /// At its own size at each cell, its top left `at` from the cell's.
    At,
    /// Over each group of the cells, as large as the group's box.
    Box,
}

/// Another picture of a piece: a frame of its cycle, a picture drawn
/// while a test holds, or an alternative.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceArt {
    /// Its name, as the piece's own.
    pub name: String,
    pub art: String,
    /// Left out: the piece's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[i64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_size: Option<[i64; 2]>,
    /// A frame: the game frames it shows. Left out: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<u64>,
    /// A picture drawn while a test holds: `COUNTER CMP VALUE`, several
    /// one after another (`stage >= 2 lives > 0`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub test: String,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_u(n: &u64) -> bool {
    *n == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl Piece {
    /// Whether it is laid by cells, not placed.
    pub fn by_cells(&self) -> bool {
        !self.cells.is_empty()
    }

    /// The piece as [`crate::place::order`] sorts it.
    pub fn thing(&self) -> crate::place::Thing {
        crate::place::Thing {
            name: self.name.clone(),
            piece: true,
            lane: self.lane,
            distance: self.distance,
            over_actors: self.over_actors,
        }
    }
}

impl Room {
    /// The version its record is written as: 2 when it was read as 2 or
    /// holds a piece, else 1.
    pub fn version(&self) -> u32 {
        if self.v2
            || !self.pieces.is_empty()
            || self.placed
            || self.stage.is_some()
            || !self.stage_pieces.is_empty()
            || !self.parts.is_empty()
        {
            2
        } else {
            1
        }
    }

    /// What a version 2 record holds that only the game's data layer may:
    /// the copied lines, which place pieces by the board's tiles and
    /// pixels. Empty for a version 1 record.
    pub fn board_names(&self) -> Vec<String> {
        if self.version() < 2 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (what, chunks) in [
            ("art", &self.art),
            ("made_from", &self.made_from),
            ("frame_checks", &self.frame_checks),
        ] {
            if !chunks.is_empty() {
                out.push(format!(
                    "room {}: {} `[[{what}]]` block(s) of copied lines, which name the board's sprites, tiles and pixel tests",
                    self.name,
                    chunks.len()
                ));
            }
        }
        out
    }
}

/// A plane of a room: a depth the pieces on it are drawn at.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plane {
    pub name: String,
    /// Sorted with the actors' depths; a larger one is in front.
    pub depth: i64,
    /// The room's pieces on it, by the names its lines give them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<String>,
}

/// The rooms folder of a theme's source folder.
pub fn dir(src: &Path) -> PathBuf {
    src.join("rooms")
}

/// A room's record file.
pub fn path(src: &Path, name: &str) -> PathBuf {
    dir(src).join(format!("{name}.toml"))
}

/// Whether `name` can name a room.
pub fn name_ok(name: &str) -> bool {
    crate::actor::name_ok(name)
}

/// A room's record from its text.
pub fn from_text(text: &str) -> Result<Room, String> {
    let (n, t) = record_format::toml_table(Kind::Room, text)?;
    let mut r: Room = t
        .try_into()
        .map_err(|e: toml::de::Error| e.to_string().trim_end().to_owned())?;
    r.v2 = n >= 2;
    Ok(r)
}

/// A room's record as its file's text.
pub fn to_text(r: &Room) -> Result<String, String> {
    record_format::toml_text_of(Kind::Room, r.version(), r)
}

/// Every room of the theme whose source folder is `src`, by name, and a
/// line for each file that can't be read as one.
pub fn read_all(src: &Path) -> (Vec<Room>, Vec<String>) {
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
            Ok(r) => out.push(r),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    (out, bad)
}

/// Writes a room's record.
pub fn write(src: &Path, r: &Room) -> Result<PathBuf, String> {
    if !name_ok(&r.name) {
        return Err(format!(
            "{:?} can't name a room: lower-case letters, digits, `-` and `_`",
            r.name
        ));
    }
    if let Some(p) = r.problems().first() {
        return Err(format!("room {}: {p}", r.name));
    }
    let d = dir(src);
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let f = path(src, &r.name);
    fs::write(&f, to_text(r)?).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(f)
}

/// The words of a line that is a rule, not a note: None for a blank line
/// and a `#` note (a `#+` line is a rule).
fn rule_words(l: &str) -> Option<Vec<&str>> {
    let w: Vec<&str> = l.split_whitespace().collect();
    match w.first() {
        None => None,
        Some(&"#+") => Some(w),
        Some(f) if f.starts_with('#') => None,
        Some(_) => Some(w),
    }
}

impl Room {
    /// Its art.txt lines, in order.
    pub fn art_lines(&self) -> Vec<&str> {
        self.art.iter().flat_map(|c| c.lines.split('\n')).collect()
    }

    /// The board's tile sets its `#+ room NAME sets=...` lines name.
    pub fn sets(&self) -> Vec<String> {
        let mut out = Vec::new();
        for l in self.art_lines() {
            let Some(w) = rule_words(l) else { continue };
            if w.get(1) == Some(&"room") {
                for x in &w[3..] {
                    if let Some(s) = x.strip_prefix("sets=") {
                        out.extend(s.split(',').map(str::to_owned));
                    }
                }
            }
        }
        out
    }

    /// Its tiles' and pieces' pictures: each picture file its pieces draw,
    /// then each its lines draw, once, in the order found.
    pub fn pictures(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for p in &self.pieces {
            let more = p.frames.iter().chain(&p.when).chain(&p.alts);
            for a in std::iter::once(&p.art).chain(more.map(|x| &x.art)) {
                if seen.insert(a.clone()) {
                    out.push(a.clone());
                }
            }
        }
        for l in self.art_lines() {
            let Some(w) = rule_words(l) else { continue };
            for x in w {
                let file = x.split_once('=').map_or(x, |(_, v)| v);
                if gp_theme::pix::names_picture(file) && seen.insert(file.to_owned()) {
                    out.push(file.to_owned());
                }
            }
        }
        out
    }

    /// Its behaviours: the lines that move or change a piece as the game
    /// plays (`#+ room_react*`, `#+ room_scroll`, `#+ on`).
    pub fn behaviours(&self) -> Vec<&str> {
        self.art_lines()
            .into_iter()
            .filter(|l| {
                rule_words(l).is_some_and(|w| {
                    w[0] == "#+"
                        && w.get(1).is_some_and(|k| {
                            k.starts_with("room_react") || *k == "room_scroll" || *k == "on"
                        })
                })
            })
            .collect()
    }

    /// What is wrong with it: two planes of one name, and each piece's
    /// fields that do not go together ([`crate::room_lines::piece_problems`]).
    pub fn problems(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut out: Vec<String> = self
            .planes
            .iter()
            .filter(|p| !seen.insert(p.name.as_str()))
            .map(|p| format!("two planes are named {}", p.name))
            .collect();
        for p in &self.pieces {
            out.extend(
                crate::room_lines::piece_problems(p)
                    .into_iter()
                    .map(|e| format!("piece {}: {e}", p.name)),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(s: &str) -> Chunk {
        Chunk {
            lines: s.to_owned(),
        }
    }

    #[test]
    fn a_room_reads_its_sets_pictures_and_behaviours_from_its_lines() {
        let r = Room {
            name: "screen_hall".into(),
            art: vec![
                chunk(
                    "# the hall\n#+ room screen_hall sets=moss,moss2\n#+ room_cells t01 tile=0x01",
                ),
                chunk(
                    "#+ room_fill floor pieces/hall/floor.png 0 0\n#+ room_react lamp pieces/hall/lamp.png when lit\n#+ room_scroll clouds 2",
                ),
            ],
            ..Room::default()
        };
        assert_eq!(r.sets(), vec!["moss", "moss2"]);
        assert_eq!(
            r.pictures(),
            vec!["pieces/hall/floor.png", "pieces/hall/lamp.png"]
        );
        assert_eq!(
            r.behaviours(),
            vec![
                "#+ room_react lamp pieces/hall/lamp.png when lit",
                "#+ room_scroll clouds 2"
            ]
        );
    }

    #[test]
    fn a_room_round_trips_with_its_planes_and_refuses_two_of_a_name() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Room {
            name: "screen_hall".into(),
            planes: vec![
                Plane {
                    name: "wall".into(),
                    depth: -10,
                    pieces: vec!["floor".into()],
                },
                Plane {
                    name: "bar".into(),
                    depth: 5,
                    pieces: vec![],
                },
            ],
            art: vec![chunk("#+ room screen_hall\n\n# two lines, one blank")],
            ..Room::default()
        };
        let f = write(d.path(), &r).unwrap();
        let t = fs::read_to_string(&f).unwrap();
        assert!(t.starts_with("format = \"gp-room 1\"\n"), "{t}");
        let (all, bad) = read_all(d.path());
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(all, vec![r.clone()]);
        r.planes[1].name = "wall".into();
        assert_eq!(r.problems(), vec!["two planes are named wall"]);
        assert!(write(d.path(), &r).is_err());
        assert!(
            write(
                d.path(),
                &Room {
                    name: "Bad Name".into(),
                    ..Room::default()
                }
            )
            .is_err()
        );
    }
}
