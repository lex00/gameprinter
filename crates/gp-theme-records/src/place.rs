//! Places in the game's terms (GitHub issue 296, the format issue 278
//! decided): where a thing is on a lane, how a view turns that into a
//! place on the screen, and which of two things is in front.
//!
//! - [`Place`]: on an actor's record, how its place in the game's terms is
//!   read: a lane, a distance along it and a height over it, each a fixed
//!   number or a field of its body. Its screen place stays the body's own,
//!   as the game gives it, so a clip still checks it.
//! - [`At`]: one thing's place on one frame.
//! - [`View`]: a record of its own, `THEME-src/views/NAME.toml`
//!   (`format = "gp-view 1"`). Its kind is `flat`: each lane is a line on
//!   the screen, and a place on it is that many steps along the line.
//!   A later kind (a turn for each lane, a scale by distance) is one more
//!   kind here and no change to any actor.
//! - [`Transform`]: a 2x3 matrix a draw may carry, the identity when it
//!   has none.
//! - [`order`]: the things of a frame back to front, by their places. A
//!   depth is not typed on an actor: it comes from its lane and from its
//!   side of each piece.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

/// Where one number of a place comes from: fixed, or a field of the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Source {
    /// The same on every frame.
    Fixed(i64),
    /// The body's field of that name in the game's model (`x`, `row`).
    Field(String),
}

impl Default for Source {
    fn default() -> Self {
        Source::Fixed(0)
    }
}

impl Source {
    /// Its value this frame: `field` gives a field of the body.
    pub fn value(&self, field: &dyn Fn(&str) -> Option<i64>) -> Result<i64, String> {
        match self {
            Source::Fixed(n) => Ok(*n),
            Source::Field(f) => field(f).ok_or_else(|| format!("the body has no field {f:?}")),
        }
    }
}

/// How an actor's place in the game's terms is read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The lane it is on, by the view's number for it.
    pub lane: Source,
    /// How far along the lane.
    pub distance: Source,
    /// How far over the lane (a jump). Left out: on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Source>,
}

impl Place {
    /// The place this frame.
    pub fn at(&self, field: &dyn Fn(&str) -> Option<i64>) -> Result<At, String> {
        Ok(At {
            lane: self.lane.value(field)?,
            distance: self.distance.value(field)?,
            height: match &self.height {
                Some(h) => h.value(field)?,
                None => 0,
            },
        })
    }
}

/// A place in the game's terms on one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct At {
    pub lane: i64,
    pub distance: i64,
    pub height: i64,
}

/// One part in [`Transform::ONE`] of a transform's first four numbers.
pub const TRANSFORM_ONE: i64 = 1024;

/// A 2x3 matrix on a draw, `[a, b, c, d, e, f]`: a point `(x, y)` from
/// the middle of the draw's box goes to `(a x + c y + e, b x + d y + f)`.
/// `a` to `d` are in 1024ths, and `e` and `f` in sixteenths of a game
/// pixel, so the record holds whole numbers and reads back the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Transform(pub [i64; 6]);

impl Transform {
    /// The transform that changes nothing.
    pub const IDENTITY: Transform = Transform([TRANSFORM_ONE, 0, 0, TRANSFORM_ONE, 0, 0]);

    /// Whether it changes nothing.
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// The transform of a draw that may have none.
    pub fn of(t: Option<Transform>) -> Transform {
        t.unwrap_or(Self::IDENTITY)
    }
}

/// Which end of a lane is nearer the person looking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nearer {
    /// A larger distance is in front.
    #[default]
    More,
    /// A smaller distance is in front.
    Less,
}

/// A lane of a flat view: a line on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    /// Its number, which a place names.
    pub lane: i64,
    /// Where distance 0 and height 0 is, in game pixels.
    pub origin: [i64; 2],
    /// One step of distance, in game pixels.
    pub along: [i64; 2],
    /// One step of height, in game pixels. Left out: one pixel up.
    #[serde(default = "up", skip_serializing_if = "is_up")]
    pub up: [i64; 2],
    /// Which end is in front.
    #[serde(default, skip_serializing_if = "is_more")]
    pub nearer: Nearer,
}

fn up() -> [i64; 2] {
    [0, -1]
}

fn is_up(v: &[i64; 2]) -> bool {
    *v == up()
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_more(n: &Nearer) -> bool {
    *n == Nearer::More
}

/// A view's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Its name, the file's too.
    pub name: String,
    /// `flat`, the one kind there is.
    pub kind: String,
    /// Its lanes, back to front.
    #[serde(default, rename = "lane", skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<Lane>,
}

/// The one kind of view there is.
pub const FLAT: &str = "flat";

/// The views folder of a theme's source folder.
pub fn dir(src: &Path) -> PathBuf {
    src.join("views")
}

/// A view's record file.
pub fn path(src: &Path, name: &str) -> PathBuf {
    dir(src).join(format!("{name}.toml"))
}

