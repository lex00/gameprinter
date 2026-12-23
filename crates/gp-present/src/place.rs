//! Places in the game's terms, as a runtime draws by them (GitHub issues
//! 296 and 297): a thing is on a lane, a distance along it and a height
//! over it; a flat view puts it on the screen; and things are drawn back
//! to front by their places. A theme's records (gp-theme-records' `place`)
//! hold the same numbers and sort through [`order`], so the record and
//! the painter can't disagree.
//!
//! A flat view sorts and moves nothing. A [`Placing`] view also says where
//! each thing is drawn (GitHub issue 310): [`Placing::point`] is the point
//! of the screen a place's foot stands on, and [`Placing::back`] is the
//! place on the ground under a point of the screen. [`Placing::meet`] does
//! it for one lane, with either number of the place left to find: what a
//! press is read by ([`crate::art::ground`], GitHub issue 330).
//!
//! A camera that moves and turns ([`Camera`], GitHub issue 326) places a
//! thing by its place in the world, whose first number is how far across it
//! is and no lane.
//!
//! Lanes that come out from a centre at any angle are a [`Radial`] view
//! (GitHub issue 342). It sorts by the foot's row on the screen.

mod camera;
mod radial;

pub use camera::{Camera, Seen, World, bearing, nearest_angle};
pub use radial::{Radial, Ray};

/// A place in the game's terms on one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct At {
    pub lane: i64,
    /// In place of the lane: how far across it is, a number of its own
    /// (GitHub issue 351). A camera's view alone has such a place.
    pub across: Option<i64>,
    pub distance: i64,
    pub height: i64,
}

/// A lane of a flat view: a line on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lane {
    /// Its number, which a place names.
    pub lane: i64,
    /// Where distance 0 and height 0 is, in game pixels.
    pub origin: [i64; 2],
    /// One step of distance, in game pixels.
    pub along: [i64; 2],
    /// One step of height, in game pixels.
    pub up: [i64; 2],
    /// Whether the smaller distance is in front (else the larger).
    pub nearer_less: bool,
}

/// One thing of a frame that [`order`] sorts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Thing {
    /// Whether it is a room's piece (else an actor).
    pub piece: bool,
    /// Its lane. None: behind every lane (a back wall).
    pub lane: Option<i64>,
    /// In place of the lane: how far across it is ([`At::across`]).
    pub across: Option<i64>,
    pub distance: i64,
    /// How high it stands: a perspective view alone reads it.
    pub height: i64,
    /// A piece only: whether an actor at its very place is behind it.
    pub over_actors: bool,
}

/// One part in this many of a transform's first four numbers and of a
/// line's scale.
pub const ONE: i64 = 1024;

/// The transform that changes nothing: `[a, b, c, d, e, f]`, a point
/// `(x, y)` from the middle of a draw's box going to `(a x + c y + e,
/// b x + d y + f)`; `a` to `d` in [`ONE`]ths, `e` and `f` in sixteenths of
/// a game pixel.
pub const IDENTITY: [i64; 6] = [ONE, 0, 0, ONE, 0, 0];

/// A lane by its number, with its rank from the back.
fn lane(lanes: &[Lane], n: i64) -> Result<(usize, &Lane), String> {
    lanes
        .iter()
        .enumerate()
        .find(|(_, l)| l.lane == n)
        .ok_or_else(|| format!("the view has no lane {n}"))
}

/// At one place: pieces actors stand in front of, then actors, then pieces
/// that cover them.
pub(crate) fn tie(t: &Thing) -> u8 {
    match (t.piece, t.over_actors) {
        (true, false) => 0,
        (false, _) => 1,
        (true, true) => 2,
    }
}

/// Where a place is on the screen, in game pixels.
pub fn screen(lanes: &[Lane], at: At) -> Result<[i64; 2], String> {
    let (_, l) = lane(lanes, at.lane)?;
    Ok([
        l.origin[0] + at.distance * l.along[0] + at.height * l.up[0],
        l.origin[1] + at.distance * l.along[1] + at.height * l.up[1],
    ])
}

/// The things of a frame back to front, by their numbers in `things`.
/// Lanes sort as the view lists them; on one lane the nearer distance is
/// in front; a piece and an actor at one place fall to the piece's tie
/// rule; two actors (or two pieces) at one place keep the order they came
/// in.
pub fn order(lanes: &[Lane], things: &[Thing]) -> Result<Vec<usize>, String> {
    let mut keyed = Vec::with_capacity(things.len());
    for (i, t) in things.iter().enumerate() {
        let (rank, near) = match t.lane {
            None => (0, i64::MIN),
            Some(n) => {
                let (r, l) = lane(lanes, n)?;
                (
                    r + 1,
                    if l.nearer_less {
                        -t.distance
                    } else {
                        t.distance
                    },
                )
            }
        };
        keyed.push((rank, near, tie(t), i));
    }
    keyed.sort_unstable();
    Ok(keyed.into_iter().map(|(_, _, _, i)| i).collect())
}

/// Parts of a game pixel a [`Point`] is in: a draw's own
/// ([`crate::art::ART_SUB`]).
pub const SUB: i64 = 16;

/// The largest number a view's line may hold, either way: a sum of a place
/// by it never overflows.
pub const MOST: i64 = 1 << 20;

/// Where a view puts the foot of a thing at a place: a point of the
/// screen, in [`SUB`] parts of a game pixel, and the scale it is drawn at
/// about that point, in [`ONE`]ths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
    pub scale: i64,
    /// How far it is turned to the right about that point, in [`FINE`]ths of
    /// a turn.
    pub turn: i64,
}

impl Point {
    /// Where a point of the thing goes, given from its foot at its own size,
    /// both in [`SUB`] parts of a game pixel.
    #[must_use]
    pub fn carry(&self, [x, y]: [i64; 2]) -> [i64; 2] {
        if self.turn == 0 {
            return [
                self.x + round(x * self.scale, ONE),
                self.y + round(y * self.scale, ONE),
            ];
        }
        let [n, m] = turning(self.scale, self.turn);
        let by = |v: i128| nearest(v, i128::from(ONE * FINE)) as i64;
        let [x, y] = [x, y].map(i128::from);
        [self.x + by(m * x - n * y), self.y + by(n * x + m * y)]
    }
}

/// The sine and cosine of a turn (in [`FINE`]ths) times a scale (in
/// [`ONE`]ths).
fn turning(scale: i64, turn: i64) -> [i128; 2] {
    let a = gp_sim::Fx::from_raw(turn);
    [gp_sim::trig::sin(a), gp_sim::trig::cos(a)].map(|v| i128::from(v.raw()) * i128::from(scale))
}

/// The transform `t` of a draw whose thing is scaled and turned to the right
/// about a point: `arm` is that point from the middle of the draw's box, in
/// halves of a [`SUB`] part. The point stays where the box has it, but for
/// `t`'s own move, which is scaled and turned with the thing.
#[must_use]
pub fn carried(t: [i64; 6], arm: [i64; 2], scale: i64, turn: i64) -> [i64; 6] {
    if turn == 0 {
        let by = |v: i64| round(v * scale, ONE);
        let shift = |k: usize| round(2 * scale * t[4 + k] + (ONE - scale) * arm[k], 2 * ONE);
        return [by(t[0]), by(t[1]), by(t[2]), by(t[3]), shift(0), shift(1)];
    }
    let [n, m] = turning(scale, turn);
    let one = i128::from(ONE * FINE);
    let [a, b, c, d, e, f] = t.map(i128::from);
    let [px, py] = arm.map(i128::from);
    let by = |v: i128| nearest(v, one) as i64;
    let half = |v: i128| nearest(v, 2 * one) as i64;
    [
        by(m * a - n * b),
        by(n * a + m * b),
        by(m * c - n * d),
        by(n * c + m * d),
        half(2 * (m * e - n * f) + one * px - (m * px - n * py)),
        half(2 * (n * e + m * f) + one * py - (n * px + m * py)),
    ]
}

