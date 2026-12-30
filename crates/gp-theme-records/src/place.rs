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
//!   the screen, and a place on it is that many steps along the line. A
//!   flat view sorts what is drawn and moves nothing. A view that places
//!   it too (`gp-view 2`; GitHub issue 310) is one more kind here and no
//!   change to any actor: `oblique`, parallel lanes from a fixed angle,
//!   and `perspective`, a camera that does not move (issue 311). `camera`
//!   is one that moves and turns, and is version 3 (issue 326). `radial`,
//!   lanes from one centre at any angle, is version 4 (issue 342).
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
    /// A counter of the game's model (`{ counter = "bar" }`). A painter
    /// reads it for a lane only, the lane of the view whose number it
    /// holds (GitHub issue 305).
    Counter { counter: String },
    /// The lane of the band a coordinate of the board falls in (GitHub
    /// issue 310): `{ band = "y", start = 40, step = 48, lanes = [0, 1] }`.
    /// For a lane, and for the data layer alone: the numbers are the
    /// board's.
    Band {
        /// `x`, `y` or another field of the body.
        band: String,
        /// Where the first band starts, and how wide each is.
        #[serde(default)]
        start: i64,
        step: i64,
        /// Each band's lane, in order.
        lanes: Vec<i64>,
    },
}

impl Default for Source {
    fn default() -> Self {
        Source::Fixed(0)
    }
}

impl Source {
    /// Its value this frame: `field` gives a field of the body.
    pub fn value(&self, field: &dyn Fn(&str) -> Option<i64>) -> Result<i64, String> {
        self.value_in(field, &|_| None)
    }

    /// Its value this frame: `field` gives a field of the body, `counter`
    /// a counter of the model.
    pub fn value_in(
        &self,
        field: &dyn Fn(&str) -> Option<i64>,
        counter: &dyn Fn(&str) -> Option<i64>,
    ) -> Result<i64, String> {
        match self {
            Source::Fixed(n) => Ok(*n),
            Source::Field(f) => field(f).ok_or_else(|| format!("the body has no field {f:?}")),
            Source::Counter { counter: c } => {
                counter(c).ok_or_else(|| format!("the model has no counter {c:?}"))
            }
            Source::Band {
                band,
                start,
                step,
                lanes,
            } => {
                let v = field(band).ok_or_else(|| format!("the body has no field {band:?}"))?;
                if *step <= 0 {
                    return Err(format!("its bands of {band:?} are {step} wide"));
                }
                usize::try_from((v - start).div_euclid(*step))
                    .ok()
                    .and_then(|k| lanes.get(k))
                    .copied()
                    .ok_or_else(|| format!("{band} {v} falls in no band"))
            }
        }
    }
}

/// How an actor's place in the game's terms is read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The lane it is on, by the view's number for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<Source>,
    /// In place of a lane: how far across the world of a view with a camera
    /// it is, to the right (GitHub issues 326 and 351).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<Source>,
    /// How far along the lane, or along the world.
    pub distance: Source,
    /// How far over the lane (a jump). Left out: on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Source>,
    /// Which way it faces, as a heading over the ground: 0 is along, and it
    /// grows to the right. For its pictures by angle (`[[pose.angle]]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<crate::line_layer::Turn>,
    /// Drawn for a lane that runs straight down the window, and turned with
    /// its own about its foot (GitHub issue 342). For a `radial` view.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turned: bool,
}

impl Place {
    /// The place this frame.
    pub fn at(&self, field: &dyn Fn(&str) -> Option<i64>) -> Result<At, String> {
        let (lane, across) = match self.side()? {
            Side::Lane(l) => (l.value(field)?, None),
            Side::Across(a) => (0, Some(a.value(field)?)),
        };
        Ok(At {
            lane,
            across,
            distance: self.distance.value(field)?,
            height: match &self.height {
                Some(h) => h.value(field)?,
                None => 0,
            },
        })
    }