/// A view's record from its text.
pub fn from_text(text: &str) -> Result<View, String> {
    let v: View = record_format::read_toml(Kind::View, text)?;
    if v.kind != FLAT {
        return Err(format!(
            "its kind is {:?}; this gp reads the kind {FLAT:?}",
            v.kind
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for l in &v.lanes {
        if !seen.insert(l.lane) {
            return Err(format!("lane {} is there twice", l.lane));
        }
    }
    Ok(v)
}

/// A view's record as its file's text.
pub fn to_text(v: &View) -> Result<String, String> {
    record_format::toml_text(Kind::View, v)
}

/// Reads a theme's view.
pub fn read(src: &Path, name: &str) -> Result<View, String> {
    let p = path(src, name);
    fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e}", p.display()))
        .and_then(|t| from_text(&t).map_err(|e| format!("{}: {e}", p.display())))
}

/// Writes a theme's view.
pub fn write(src: &Path, v: &View) -> Result<PathBuf, String> {
    if !crate::actor::name_ok(&v.name) {
        return Err(format!(
            "{:?} can't name a view: lower-case letters, digits, `-` and `_`",
            v.name
        ));
    }
    let p = path(src, &v.name);
    fs::create_dir_all(dir(src)).map_err(|e| e.to_string())?;
    fs::write(&p, to_text(v)?).map_err(|e| e.to_string())?;
    Ok(p)
}

impl View {
    /// A lane by its number, with its rank from the back.
    fn lane(&self, n: i64) -> Result<(usize, &Lane), String> {
        self.lanes
            .iter()
            .enumerate()
            .find(|(_, l)| l.lane == n)
            .ok_or_else(|| format!("view {}: it has no lane {n}", self.name))
    }

    /// Where a place is on the screen, in game pixels.
    pub fn screen(&self, at: At) -> Result<[i64; 2], String> {
        let (_, l) = self.lane(at.lane)?;
        Ok([
            l.origin[0] + at.distance * l.along[0] + at.height * l.up[0],
            l.origin[1] + at.distance * l.along[1] + at.height * l.up[1],
        ])
    }

    /// What a place sorts by: its lane's rank from the back, then how
    /// near it is along the lane. A larger key is in front.
    fn key(&self, lane: i64, distance: i64) -> Result<(usize, i64), String> {
        let (rank, l) = self.lane(lane)?;
        Ok((
            rank,
            match l.nearer {
                Nearer::More => distance,
                Nearer::Less => -distance,
            },
        ))
    }
}

/// One thing of a frame that [`order`] sorts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    /// Its name: a piece's, or an actor's.
    pub name: String,
    /// Whether it is a room's piece (else an actor).
    pub piece: bool,
    /// Its lane. None: behind every lane (a back wall).
    pub lane: Option<i64>,
    pub distance: i64,
    /// A piece only: whether an actor at its very place is behind it.
    pub over_actors: bool,
}

/// The things of a frame back to front, by their names. Lanes sort as the
/// view lists them; on one lane the nearer distance is in front; a piece
/// and an actor at one place fall to the piece's tie rule; two actors (or
/// two pieces) at one place keep the order they came in.
pub fn order(view: &View, things: &[Thing]) -> Result<Vec<String>, String> {
    let mut keyed = Vec::with_capacity(things.len());
    for (i, t) in things.iter().enumerate() {
        let (rank, near) = match t.lane {
            None => (0, i64::MIN),
            Some(l) => {
                let (r, n) = view
                    .key(l, t.distance)
                    .map_err(|e| format!("{}: {e}", t.name))?;
                (r + 1, n)
            }
        };
        // At one place: pieces actors stand in front of, then actors, then
        // pieces that cover them.
        let tie = match (t.piece, t.over_actors) {
            (true, false) => 0,
            (false, _) => 1,
            (true, true) => 2,
        };
        keyed.push((rank, near, tie, i));
    }
    keyed.sort();
    Ok(keyed
        .into_iter()
        .map(|(_, _, _, i)| things[i].name.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        from_text(
            "format = \"gp-view 1\"\nname = \"flat\"\nkind = \"flat\"\n\n\
             [[lane]]\nlane = 0\norigin = [0, 100]\nalong = [1, 0]\n\n\
             [[lane]]\nlane = 1\norigin = [8, 140]\nalong = [2, 0]\nnearer = \"less\"\n",
        )
        .unwrap()
    }

    fn actor(name: &str, lane: i64, distance: i64) -> Thing {
        Thing {
            name: name.into(),
            piece: false,
            lane: Some(lane),
            distance,
            over_actors: false,
        }
    }

    #[test]
    fn a_view_reads_and_writes_whole() {
        let v = view();
        assert_eq!(from_text(&to_text(&v).unwrap()).unwrap(), v);
        assert!(to_text(&v).unwrap().starts_with("format = \"gp-view 1\"\n"));
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &v).unwrap();
        assert_eq!(read(d.path(), "flat").unwrap(), v);
    }

    #[test]
    fn a_view_of_another_kind_or_with_a_lane_twice_is_refused() {
        let e = from_text("name = \"v\"\nkind = \"radial\"\n").unwrap_err();
        assert!(e.contains("radial") && e.contains("flat"), "{e}");
        let e = from_text(
            "name = \"v\"\nkind = \"flat\"\n[[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n\
             [[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n",
        )
        .unwrap_err();
        assert!(e.contains("twice"), "{e}");
    }

    #[test]
    fn a_flat_view_puts_a_place_on_its_lanes_line() {
        let v = view();
        let at = |lane, distance, height| At {
            lane,
            distance,
            height,
        };
        assert_eq!(v.screen(at(0, 30, 0)).unwrap(), [30, 100]);
        assert_eq!(v.screen(at(0, 30, 12)).unwrap(), [30, 88]);
        assert_eq!(v.screen(at(1, 30, 0)).unwrap(), [68, 140]);
        assert!(v.screen(at(7, 0, 0)).unwrap_err().contains("no lane 7"));
    }

    #[test]
    fn a_place_reads_its_numbers_from_the_body() {
        let p: Place = toml::from_str("lane = 1\ndistance = \"x\"\nheight = \"jump\"\n").unwrap();
        let field = |f: &str| match f {
            "x" => Some(40),
            "jump" => Some(6),
            _ => None,
        };
        assert_eq!(
            p.at(&field).unwrap(),
            At {
                lane: 1,
                distance: 40,
                height: 6
            }
        );
        let q: Place = toml::from_str("lane = \"row\"\ndistance = 0\n").unwrap();
        assert!(q.at(&field).unwrap_err().contains("row"));
        assert_eq!(
            toml::from_str::<Place>(&toml::to_string(&p).unwrap()).unwrap(),
            p
        );
    }

    /// The case the planes spike found: one piece at the end of a lane,
    /// one actor past it and one before it. No one order of planes draws
    /// both; their places do.
    #[test]
    fn two_actors_on_two_sides_of_one_piece_are_each_drawn_on_their_side() {
        let v = view();
        let door = Thing {
            name: "door-end".into(),
            piece: true,
            lane: Some(0),
            distance: 50,
            over_actors: true,
        };
        let wall = Thing {
            name: "wall".into(),
            piece: true,
            lane: None,
            distance: 0,
            over_actors: false,
        };
        let things = [
            actor("server", 0, 60),
            door.clone(),
            actor("mug", 0, 40),
            wall,
        ];
        assert_eq!(
            order(&v, &things).unwrap(),
            ["wall", "mug", "door-end", "server"]
        );
        // On a lane whose smaller distance is nearer, the sides swap.
        let things = [
            actor("server", 1, 60),
            Thing {
                lane: Some(1),
                ..door.clone()
            },
            actor("mug", 1, 40),
        ];
        assert_eq!(order(&v, &things).unwrap(), ["server", "door-end", "mug"]);
        // A front lane is over a back lane wherever its things stand.
        let things = [actor("near", 1, 0), actor("far", 0, 999)];
        assert_eq!(order(&v, &things).unwrap(), ["far", "near"]);
    }

    #[test]
    fn at_one_place_a_piece_s_tie_rule_says_which_is_in_front() {
        let v = view();
        let piece = |over| Thing {
            name: "stool".into(),
            piece: true,
            lane: Some(0),
            distance: 10,
            over_actors: over,
        };
        let a = actor("guest", 0, 10);
        assert_eq!(
            order(&v, &[a.clone(), piece(false)]).unwrap(),
            ["stool", "guest"]
        );
        assert_eq!(
            order(&v, &[a.clone(), piece(true)]).unwrap(),
            ["guest", "stool"]
        );
        // Two actors at one place keep the order they came in.
        let b = actor("other", 0, 10);
        assert_eq!(order(&v, &[b, a]).unwrap(), ["other", "guest"]);
    }

    #[test]
    fn a_transform_left_out_is_the_identity() {
        assert!(Transform::of(None).is_identity());
        let t = Transform([512, 0, 0, 512, 16, 0]);
        assert!(!Transform::of(Some(t)).is_identity());
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct D {
            #[serde(default, skip_serializing_if = "Option::is_none")]
            transform: Option<Transform>,
        }
        let d: D = toml::from_str("transform = [512, 0, 0, 512, 16, 0]\n").unwrap();
        assert_eq!(d.transform, Some(t));
        assert_eq!(
            toml::to_string(&d).unwrap(),
            "transform = [512, 0, 0, 512, 16, 0]\n"
        );
        assert_eq!(toml::from_str::<D>("").unwrap().transform, None);
    }
}
