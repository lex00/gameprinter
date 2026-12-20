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
//! - `#+ place BUILD LANE DISTANCE HEIGHT`: the place of a body that shows
//!   the build's picture, each a whole number, `x` or `y` (the body's own
//!   place in game pixels), `field:NAME` (another field of the body) or,
//!   for the lane only, `counter:NAME` (the lane whose number a counter
//!   of the model holds; GitHub issue 305).
//! - `#+ piece SCREEN NAME ART W H X Y LANE DISTANCE over|under [a b c d
//!   e f]`: a room's piece on the screen picture SCREEN (`-`: every
//!   screen), drawn at X Y of the room, standing on LANE (`-`: behind
//!   every lane) at DISTANCE, in front of an actor at its very place
//!   (`over`) or behind it, with a transform when six numbers follow, and
//!   with a last word `sets=A,B` only on a lift of one of those ROM sets.
//!   A screen with a piece of its own is drawn by its pieces: the board's
//!   screen is not drawn under them (GitHub issue 305).
//! - `#+ view_cuts SCREEN...`: those screens keep their cut rules (`#+
//!   room_front`) and are not drawn by place, as a theme with no view. A room not yet in pieces stands beside one that
//!   is (GitHub issue 305).
//! - `#+ line_layer SCREEN NAME ART LANE DISTANCE` and `#+ line_key NAME
//!   ROW SRC SCALE SHIFT`: a picture drawn line by line between its keys
//!   ([`crate::place::lines`]).
//! - `#+ transform BUILD a b c d e f`: the transform on the art drawn for
//!   the build's picture.
//! - A room's `#+ room_place` lines ([`super::room`]): cells of the room
//!   that stand at a place. The room is drawn again over them in depth
//!   order (GitHub issue 307).
//!
//! `gp theme build` makes these lines from a theme's version 2 records.

use super::{ART_SUB, ArtDraw, ArtFrame, Of, Src};
use crate::place::{self, IDENTITY, Lane, Thing};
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
}

/// A body's field this frame: the body's number in the scene and the
/// field's name. None for one it has not got.
pub type Fields<'a> = &'a dyn Fn(usize, &str) -> Option<i64>;

impl From {
    fn read(w: &str) -> Result<From, ()> {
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
            n => n.parse().map(From::Fixed).map_err(|_| ()),
        }
    }

    /// Its value for body `i` at `x`, `y`: a counter's is the lane of
    /// `lanes` it holds the number of. None when it can't be read.
    fn value(
        &self,
        i: usize,
        [x, y]: [i64; 2],
        lanes: &[Lane],
        counters: super::Holds,
        fields: Fields,
    ) -> Option<i64> {
        match self {
            From::Fixed(n) => Some(*n),
            From::X => Some(x),
            From::Y => Some(y),
            From::Field(f) => fields(i, f),
            From::Counter(c) => lanes
                .iter()
                .find(|l| counters(c, "==", l.lane))
                .map(|l| l.lane),
        }
    }
}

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

/// The rules of a theme on the new format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepthRules {
    /// `#+ view flat` was read: the theme is on the new format.
    pub view: bool,
    pub lanes: Vec<Lane>,
    pub places: Vec<PlaceRule>,
    pub pieces: Vec<PieceRule>,
    pub layers: Vec<LayerRule>,
    pub transforms: Vec<(String, [i64; 6])>,
    /// `#+ view_cuts`: the screens that keep their cut rules.
    pub cuts: Vec<String>,
}

