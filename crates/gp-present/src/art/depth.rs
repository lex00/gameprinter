//! Depth by place, a transform on a draw and per-line layers (GitHub
//! issue 297): the rules of a theme on the new format, read from art.txt's
//! `#+` lines, and how a frame's draws are put in order by them. One frame
//! builder ([`super::Painter::frame_when`]) feeds every painter, so the
//! page and the Rust painter draw the same order.
//!
//! - `#+ view flat`: the theme is on the new format. Its `#+ room_front`
//!   boxes are not drawn. A `#+ mask_sprite` holds on every screen (GitHub
//!   issue 306).
//! - `#+ lane N OX OY AX AY UX UY more|less`: a lane of the view, back to
//!   front as the lines come: where distance 0 is, one step of distance,
//!   one step of height, and which end is in front.
//! - `#+ view oblique OX OY AX AY CX CY UX UY more|less|board LANE...`: a
//!   view that places what it draws (GitHub issue 310;
//!   [`crate::place::Oblique`]): the front lane's origin in game pixels,
//!   then one step along a lane, one lane deeper and one step up in 1024ths
//!   of a pixel, which of two things on a lane is in front, and the lanes
//!   back to front. A body is moved so that its foot, the middle of the
//!   bottom of the game's own picture, stands on the view's point for its
//!   place, and every draw of it moves with it.
//! - `#+ view perspective VX VY FOCAL HEIGHT EYE more|less [CENTRE]`: a
//!   camera that does not move (GitHub issue 311;
//!   [`crate::place::Perspective`]): the vanishing point in game pixels of
//!   the window, how far off a thing is drawn at its own size, how high the
//!   camera is, where it is along the lanes, which end of them is nearer,
//!   and the number across that is straight ahead for a place that says its
//!   own (GitHub issue 440; 0 when left out). Each body, and each piece on
//!   a lane, is scaled about its foot by its distance.
//! - `#+ view camera VX VY FOCAL CIRCLE ACROSS ALONG HEIGHT HEADING PITCH
//!   ROLL`: a camera that moves and turns (GitHub issue 326;
//!   [`crate::place::Camera`]): the point of the window straight ahead, how
//!   far off a thing is drawn at its own size, how much of a turn's number
//!   is a whole turn, and then where it is and how it is turned, each a
//!   number, `counter:NAME` (a counter of the model) or `field:NAME` (that
//!   field of the first body that has it). One it can't read is 0. A thing
//!   is scaled about its foot by how far ahead it is, and leans with what
//!   the camera sees.
//! - `#+ view radial OX OY START AX AY UX UY CIRCLE`: lanes that come out
//!   from one centre at any angle (GitHub issue 342;
//!   [`crate::place::Radial`]): the centre in game pixels, how many steps
//!   out from it distance 0 is, a step out across the window and down it and
//!   one step up in 1024ths of a pixel, and how much of a lane's angle is a
//!   whole turn. What stands lower on the screen is in front.
//! - `#+ ray LANE ANGLE`: a lane of it: 0 runs straight down the window, a
//!   quarter turn to the right.
//! - `#+ turned BUILD...`: a body that shows one of these pictures is drawn
//!   for a lane straight down and turned with its own, about its foot.
//! - `#+ track LANE ACROSS`: a lane of either camera's, how far across it is.
//! - `#+ board_lane N OX OY AX AY UX UY`: where the game itself puts a
//!   place of lane N, for the view's check alone ([`super::faults`]).
//! - `#+ drawn_over BUILD...`: bodies with no place, on purpose.
//! - `#+ place BUILD LANE DISTANCE HEIGHT`: the place of a body that shows
//!   the build's picture, each a whole number, `x` or `y` (the body's own
//!   place in game pixels), `field:NAME` (another field of the body) or,
//!   for the lane only, `counter:NAME` (the lane whose number a counter
//!   of the model holds; GitHub issue 305) or `band:FROM:START:STEP:N,N...`
//!   (the lane of the band, STEP wide and the first from START, that `x`,
//!   `y` or `field:NAME` falls in; GitHub issue 310). In place of a lane,
//!   `across:N` is how far across a camera's world it is (GitHub issues 326
//!   and 351): N, the distance and the height are then each a number, `x`,
//!   `y`, `field:NAME` or `counter:NAME`, that counter's own number.
//!   BUILD `text:NAME` is a text of the model that stands in the level
//!   ([`super::typeface`]): at its body's place, or its own `at`.
//! - `#+ piece SCREEN NAME ART W H X Y LANE DISTANCE over|under [a b c d
//!   e f]`: a room's piece on the screen picture SCREEN (`-`: every
//!   screen), drawn at X Y of the room, standing on LANE (`-`: behind
//!   every lane) at DISTANCE, in front of an actor at its very place
//!   (`over`) or behind it, with a transform when six numbers follow, and
//!   with a last word `sets=A,B` only on a lift of one of those ROM sets.
//!   A screen with a piece of its own is drawn by its pieces: the board's
//!   screen is not drawn under them (GitHub issue 305).
//! - `#+ piece_turned SCREEN NAME`: that piece, of a line before it, is
//!   turned with its lane as `#+ turned` turns a body, about its place.
//! - `#+ piece_base SCREEN NAME X1 Y1 X2 Y2 TALL`: the line that piece
//!   stands on in a radial view, in game pixels from its own top left, and
//!   how tall it is over it. It is cut where a thing it overlaps stands on
//!   the line's rows (`spans.rs`).
//! - `#+ view_cuts SCREEN...`: those screens keep their cut rules (`#+
//!   room_front`) and are not drawn by place, as a theme with no view. A room not yet in pieces stands beside one that
//!   is (GitHub issue 305).
//! - `#+ plane SCREEN NAME ART W H HEIGHT ALONG ACROSS`: a level plane the
//!   camera of a perspective view sees (GitHub issue 329;
//!   [`crate::place::Plane`]): its picture, `W` by `H` of its own pixels,
//!   how high it is over the ground, and how many steps along and across
//!   the picture covers before it repeats. Behind every lane. With `turn
//!   FROM CIRCLE` after them it is drawn as the camera sees it turned to
//!   the right on the spot (GitHub issue 341): FROM is a number or
//!   `field:NAME`, that field of the first body that has it, and CIRCLE is
//!   how much of it is a whole turn. Under `view camera` a plane takes its
//!   lines from the camera alone, and `turn` is not read.
//! - `#+ faces BUILD FROM CIRCLE` and `#+ angle BUILD DEGREES ART W H DX DY
//!   [flip]`: pictures of a body by the angle it is seen from
//!   ([`super::angles`]).
//! - `#+ line_layer SCREEN NAME ART LANE DISTANCE` and `#+ line_key NAME
//!   ROW SRC SCALE SHIFT`: a picture drawn line by line between its keys
//!   ([`crate::place::lines`]).
//! - `#+ far_layer ...`: a picture that slides with the level's camera at a
//!   rate of its own ([`super::far`]; GitHub issue 338). With no lane it
//!   needs no view.
//! - `#+ sky SCREEN [X Y W H]`: where a level's own picture is sky and clear
//!   ([`super::far`]; GitHub issue 359).
//! - `#+ transform BUILD a b c d e f`: the transform on the art drawn for
//!   the build's picture.
//! - A room's `#+ room_place` lines ([`super::room`]): cells of the room
//!   that stand at a place. The room is drawn again over them in depth
//!   order (GitHub issue 307).
//!
//! `gp theme build` makes these lines from a theme's version 2 records.