/// Which of two things on one lane of an oblique view is in front.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Nearer {
    /// The larger distance.
    #[default]
    More,
    /// The smaller distance.
    Less,
    /// The one the board draws later.
    Board,
}

/// An oblique view: parallel lanes seen from a fixed angle, one step on
/// the screen for each axis.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Oblique {
    /// Where distance 0 and height 0 of the front lane is, in game pixels.
    pub origin: [i64; 2],
    /// One step of distance, of one lane deeper and of height, each in
    /// [`ONE`]ths of a game pixel.
    pub along: [i64; 2],
    pub across: [i64; 2],
    pub up: [i64; 2],
    pub nearer: Nearer,
    /// The lanes' numbers, back to front.
    pub lanes: Vec<i64>,
}

/// The largest scale a perspective view draws at, in [`ONE`]ths: 64 times
/// the picture's own. What is nearer than that is at the camera's glass,
/// and is not drawn.
pub const NEAREST: i64 = 64 * ONE;

/// A perspective view from a camera that does not move (GitHub issue 311).
/// It looks along the lanes, level with the ground, and everything meets at
/// the vanishing point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Perspective {
    /// The vanishing point, in game pixels of the window.
    pub vanish: [i64; 2],
    /// How far off a thing is drawn at its own size, in steps of distance.
    pub focal: i64,
    /// How high the camera is over the ground.
    pub height: i64,
    /// Where the camera is along the lanes.
    pub eye: i64,
    /// It looks toward the larger distances, so a smaller one is nearer;
    /// else the other way.
    pub less: bool,
    /// The lanes, each its number and how far it is across from the
    /// camera, to the right.
    pub tracks: Vec<[i64; 2]>,
}

/// A level plane a camera sees, covered with one picture (GitHub issue
/// 329): a floor when it is under the camera, a ceiling when it is over it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Plane {
    /// How high it is over the ground, as a body's height is: 0 is the
    /// ground itself.
    pub height: i64,
    /// How many steps of distance the picture's height covers, and how many
    /// steps across its width does. It repeats past that, both ways.
    pub along: i64,
    pub across: i64,
    /// The picture's size, in its own pixels.
    pub size: [i64; 2],
}

/// Parts of a picture's pixel a turned line's numbers are in.
pub const FINE: i64 = 1 << 16;

/// The most a turned line steps, in [`FINE`]ths: past it, at the horizon,
/// a line is far more than a picture to a pixel.
const FAR_STEP: i128 = 1 << 48;

/// One screen line of a layer that samples its picture along any line
/// (GitHub issue 341): `[row, x, y, dx, dy, ex, ey, off]`. `row` is the screen
/// line, in game pixels from the window's top. `x, y` is the point of the
/// picture at the left end of the line's middle, `dx, dy` the step in the
/// picture for each game pixel to the right and `ex, ey` for each down
/// inside the line, all in [`FINE`]ths of a picture's pixel. The picture
/// repeats both ways without end. A line whose two steps are along one line
/// covers nothing, and is not drawn.
///
/// `off` is how many rows the line's middle is under the horizon (over it,
/// less than 0), in [`FINE`]ths of a row, for a plane whose steps are its own
/// all through the line (GitHub issue 362): `t` rows down from the middle the
/// step across is `s = off / (off + t)` times `dx, dy`, and the left end is
/// `t s` times `ex, ey` on, the step down at the left end. What is past the
/// horizon shows the middle's. With 0 the two steps are the same all through.
pub type Slant = [i64; 8];

/// The line `[row, src, scale, shift]` of a layer that is not turned
/// ([`lines`]) as a [`Slant`]: the step across is level, and the step down
/// is too small to leave the picture's row. The picture is `pw` wide and the
/// layer's box `wide` game pixels.
#[must_use]
pub fn level([row, src, scale, shift]: [i64; 4], pw: i64, wide: i64) -> Slant {
    let step = round(FINE * ONE, scale);
    // From the picture's middle, which is at the box's plus the shift.
    let left = round(-(wide * SUB + 2 * shift) * FINE * ONE, 2 * SUB * scale);
    [
        row,
        pw * FINE / 2 + left,
        src * (FINE / SUB),
        step,
        0,
        0,
        (step / ONE).max(1),
        0,
    ]
}

/// The largest side of a plane's picture.
pub const PLANE_SIDE: i64 = 4096;

/// The most times a plane's picture is across the window on one line. Far
/// off, where it would be there more often, it is drawn twice as wide until
/// it is not: each is then under a 64th of the window.
const COPIES: i64 = 64;

impl Plane {
    /// Whether its numbers can be drawn.
    #[must_use]
    pub fn sound(&self) -> bool {
        let side = |v: i64| (1..=PLANE_SIDE).contains(&v);
        let step = |v: i64| (1..=MOST).contains(&v);
        step(self.along)
            && step(self.across)
            && side(self.size[0])
            && side(self.size[1])
            && self.height.abs() <= MOST
    }
}

/// A view that places what it draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placing {
    Oblique(Oblique),
    Perspective(Perspective),
    /// A camera that moves and turns, as it is on one frame.
    Camera(Camera),
    /// Lanes from one centre, each at an angle of its own.
    Radial(Radial),
}

/// A number of a perspective view's sums, held to what they can take.
fn near_held(v: i64) -> i64 {
    v.clamp(-MOST, MOST)
}

impl Perspective {
    /// How far in front of the camera a distance is; 0 or under is behind.
    #[must_use]
    pub fn depth(&self, distance: i64) -> i64 {
        let ahead = held(distance) - self.eye;
        if self.less { ahead } else { -ahead }
    }

    /// The scale of what is `depth` in front of the camera. None when it
    /// is behind it or at the glass ([`NEAREST`]).
    #[must_use]
    pub fn scale(&self, depth: i64) -> Option<i64> {
        if depth <= 0 {
            return None;
        }
        let s = round(ONE * self.focal, depth);
        (s <= NEAREST).then_some(s)
    }

    /// The row of the window, in [`SUB`] parts of a game pixel, of what is
    /// `height` over the ground and `depth` in front.
    #[must_use]
    pub fn row(&self, height: i64, depth: i64) -> i64 {
        self.vanish[1] * SUB
            + round(
                SUB * near_held(self.height - held(height)) * self.focal,
                depth,
            )
    }

    /// The lines of a plane on a window of `size` game pixels, each `[row,
    /// src, scale, shift]` as [`lines`] gives a layer's, from the horizon
    /// to the window's edge. A row has a line for each time the picture is
    /// across it. The picture's bottom edge is at distance 0, its top is
    /// away from the camera, and its middle is at 0 across. None for a
    /// plane at the camera's own height: it is seen edge on.
    ///
    /// Each line is the plane at the middle of its row, so a foot on the
    /// plane is within half a row of the line of its distance.
    #[must_use]
    pub fn plane(&self, p: &Plane, size: [i64; 2]) -> Vec<[i64; 4]> {
        let drop = self.height - p.height;
        if drop == 0 || !p.sound() {
            return Vec::new();
        }
        let [vx, vy] = self.vanish;
        let rows = if drop > 0 {
            vy.max(0)..size[1]
        } else {
            0..vy.min(size[1])
        };
        let deep = i128::from(drop.abs());
        let [pw, ph] = p.size.map(i128::from);
        let (one, sub) = (i128::from(ONE), i128::from(SUB));
        // The window's width, and the vanishing point's column.
        let wide = i128::from(size[0]) * sub;
        let mid = i128::from(vx) * sub;
        let mut out = Vec::new();
        for row in rows {
            // The row's middle from the horizon; the depth there is
            // `deep * focal * SUB / dy`.
            let dy = i128::from(((row - vy) * SUB + SUB / 2).abs());
            // How far away along the lanes, times `dy`.
            let eye = i128::from(if self.less { self.eye } else { -self.eye });
            let away = eye * dy + deep * i128::from(self.focal) * sub;
            let period = i128::from(p.along) * dy;
            let src = sub * ph - 1 - sub * ph * away.rem_euclid(period) / period;
            // From one picture's middle to the next, times `deep`.
            let mut pitch = i128::from(p.across) * dy;
            while pitch * i128::from(COPIES) < wide * deep {
                pitch *= 2;
            }
            // A sixteenth wider than that, so no gap is between two whose
            // places are rounded apart.
            let scale = (one * (pitch + deep) + sub * pw * deep - 1) / (sub * pw * deep);
            let first = (pitch / 2 - mid * deep).div_euclid(pitch);
            let last = (pitch / 2 + (wide - mid) * deep).div_euclid(pitch);
            for m in first..=last {
                let at = mid + (2 * m * pitch + deep).div_euclid(2 * deep);
                out.push([row, src as i64, scale as i64, (at - wide / 2) as i64]);
            }
        }
        out
    }

