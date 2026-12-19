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
    /// Whether the record was read as version 2 ([`Room::version`]).
    #[serde(skip)]
    pub v2: bool,
}

/// A piece of a version 2 room: one picture, where it is drawn and where
/// it stands in the game's terms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub name: String,
    /// The theme's picture file.
    pub art: String,
    /// Its size in game pixels.
    pub size: [i64; 2],
    /// Where its top left is on the room, in game pixels.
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
    /// A transform on the draw. Left out: the identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<crate::place::Transform>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl Piece {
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
        if self.v2 || !self.pieces.is_empty() {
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

    /// Its tiles' and pieces' pictures: each picture file its lines draw,
    /// once, in the order found.
    pub fn pictures(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for l in self.art_lines() {
            let Some(w) = rule_words(l) else { continue };
            for x in w {
                let file = x.split_once('=').map_or(x, |(_, v)| v);
                if file.ends_with(".png") && seen.insert(file.to_owned()) {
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

    /// What is wrong with it: two planes of one name.
    pub fn problems(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        self.planes
            .iter()
            .filter(|p| !seen.insert(p.name.as_str()))
            .map(|p| format!("two planes are named {}", p.name))
            .collect()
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