use std::borrow::Cow;

use super::angles::AngleRules;
use super::far::{FarRule, SkyRule, Stand};
use super::spans::{self, Line, Stood};
use super::{ART_SUB, ArtDraw, ArtFrame, Of, Src};
use crate::place::{
    self, At, Camera, IDENTITY, Lane, MOST, Nearer, Oblique, Perspective, Placing, Plane, Point,
    Radial, Ray, Thing, World,
};
use crate::{Present, Scene};

/// Where one number of a place comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum From {
    Fixed(i64),
    /// The body's place across, in game pixels.
    X,
    /// The body's place down, in game pixels.
    Y,
    /// Another field of the body in the game's model (`field:NAME`;
    /// GitHub issue 305).
    Field(String),
    /// A counter of the game's model (`counter:NAME`), for a lane only:
    /// the lane of the view whose number it holds.
    Counter(String),
    /// The lane of the band a coordinate falls in (`band:...`), for a lane
    /// only: the first band starts at `start` and each is `step` wide. A
    /// coordinate in none has no lane.
    Band {
        of: Box<From>,
        start: i64,
        step: i64,
        lanes: Vec<i64>,
    },
    /// In place of a lane: so far across a camera's world (`across:...`).
    Across(Box<From>),
    /// A counter's own number, in a place with an `Across`.
    Count(String),
}

/// A body's field this frame: the body's number in the scene and the
/// field's name. None for one it has not got.
pub type Fields<'a> = &'a dyn Fn(usize, &str) -> Option<i64>;

impl From {
    pub(super) fn read(w: &str) -> Result<From, ()> {
        let word = |n: &str| {
            !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        };
        match w {
            "x" => Ok(From::X),
            "y" => Ok(From::Y),
            w if w.starts_with("field:") && word(&w[6..]) => Ok(From::Field(w[6..].to_owned())),
            w if w.starts_with("counter:") && word(&w[8..]) => Ok(From::Counter(w[8..].to_owned())),
            w if w.starts_with("band:") => {
                // The coordinate may hold a colon of its own (`field:row`).
                let v: Vec<&str> = w[5..].rsplitn(4, ':').collect();
                let [lanes, step, start, of] = v[..] else {
                    return Err(());
                };
                let of = From::read(of)?;
                let step = num(step)?;
                if step <= 0 || !matches!(of, From::X | From::Y | From::Field(_)) {
                    return Err(());
                }
                Ok(From::Band {
                    of: Box::new(of),
                    start: num(start)?,
                    step,
                    lanes: lanes.split(',').map(int).collect::<Result<_, _>>()?,
                })
            }
            n => n.parse().map(From::Fixed).map_err(|_| ()),
        }
    }

    /// Reads one number of a place on no lane: a counter there is its own
    /// number, no lane's.
    fn read_free(w: &str) -> Result<From, ()> {
        match From::read(w)? {
            From::Counter(c) => Ok(From::Count(c)),
            From::Band { .. } => Err(()),
            from => Ok(from),
        }
    }

    /// Whether it gives a lane and nothing else.
    fn lane_only(&self) -> bool {
        matches!(self, From::Counter(_) | From::Band { .. })
    }

    /// A number of the look's own that is no body's place: itself, or a
    /// counter's or a field's of the first of `bodies` bodies that has it.
    pub(super) fn number(
        &self,
        bodies: usize,
        counters: super::Holds,
        fields: Fields,
    ) -> Option<i64> {
        match self {
            From::Fixed(n) => Some(*n),
            From::Field(f) => (0..bodies).find_map(|i| fields(i, f)),
            From::Counter(c) | From::Count(c) => counter(c, counters),
            _ => None,
        }
    }

    /// Reads one [`From::number`] takes: a number a view's sums can take, a
    /// counter or a field.
    pub(super) fn read_number(w: &str) -> Result<From, ()> {
        match From::read(w)? {
            From::Fixed(n) if n.abs() > MOST => Err(()),
            f @ (From::Fixed(_) | From::Field(_) | From::Counter(_)) => Ok(f),
            _ => Err(()),
        }
    }

    /// Its value for body `i` at `x`, `y`: a counter's is the lane of
    /// `lanes` it holds the number of. None when it can't be read.
    fn value(
        &self,
        i: usize,
        [x, y]: [i64; 2],
        lanes: &[i64],
        counters: super::Holds,
        fields: Fields,
    ) -> Option<i64> {
        match self {
            From::Fixed(n) => Some(*n),
            From::X => Some(x),
            From::Y => Some(y),
            From::Field(f) => fields(i, f),
            From::Counter(c) => lanes.iter().find(|l| counters(c, "==", **l)).copied(),
            From::Band {
                of,
                start,
                step,
                lanes: by,
            } => {
                let v = of.value(i, [x, y], lanes, counters, fields)?;
                let band = v.saturating_sub(*start).div_euclid(*step);
                by.get(usize::try_from(band).ok()?).copied()
            }
            From::Count(c) => counter(c, counters),
            // It is no lane.
            From::Across(_) => None,
        }
    }

    /// Its value as the first number of a place: a lane, or how far across.
    fn first(&self, value: impl Fn(&From) -> Option<i64>) -> Option<(i64, Option<i64>)> {
        match self {
            From::Across(of) => Some((0, Some(value(of)?))),
            lane => Some((value(lane)?, None)),
        }
    }
}

/// A counter's number, from the tests a runtime answers. None for a counter
/// the model has not got. One past [`COUNTS`] either way is held there.
pub(super) fn counter(name: &str, holds: super::Holds) -> Option<i64> {
    let (mut low, mut over) = (-COUNTS, COUNTS + 1);
    if !holds(name, ">=", low) {
        return holds(name, "<", low).then_some(low);
    }
    while over - low > 1 {
        let mid = low + (over - low) / 2;
        if holds(name, ">=", mid) {
            low = mid;
        } else {
            over = mid;
        }
    }
    Some(low)
}

/// The largest number of a counter a place in the world is read as.
const COUNTS: i64 = 1 << 31;

/// `#+ place`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceRule {
    pub build: String,
    pub lane: From,
    pub distance: From,
    pub height: From,
}

/// `#+ piece`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceRule {
    /// The screen picture it is on. None: every screen.
    pub screen: Option<String>,
    pub name: String,
    pub art: String,
    pub size: [i64; 2],
    pub at: [i64; 2],
    pub lane: Option<i64>,
    pub distance: i64,
    pub over_actors: bool,
    pub transform: Option<[i64; 6]>,
    /// `sets=A,B`: the ROM sets it is drawn on. Empty: every set.
    pub sets: Vec<String>,
    /// `#+ piece_turned`: it is turned with its lane.
    pub turned: bool,
    /// `#+ piece_base`: the line it stands on.
    pub base: Option<Base>,
}

/// `#+ piece_base`: the line a piece stands on, from its own top left, and
/// how tall it is over it, in game pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base {
    pub ends: [[i64; 2]; 2],
    pub tall: i64,
}

/// `#+ line_layer` with its `#+ line_key` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRule {
    pub screen: Option<String>,
    pub name: String,
    pub art: String,
    pub lane: Option<i64>,
    pub distance: i64,
    /// Each `[row, src, scale, shift]`.
    pub keys: Vec<[i64; 4]>,
}

/// `#+ plane`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaneRule {
    pub screen: Option<String>,
    pub name: String,
    pub art: String,
    pub plane: Plane,
    /// `turn FROM CIRCLE`. None: it does not turn.
    pub turn: Option<Turn>,
}