    /// The lines of a plane as the camera sees it when it has turned to the
    /// right by `turn` turns on the spot, one for each row from the horizon
    /// to the window's edge (GitHub issue 341). With no turn each shows what
    /// [`Perspective::plane`]'s line of the row does. A row is the plane at
    /// its middle, and its step down is the plane's own at the middle of the
    /// window.
    #[must_use]
    pub fn turned(&self, p: &Plane, turn: gp_sim::Fx, size: [i64; 2]) -> Vec<Slant> {
        let drop = self.height - p.height;
        if drop == 0 || !p.sound() {
            return Vec::new();
        }
        let [vx, vy] = self.vanish;
        let rows = if drop > 0 {
            vy.max(0)..size[1]
        } else {
            0..vy.min(size[1])
        };
        // Both are in FINEths, as a line's numbers are.
        let [sin, cos] =
            [gp_sim::trig::sin(turn), gp_sim::trig::cos(turn)].map(|v| i128::from(v.raw()));
        let (fine, sub) = (i128::from(FINE), i128::from(SUB));
        let [pw, ph] = p.size.map(i128::from);
        let [across, along] = [p.across, p.along].map(i128::from);
        let (deep, focal) = (i128::from(drop.abs()), i128::from(self.focal));
        let (left, eye) = (
            i128::from(-vx),
            i128::from(if self.less { self.eye } else { -self.eye }),
        );
        // Twice the window's middle from the vanishing point.
        let mid = i128::from(size[0] - 2 * vx);
        let held = |v: i128| v.clamp(-FAR_STEP, FAR_STEP) as i64;
        rows.map(|row| {
            // The row's middle from the horizon. What is there is `deep *
            // focal * SUB / dy` off, and a pixel across is `deep * SUB / dy`.
            let dy = i128::from(((row - vy) * SUB + SUB / 2).abs());
            let near = deep * sub;
            let x = nearest(pw * near * (focal * sin + left * cos), dy * across) + fine * pw / 2;
            let y = nearest(
                -ph * (eye * fine * dy + near * (focal * cos - left * sin)),
                dy * along,
            );
            let (dx, dy_) = (
                nearest(pw * near * cos, dy * across),
                nearest(ph * near * sin, dy * along),
            );
            // A row further from the horizon is that much nearer.
            let down = if drop > 0 { -near * sub } else { near * sub };
            let ex = nearest(
                pw * down * (2 * focal * sin + mid * cos),
                2 * dy * dy * across,
            );
            let ey = nearest(
                -ph * down * (2 * focal * cos - mid * sin),
                2 * dy * dy * along,
            );
            [
                row,
                x.rem_euclid(pw * fine) as i64,
                y.rem_euclid(ph * fine) as i64,
                held(dx),
                held(dy_),
                held(ex),
                held(ey),
                0,
            ]
        })
        .collect()
    }

    fn across(&self, lane: i64) -> Result<i64, String> {
        track(&self.tracks, lane)
    }

    /// The same camera as one that could turn, looking along `along`: a
    /// distance's `along` is [`Perspective::along`].
    fn camera(&self) -> Camera {
        Camera {
            vanish: self.vanish,
            focal: self.focal,
            at: World {
                across: 0,
                along: self.along(self.eye),
                up: self.height,
            },
            tracks: self.tracks.clone(),
            ..Camera::default()
        }
    }

    /// A distance along the way the camera looks, and back.
    fn along(&self, distance: i64) -> i64 {
        if self.less { distance } else { -distance }
    }
}

/// How far across lane `lane` of a camera's lanes is.
fn track(tracks: &[[i64; 2]], lane: i64) -> Result<i64, String> {
    tracks
        .iter()
        .find(|t| t[0] == lane)
        .map(|t| t[1])
        .ok_or_else(|| format!("the view has no lane {lane}"))
}

/// `n / d` to the nearest whole number, a half up. `d` is over 0.
#[must_use]
pub fn round(n: i64, d: i64) -> i64 {
    (2 * n + d).div_euclid(2 * d)
}

/// [`round`] for a divisor of either sign.
fn nearest(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    (2 * n + d).div_euclid(2 * d)
}

/// The transform `t`, which is about the middle of a draw's box, made about
/// another point of it: `arm` is that point from the middle, in [`SUB`]
/// parts of a game pixel, and it stays where the box has it but for `t`'s
/// own move. A sprite scaled about its foot has the arm `[0, h / 2]`. Both
/// painters turn about the middle alone, so this is the one rule for a
/// pivot (GitHub issue 321); the point is kept to half a part.
#[must_use]
pub fn about(t: [i64; 6], arm: [i64; 2]) -> [i64; 6] {
    let [a, b, c, d, e, f] = t;
    [
        a,
        b,
        c,
        d,
        e + round(arm[0] * (ONE - a) - arm[1] * c, ONE),
        f + round(arm[1] * (ONE - d) - arm[0] * b, ONE),
    ]
}

/// A body's number held to what a view's sums can take.
fn held(v: i64) -> i64 {
    v.clamp(-(1 << 31), 1 << 31)
}

impl Oblique {
    /// How many lanes deeper than the front one lane `n` is.
    fn deep(&self, n: i64) -> Result<i64, String> {
        self.lanes
            .iter()
            .rev()
            .position(|l| *l == n)
            .map(|k| k as i64)
            .ok_or_else(|| format!("the view has no lane {n}"))
    }

    /// The point of a place, in [`ONE`]ths of a game pixel.
    fn exact(&self, deep: i64, distance: i64, height: i64) -> [i64; 2] {
        [0, 1].map(|k| {
            self.origin[k] * ONE
                + held(distance) * self.along[k]
                + deep * self.across[k]
                + held(height) * self.up[k]
        })
    }
}

impl Placing {
    /// The numbers of its lanes.
    #[must_use]
    pub fn lanes(&self) -> Vec<i64> {
        match self {
            Placing::Oblique(o) => o.lanes.clone(),
            Placing::Perspective(p) => p.tracks.iter().map(|t| t[0]).collect(),
            Placing::Camera(c) => c.tracks.iter().map(|t| t[0]).collect(),
            Placing::Radial(r) => r.rays.iter().map(|r| r.lane).collect(),
        }
    }

    /// Whether a place in it may be so far across and on no lane.
    #[must_use]
    pub fn takes_across(&self) -> bool {
        self.on_window()
    }

    /// Whether it sees a thing from a side of its own, so that a picture by
    /// the angle is picked ([`Placing::seen_from`]).
    #[must_use]
    pub fn sees_sides(&self) -> bool {
        !matches!(self, Placing::Oblique(_))
    }