    /// Its lane, or how far across it is. An error for one with both or
    /// neither.
    pub fn side(&self) -> Result<Side<'_>, String> {
        match (&self.lane, &self.across) {
            (Some(l), None) => Ok(Side::Lane(l)),
            (None, Some(a)) => Ok(Side::Across(a)),
            _ => Err("its place takes a `lane` or an `across`, one of the two".to_owned()),
        }
    }
}

/// The first number of a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side<'a> {
    Lane(&'a Source),
    Across(&'a Source),
}

pub use gp_present::place::At;

/// One part in this many of a transform's first four numbers.
pub const TRANSFORM_ONE: i64 = gp_present::place::ONE;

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
    /// What the board paints later is in front. For an oblique view.
    Board,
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
    /// `flat`, `oblique`, `perspective`, `camera` or `radial`.
    pub kind: String,
    /// `oblique`: where distance 0 and height 0 of the front lane is, in
    /// game pixels. `radial`: the centre its lanes come out from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<[i64; 2]>,
    /// `radial`: how many steps out from the centre distance 0 is. Left
    /// out: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    /// `oblique`: one step of distance, in 1024ths of a game pixel.
    /// `radial`: one step out on a lane that runs across the window, and on
    /// one that runs down it. Left out: a pixel each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[i64; 2]>,
    /// `oblique`: one lane deeper, in 1024ths of a game pixel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<[i64; 2]>,
    /// `oblique` and `radial`: one step of height, in 1024ths of a game
    /// pixel. Left out: one pixel up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<[i64; 2]>,
    /// `oblique`: which of two things on one lane is in front.
    /// `perspective`: which end of the lanes the camera is at.
    #[serde(default, skip_serializing_if = "is_more")]
    pub nearer: Nearer,
    /// `oblique`: the lanes' numbers, back to front.
    #[serde(default, rename = "lanes", skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<i64>,
    /// `perspective`: the vanishing point, in game pixels of the window.
    /// `camera`: the point straight ahead of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vanish: Option<[i64; 2]>,
    /// `perspective` and `camera`: how far off a thing is drawn at its own
    /// size, in steps of distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focal: Option<i64>,
    /// `perspective`: how high the camera is over the ground.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    /// `perspective`: where the camera is along the lanes. Left out: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye: Option<i64>,
    /// `perspective`: the number across that is straight ahead of the
    /// camera, for a place that says its own across. Left out: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centre: Option<i64>,
    /// `camera`: where it is and how it is turned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    /// `perspective` and `camera`: its lanes.
    #[serde(default, rename = "track", skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// `radial`: how much of a lane's angle is a whole turn. Left out: 360,
    /// for degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circle: Option<i64>,
    /// `radial`: its lanes.
    #[serde(default, rename = "ray", skip_serializing_if = "Vec::is_empty")]
    pub rays: Vec<Ray>,
    /// `flat`: its lanes, back to front.
    #[serde(default, rename = "lane", skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<Lane>,
    /// Written as note lines above its lines (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

/// A camera that moves and turns (GitHub issue 326): each a number, a
/// counter of the model, or a field, read of the first body on the stage
/// that has it. Left out: 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Camera {
    /// Where it is over the ground, as a place's `across` and `distance`.
    #[serde(skip_serializing_if = "is_none")]
    pub across: Source,
    #[serde(skip_serializing_if = "is_none")]
    pub along: Source,
    /// How high it is over the ground.
    #[serde(skip_serializing_if = "is_none")]
    pub height: Source,
    /// Which way it looks: 0 toward the larger distances, and it grows to
    /// the right.
    #[serde(skip_serializing_if = "is_none")]
    pub heading: Source,
    /// How far up it looks.
    #[serde(skip_serializing_if = "is_none")]
    pub pitch: Source,
    /// How far it leans to its right.
    #[serde(skip_serializing_if = "is_none")]
    pub roll: Source,
    /// How much of the last three is a whole turn: 360 for degrees, left
    /// out.
    #[serde(skip_serializing_if = "is_degrees")]
    pub circle: i64,
}