/// How far a plane is turned: a number, and how much of it is a whole turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub from: From,
    pub circle: i64,
}

impl Turn {
    fn read(w: &[&str]) -> Result<Option<Turn>, ()> {
        let [word, from, circle] = w else {
            return if w.is_empty() { Ok(None) } else { Err(()) };
        };
        let (from, circle) = (From::read(from)?, num(circle)?);
        if *word != "turn" || circle <= 0 || !matches!(from, From::Fixed(_) | From::Field(_)) {
            return Err(());
        }
        Ok(Some(Turn { from, circle }))
    }

    /// The turn this frame, in turns. None when no body has the field.
    fn value(&self, bodies: usize, fields: Fields) -> Option<gp_sim::Fx> {
        let v = match &self.from {
            From::Fixed(n) => *n,
            From::Field(f) => (0..bodies).find_map(|i| fields(i, f))?,
            _ => return None,
        };
        Some(turns(v, self.circle))
    }
}

/// `#+ view camera`: where each number of the camera comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraRule {
    /// How much of a heading, a pitch or a roll is a whole turn.
    pub circle: i64,
    /// Across, along, height, heading, pitch and roll.
    pub from: [From; 6],
}

impl CameraRule {
    /// The camera `c` as it is this frame.
    fn now(&self, c: &Camera, bodies: usize, counters: super::Holds, fields: Fields) -> Camera {
        let n = |k: usize| self.from[k].number(bodies, counters, fields).unwrap_or(0);
        let turns = |k: usize| turns(n(k), self.circle);
        Camera {
            at: World {
                across: n(0),
                along: n(1),
                up: n(2),
            },
            heading: turns(3),
            pitch: turns(4),
            roll: turns(5),
            ..c.clone()
        }
    }
}

/// `v` as turns, `circle` of it a whole one.
#[must_use]
pub fn turns(v: i64, circle: i64) -> gp_sim::Fx {
    let part = i128::from(v.rem_euclid(circle)) * i128::from(gp_sim::Fx::ONE.raw());
    gp_sim::Fx::from_raw((part / i128::from(circle)) as i64)
}

/// The rules of a theme on the new format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepthRules {
    /// A `#+ view` was read: the theme is on the new format.
    pub view: bool,
    /// The view, when it places what it draws. None: a flat view, which
    /// sorts and moves nothing. A camera that moves has the numbers of a
    /// frame only in [`DepthRules::now`].
    pub placing: Option<Placing>,
    /// `#+ view camera`: what its numbers are read from.
    pub camera: Option<CameraRule>,
    /// `#+ turned`: pictures of bodies turned with their lane.
    pub turned: Vec<String>,
    /// `#+ faces` and `#+ angle` ([`super::angles`]).
    pub angles: AngleRules,
    /// `#+ board_lane`: where the game itself puts a place.
    pub board: Vec<Lane>,
    /// `#+ drawn_over`: pictures of bodies with no place, on purpose.
    pub over: Vec<String>,
    pub lanes: Vec<Lane>,
    pub places: Vec<PlaceRule>,
    pub pieces: Vec<PieceRule>,
    pub layers: Vec<LayerRule>,
    pub planes: Vec<PlaneRule>,
    /// `#+ far_layer`, back to front.
    pub far: Vec<FarRule>,
    /// `#+ sky`: where the levels' own pictures are clear.
    pub skies: Vec<SkyRule>,
    pub transforms: Vec<(String, [i64; 6])>,
    /// `#+ view_cuts`: the screens that keep their cut rules.
    pub cuts: Vec<String>,
}

fn int(w: &str) -> Result<i64, ()> {
    w.parse().map_err(|_| ())
}

/// A view's number: whole, and no larger than its sums can take.
fn num(w: &str) -> Result<i64, ()> {
    int(w).and_then(|n| if n.abs() <= MOST { Ok(n) } else { Err(()) })
}

/// Which end of a flat lane is in front, as its line says it.
fn nearer_less(w: &str) -> Result<bool, ()> {
    match w {
        "more" => Ok(false),
        "less" => Ok(true),
        _ => Err(()),
    }
}

fn six(w: &[&str]) -> Result<[i64; 6], ()> {
    let v: Vec<i64> = w.iter().map(|x| int(x)).collect::<Result<_, _>>()?;
    v.try_into().map_err(|_| ())
}

/// A transform as a draw keeps it: none for the identity.
fn kept(t: [i64; 6]) -> Option<[i64; 6]> {
    (t != IDENTITY).then_some(t)
}

fn dash<T>(w: &str, read: impl Fn(&str) -> Result<T, ()>) -> Result<Option<T>, ()> {
    if w == "-" {
        Ok(None)
    } else {
        read(w).map(Some)
    }
}

impl DepthRules {
    /// Takes the view out, and leaves the transforms.
    pub(super) fn drop_view(&mut self) {
        self.view = false;
        self.placing = None;
        self.camera = None;
    }