    /// Whether the nearer of two things is in front whatever order the board
    /// paints them in.
    #[must_use]
    pub fn sorts_by_sight(&self) -> bool {
        !matches!(self, Placing::Oblique(_))
    }

    /// How far a thing drawn to lie along its lane is turned to the right
    /// there ([`Radial::turn`]): what a theme asks for with `turned`. 0 in a
    /// view whose lanes have no angle, and on a lane it has not got.
    #[must_use]
    pub fn lane_turn(&self, lane: i64) -> i64 {
        match self {
            Placing::Radial(r) => r.turn(lane).unwrap_or(0),
            _ => 0,
        }
    }

    /// How far across a place is: its own number, or its lane's. A radial
    /// view's lane has its angle there, in parts of a turn.
    fn across(&self, lane: i64, across: Option<i64>) -> Result<i64, String> {
        match (self, across) {
            (Placing::Oblique(_) | Placing::Radial(_), Some(n)) => Err(format!(
                "{n} across is no lane, and a view with no camera has lanes alone"
            )),
            (Placing::Radial(r), None) => r.angle(lane).map(gp_sim::Fx::raw),
            (_, Some(n)) => Ok(n),
            (Placing::Oblique(o), None) => o.deep(lane),
            (Placing::Perspective(p), None) => p.across(lane),
            (Placing::Camera(c), None) => track(&c.tracks, lane),
        }
    }

    /// The angle a thing at `at` that faces `faces` is seen from, both in
    /// turns ([`Camera::sees`]); 0 faces the way a fixed camera looks, and
    /// along the world for one that turns. In a radial view 0 faces out along
    /// the thing's lane, and the angle is the lane's less that. The one place
    /// it is worked out: a picture for each of a few angles is picked by it
    /// ([`nearest_angle`], [`crate::art::angles`]). None for a view that sees
    /// every thing from one side.
    #[must_use]
    pub fn seen_from(&self, at: At, faces: gp_sim::Fx) -> Option<gp_sim::Fx> {
        let across = self.across(at.lane, at.across).ok()?;
        let w = |along| World {
            across,
            along,
            up: at.height,
        };
        match self {
            Placing::Oblique(_) => None,
            Placing::Perspective(p) => Some(p.camera().sees(w(p.along(at.distance)), faces)),
            Placing::Camera(c) => Some(c.sees(w(at.distance), faces)),
            // Every lane is seen from the window's bottom edge, and what
            // faces out along one shows the side the lane's angle says.
            Placing::Radial(_) => Some(gp_sim::Fx::from_raw(
                (across - faces.raw()).rem_euclid(FINE),
            )),
        }
    }

    /// Whether its points are the window's own, which a room that scrolls
    /// does not move: a camera's are.
    #[must_use]
    pub fn on_window(&self) -> bool {
        matches!(self, Placing::Perspective(_) | Placing::Camera(_))
    }

    /// The point of the screen the foot of a thing at `at` stands on. An
    /// oblique and a radial view's is a whole game pixel, so a picture is
    /// moved and never sampled again. None: it is not in front of the view, and is
    /// not drawn. An error names a lane the view has not got.
    pub fn point(&self, at: At) -> Result<Option<Point>, String> {
        let across = self.across(at.lane, at.across)?;
        match self {
            Placing::Oblique(o) => {
                let [x, y] = o
                    .exact(across, at.distance, at.height)
                    .map(|v| round(v, ONE) * SUB);
                Ok(Some(Point {
                    x,
                    y,
                    scale: ONE,
                    turn: 0,
                }))
            }
            Placing::Camera(c) => Ok(c.point(World {
                across,
                along: at.distance,
                up: at.height,
            })),
            Placing::Radial(r) => Ok(Some(r.point(
                gp_sim::Fx::from_raw(across),
                at.distance,
                at.height,
            ))),
            Placing::Perspective(p) => {
                let across = held(across);
                let depth = p.depth(at.distance);
                Ok(p.scale(depth).map(|scale| Point {
                    x: p.vanish[0] * SUB + round(SUB * across * p.focal, depth),
                    y: p.row(at.height, depth),
                    scale,
                    turn: 0,
                }))
            }
        }
    }

    /// The place at `height` under the point `[x, y]` of the screen (in
    /// [`SUB`] parts of a game pixel), what [`Placing::point`] turns round:
    /// the nearest lane, and the whole distance along it nearest the point.
    /// Of two lanes as near, the one in front. None when no place of the
    /// view is there (a view with no lane, or with no step along one; for a
    /// camera, a point at or past the horizon, where that height never is).
    /// Far from a camera a row of the screen is many steps deep, and the
    /// place is as near as the row tells.
    #[must_use]
    pub fn back(&self, [x, y]: [i64; 2], height: i64) -> Option<At> {
        match self {
            Placing::Radial(r) => r.back([x, y], height),
            Placing::Oblique(o) => {
                let [ax, ay] = o.along.map(i128::from);
                let long = ax * ax + ay * ay;
                if long == 0 {
                    return None;
                }
                let mut best: Option<(i128, At)> = None;
                for (deep, lane) in (0i64..).zip(o.lanes.iter().rev()) {
                    let [ox, oy] = o.exact(deep, 0, height);
                    let (px, py) = (
                        i128::from(held(x) * (ONE / SUB) - ox),
                        i128::from(held(y) * (ONE / SUB) - oy),
                    );
                    let d = (2 * (px * ax + py * ay) + long).div_euclid(2 * long);
                    // How far the point is from the lane's line, squared
                    // and times `long`.
                    let off = (px * ay - py * ax).pow(2);
                    if best.is_none_or(|(b, _)| off < b) {
                        let distance = i64::try_from(d).ok()?;
                        best = Some((
                            off,
                            At {
                                lane: *lane,
                                distance,
                                height,
                                across: None,
                            },
                        ));
                    }
                }
                best.map(|(_, at)| at)
            }
            Placing::Perspective(p) => {
                let up = SUB * near_held(p.height - held(height)) * p.focal;
                let down = held(y) - p.vanish[1] * SUB;
                if up == 0 || down == 0 || (up > 0) != (down > 0) {
                    return None;
                }
                let depth = round(up.abs(), down.abs()).max(1);
                let across = i128::from(held(x) - p.vanish[0] * SUB) * i128::from(depth);
                let wide = i128::from(SUB * p.focal);
                let lane = p
                    .tracks
                    .iter()
                    .min_by_key(|t| (i128::from(t[1]) * wide - across).abs())?[0];
                Some(At {
                    lane,
                    distance: if p.less { p.eye + depth } else { p.eye - depth },
                    height,
                    across: None,
                })
            }
            Placing::Camera(c) => {
                let (_, w) = c.meet([x, y], [None, None, Some(height)])?;
                let near = c.tracks.iter().min_by_key(|t| (t[1] - w.across).abs());
                Some(At {
                    lane: near.map_or(0, |t| t[0]),
                    distance: w.along,
                    height,
                    across: near.is_none().then_some(w.across),
                })
            }
        }
    }

    /// [`Placing::meet`] for a place that is so far across and on no lane:
    /// the place under a point of the screen, of those with the numbers of
    /// `known` (across, distance and height) that are given. At least one
    /// is. None for a view that has lanes alone.
    #[must_use]
    pub fn meet_across(&self, at: [i64; 2], known: [Option<i64>; 3]) -> Option<(i128, [i64; 3])> {
        match self {
            Placing::Oblique(_) | Placing::Radial(_) => None,
            Placing::Camera(c) => c
                .meet(at, known)
                .map(|(off, w)| (off, [w.across, w.along, w.up])),
            Placing::Perspective(p) => {
                let along = |v: Option<i64>| v.map(|v| p.along(held(v)));
                p.camera()
                    .meet(at, [known[0], along(known[1]), known[2]])
                    .map(|(off, w)| (off, [w.across, p.along(w.along), w.up]))
            }
        }
    }

