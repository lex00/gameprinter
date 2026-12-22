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
//! place on the ground under a point of the screen.

/// A place in the game's terms on one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct At {
    pub lane: i64,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thing {
    /// Whether it is a room's piece (else an actor).
    pub piece: bool,
    /// Its lane. None: behind every lane (a back wall).
    pub lane: Option<i64>,
    pub distance: i64,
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
fn tie(t: &Thing) -> u8 {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
    pub scale: i64,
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

/// A view that places what it draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placing {
    Oblique(Oblique),
}

/// `n / d` to the nearest whole number, a half up. `d` is over 0.
#[must_use]
pub fn round(n: i64, d: i64) -> i64 {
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
        }
    }

    /// The point of the screen the foot of a thing at `at` stands on. An
    /// oblique view's is a whole game pixel, so a picture is moved and
    /// never sampled again. None: it is not in front of the view, and is
    /// not drawn. An error names a lane the view has not got.
    pub fn point(&self, at: At) -> Result<Option<Point>, String> {
        match self {
            Placing::Oblique(o) => {
                let [x, y] = o
                    .exact(o.deep(at.lane)?, at.distance, at.height)
                    .map(|v| round(v, ONE) * SUB);
                Ok(Some(Point { x, y, scale: ONE }))
            }
        }
    }

    /// The place at `height` under the point `[x, y]` of the screen (in
    /// [`SUB`] parts of a game pixel), what [`Placing::point`] turns round:
    /// the nearest lane, and the whole distance along it nearest the point.
    /// Of two lanes as near, the one in front. None when no place of the
    /// view is there (a view with no lane, or with no step along one).
    #[must_use]
    pub fn back(&self, [x, y]: [i64; 2], height: i64) -> Option<At> {
        match self {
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
                            },
                        ));
                    }
                }
                best.map(|(_, at)| at)
            }
        }
    }

    /// [`order`] for this view: the things of a frame back to front.
    pub fn order(&self, things: &[Thing]) -> Result<Vec<usize>, String> {
        let mut keyed = Vec::with_capacity(things.len());
        for (i, t) in things.iter().enumerate() {
            let key = match (self, t.lane) {
                (_, None) => (0, 0),
                (Placing::Oblique(o), Some(n)) => (
                    o.lanes.len() as i64 - o.deep(n)?,
                    match o.nearer {
                        Nearer::More => t.distance,
                        Nearer::Less => -t.distance,
                        Nearer::Board => 0,
                    },
                ),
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
            let Placing::Oblique(o) = tilt();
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

    #[test]
    fn an_oblique_view_sorts_lanes_first_and_can_keep_the_board_s_order() {
        let Placing::Oblique(o) = tilt();
        let body = |lane, distance| Thing {
            piece: false,
            lane: Some(lane),
            distance,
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
            lane: 0,
            distance: 30,
            height: 12,
        };
        assert_eq!(screen(&lanes, at).unwrap(), [30, 88]);
        assert!(screen(&lanes, At { lane: 3, ..at }).is_err());
        let actor = |distance| Thing {
            piece: false,
            lane: Some(0),
            distance,
            over_actors: false,
        };
        let door = Thing {
            piece: true,
            lane: Some(0),
            distance: 50,
            over_actors: true,
        };
        assert_eq!(
            order(&lanes, &[actor(60), door, actor(40)]).unwrap(),
            [2, 1, 0]
        );
    }
}