    /// The view that places what it draws, as it is this frame: a camera
    /// that moves is where its counters and fields have it. `bodies` is how
    /// many the scene has.
    #[must_use]
    pub fn now(
        &self,
        bodies: usize,
        counters: super::Holds,
        fields: Fields,
    ) -> Option<Cow<'_, Placing>> {
        Some(match (self.placing.as_ref()?, &self.camera) {
            (Placing::Camera(c), Some(r)) => {
                Cow::Owned(Placing::Camera(r.now(c, bodies, counters, fields)))
            }
            (v, _) => Cow::Borrowed(v),
        })
    }

    /// The screens drawn by their pieces in place of the board's own, by
    /// name: those a piece names, with a view, that keep no cut rules
    /// (GitHub issue 305).
    #[must_use]
    pub fn replaced(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        if !self.view {
            return out;
        }
        for p in &self.pieces {
            if let Some(s) = p.screen.as_deref()
                && !self.cuts.iter().any(|c| c == s)
                && !out.contains(&s)
            {
                out.push(s);
            }
        }
        out
    }

    /// The numbers of the view's lanes.
    #[must_use]
    pub fn lane_numbers(&self) -> Vec<i64> {
        match &self.placing {
            Some(v) => v.lanes(),
            None => self.lanes.iter().map(|l| l.lane).collect(),
        }
    }

    /// Reads a `#+` line's words when it is one of these rules.
    pub(super) fn line(&mut self, w: &[&str]) -> Result<bool, ()> {
        match w {
            ["view", "flat"] => self.view = true,
            [
                "view",
                "oblique",
                ox,
                oy,
                ax,
                ay,
                cx,
                cy,
                ux,
                uy,
                nearer,
                lanes @ ..,
            ] => {
                let lanes: Vec<i64> = lanes.iter().map(|l| int(l)).collect::<Result<_, _>>()?;
                let twice = (1..lanes.len()).any(|i| lanes[..i].contains(&lanes[i]));
                if lanes.is_empty() || twice {
                    return Err(());
                }
                self.placing = Some(Placing::Oblique(Oblique {
                    origin: [num(ox)?, num(oy)?],
                    along: [num(ax)?, num(ay)?],
                    across: [num(cx)?, num(cy)?],
                    up: [num(ux)?, num(uy)?],
                    nearer: match *nearer {
                        "more" => Nearer::More,
                        "less" => Nearer::Less,
                        "board" => Nearer::Board,
                        _ => return Err(()),
                    },
                    lanes,
                }));
                self.view = true;
            }
            [
                "view",
                "perspective",
                vx,
                vy,
                focal,
                height,
                eye,
                nearer,
                centre @ ..,
            ] if centre.len() <= 1 => {
                let focal = num(focal)?;
                if focal <= 0 {
                    return Err(());
                }
                self.placing = Some(Placing::Perspective(Perspective {
                    vanish: [num(vx)?, num(vy)?],
                    focal,
                    height: num(height)?,
                    eye: num(eye)?,
                    less: nearer_less(nearer)?,
                    tracks: Vec::new(),
                    centre: centre.first().map_or(Ok(0), |c| num(c))?,
                }));
                self.view = true;
            }
            ["view", "camera", vx, vy, focal, circle, from @ ..] => {
                let (focal, circle) = (num(focal)?, num(circle)?);
                let from: Vec<From> = from
                    .iter()
                    .map(|w| From::read_number(w))
                    .collect::<Result<_, _>>()?;
                let from: [From; 6] = from.try_into().map_err(|_| ())?;
                if focal <= 0 || circle <= 0 {
                    return Err(());
                }
                let rule = CameraRule { circle, from };
                let c = Camera {
                    vanish: [num(vx)?, num(vy)?],
                    focal,
                    ..Camera::default()
                };
                // The numbers that are the same on every frame.
                let c = rule.now(&c, 0, &|_, _, _| false, &|_, _| None);
                self.placing = Some(Placing::Camera(c));
                self.camera = Some(rule);
                self.view = true;
            }
            ["view", "radial", n @ ..] => {
                let n: Vec<i64> = n.iter().map(|w| num(w)).collect::<Result<_, _>>()?;
                let [ox, oy, start, ax, ay, ux, uy, circle] = n[..] else {
                    return Err(());
                };
                if ax <= 0 || ay <= 0 || circle <= 0 {
                    return Err(());
                }
                self.placing = Some(Placing::Radial(Radial {
                    origin: [ox, oy],
                    start,
                    along: [ax, ay],
                    up: [ux, uy],
                    circle,
                    rays: Vec::new(),
                }));
                self.view = true;
            }
            ["ray", lane, angle] => {
                let Some(Placing::Radial(r)) = &mut self.placing else {
                    return Err(());
                };
                let lane = int(lane)?;
                if r.rays.iter().any(|x| x.lane == lane) {
                    return Err(());
                }
                let angle = turns(num(angle)?, r.circle);
                r.rays.push(Ray { lane, angle });
            }
            ["turned", builds @ ..] if !builds.is_empty() => {
                self.turned.extend(builds.iter().map(|s| (*s).to_owned()));
            }
            ["piece_turned", screen, name] => self.piece(screen, name)?.turned = true,
            ["piece_base", screen, name, x1, y1, x2, y2, tall] => {
                let base = Base {
                    ends: [[num(x1)?, num(y1)?], [num(x2)?, num(y2)?]],
                    tall: num(tall)?,
                };
                if base.tall < 0 {
                    return Err(());
                }
                self.piece(screen, name)?.base = Some(base);
            }
            ["track", lane, across] => {
                let tracks = match &mut self.placing {
                    Some(Placing::Perspective(p)) => &mut p.tracks,
                    Some(Placing::Camera(c)) => &mut c.tracks,
                    _ => return Err(()),
                };
                let lane = int(lane)?;
                if tracks.iter().any(|t| t[0] == lane) {
                    return Err(());
                }
                tracks.push([lane, num(across)?]);
            }
            ["faces", rest @ ..] => self.angles.faces(rest)?,
            ["angle", rest @ ..] => self.angles.angle(rest)?,
            ["board_lane", n, ox, oy, ax, ay, ux, uy] => self.board.push(Lane {
                lane: int(n)?,
                origin: [num(ox)?, num(oy)?],
                along: [num(ax)?, num(ay)?],
                up: [num(ux)?, num(uy)?],
                nearer_less: false,
            }),
            ["drawn_over", builds @ ..] if !builds.is_empty() => {
                self.over.extend(builds.iter().map(|s| (*s).to_owned()));
            }
            ["view_cuts", screens @ ..] if !screens.is_empty() => {
                self.cuts.extend(screens.iter().map(|s| (*s).to_owned()));
            }
            ["lane", n, ox, oy, ax, ay, ux, uy, nearer] => {
                let lane = int(n)?;
                if self.lanes.iter().any(|l| l.lane == lane) {
                    return Err(());
                }
                self.lanes.push(Lane {
                    lane,
                    origin: [int(ox)?, int(oy)?],
                    along: [int(ax)?, int(ay)?],
                    up: [int(ux)?, int(uy)?],
                    nearer_less: nearer_less(nearer)?,
                });
            }
            ["place", build, lane, distance, height] if lane.starts_with("across:") => {
                self.places.push(PlaceRule {
                    build: (*build).to_owned(),
                    lane: From::Across(Box::new(From::read_free(&lane[7..])?)),
                    distance: From::read_free(distance)?,
                    height: From::read_free(height)?,
                });
            }
            ["place", build, lane, distance, height] => {
                let (distance, height) = (From::read(distance)?, From::read(height)?);
                // A counter and a band give a lane only.
                if distance.lane_only() || height.lane_only() {
                    return Err(());
                }
                self.places.push(PlaceRule {
                    build: (*build).to_owned(),
                    lane: From::read(lane)?,
                    distance,
                    height,
                });
            }
            [
                "piece",
                screen,
                name,
                art,
                pw,
                ph,
                x,
                y,
                lane,
                distance,
                tie,
                rest @ ..,
            ] => {
                // A last word `sets=A,B`, then six numbers or none.
                let (rest, sets) = match rest.split_last() {
                    Some((l, r)) if l.starts_with("sets=") => {
                        let v: Vec<String> =
                            l["sets=".len()..].split(',').map(str::to_owned).collect();
                        if v.iter().any(|x| !super::region_name(x)) {
                            return Err(());
                        }
                        (r, v)
                    }
                    _ => (rest, Vec::new()),
                };
                if !rest.is_empty() && rest.len() != 6 {
                    return Err(());
                }
                self.pieces.push(PieceRule {
                    screen: dash(screen, |s| Ok(s.to_owned()))?,
                    name: (*name).to_owned(),
                    art: (*art).to_owned(),
                    size: [int(pw)?, int(ph)?],
                    at: [int(x)?, int(y)?],
                    lane: dash(lane, int)?,
                    distance: int(distance)?,
                    over_actors: match *tie {
                        "over" => true,
                        "under" => false,
                        _ => return Err(()),
                    },
                    transform: if rest.is_empty() {
                        None
                    } else {
                        kept(six(rest)?)
                    },
                    sets,
                    turned: false,
                    base: None,
                });
            }
            ["line_layer", screen, name, art, lane, distance] => self.layers.push(LayerRule {
                screen: dash(screen, |s| Ok(s.to_owned()))?,
                name: (*name).to_owned(),
                art: (*art).to_owned(),
                lane: dash(lane, int)?,
                distance: int(distance)?,
                keys: Vec::new(),
            }),
            [
                "plane",
                screen,
                name,
                art,
                w,
                h,
                height,
                along,
                across,
                turn @ ..,
            ] => {
                let plane = Plane {
                    height: num(height)?,
                    along: num(along)?,
                    across: num(across)?,
                    size: [num(w)?, num(h)?],
                };
                if !plane.sound() {
                    return Err(());
                }
                self.planes.push(PlaneRule {
                    screen: dash(screen, |s| Ok(s.to_owned()))?,
                    name: (*name).to_owned(),
                    art: (*art).to_owned(),
                    plane,
                    turn: Turn::read(turn)?,
                });
            }
            ["far_layer", rest @ ..] => self.far.push(FarRule::read(rest)?),
            ["sky", rest @ ..] => self.skies.push(SkyRule::read(rest)?),
            ["line_key", name, row, src, scale, shift] => {
                // The last layer of that name: one on more screens than one
                // has a line and its keys for each (GitHub issue 380).
                let l = self
                    .layers
                    .iter_mut()
                    .rev()
                    .find(|l| l.name == *name)
                    .ok_or(())?;
                let k = [int(row)?, int(src)?, int(scale)?, int(shift)?];
                if k[2] <= 0 || l.keys.last().is_some_and(|p| p[0] >= k[0]) {
                    return Err(());
                }
                l.keys.push(k);
            }
            ["transform", build, rest @ ..] if rest.len() == 6 => {
                self.transforms.push(((*build).to_owned(), six(rest)?));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The last piece of that name on that screen, as their lines name it.
    fn piece(&mut self, screen: &str, name: &str) -> Result<&mut PieceRule, ()> {
        self.pieces
            .iter_mut()
            .rev()
            .find(|p| p.name == name && p.screen.as_deref().unwrap_or("-") == screen)
            .ok_or(())
    }

    /// The art files the rules draw, in the order given.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.pieces
            .iter()
            .map(|p| p.art.as_str())
            .chain(self.layers.iter().map(|l| l.art.as_str()))
            .chain(self.planes.iter().map(|l| l.art.as_str()))
            .chain(self.far.iter().map(|l| l.art.as_str()))
            .chain(self.angles.files())
    }
}

/// A room's cells that stand at a place, as a frame draws them: the
/// screen's picture, its size in game pixels and the stands its room was
/// built with (GitHub issue 307).
#[derive(Debug, Clone, Copy)]
pub struct Stands<'a> {
    pub level: u32,
    pub size: [i64; 2],
    pub stands: &'a [super::stage::Stand],
}