    /// The place on `lane` nearest the point `[x, y]` of the screen (in
    /// [`SUB`] parts of a game pixel), of those with the `distance` and the
    /// `height` given: one left out is worked out, and with both left out a
    /// lane is a wall the point is on. With it, how far off the point the
    /// place is, squared, in those parts. An oblique view's point is a
    /// whole game pixel, as the places it draws are. None when the lane has
    /// no such place, or it isn't in front of a camera.
    #[must_use]
    pub fn meet(
        &self,
        [x, y]: [i64; 2],
        lane: i64,
        distance: Option<i64>,
        height: Option<i64>,
    ) -> Option<(i128, At)> {
        let whole = |v: i128| i64::try_from(v).ok().filter(|v| v.abs() <= 1 << 31);
        match self {
            Placing::Radial(r) => r.meet([x, y], lane, distance, height),
            Placing::Oblique(o) => {
                let from = o.exact(
                    o.deep(lane).ok()?,
                    distance.unwrap_or(0),
                    height.unwrap_or(0),
                );
                let px = [x, y].map(|v| held(v).div_euclid(SUB) * ONE);
                let [px, py] = [0, 1].map(|k| i128::from(px[k] - from[k]));
                let [along, up] = [o.along, o.up].map(|v| v.map(i128::from));
                // On the line of the one left out: its number, and how far
                // off the point is.
                let on = |[vx, vy]: [i128; 2]| {
                    let long = vx * vx + vy * vy;
                    (long > 0).then(|| {
                        let n = nearest(px * vx + py * vy, long);
                        (n, (px * vy - py * vx).pow(2) / long)
                    })
                };
                let (d, h, off) = match (distance, height) {
                    (Some(d), Some(h)) => (d, h, px * px + py * py),
                    (None, Some(h)) => {
                        let (d, off) = on(along)?;
                        (whole(d)?, h, off)
                    }
                    (Some(d), None) => {
                        let (h, off) = on(up)?;
                        (d, whole(h)?, off)
                    }
                    (None, None) => {
                        let turn = along[0] * up[1] - along[1] * up[0];
                        if turn == 0 {
                            return None;
                        }
                        let d = nearest(px * up[1] - py * up[0], turn);
                        let h = nearest(along[0] * py - along[1] * px, turn);
                        (whole(d)?, whole(h)?, 0)
                    }
                };
                let part = i128::from(ONE / SUB);
                Some((
                    off / (part * part),
                    At {
                        lane,
                        distance: d,
                        height: h,
                        across: None,
                    },
                ))
            }
            Placing::Camera(c) => {
                let across = track(&c.tracks, lane).ok()?;
                let (off, w) = c.meet([x, y], [Some(across), distance, height])?;
                Some((
                    off,
                    At {
                        lane,
                        distance: w.along,
                        height: w.up,
                        across: None,
                    },
                ))
            }
            Placing::Perspective(p) => {
                let across = p.across(lane).ok()?;
                let focal = i128::from(SUB * p.focal);
                let right = i128::from(held(x) - p.vanish[0] * SUB);
                let down = i128::from(held(y) - p.vanish[1] * SUB);
                // A length over the screen's: how far off it is seen so.
                let seen = |long: i128, on: i128| {
                    (on != 0 && (long > 0) == (on > 0) && long != 0)
                        .then(|| nearest(long * focal, on).max(1))
                };
                let depth = whole(match (distance, height) {
                    (Some(d), _) => i128::from(p.depth(d)),
                    (None, Some(h)) => seen(i128::from(near_held(p.height - held(h))), down)?,
                    (None, None) => seen(i128::from(across), right)?,
                })?;
                p.scale(depth)?;
                let at = At {
                    lane,
                    across: None,
                    distance: distance.unwrap_or(if p.less {
                        p.eye + depth
                    } else {
                        p.eye - depth
                    }),
                    height: match height {
                        Some(h) => h,
                        None => {
                            whole(i128::from(p.height) - nearest(down * i128::from(depth), focal))?
                        }
                    },
                };
                let to = self.point(at).ok()??;
                let gap = |a: i64, b: i64| i128::from(held(a) - b).pow(2);
                let off = match (distance, height) {
                    (None, None) => 0,
                    (Some(_), Some(_)) => gap(x, to.x) + gap(y, to.y),
                    _ => gap(x, to.x),
                };
                Some((off, at))
            }
        }
    }

    /// Whether the point `[x, y]` of the screen (in [`SUB`] parts of a game
    /// pixel) is on the lanes at `height`. A lane goes half way to the one
    /// beside it, and an outer one as far on its open side; one lane alone
    /// has no width, and the whole of that height is its. A camera has none
    /// at or past the horizon.
    #[must_use]
    pub fn on_lanes(&self, [x, y]: [i64; 2], height: i64) -> bool {
        match self {
            Placing::Radial(r) => r.on_lanes([x, y], height),
            Placing::Oblique(o) => {
                let from = o.exact(0, 0, height);
                let px = [x, y].map(|v| held(v).div_euclid(SUB) * ONE);
                let [px, py] = [0, 1].map(|k| i128::from(px[k] - from[k]));
                let [ax, ay] = o.along.map(i128::from);
                let [cx, cy] = o.across.map(i128::from);
                let (mut deep, mut one) = (px * ay - py * ax, cx * ay - cy * ax);
                if one < 0 {
                    (deep, one) = (-deep, -one);
                }
                let n = o.lanes.len() as i128;
                n > 0 && (n == 1 || one == 0 || (-one..(2 * n - 1) * one).contains(&(2 * deep)))
            }
            Placing::Perspective(p) => {
                let up = i128::from(near_held(p.height - held(height)));
                let right = i128::from(held(x) - p.vanish[0] * SUB);
                let down = i128::from(held(y) - p.vanish[1] * SUB);
                if up == 0 || down == 0 || (up > 0) != (down > 0) || p.tracks.is_empty() {
                    return false;
                }
                let mut t: Vec<i128> = p.tracks.iter().map(|t| i128::from(t[1])).collect();
                t.sort_unstable();
                t.dedup();
                let [first, .., last] = t[..] else {
                    return true;
                };
                // Twice the outer edges, times how far down the point is.
                let edges = [3 * first - t[1], 3 * last - t[t.len() - 2]];
                let at = 2 * right * up.abs();
                (edges[0] * down.abs()..edges[1] * down.abs()).contains(&at)
            }
            Placing::Camera(c) => {
                let Some((_, w)) = c.meet([x, y], [None, None, Some(height)]) else {
                    return false;
                };
                let mut t: Vec<i64> = c.tracks.iter().map(|t| t[1]).collect();
                t.sort_unstable();
                t.dedup();
                match t[..] {
                    [] => false,
                    [_] => true,
                    [first, .., last] => {
                        (3 * first - t[1]..3 * last - t[t.len() - 2]).contains(&(2 * w.across))
                    }
                }
            }
        }
    }