impl Default for Camera {
    fn default() -> Self {
        let none = Source::default;
        Camera {
            across: none(),
            along: none(),
            height: none(),
            heading: none(),
            pitch: none(),
            roll: none(),
            circle: DEGREES,
        }
    }
}

const DEGREES: i64 = 360;

fn is_none(s: &Source) -> bool {
    *s == Source::default()
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_degrees(n: &i64) -> bool {
    *n == DEGREES
}

impl Camera {
    /// Its words on a `#+ view camera` line, after the focal length. An
    /// error names what a painter can't read.
    pub fn words(&self) -> Result<String, String> {
        let most = gp_present::place::MOST;
        if !(1..=most).contains(&self.circle) {
            return Err(format!("its camera's `circle` is not 1 to {most}"));
        }
        let mut out = self.circle.to_string();
        for (n, s) in [
            ("across", &self.across),
            ("along", &self.along),
            ("height", &self.height),
            ("heading", &self.heading),
            ("pitch", &self.pitch),
            ("roll", &self.roll),
        ] {
            out.push(' ');
            match s {
                Source::Fixed(v) if v.abs() <= most => out.push_str(&v.to_string()),
                Source::Field(f) => out.push_str(&format!("field:{f}")),
                Source::Counter { counter } => out.push_str(&format!("counter:{counter}")),
                Source::Fixed(v) => {
                    return Err(format!(
                        "{v} is out of range; a number of it is {most} at most"
                    ));
                }
                Source::Band { .. } => {
                    return Err(format!(
                        "its camera's `{n}` reads a band; it is a number, a field or a counter"
                    ));
                }
            }
        }
        Ok(out)
    }

    /// The numbers of it that are the same on every frame, the others 0.
    fn fixed(&self) -> gp_present::place::Camera {
        use gp_present::place::World;
        let n = |s: &Source| if let Source::Fixed(n) = s { *n } else { 0 };
        let turns = |s| gp_present::art::depth::turns(n(s), self.circle.max(1));
        gp_present::place::Camera {
            at: World {
                across: n(&self.across),
                along: n(&self.along),
                up: n(&self.height),
            },
            heading: turns(&self.heading),
            pitch: turns(&self.pitch),
            roll: turns(&self.roll),
            ..gp_present::place::Camera::default()
        }
    }
}

/// A lane of a view with a camera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub lane: i64,
    /// How far across it is from the camera, to the right.
    pub across: i64,
}

/// A lane of a radial view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ray {
    pub lane: i64,
    /// Which way it runs out: 0 straight down the window, and it grows to
    /// the right hand side, so 90 of 360 runs to the right.
    pub angle: i64,
}