/// Which screens a piece or a layer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum On {
    Every,
    /// The screen picture of that number; None when the build has no
    /// picture of the name, so never.
    Screen(Option<u32>),
}

impl On {
    pub(super) fn shows(self, level: Option<u32>) -> bool {
        match self {
            On::Every => true,
            On::Screen(p) => p.is_some() && p == level,
        }
    }
}

/// Where a view puts a body this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    /// Its foot on this point of the window.
    At(Point),
    /// Not in front of the view: it is not drawn.
    Hidden,
    /// Its lane is none of the view's: it is drawn where the game has it,
    /// in its turn.
    NoLane,
}

/// A body with a place this frame, under a view that places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Put {
    /// The body whose place it takes: itself, or the one it is a part or
    /// another sprite of.
    pub owner: usize,
    pub at: At,
    /// The owner's foot as the game has it, in the window, in sixteenths:
    /// the middle of the bottom of the game's own picture.
    pub from: [i64; 2],
    pub to: Where,
}

impl Put {
    /// Whether it is drawn by its place, or not drawn for it.
    fn placed(&self) -> bool {
        self.to != Where::NoLane
    }

    /// Moves a draw of the body to where the view puts it. False when the
    /// view does not draw it; one on no lane stays where it is.
    pub(super) fn carry(&self, d: &mut ArtDraw) -> bool {
        match self.to {
            Where::At(to) => moved(d, self.from, to),
            Where::Hidden => return false,
            Where::NoLane => {}
        }
        true
    }
}

/// A burst of particles with a place (GitHub issue 337): the place of the
/// body that started it, on the frame it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Thrown {
    pub at: At,
    /// The body's foot as the game had it, in the window, in sixteenths.
    pub from: [i64; 2],
    pub draws: Vec<ArtDraw>,
}

/// Moves a draw from where the game has it to where the view does: what
/// stands at `from` stands at `to`, and a view that scales scales the draw
/// about that point, over its own transform.
fn moved(d: &mut ArtDraw, from: [i64; 2], to: Point) {
    let (dx, dy) = (to.x - from[0], to.y - from[1]);
    d.x += dx;
    d.y += dy;
    if let Some(c) = &mut d.clip {
        c[0] += dx;
        c[1] += dy;
    }
    // Moved by whole pixels at its own size, it is painted as it was. By a
    // part of one it has a transform, which both painters smooth alike.
    if to.scale == place::ONE && to.turn == 0 && dx % ART_SUB == 0 && dy % ART_SUB == 0 {
        return;
    }
    let s = to.scale;
    let by = |v: i64| place::round(v * s, place::ONE);
    // A box of a colour is drawn as the box it scales to, upright about its
    // middle where the thing is turned.
    if matches!(d.src, Src::Fill(_)) && to.turn != 0 {
        let (w, h) = (by(d.w).max(1), by(d.h).max(1));
        let mid = to.carry([d.x + d.w / 2 - to.x, d.y + d.h / 2 - to.y]);
        [d.x, d.y, d.w, d.h] = [mid[0] - w / 2, mid[1] - h / 2, w, h];
        return;
    }
    if matches!(d.src, Src::Fill(_)) {
        let (x1, y1) = (to.x + by(d.x + d.w - to.x), to.y + by(d.y + d.h - to.y));
        d.x = to.x + by(d.x - to.x);
        d.y = to.y + by(d.y - to.y);
        d.w = (x1 - d.x).max(1);
        d.h = (y1 - d.y).max(1);
        return;
    }
    // From the box's middle to the point, in halves of a sixteenth.
    let arm = [2 * (to.x - d.x) - d.w, 2 * (to.y - d.y) - d.h];
    let t = d.transform.unwrap_or(IDENTITY);
    d.transform = Some(place::carried(t, arm, s, to.turn));
    if let Some(c) = &mut d.clip {
        if to.turn != 0 {
            // The box round the turned one: a clip is upright.
            let (x0, y0) = (c[0] - to.x, c[1] - to.y);
            let (x1, y1) = (x0 + c[2], y0 + c[3]);
            let at = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|p| to.carry(p));
            let ends = |k: usize| {
                let v = at.map(|p| p[k]);
                (
                    v.into_iter().min().unwrap_or(0),
                    v.into_iter().max().unwrap_or(0),
                )
            };
            let ((x0, x1), (y0, y1)) = (ends(0), ends(1));
            *c = [x0, y0, x1 - x0, y1 - y0];
            return;
        }
        let (x1, y1) = (to.x + by(c[0] + c[2] - to.x), to.y + by(c[1] + c[3] - to.y));
        c[0] = to.x + by(c[0] - to.x);
        c[1] = to.y + by(c[1] - to.y);
        c[2] = x1 - c[0];
        c[3] = y1 - c[1];
    }
}

/// What stands at a place and is no piece, as it is sorted.
fn actor(at: At) -> Thing {
    Thing {
        piece: false,
        lane: Some(at.lane),
        across: at.across,
        distance: at.distance,
        height: at.height,
        over_actors: false,
    }
}

/// Where `view` puts what stands at `at`, in the window, with the room's
/// top left at `room` of it.
fn lands(view: &Placing, at: At, room: [i64; 2]) -> Where {
    let corner = if view.on_window() { [0, 0] } else { room };
    match view.point(at) {
        Err(_) => Where::NoLane,
        Ok(None) => Where::Hidden,
        Ok(Some(p)) => Where::At(Point {
            x: p.x + corner[0] * ART_SUB,
            y: p.y + corner[1] * ART_SUB,
            ..p
        }),
    }
}