    /// [`order`] for this view: the things of a frame back to front.
    pub fn order(&self, things: &[Thing]) -> Result<Vec<usize>, String> {
        let mut keyed = Vec::with_capacity(things.len());
        for (i, t) in things.iter().enumerate() {
            if t.lane.is_none() && t.across.is_none() {
                keyed.push(((i64::MIN, 0), tie(t), i));
                continue;
            }
            let across = self.across(t.lane.unwrap_or(0), t.across)?;
            let key = match self {
                Placing::Oblique(o) => (
                    o.lanes.len() as i64 - across,
                    match o.nearer {
                        Nearer::More => t.distance,
                        Nearer::Less => -t.distance,
                        Nearer::Board => 0,
                    },
                ),
                // The farthest first; at one distance, the one whose foot
                // is lower on the screen in front.
                Placing::Perspective(p) => {
                    let depth = p.depth(t.distance);
                    (-depth, if depth > 0 { p.row(t.height, depth) } else { 0 })
                }
                Placing::Camera(c) => {
                    let [depth, row] = c.depth(World {
                        across,
                        along: t.distance,
                        up: t.height,
                    });
                    (-depth, row)
                }
                // The one whose foot is lower on the screen is in front.
                Placing::Radial(r) => (r.row(gp_sim::Fx::from_raw(across), t.distance), 0),
            };
            keyed.push((key, tie(t), i));
        }
        keyed.sort_unstable();
        Ok(keyed.into_iter().map(|(_, _, i)| i).collect())
    }
}

