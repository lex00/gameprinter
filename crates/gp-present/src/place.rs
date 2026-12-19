//! Places in the game's terms, as a runtime draws by them (GitHub issues
//! 296 and 297): a thing is on a lane, a distance along it and a height
//! over it; a flat view puts it on the screen; and things are drawn back
//! to front by their places. A theme's records (gp-theme-records' `place`)
//! hold the same numbers and sort through [`order`], so the record and
//! the painter can't disagree.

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
        // At one place: pieces actors stand in front of, then actors, then
        // pieces that cover them.
        let tie = match (t.piece, t.over_actors) {
            (true, false) => 0,
            (false, _) => 1,
            (true, true) => 2,
        };
        keyed.push((rank, near, tie, i));
    }
    keyed.sort_unstable();
    Ok(keyed.into_iter().map(|(_, _, _, i)| i).collect())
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