/// The rules resolved against a build's pictures and the look's files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Depth {
    /// By the build's picture: its place rule.
    places: Vec<Option<[From; 3]>>,
    /// By the build's picture: the transform on its art.
    transforms: Vec<Option<[i64; 6]>>,
    /// Each piece's file and screens, as the rules list them.
    pieces: Vec<(u32, On)>,
    layers: Vec<(u32, On)>,
    planes: Vec<(u32, On)>,
    pub(super) far: Vec<(u32, On)>,
    /// By the build's picture: its pictures by angle.
    pub(super) angles: Vec<Option<super::angles::AnglesAt>>,
    /// `#+ view_cuts`: the screens that keep their cut rules, by picture.
    cuts: Vec<u32>,
    /// A `#+ view` was read.
    view: bool,
    /// The view places what it draws.
    placing: bool,
    /// `#+ drawn_over`, by picture.
    over: Vec<u32>,
    /// `#+ turned`, by picture.
    turned: Vec<u32>,
}

/// A frame's scene as a view reads it: the bodies' own pictures' sizes,
/// the window's offset, the counters and the bodies' fields.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub scene: &'a Scene,
    /// A picture's size in game pixels.
    pub size: &'a dyn Fn(u32) -> [i64; 2],
    /// The room's top left from the window's.
    pub room: [i64; 2],
    pub counters: super::Holds<'a>,
    pub fields: Fields<'a>,
    /// The painter's clock, which a far layer that drifts moves by.
    pub clock: u64,
}

impl Depth {
    /// Resolves `rules`: `pic` gives a build's picture by its name, `file`
    /// an art file's number.
    pub(super) fn new(
        rules: &DepthRules,
        p: &Present,
        pic: &dyn Fn(&str) -> Option<u32>,
        file: &dyn Fn(&str) -> u32,
    ) -> Self {
        let n = p.pictures.len();
        let mut places = vec![None; n];
        for r in &rules.places {
            if let Some(i) = pic(&r.build) {
                places[i as usize] = Some([r.lane.clone(), r.distance.clone(), r.height.clone()]);
            }
        }
        let mut transforms = vec![None; n];
        for (b, t) in &rules.transforms {
            if let Some(i) = pic(b) {
                transforms[i as usize] = kept(*t);
            }
        }
        let on = |s: &Option<String>| match s {
            None => On::Every,
            Some(name) => On::Screen(pic(name)),
        };
        Depth {
            places,
            transforms,
            pieces: rules
                .pieces
                .iter()
                .map(|x| (file(&x.art), on(&x.screen)))
                .collect(),
            layers: rules
                .layers
                .iter()
                .map(|x| (file(&x.art), on(&x.screen)))
                .collect(),
            planes: rules
                .planes
                .iter()
                .map(|x| (file(&x.art), on(&x.screen)))
                .collect(),
            far: rules
                .far
                .iter()
                .map(|x| (file(&x.art), on(&x.screen)))
                .collect(),
            angles: rules.angles.resolve(n, pic, file),
            cuts: rules.cuts.iter().filter_map(|s| pic(s)).collect(),
            view: rules.view,
            placing: rules.placing.is_some(),
            over: rules.over.iter().filter_map(|s| pic(s)).collect(),
            turned: rules.turned.iter().filter_map(|s| pic(s)).collect(),
        }
    }

    /// Takes the view out, and leaves the transforms.
    pub(super) fn drop_view(&mut self) {
        self.view = false;
        self.placing = false;
    }

    /// Whether the screen `level` is drawn by place: the theme has a view
    /// and `#+ view_cuts` does not name the screen.
    #[must_use]
    pub fn by_place(&self, level: Option<u32>) -> bool {
        self.view && !level.is_some_and(|l| self.cuts.contains(&l))
    }

    /// Whether the screen `level` is drawn by its pieces alone: it is drawn
    /// by place and a piece names it, or the view places what it draws. The
    /// board's own screen is then not drawn under them (GitHub issue 305).
    #[must_use]
    pub fn replaces(&self, level: Option<u32>) -> bool {
        self.places(level)
            || self.by_place(level)
                && level.is_some()
                && self
                    .pieces
                    .iter()
                    .any(|(_, on)| matches!(on, On::Screen(Some(p)) if Some(*p) == level))
    }

    /// Whether the screen `level` is drawn by a view that places what it
    /// draws: the board's own screen, the level's changed cells and the
    /// masks are laid out for the board, and none of them is drawn.
    #[must_use]
    pub fn places(&self, level: Option<u32>) -> bool {
        self.placing && self.by_place(level)
    }

    /// The place rule of the build's picture `pic`: its lane, distance and
    /// height.
    pub(super) fn place_of(&self, pic: usize) -> Option<&[From; 3]> {
        self.places.get(pic)?.as_ref()
    }

    /// Whether a body showing `pic` has no place on purpose
    /// (`#+ drawn_over`).
    #[must_use]
    pub fn drawn_over(&self, pic: u32) -> bool {
        self.over.contains(&pic)
    }

    /// By body: where the view puts it this frame. None for one with no
    /// place it can read, and on a screen no placing view draws. Another
    /// sprite of a body ([`Scene::owner`]) takes that body's place, and a
    /// part of a figure ([`Scene::figure`]) with no place of its own that
    /// of the first body of the figure that has one.
    #[must_use]
    pub fn puts(&self, rules: &DepthRules, f: &Seen) -> Vec<Option<Put>> {
        let s = f.scene;
        let n = s.bodies.len();
        let Some(view) = rules
            .now(n, f.counters, f.fields)
            .filter(|_| self.places(s.level))
        else {
            return vec![None; n];
        };
        let view = &*view;
        let own = |i: usize| -> Option<Put> {
            let (at, foot) = self.stands(rules, f, i)?;
            Some(Put {
                owner: i,
                at,
                from: [0, 1].map(|k| foot[k] + f.room[k] * ART_SUB),
                to: match lands(view, at, f.room) {
                    Where::At(p) if s.bodies[i].is_some_and(|b| self.turned.contains(&b.pic)) => {
                        Where::At(Point {
                            turn: p.turn + view.lane_turn(at.lane),
                            ..p
                        })
                    }
                    to => to,
                },
            })
        };
        let first: Vec<Option<Put>> = (0..n)
            .map(|i| (s.owner_of(i) == i).then(|| own(i)).flatten())
            .collect();
        (0..n)
            .map(|i| {
                s.bodies[i]?;
                let o = s.owner_of(i);
                first.get(o).copied().flatten().or_else(|| {
                    let figure = s.figure_of(o);
                    (0..n)
                        .find(|&j| first[j].is_some() && s.figure_of(j) == figure)
                        .and_then(|j| first[j])
                })
            })
            .collect()
    }