fn int(w: &str) -> Result<i64, ()> {
    w.parse().map_err(|_| ())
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

    /// Reads a `#+` line's words when it is one of these rules.
    pub(super) fn line(&mut self, w: &[&str]) -> Result<bool, ()> {
        match w {
            ["view", "flat"] => self.view = true,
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
                    nearer_less: match *nearer {
                        "more" => false,
                        "less" => true,
                        _ => return Err(()),
                    },
                });
            }
            ["place", build, lane, distance, height] => {
                let (distance, height) = (From::read(distance)?, From::read(height)?);
                // A counter gives a lane only.
                if matches!(distance, From::Counter(_)) || matches!(height, From::Counter(_)) {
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
            ["line_key", name, row, src, scale, shift] => {
                let l = self.layers.iter_mut().find(|l| l.name == *name).ok_or(())?;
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

    /// The art files the rules draw, in the order given.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.pieces
            .iter()
            .map(|p| p.art.as_str())
            .chain(self.layers.iter().map(|l| l.art.as_str()))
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
enum On {
    Every,
    /// The screen picture of that number; None when the build has no
    /// picture of the name, so never.
    Screen(Option<u32>),
}

impl On {
    fn shows(self, level: Option<u32>) -> bool {
        match self {
            On::Every => true,
            On::Screen(p) => p.is_some() && p == level,
        }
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
    /// `#+ view_cuts`: the screens that keep their cut rules, by picture.
    cuts: Vec<u32>,
    /// `#+ view flat` was read.
    view: bool,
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
            cuts: rules.cuts.iter().filter_map(|s| pic(s)).collect(),
            view: rules.view,
        }
    }

    /// Whether the screen `level` is drawn by place: the theme has a view
    /// and `#+ view_cuts` does not name the screen.
    #[must_use]
    pub fn by_place(&self, level: Option<u32>) -> bool {
        self.view && !level.is_some_and(|l| self.cuts.contains(&l))
    }

    /// Whether the screen `level` is drawn by its pieces alone: it is drawn
    /// by place and a piece names it. The board's own screen is then not
    /// drawn under them (GitHub issue 305).
    #[must_use]
    pub fn replaces(&self, level: Option<u32>) -> bool {
        self.by_place(level)
            && level.is_some()
            && self
                .pieces
                .iter()
                .any(|(_, on)| matches!(on, On::Screen(Some(p)) if Some(*p) == level))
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
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply(
        &self,
        rules: &DepthRules,
        s: &Scene,
        [ox, oy]: [i64; 2],
        mark: usize,
        set: Option<&str>,
        stands: Option<Stands>,
        out: &mut ArtFrame,
        counters: super::Holds,
        fields: Fields,
    ) {
        let pic_of = |i: usize| s.bodies.get(i).copied().flatten();
        for d in &mut out.draws {
            if let (Of::Body(i), Src::Art(_)) = (d.of, d.src)
                && let Some(b) = pic_of(i)
                && let Some(Some(t)) = self.transforms.get(b.pic as usize)
            {
                d.transform = Some(*t);
            }
        }
        if !self.by_place(s.level) {
            return;
        }
        let u = ART_SUB;
        let mut things: Vec<Thing> = Vec::new();
        let mut groups: Vec<Vec<ArtDraw>> = Vec::new();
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
            things.push(Thing {
                piece: true,
                lane: r.lane,
                distance: r.distance,
                over_actors: r.over_actors,
            });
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
                lane: r.lane,
                distance: r.distance,
                over_actors: false,
            });
            groups.push(vec![d]);
        }
        // The room's cells that stand at a place: the room again, cut to
        // each of their boxes.
        let mut unplaced: Vec<bool> = vec![false; groups.len()];
        if let Some(st) = stands {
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
                    lane: Some(t.lane),
                    distance: t.distance,
                    over_actors: t.over_actors,
                });
                groups.push(draws);
                unplaced.push(t.unplaced);
            }
        }
        // The bodies with a place, each with every draw that is its own.
        let mut rest: Vec<ArtDraw> = Vec::new();
        let mut of_body: Vec<(usize, usize)> = Vec::new();
        for d in out.draws.split_off(mark.min(out.draws.len())) {
            let placed = match d.of {
                Of::Body(i) => pic_of(i).and_then(|b| {
                    let [lane, distance, _] = self.places.get(b.pic as usize)?.as_ref()?;
                    let v = |f: &From| f.value(i, [b.x, b.y], &rules.lanes, counters, fields);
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
                lane: Some(lane),
                distance,
                over_actors: false,
            });
            groups.push(vec![d]);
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