/// Every screen line of a per-line layer from its key lines, each `[row,
/// src, scale, shift]`: a line between two keys has their numbers in
/// proportion, rounded down. `row` is the screen line, `src` the
/// picture's row in sixteenths of a pixel, `scale` the width of a picture
/// pixel in [`ONE`]ths of a game pixel, `shift` the picture's middle from
/// the screen's in sixteenths of a game pixel.
#[must_use]
pub fn lines(keys: &[[i64; 4]]) -> Vec<[i64; 4]> {
    let mut out = Vec::new();
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        let span = b[0] - a[0];
        if span <= 0 {
            continue;
        }
        for row in a[0]..b[0] {
            let t = row - a[0];
            let mid = |k: usize| a[k] + (b[k] - a[k]) * t / span;
            out.push([row, mid(1), mid(2), mid(3)]);
        }
    }
    out.extend(keys.last());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_between_two_keys_are_theirs_in_proportion() {
        let l = lines(&[[120, 0, 256, 0], [124, 64, 1024, -32]]);
        assert_eq!(
            l,
            [
                [120, 0, 256, 0],
                [121, 16, 448, -8],
                [122, 32, 640, -16],
                [123, 48, 832, -24],
                [124, 64, 1024, -32],
            ]
        );
        assert!(lines(&[]).is_empty());
    }

    /// A transform about a point of the box leaves the point where it was,
    /// to half a sixteenth of a pixel, whatever it does.
    #[test]
    fn a_transform_about_a_point_leaves_it_where_it_is() {
        for t in [
            IDENTITY,
            [256, 0, 0, 256, 0, 0],
            [989, 265, -265, 989, 0, 0],
            [-1536, 0, 300, 777, 0, 0],
        ] {
            for arm in [[0, 128], [-128, 128], [37, -5], [0, 0]] {
                let [a, b, c, d, e, f] = about(t, arm);
                assert_eq!([a, b, c, d], t[..4]);
                let x = (a * arm[0] + c * arm[1]) as f64 / ONE as f64 + e as f64;
                let y = (b * arm[0] + d * arm[1]) as f64 / ONE as f64 + f as f64;
                assert!((x - arm[0] as f64).abs() <= 0.5, "{t:?} {arm:?}: {x}");
                assert!((y - arm[1] as f64).abs() <= 0.5, "{t:?} {arm:?}: {y}");
            }
        }
        // The transform's own move is kept.
        assert_eq!(
            about([512, 0, 0, 512, 32, 0], [0, 128]),
            [512, 0, 0, 512, 32, 64]
        );
    }

    fn tilt() -> Placing {
        Placing::Oblique(Oblique {
            origin: [20, 200],
            // A step of three quarters of a pixel; a lane half a pixel
            // right and 40 and a half up.
            along: [768, 0],
            across: [512, -41472],
            up: [0, -ONE],
            nearer: Nearer::More,
            lanes: vec![7, 3, 5],
        })
    }

    /// GitHub issue 310: an oblique view's point is its origin and a step
    /// for each axis, the steps no whole pixels and the point one.
    #[test]
    fn an_oblique_view_steps_along_across_and_up() {
        let v = tilt();
        let at = |lane, distance, height| {
            let p = v
                .point(At {
                    across: None,
                    lane,
                    distance,
                    height,
                })
                .unwrap()
                .unwrap();
            assert_eq!((p.x % SUB, p.y % SUB, p.scale), (0, 0, ONE));
            [p.x / SUB, p.y / SUB]
        };
        // The front lane is the last listed.
        assert_eq!(at(5, 0, 0), [20, 200]);
        assert_eq!(at(5, 40, 0), [50, 200]);
        assert_eq!(at(5, 1, 0), [21, 200]);
        assert_eq!(at(5, 40, 12), [50, 188]);
        // One and two lanes deeper: 40.5 and 81 up, half a pixel to the
        // nearest whole one.
        assert_eq!(at(3, 40, 0), [51, 160]);
        assert_eq!(at(7, 40, 0), [51, 119]);
        assert!(
            v.point(At {
                lane: 9,
                ..At::default()
            })
            .unwrap_err()
            .contains("no lane 9")
        );
    }

    /// The point of a place turned back is the place (GitHub issue 330
    /// reads a pointer by it): every lane, distance and height.
    #[test]
    fn an_oblique_view_turns_a_point_back_to_its_place() {
        for nearer in [Nearer::More, Nearer::Less, Nearer::Board] {
            let Placing::Oblique(o) = tilt() else {
                unreachable!()
            };
            // A lane that runs down and right as well.
            for along in [[768, 0], [1024, 256], [-1500, 700]] {
                let v = Placing::Oblique(Oblique {
                    along,
                    nearer,
                    ..o.clone()
                });
                for lane in [7, 3, 5] {
                    for distance in (-40..200).step_by(7) {
                        for height in [0, 9, -3] {
                            let at = At {
                                across: None,
                                lane,
                                distance,
                                height,
                            };
                            let p = v.point(at).unwrap().unwrap();
                            let b = v.back([p.x, p.y], height).unwrap();
                            assert_eq!((b.lane, b.height), (lane, height));
                            // A step under a pixel gives two distances one
                            // pixel.
                            assert!((b.distance - distance).abs() <= 1, "{at:?} {b:?}");
                        }
                    }
                }
            }
        }
        let still = Placing::Oblique(Oblique {
            lanes: vec![0],
            ..Oblique::default()
        });
        assert_eq!(still.back([0, 0], 0), None);
    }

    /// GitHub issue 330: a lane meets the point of each of its places at
    /// that place, whichever of its two numbers is left to find, in both
    /// kinds of view.
    #[test]
    fn a_lane_meets_a_point_at_its_place() {
        let c = hall();
        let step = |v: &Placing, at: At| match v {
            Placing::Oblique(_) => 1,
            _ => {
                let p = &c;
                let z = p.depth(at.distance);
                let near = p.across(at.lane).unwrap().abs().min(p.height - at.height);
                z * z / (2 * SUB * p.focal * near) + 1
            }
        };
        // The fixed camera, and the same one as a camera that could turn.
        let same = Placing::Camera(c.camera());
        for v in [tilt(), Placing::Perspective(c.clone()), same] {
            for lane in v.lanes() {
                for distance in (-60..300).step_by(7) {
                    for height in [0, 9, 31] {
                        let at = At {
                            across: None,
                            lane,
                            distance,
                            height,
                        };
                        let p = v.point(at).unwrap().unwrap();
                        let near = step(&v, at);
                        for (d, h) in [
                            (Some(distance), Some(height)),
                            (None, Some(height)),
                            (Some(distance), None),
                            (None, None),
                        ] {
                            let (off, b) = v.meet([p.x, p.y], lane, d, h).unwrap();
                            assert!(off <= 256, "{at:?} {b:?}: {off}");
                            assert_eq!(b.lane, lane);
                            assert!((b.distance - distance).abs() <= near, "{at:?} {b:?}");
                            assert!((b.height - height).abs() <= near, "{at:?} {b:?}");
                        }
                    }
                }
            }
        }
        // A wall straight ahead of the camera is seen edge on.
        let mut c = hall();
        c.tracks.push([2, 0]);
        let v = Placing::Perspective(c);
        assert_eq!(v.meet([128 * SUB, 100 * SUB], 2, None, None), None);
        assert!(v.meet([128 * SUB, 100 * SUB], 2, None, Some(0)).is_some());
        // The sky meets no ground, and a lane the view has not got nothing.
        assert_eq!(v.meet([128 * SUB, 40 * SUB], 0, None, Some(0)), None);
        assert_eq!(v.meet([128 * SUB, 100 * SUB], 9, None, Some(0)), None);
    }

    /// The lanes end half a lane past the outer ones.
    #[test]
    fn a_point_past_the_outer_lanes_is_on_none() {
        // The front lane is at 200 and each is 40 and a half further up.
        let v = tilt();
        let on = |y: i64| v.on_lanes([90 * SUB, y * SUB], 0);
        assert!(on(200) && on(219) && !on(221));
        assert!(on(119) && on(100) && !on(98));
        // The camera's tracks are at -80 and 40 across, so the ground is
        // from -140 to 100: at row 140 a step across is a pixel.
        let v = Placing::Perspective(hall());
        let on = |x: i64, y: i64| v.on_lanes([(128 + x) * SUB, y * SUB], 0);
        assert!(!on(-141, 140) && on(-139, 140) && on(99, 140) && !on(101, 140));
        assert!(!on(0, 80) && !on(0, 20));
    }

    fn hall() -> Perspective {
        Perspective {
            vanish: [128, 80],
            focal: 200,
            height: 60,
            eye: -100,
            less: true,
            tracks: vec![[0, -80], [1, 40]],
        }
    }

    /// GitHub issue 311: a camera's lane is a line to the vanishing point,
    /// and a thing on it is smaller the farther it is.
    #[test]
    fn a_perspective_view_puts_a_place_on_its_lane_s_line() {
        let v = Placing::Perspective(hall());
        let at = |lane, distance, height| {
            v.point(At {
                across: None,
                lane,
                distance,
                height,
            })
            .unwrap()
        };
        // 200 in front is drawn at its own size: 80 left of the vanishing
        // point and 60 under it.
        let own = Point {
            turn: 0,
            x: (128 - 80) * SUB,
            y: (80 + 60) * SUB,
            scale: ONE,
        };
        assert_eq!(at(0, 100, 0), Some(own));
        // Twice as far is half of all three, and 30 up is half the way.
        let half = Point {
            turn: 0,
            x: (128 - 40) * SUB,
            y: (80 + 30) * SUB,
            scale: ONE / 2,
        };
        assert_eq!(at(0, 300, 0), Some(half));
        assert_eq!(at(0, 300, 30).unwrap().y, (80 + 15) * SUB);
        // Behind the camera, beside it and at the glass: not drawn.
        for d in [-101, -100, -98] {
            assert_eq!(at(0, d, 0), None, "{d}");
        }
        assert!(at(0, -96, 0).is_some());
        // Every distance of a lane is on one line, to a sixteenth.
        for d in (-90..2000).step_by(13) {
            for (lane, across) in [(0, -80), (1, 40)] {
                let p = at(lane, d, 0).unwrap();
                let (dx, dy) = (p.x - 128 * SUB, p.y - 80 * SUB);
                assert!((dx * 60 - dy * across).abs() <= 60 + 80, "{lane} {d}");
            }
        }
        assert!(
            v.point(At {
                lane: 7,
                ..At::default()
            })
            .is_err()
        );
        // The other way: the larger distance is nearer.
        let back = Placing::Perspective(Perspective {
            eye: 500,
            less: false,
            ..hall()
        });
        let p = |distance| {
            back.point(At {
                distance,
                ..At::default()
            })
            .unwrap()
        };
        assert_eq!(p(300), Some(own));
        assert_eq!(p(501), None);
    }

    /// A point of a camera's screen turned back is its place, as near as a
    /// sixteenth of a pixel tells (GitHub issue 330 reads a pointer by it).
    #[test]
    fn a_perspective_view_turns_a_point_back_to_its_place() {
        for (eye, less) in [(-100, true), (900, false)] {
            let c = Perspective {
                eye,
                less,
                ..hall()
            };
            let v = Placing::Perspective(c.clone());
            for lane in [0, 1] {
                for distance in (-90..800).step_by(11) {
                    // On the ground, over it, and over the camera.
                    for height in [0, 25, 90] {
                        let at = At {
                            across: None,
                            lane,
                            distance,
                            height,
                        };
                        let p = v.point(at).unwrap().unwrap();
                        let b = v.back([p.x, p.y], height).unwrap();
                        assert_eq!((b.lane, b.height), (lane, height), "{at:?}");
                        let z = c.depth(distance);
                        let step = z * z / (2 * SUB * c.focal * (c.height - height).abs()) + 1;
                        assert!((b.distance - distance).abs() <= step, "{at:?} {b:?}");
                    }
                }
            }
            // The horizon and the sky have no ground.
            assert_eq!(v.back([100 * SUB, 80 * SUB], 0), None);
            assert_eq!(v.back([100 * SUB, 20 * SUB], 0), None);
            assert_eq!(v.back([100 * SUB, 100 * SUB], c.height), None);
        }
    }

    /// GitHub issue 329: the lines of a floor and a ceiling are where the
    /// camera puts a thing that stands on them, and leave no gap.
    #[test]
    fn a_plane_s_lines_are_where_the_view_puts_its_places() {
        for (eye, less, camera) in [(-100, true, 60), (900, false, 60), (-100, true, 25)] {
            let c = Perspective {
                eye,
                less,
                height: camera,
                ..hall()
            };
            let v = Placing::Perspective(c.clone());
            for (height, rows) in [(0, 80..224), (110, 0..80)] {
                // One picture is longer than the plane is seen, but for
                // the last rows before the horizon.
                let plane = Plane {
                    height,
                    along: 4096,
                    across: 64,
                    size: [128, 4096],
                };
                let l = c.plane(&plane, [256, 224]);
                for row in rows.clone() {
                    let on: Vec<_> = l.iter().filter(|l| l[0] == row).collect();
                    assert!(!on.is_empty() && on.len() <= 66, "{row}: {}", on.len());
                    // From edge to edge with no gap.
                    let edge = |l: &[i64; 4], side: i64| {
                        (128 + side * 64 * l[2] / 1024) as f64
                            + l[3] as f64 / 16.0
                            + side as f64 * (64 * l[2] % 1024) as f64 / 1024.0
                    };
                    assert!(edge(on[0], -1) <= 0.0, "{row}");
                    assert!(edge(on[on.len() - 1], 1) >= 256.0, "{row}");
                    for w in on.windows(2) {
                        assert!(edge(w[1], -1) <= edge(w[0], 1), "{row}");
                    }
                    // The distance the line shows is on the row.
                    let mut away = (4096 * 16 - 1 - on[0][1]) / 16;
                    if away > 2048 {
                        away -= 4096;
                    }
                    let distance = if less { away } else { -away };
                    let z = c.depth(distance);
                    if (row - 80).abs() * 1000 > (camera - height).abs() * 200 {
                        assert!(z > 0, "{row}: {z}");
                        let y = v.point(At {
                            across: None,
                            height,
                            distance,
                            lane: 0,
                        });
                        // At the glass there is no place, and there the
                        // plane is off the window.
                        let y = y.unwrap().unwrap().y;
                        let next = c.row(height, z + 1);
                        let (lo, hi) = (y.min(next), y.max(next));
                        let mid = row * SUB + SUB / 2;
                        assert!(lo - 1 <= mid && mid <= hi + 1, "{row}: {lo} {mid} {hi}");
                    }
                }
                assert!(l.iter().all(|l| rows.contains(&l[0])));
            }
            // Seen edge on it is not there.
            let edge = Plane {
                height: camera,
                along: 64,
                across: 64,
                size: [16, 16],
            };
            assert!(c.plane(&edge, [256, 224]).is_empty());
        }
    }

    /// GitHub issue 341: each line of a turned plane shows, at every column
    /// of its row, the point of the picture the camera sees there, worked
    /// out here from the ray through the pixel; and a floor and a ceiling
    /// with no turn are the plane as it is drawn unturned.
    #[test]
    fn a_turned_plane_s_lines_are_what_the_camera_sees() {
        let size = [256, 224];
        for (eye, less, height) in [(-100, true, 0), (900, false, 0), (-100, true, 110)] {
            let c = Perspective {
                eye,
                less,
                ..hall()
            };
            let p = Plane {
                height,
                along: 300,
                across: 180,
                size: [96, 128],
            };
            let rows = if height == 0 { 80..224 } else { 0..80 };
            for deg in [0, 1, 45, 90, 137, 180, 270, 359] {
                let turn = gp_sim::Fx::from_raw(65536 * deg / 360);
                let l = c.turned(&p, turn, size);
                assert_eq!(
                    l.iter().map(|l| l[0]).collect::<Vec<_>>(),
                    rows.clone().collect::<Vec<_>>()
                );
                let (sin, cos) = (turn.raw() as f64 / 65536.0 * std::f64::consts::TAU).sin_cos();
                for [row, x, y, dx, dy, ex, ey, _] in l {
                    for col in [0, 90, 128, 255] {
                        let gx = col as f64 + 0.5;
                        let z = f64::from((c.height - height).abs() as i32) * c.focal as f64
                            / (row as f64 + 0.5 - 80.0).abs();
                        let right = (gx - c.vanish[0] as f64) * z / c.focal as f64;
                        // Turned to the right, ahead is that much to the right.
                        let ahead = z * cos - right * sin + if less { eye } else { -eye } as f64;
                        let side = z * sin + right * cos;
                        let want = [48.0 + 96.0 * side / 180.0, 128.0 - 128.0 * ahead / 300.0];
                        let got = [(x, dx, 96.0), (y, dy, 128.0)]
                            .map(|(at, d, wide)| ((at as f64 + d as f64 * gx) / 65536.0, wide));
                        for k in 0..2 {
                            let (got, wide) = got[k];
                            let off = (got - want[k]).rem_euclid(wide);
                            let off = off.min(wide - off);
                            // The table's sine is within 2/65536 of the true
                            // one, which far off is more of the picture.
                            let most = 0.01 + z * 4.0 / 65536.0;
                            assert!(off <= most, "{deg} {row} {col}: {got} {} {off}", want[k]);
                        }
                    }
                    // One row down is the next row's middle, near the camera.
                    let far = (row - 80).abs();
                    if (60..140).contains(&far) {
                        let next = c.turned(&p, turn, size);
                        let next = next.iter().find(|l| l[0] == row + 1).unwrap();
                        for (at, to, d, e, wide) in [
                            (x, next[1], (dx, next[3]), ex, 96.0),
                            (y, next[2], (dy, next[4]), ey, 128.0),
                        ] {
                            // At the window's middle.
                            let got = (at + d.0 * 128 + e) as f64 / 65536.0;
                            let want = (to + d.1 * 128) as f64 / 65536.0;
                            let off = (got - want).rem_euclid(wide);
                            assert!(off.min(wide - off) < 0.05, "{deg} {row}: {got} {want}");
                        }
                    }
                }
            }
            // With no turn, the row of the picture a plane's own line has.
            let flat = c.plane(&p, size);
            for l in c.turned(&p, gp_sim::Fx::ZERO, size) {
                let own = flat.iter().find(|f| f[0] == l[0]).unwrap();
                let off = (l[2] / (FINE / SUB) - own[1]).rem_euclid(128 * SUB);
                assert!(off <= 1 || off >= 128 * SUB - 1, "{l:?} {own:?}");
                assert_eq!(l[4], 0);
            }
            let edge = Plane {
                height: c.height,
                ..p
            };
            assert!(c.turned(&edge, turn_of(1), size).is_empty());
        }
        // Numbers at their limits hold.
        let c = Perspective {
            vanish: [-MOST, 10],
            focal: MOST,
            height: MOST,
            eye: MOST,
            less: true,
            tracks: vec![],
        };
        let p = Plane {
            height: -MOST,
            along: 1,
            across: 1,
            size: [PLANE_SIDE; 2],
        };
        assert_eq!(c.turned(&p, turn_of(33), size).len(), 214);
    }

    fn turn_of(deg: i64) -> gp_sim::Fx {
        gp_sim::Fx::from_raw(65536 * deg / 360)
    }

    #[test]
    fn a_perspective_view_sorts_by_distance_and_then_by_the_foot() {
        let v = Placing::Perspective(hall());
        let body = |lane, distance, height| Thing {
            across: None,
            piece: false,
            lane: Some(lane),
            distance,
            height,
            over_actors: false,
        };
        let things = [
            body(0, 50, 0),
            body(1, 300, 0),
            body(1, 50, 20),
            Thing {
                piece: true,
                lane: None,
                ..body(0, 0, 0)
            },
            body(0, 299, 0),
        ];
        // The wall, the far two, then at one distance the higher one
        // behind the one on the ground.
        assert_eq!(v.order(&things).unwrap(), [3, 1, 4, 2, 0]);
    }

    #[test]
    fn an_oblique_view_sorts_lanes_first_and_can_keep_the_board_s_order() {
        let Placing::Oblique(o) = tilt() else {
            unreachable!()
        };
        let body = |lane, distance| Thing {
            across: None,
            piece: false,
            lane: Some(lane),
            distance,
            height: 0,
            over_actors: false,
        };
        let post = |over_actors| Thing {
            piece: true,
            over_actors,
            ..body(3, 10)
        };
        let wall = Thing {
            lane: None,
            ..post(false)
        };
        let things = [
            body(5, 0),
            body(3, 90),
            body(3, 10),
            post(true),
            post(false),
            body(7, 999),
            wall,
        ];
        let by = |nearer| {
            Placing::Oblique(Oblique {
                nearer,
                ..o.clone()
            })
            .order(&things)
            .unwrap()
        };
        assert_eq!(by(Nearer::More), [6, 5, 4, 2, 3, 1, 0]);
        assert_eq!(by(Nearer::Less), [6, 5, 1, 4, 2, 3, 0]);
        // The bodies as the board lists them, between the pieces they
        // stand in front of and those that cover them.
        assert_eq!(by(Nearer::Board), [6, 5, 4, 1, 2, 3, 0]);
    }

    #[test]
    fn a_place_is_on_its_lane_s_line_and_sorts_by_it() {
        let lanes = [Lane {
            lane: 0,
            origin: [0, 100],
            along: [1, 0],
            up: [0, -1],
            nearer_less: false,
        }];
        let at = At {
            across: None,
            lane: 0,
            distance: 30,
            height: 12,
        };
        assert_eq!(screen(&lanes, at).unwrap(), [30, 88]);
        assert!(screen(&lanes, At { lane: 3, ..at }).is_err());
        let actor = |distance| Thing {
            across: None,
            piece: false,
            lane: Some(0),
            distance,
            height: 0,
            over_actors: false,
        };
        let door = Thing {
            across: None,
            piece: true,
            lane: Some(0),
            distance: 50,
            height: 0,
            over_actors: true,
        };
        assert_eq!(
            order(&lanes, &[actor(60), door, actor(40)]).unwrap(),
            [2, 1, 0]
        );
    }
}