    /// Body `i`'s own place this frame, by its picture's rule, and its foot
    /// as the game has it, in sixteenths of a pixel of the room: the middle
    /// of the bottom of the game's picture. None with no place it can read.
    /// A flat view reads no height, so one it can't read is 0 there.
    pub(super) fn stands(&self, rules: &DepthRules, f: &Seen, i: usize) -> Option<(At, [i64; 2])> {
        let b = f.scene.bodies.get(i).copied().flatten()?;
        let [lane, distance, height] = self.places.get(b.pic as usize)?.as_ref()?;
        let view = rules.placing.as_ref();
        let lanes = view.map_or_else(|| rules.lane_numbers(), Placing::lanes);
        let v = |from: &From| from.value(i, [b.x, b.y], &lanes, f.counters, f.fields);
        let (lane, across) = lane.first(v)?;
        // A flat view has lanes alone.
        if across.is_some() && view.is_none() {
            return None;
        }
        let at = At {
            lane,
            across,
            distance: v(distance)?,
            height: match (v(height), view) {
                (None, None) => 0,
                (h, _) => h?,
            },
        };
        let [w, h] = (f.size)(b.pic);
        // An oblique view's points are whole pixels, so the foot is too:
        // of an odd width, the pixel left of the middle.
        let half = if view.is_some_and(Placing::on_window) {
            w * ART_SUB / 2
        } else {
            w / 2 * ART_SUB
        };
        Some((at, [b.x * ART_SUB + half, (b.y + h) * ART_SUB]))
    }

    /// Where a `#+ place text:NAME` line puts a text of the model that
    /// stands in the level: the point of the window its own place is at.
    /// None for a text with no such line, or one whose place it can't read;
    /// `Some(None)` for one not in front of the view.
    pub(super) fn text_point(
        &self,
        rules: &DepthRules,
        f: &Seen,
        name: &str,
        said: &crate::words::Said,
    ) -> Option<Option<Point>> {
        use crate::words::On;
        let view = rules
            .now(f.scene.bodies.len(), f.counters, f.fields)
            .filter(|_| self.places(f.scene.level))?;
        let name = super::typeface::place_name(name);
        let r = rules.places.iter().rev().find(|r| r.build == name)?;
        let (i, own) = match said.on {
            On::Body(i, own) => (i, own),
            _ => (usize::MAX, said.at),
        };
        let lanes = view.lanes();
        let v = |from: &From| from.value(i, own, &lanes, f.counters, f.fields);
        let (lane, across) = r.lane.first(v)?;
        let at = At {
            lane,
            across,
            distance: v(&r.distance)?,
            height: v(&r.height)?,
        };
        let corner = if view.on_window() { [0, 0] } else { f.room };
        view.point(at).ok().map(|p| {
            p.map(|p| Point {
                x: p.x + corner[0] * ART_SUB,
                y: p.y + corner[1] * ART_SUB,
                ..p
            })
        })
    }

    /// The art files of the pieces on the screen `level`, when it is drawn
    /// by place, in the order of their lines.
    #[must_use]
    pub fn piece_files(&self, level: Option<u32>) -> Vec<u32> {
        if !self.by_place(level) {
            return Vec::new();
        }
        self.pieces
            .iter()
            .filter(|(_, on)| on.shows(level))
            .map(|(f, _)| *f)
            .collect()
    }