/// The kind of view that sorts what is drawn and moves nothing.
pub const FLAT: &str = "flat";
/// Parallel lanes from a fixed angle (GitHub issue 310).
pub const OBLIQUE: &str = "oblique";
/// A camera that does not move (GitHub issue 311).
pub const PERSPECTIVE: &str = "perspective";
/// A camera that moves and turns (GitHub issue 326).
pub const CAMERA: &str = "camera";
/// Lanes from one centre, each at any angle (GitHub issue 342).
pub const RADIAL: &str = "radial";
/// The kinds of view this gp reads.
pub const KINDS: [&str; 5] = [FLAT, OBLIQUE, PERSPECTIVE, CAMERA, RADIAL];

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
    if !KINDS.contains(&v.kind.as_str()) {
        return Err(format!(
            "its kind is {:?}; this gp reads the kinds {}",
            v.kind,
            KINDS.join(", ")
        ));
    }
    v.fields()?;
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
    record_format::toml_text_of(Kind::View, v.version(), v)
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
    /// The version its record is written as: 1 for a flat view, so a
    /// record from before the others reads and writes as it did.
    pub fn version(&self) -> u32 {
        match self.kind.as_str() {
            FLAT => 1,
            CAMERA => 3,
            RADIAL => 4,
            _ => 2,
        }
    }

    /// Holds the record to the fields its kind takes, in range.
    fn fields(&self) -> Result<(), String> {
        let given = [
            ("origin", self.origin.is_some()),
            ("along", self.along.is_some()),
            ("across", self.across.is_some()),
            ("up", self.up.is_some()),
            ("nearer", self.nearer != Nearer::More),
            ("lanes", !self.order.is_empty()),
            ("vanish", self.vanish.is_some()),
            ("focal", self.focal.is_some()),
            ("height", self.height.is_some()),
            ("eye", self.eye.is_some()),
            ("centre", self.centre.is_some()),
            ("[camera]", self.camera.is_some()),
            ("[[track]]", !self.tracks.is_empty()),
            ("start", self.start.is_some()),
            ("circle", self.circle.is_some()),
            ("[[ray]]", !self.rays.is_empty()),
            ("[[lane]]", !self.lanes.is_empty()),
        ];
        let (takes, needs): (&[&str], &[&str]) = match self.kind.as_str() {
            OBLIQUE => (
                &["origin", "along", "across", "up", "nearer", "lanes"],
                &["origin", "along", "lanes"],
            ),
            PERSPECTIVE => (
                &[
                    "nearer",
                    "vanish",
                    "focal",
                    "height",
                    "eye",
                    "centre",
                    "[[track]]",
                ],
                &["vanish", "focal", "height", "[[track]]"],
            ),
            CAMERA => (
                &["vanish", "focal", "[camera]", "[[track]]"],
                &["vanish", "focal", "[camera]"],
            ),
            RADIAL => (
                &["origin", "start", "along", "up", "circle", "[[ray]]"],
                &["origin", "[[ray]]"],
            ),
            _ => (&["[[lane]]"], &[]),
        };
        for (n, there) in given {
            if there && !takes.contains(&n) {
                return Err(format!("the kind {} takes no `{n}`", self.kind));
            }
            if !there && needs.contains(&n) {
                return Err(format!("the kind {} needs `{n}`", self.kind));
            }
        }
        let camera_board = self.kind == PERSPECTIVE && self.nearer == Nearer::Board;
        if camera_board || self.lanes.iter().any(|l| l.nearer == Nearer::Board) {
            return Err("`nearer = \"board\"` is for an oblique view".to_owned());
        }
        if let Some(c) = &self.camera {
            c.words()?;
        }
        if self.focal.is_some_and(|f| f <= 0) {
            return Err("its `focal` is not over 0".to_owned());
        }
        let numbers: Vec<i64> = self
            .order
            .iter()
            .copied()
            .chain(self.tracks.iter().map(|t| t.lane))
            .chain(self.rays.iter().map(|r| r.lane))
            .collect();
        for (i, l) in numbers.iter().enumerate() {
            if numbers[..i].contains(l) {
                return Err(format!("lane {l} is there twice"));
            }
        }
        let most = gp_present::place::MOST;
        if self.circle.is_some_and(|c| c <= 0) {
            return Err("its `circle` is not over 0".to_owned());
        }
        if self.kind == RADIAL && self.along.is_some_and(|a| a.iter().any(|n| *n <= 0)) {
            return Err("its `along` is not over 0 both ways".to_owned());
        }
        let steps = [self.origin, self.along, self.across, self.up];
        if let Some(n) = steps
            .iter()
            .flatten()
            .flatten()
            .chain(self.vanish.iter().flatten())
            .chain(
                [&self.focal, &self.height, &self.eye, &self.centre]
                    .into_iter()
                    .flatten(),
            )
            .chain([&self.start, &self.circle].into_iter().flatten())
            .chain(self.rays.iter().map(|r| &r.angle))
            .chain(self.tracks.iter().map(|t| &t.across))
            .find(|n| n.abs() > most)
        {
            return Err(format!(
                "{n} is out of range; a number of it is {most} at most"
            ));
        }
        Ok(())
    }

    /// The view as a runtime places by it. None for a flat one, which
    /// moves nothing.
    pub fn placing(&self) -> Option<gp_present::place::Placing> {
        use gp_present::place::{self as p, Oblique, Perspective, Placing};
        match self.kind.as_str() {
            OBLIQUE => Some(Placing::Oblique(Oblique {
                origin: self.origin.unwrap_or_default(),
                along: self.along.unwrap_or_default(),
                across: self.across.unwrap_or_default(),
                up: self.up.unwrap_or([0, -p::ONE]),
                nearer: match self.nearer {
                    Nearer::More => p::Nearer::More,
                    Nearer::Less => p::Nearer::Less,
                    Nearer::Board => p::Nearer::Board,
                },
                lanes: self.order.clone(),
            })),
            PERSPECTIVE => Some(Placing::Perspective(Perspective {
                vanish: self.vanish.unwrap_or_default(),
                focal: self.focal.unwrap_or(1),
                height: self.height.unwrap_or_default(),
                eye: self.eye.unwrap_or_default(),
                less: self.nearer == Nearer::Less,
                tracks: self.tracks.iter().map(|t| [t.lane, t.across]).collect(),
                centre: self.centre.unwrap_or_default(),
            })),
            CAMERA => Some(Placing::Camera(p::Camera {
                vanish: self.vanish.unwrap_or_default(),
                focal: self.focal.unwrap_or(1),
                tracks: self.tracks.iter().map(|t| [t.lane, t.across]).collect(),
                ..self.camera.clone().unwrap_or_default().fixed()
            })),
            RADIAL => {
                let circle = self.circle.unwrap_or(DEGREES);
                Some(Placing::Radial(p::Radial {
                    origin: self.origin.unwrap_or_default(),
                    start: self.start.unwrap_or_default(),
                    along: self.along.unwrap_or([p::ONE; 2]),
                    up: self.up.unwrap_or([0, -p::ONE]),
                    circle,
                    rays: self
                        .rays
                        .iter()
                        .map(|r| p::Ray {
                            lane: r.lane,
                            angle: gp_present::art::depth::turns(r.angle, circle),
                        })
                        .collect(),
                }))
            }
            _ => None,
        }
    }

    /// Its lanes as a runtime draws by them.
    pub fn lanes(&self) -> Vec<gp_present::place::Lane> {
        self.lanes
            .iter()
            .map(|l| gp_present::place::Lane {
                lane: l.lane,
                origin: l.origin,
                along: l.along,
                up: l.up,
                nearer_less: l.nearer == Nearer::Less,
            })
            .collect()
    }

    /// Where a place is on the screen, in game pixels.
    pub fn screen(&self, at: At) -> Result<[i64; 2], String> {
        gp_present::place::screen(&self.lanes(), at).map_err(|e| format!("view {}: {e}", self.name))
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
    let plain: Vec<gp_present::place::Thing> = things
        .iter()
        .map(|t| gp_present::place::Thing {
            piece: t.piece,
            lane: t.lane,
            distance: t.distance,
            over_actors: t.over_actors,
            ..gp_present::place::Thing::default()
        })
        .collect();
    let by = gp_present::place::order(&view.lanes(), &plain)
        .map_err(|e| format!("view {}: {e}", view.name))?;
    Ok(by.into_iter().map(|i| things[i].name.clone()).collect())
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
        let e = from_text("name = \"v\"\nkind = \"spiral\"\n").unwrap_err();
        assert!(e.contains("spiral") && e.contains("flat"), "{e}");
        let e = from_text(
            "name = \"v\"\nkind = \"flat\"\n[[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n\
             [[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n",
        )
        .unwrap_err();
        assert!(e.contains("twice"), "{e}");
    }

    const TILT: &str = "format = \"gp-view 2\"\nname = \"tilt\"\nkind = \"oblique\"\n\
        origin = [20, 180]\nalong = [768, 0]\nacross = [512, -20480]\nnearer = \"board\"\n\
        lanes = [0, 1]\n";

    /// GitHub issue 310: an oblique view is version 2 of the record, and a
    /// flat one stays version 1.
    #[test]
    fn an_oblique_view_is_version_2_and_takes_its_own_fields() {
        let v = from_text(TILT).unwrap();
        assert_eq!(to_text(&v).unwrap(), TILT);
        assert!(v.placing().is_some() && view().placing().is_none());
        for (from, to, want) in [
            ("along = [768, 0]\n", "", "needs `along`"),
            ("lanes = [0, 1]", "lanes = [1, 1]", "lane 1 is there twice"),
            ("[768, 0]", "[9999999, 0]", "out of range"),
            ("\"oblique\"", "\"flat\"", "takes no `origin`"),
            (
                "lanes = [0, 1]\n",
                "lanes = [0]\n[[lane]]\nlane = 0\norigin = [0, 0]\nalong = [1, 0]\n",
                "takes no `[[lane]]`",
            ),
        ] {
            let e = from_text(&TILT.replace(from, to)).unwrap_err();
            assert!(e.contains(want), "{want}: {e}");
        }
    }

    /// GitHub issue 311.
    #[test]
    fn a_perspective_view_takes_a_camera_and_its_tracks() {
        let text = "format = \"gp-view 2\"\nname = \"hall\"\nkind = \"perspective\"\n\
            nearer = \"less\"\nvanish = [128, 80]\nfocal = 200\nheight = 60\neye = -100\n\n\
            [[track]]\nlane = 0\nacross = -80\n\n[[track]]\nlane = 1\nacross = 40\n";
        let v = from_text(text).unwrap();
        assert_eq!(to_text(&v).unwrap(), text);
        let lines = crate::data::view_lines(&v);
        assert_eq!(
            lines,
            [
                "#+ view perspective 128 80 200 60 -100 less",
                "#+ track 0 -80",
                "#+ track 1 40",
            ]
        );
        // What a runtime reads of the lines is the record's view.
        let rules =
            gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.depth.placing, v.placing());
        // A centre is one more word on the view's line (GitHub issue 440).
        let centred = text.replace("eye = -100\n", "eye = -100\ncentre = 120\n");
        let c = from_text(&centred).unwrap();
        assert_eq!(to_text(&c).unwrap(), centred);
        let lines = crate::data::view_lines(&c);
        assert_eq!(lines[0], "#+ view perspective 128 80 200 60 -100 less 120");
        let rules =
            gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert_eq!(rules.depth.placing, c.placing());
        for (from, to, want) in [
            ("focal = 200\n", "", "needs `focal`"),
            ("focal = 200", "focal = 0", "not over 0"),
            ("lane = 1", "lane = 0", "lane 0 is there twice"),
            ("\"less\"", "\"board\"", "oblique view"),
            ("eye = -100", "along = [1, 0]", "takes no `along`"),
        ] {
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains(want), "{want}: {e}");
        }
    }

    /// GitHub issue 326.
    #[test]
    fn a_camera_s_view_reads_its_numbers_from_the_model() {
        let text = "format = \"gp-view 3\"\nname = \"flight\"\nkind = \"camera\"\n\
            vanish = [128, 90]\nfocal = 160\n\n[camera]\nacross = \"x\"\nalong = \"y\"\n\
            height = 48\npitch = -10\n\n[camera.heading]\ncounter = \"heading\"\n\n\
            [[track]]\nlane = 0\nacross = -80\n";
        let v = from_text(text).unwrap();
        assert_eq!(from_text(&to_text(&v).unwrap()).unwrap(), v);
        assert!(to_text(&v).unwrap().starts_with("format = \"gp-view 3\"\n"));
        let lines = crate::data::view_lines(&v);
        assert_eq!(
            lines,
            [
                "#+ view camera 128 90 160 360 field:x field:y 48 counter:heading -10 0",
                "#+ track 0 -80",
            ]
        );
        let rules =
            gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.depth.placing, v.placing());
        for (from, to, want) in [
            ("focal = 160\n", "", "needs `focal`"),
            ("height = 48", "circle = 0", "`circle` is not 1"),
            ("height = 48", "height = 9999999", "out of range"),
            ("focal = 160\n", "focal = 160\neye = 4\n", "takes no `eye`"),
            (
                "height = 48",
                "height = { band = \"y\", step = 8, lanes = [0] }",
                "reads a band",
            ),
            ("\"camera\"", "\"perspective\"", "needs `height`"),
        ] {
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains(want), "{want}: {e}");
        }
    }

    /// GitHub issue 342.
    #[test]
    fn a_radial_view_has_a_ray_for_each_lane() {
        let text = "format = \"gp-view 4\"\nname = \"station\"\nkind = \"radial\"\n\
            origin = [128, 120]\nstart = 12\nalong = [1024, 700]\n\n\
            [[ray]]\nlane = 0\nangle = 0\n\n[[ray]]\nlane = 1\nangle = 61\n";
        let v = from_text(text).unwrap();
        assert_eq!(to_text(&v).unwrap(), text);
        let lines = crate::data::view_lines(&v);
        assert_eq!(
            lines,
            [
                "#+ view radial 128 120 12 1024 700 0 -1024 360",
                "#+ ray 0 0",
                "#+ ray 1 61",
            ]
        );
        let rules =
            gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", lines.join("\n"))).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.depth.placing, v.placing());
        for (from, to, want) in [
            ("origin = [128, 120]\n", "", "needs `origin`"),
            ("lane = 1", "lane = 0", "lane 0 is there twice"),
            ("[1024, 700]", "[1024, 0]", "not over 0"),
            ("start = 12", "circle = 0", "`circle`"),
            ("start = 12", "start = 9999999", "out of range"),
            ("start = 12", "eye = 4", "takes no `eye`"),
            ("\"radial\"", "\"flat\"", "takes no `origin`"),
        ] {
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains(want), "{want}: {e}");
        }
    }

    /// GitHub issue 351.
    #[test]
    fn a_place_is_on_a_lane_or_so_far_across() {
        let p: Place = toml::from_str("across = \"x\"\ndistance = \"y\"\n").unwrap();
        let at = p.at(&|f| Some(if f == "x" { 7 } else { 9 })).unwrap();
        assert_eq!((at.across, at.distance), (Some(7), 9));
        for bad in ["distance = 0\n", "lane = 0\nacross = 0\ndistance = 0\n"] {
            let p: Place = toml::from_str(bad).unwrap();
            assert!(p.at(&|_| None).unwrap_err().contains("one of the two"));
        }
    }

    #[test]
    fn a_band_s_lane_is_read_from_a_coordinate() {
        let p: Place = toml::from_str(
            "lane = { band = \"y\", start = 40, step = 48, lanes = [2, 0] }\ndistance = \"x\"\n",
        )
        .unwrap();
        let lane = |y| {
            p.at(&|f| Some(if f == "y" { y } else { 7 }))
                .map(|a| a.lane)
        };
        assert_eq!([40, 87, 88, 135].map(|y| lane(y).unwrap()), [2, 2, 0, 0]);
        assert!(lane(39).unwrap_err().contains("no band"));
        assert!(lane(136).is_err());
        assert_eq!(
            toml::from_str::<Place>(&toml::to_string(&p).unwrap()).unwrap(),
            p
        );
    }

    #[test]
    fn a_flat_view_puts_a_place_on_its_lanes_line() {
        let v = view();
        let at = |lane, distance, height| At {
            lane,
            distance,
            height,
            ..At::default()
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
                height: 6,
                ..At::default()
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