    /// Puts a frame's draws in order by place. `mark` is where the bodies
    /// that are not behind the level start in `out.draws`; the window's
    /// top left is at `(-ox, -oy)` of the room.
    ///
    /// Every art draw of a body whose picture has a transform gets it.
    /// With a view, each piece and layer of the screen and each body
    /// whose picture has a place are sorted back to front
    /// ([`place::order`]) and drawn from `mark`; a body with no place
    /// keeps its turn after them. The room's cells that stand at a place
    /// (`stands`) are sorted with them, each the room drawn again cut to
    /// its boxes; one that hides the bodies with no place has them drawn
    /// just before it (GitHub issue 307).
    ///
    /// A view that places moves the draws of each body with a place
    /// ([`Depth::puts`]), those behind the level too, and its pieces; the
    /// room's cells are not drawn.
    ///
    /// The bursts with a place (`thrown`) are sorted with the bodies, each
    /// in front of what stands at its very place, and a view that places
    /// moves and scales them as it does the body that started each.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply(
        &self,
        rules: &DepthRules,
        f: &Seen,
        mark: usize,
        set: Option<&str>,
        stands: Option<Stands>,
        thrown: Vec<Thrown>,
        out: &mut ArtFrame,
    ) {
        let Seen {
            scene: s,
            room: [ox, oy],
            counters,
            fields,
            ..
        } = *f;
        let pic_of = |i: usize| s.bodies.get(i).copied().flatten();
        for d in &mut out.draws {
            if let (Of::Body(i), Src::Art(_)) = (d.of, d.src)
                && let Some(b) = pic_of(i)
                && let Some(Some(t)) = self.transforms.get(b.pic as usize)
                // One of its own (a behaviour's frame) stays.
                && d.transform.is_none()
            {
                d.transform = Some(*t);
            }
        }
        if !self.by_place(s.level) {
            return;
        }
        let u = ART_SUB;
        let now = rules.now(s.bodies.len(), counters, fields);
        let view = now.as_deref();
        let mut things: Vec<Thing> = Vec::new();
        let mut groups: Vec<Vec<ArtDraw>> = Vec::new();
        // The lines the pieces stand on, by the thing's number.
        let mut lines: Vec<(usize, Line)> = Vec::new();
        for (r, &(file, on)) in rules.pieces.iter().zip(&self.pieces) {
            if !on.shows(s.level)
                || !(r.sets.is_empty() || set.is_some_and(|x| r.sets.iter().any(|y| y == x)))
            {
                continue;
            }
            let mut d = ArtDraw::new(
                Src::Art(file),
                (r.at[0] + ox) * u,
                (r.at[1] + oy) * u,
                r.size[0] * u,
                r.size[1] * u,
            );
            d.transform = r.transform;
            // Under a view that places, a piece on a lane stands on the
            // view's point, its `X Y` from there. One on a lane the view
            // has not got is not drawn: it has no other place.
            if let (Some(v), Some(lane)) = (view, r.lane) {
                let at = At {
                    lane,
                    across: None,
                    distance: r.distance,
                    height: 0,
                };
                let Ok(Some(mut p)) = v.point(at) else {
                    continue;
                };
                if r.turned {
                    p.turn += v.lane_turn(lane);
                }
                let room = [ox * u, oy * u];
                let to = if v.on_window() {
                    p
                } else {
                    Point {
                        x: p.x + room[0],
                        y: p.y + room[1],
                        ..p
                    }
                };
                moved(&mut d, room, to);
                if let Some(b) = &r.base {
                    let on = |p: [i64; 2]| to.carry([0, 1].map(|k| (r.at[k] + p[k]) * u));
                    let line = Line {
                        ends: b.ends.map(on),
                        tall: b.tall * u,
                    };
                    lines.push((things.len(), line));
                }
            }
            things.push(Thing {
                piece: true,
                across: None,
                lane: r.lane,
                distance: r.distance,
                height: 0,
                over_actors: r.over_actors,
            });
            groups.push(vec![d]);
        }
        // The planes a camera sees (GitHub issue 329), behind every lane:
        // their lines are the camera's, on its window.
        for (r, &(file, on)) in rules.planes.iter().zip(&self.planes) {
            if !on.shows(s.level) {
                continue;
            }
            let size = out.size.map(i64::from);
            let back = Thing {
                piece: true,
                ..Thing::default()
            };
            let c = match view {
                Some(Placing::Perspective(c)) => c,
                // One that turns gives a plane its lines whole (GitHub issue
                // 326).
                Some(Placing::Camera(c)) => {
                    if let Some(seen) = c.plane(&r.plane, size) {
                        let [x, y, w, h] = seen.cover.map(|v| v * u);
                        let mut d = ArtDraw::new(Src::Art(file), x, y, w, h);
                        d.slants = seen.lines;
                        d.transform = seen.transform;
                        things.push(back);
                        groups.push(vec![d]);
                    }
                    continue;
                }
                _ => break,
            };
            let (mut lines, mut slants) = (Vec::new(), Vec::new());
            match &r.turn {
                None => lines = c.plane(&r.plane, size),
                // One it can't read this frame is not turned.
                Some(t) => {
                    let turn = t.value(s.bodies.len(), fields).unwrap_or(gp_sim::Fx::ZERO);
                    slants = c.turned(&r.plane, turn, size);
                }
            }
            let rows = || {
                lines
                    .iter()
                    .map(|l| l[0])
                    .chain(slants.iter().map(|l| l[0]))
            };
            let (Some(first), Some(last)) = (rows().next(), rows().next_back()) else {
                continue;
            };
            let mut d = ArtDraw::new(
                Src::Art(file),
                0,
                first * u,
                size[0] * u,
                (last - first + 1) * u,
            );
            d.lines = lines;
            d.slants = slants;
            things.push(back);
            groups.push(vec![d]);
        }
        for (r, &(file, on)) in rules.layers.iter().zip(&self.layers) {
            let rows = place::lines(&r.keys);
            let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
                continue;
            };
            if !on.shows(s.level) {
                continue;
            }
            // Its box: the window's width, its first row to its last.
            let mut d = ArtDraw::new(
                Src::Art(file),
                0,
                (first[0] + oy) * u,
                i64::from(out.size[0]) * u,
                (last[0] - first[0] + 1) * u,
            );
            d.lines = rows.iter().map(|l| [l[0] + oy, l[1], l[2], l[3]]).collect();
            things.push(Thing {
                piece: true,
                across: None,
                lane: r.lane,
                distance: r.distance,
                height: 0,
                over_actors: false,
            });
            groups.push(vec![d]);
        }
        let far_win = super::far::Window {
            room: f.room,
            size: out.size,
            clock: f.clock,
        };
        // The far layers at a camera's horizon, over its planes.
        for (_, draws) in self.far_on_planes(rules, view, s.level, far_win) {
            things.push(Thing {
                piece: true,
                ..Thing::default()
            });
            groups.push(draws);
        }
        // The far layers on a lane (GitHub issue 338).
        let on_lane = |s: Stand| matches!(s, Stand::Lane { .. });
        for (stand, draws) in self.far(rules, view, s.level, far_win, on_lane) {
            let Stand::Lane { lane, distance } = stand else {
                continue;
            };
            things.push(Thing {
                piece: true,
                across: None,
                lane: Some(lane),
                distance,
                height: 0,
                over_actors: false,
            });
            groups.push(draws);
        }
        // The room's cells that stand at a place: the room again, cut to
        // each of their boxes.
        let mut unplaced: Vec<bool> = vec![false; groups.len()];
        if let Some(st) = stands.filter(|_| view.is_none()) {
            let [lw, lh] = st.size;
            for t in st.stands {
                let draws = t
                    .boxes
                    .iter()
                    .map(|&[x, y, w, h]| {
                        let mut d =
                            ArtDraw::new(Src::Stage(st.level), ox * u, oy * u, lw * u, lh * u);
                        d.clip = Some([(ox + x) * u, (oy + y) * u, w * u, h * u]);
                        d
                    })
                    .collect();
                things.push(Thing {
                    piece: true,
                    across: None,
                    lane: Some(t.lane),
                    distance: t.distance,
                    height: 0,
                    over_actors: t.over_actors,
                });
                groups.push(draws);
                unplaced.push(t.unplaced);
            }
        }
        if let Some(v) = view {
            let puts = self.puts(rules, f);
            let mut of_owner: Vec<(usize, usize)> = Vec::new();
            let mut keep = Vec::new();
            for (n, mut d) in std::mem::take(&mut out.draws).into_iter().enumerate() {
                let put =
                    d.by.and_then(|i| puts.get(i).copied().flatten())
                        .filter(Put::placed);
                let Some(put) = put else {
                    // In its turn: before the level, or after every thing
                    // with a place.
                    if n < mark {
                        keep.push(d);
                    } else {
                        out.draws.push(d);
                    }
                    continue;
                };
                if !put.carry(&mut d) {
                    continue;
                }
                if let Some(&(_, g)) = of_owner.iter().find(|(o, _)| *o == put.owner) {
                    groups[g].push(d);
                    continue;
                }
                of_owner.push((put.owner, groups.len()));
                things.push(actor(put.at));
                groups.push(vec![d]);
            }
            for mut t in thrown {
                match lands(v, t.at, f.room) {
                    Where::At(to) => t.draws.iter_mut().for_each(|d| moved(d, t.from, to)),
                    Where::Hidden => continue,
                    Where::NoLane => {
                        out.draws.append(&mut t.draws);
                        continue;
                    }
                }
                things.push(actor(t.at));
                groups.push(t.draws);
            }
            let rest = std::mem::replace(&mut out.draws, keep);
            if let Placing::Radial(r) = v {
                let mut lines = lines.into_iter().peekable();
                let stood = things
                    .into_iter()
                    .zip(groups)
                    .enumerate()
                    .map(|(i, (thing, draws))| Stood {
                        thing,
                        draws,
                        line: lines.next_if(|l| l.0 == i).map(|l| l.1),
                    })
                    .collect();
                out.draws.extend(spans::sort(r, f.room, stood));
                out.draws.extend(rest);
                return;
            }
            let by = v
                .order(&things)
                .unwrap_or_else(|_| (0..things.len()).collect());
            for i in by {
                out.draws.append(&mut groups[i]);
            }
            out.draws.extend(rest);
            return;
        }
        let lanes = rules.lane_numbers();
        // The bodies with a place, each with every draw that is its own.
        let mut rest: Vec<ArtDraw> = Vec::new();
        let mut of_body: Vec<(usize, usize)> = Vec::new();
        for d in out.draws.split_off(mark.min(out.draws.len())) {
            let placed = match d.of {
                Of::Body(i) => pic_of(i).and_then(|b| {
                    let [lane, distance, _] = self.places.get(b.pic as usize)?.as_ref()?;
                    let v = |f: &From| f.value(i, [b.x, b.y], &lanes, counters, fields);
                    // A place it can't read this frame: drawn in its turn.
                    Some((i, v(lane)?, v(distance)?))
                }),
                _ => None,
            };
            let Some((i, lane, distance)) = placed else {
                rest.push(d);
                continue;
            };
            if let Some(&(_, g)) = of_body.iter().find(|(j, _)| *j == i) {
                groups[g].push(d);
                continue;
            }
            of_body.push((i, groups.len()));
            things.push(Thing {
                piece: false,
                across: None,
                lane: Some(lane),
                distance,
                height: 0,
                over_actors: false,
            });
            groups.push(vec![d]);
        }
        for t in thrown {
            things.push(actor(t.at));
            groups.push(t.draws);
        }
        // A place on a lane the view has not got sorts nothing: the frame
        // is drawn in the order it came, and `gp theme look check` names
        // the lane.
        let by =
            place::order(&rules.lanes, &things).unwrap_or_else(|_| (0..things.len()).collect());
        let mut groups: Vec<Option<Vec<ArtDraw>>> = groups.into_iter().map(Some).collect();
        let mut rest = Some(rest);
        for i in by {
            // The bodies with no place, before the first stand that hides
            // them.
            if unplaced.get(i).copied().unwrap_or(false) {
                out.draws.extend(rest.take().unwrap_or_default());
            }
            out.draws.extend(groups[i].take().unwrap_or_default());
        }
        out.draws.extend(rest.unwrap_or_default());
    }
}
