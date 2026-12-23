//! The check of a view that places what it draws (GitHub issue 310; `gp
//! theme view check`): what of one frame is not where the view and the
//! board say it is. The frame is drawn twice, by the view and as the board
//! lays it out ([`Art::without_view`]), and the two are held to each other:
//!
//! - every body drawn has a place, or is listed as drawn over
//!   (`#+ drawn_over`);
//! - every lane read is one of the view's;
//! - where the theme says the board's own lanes (`#+ board_lane`), the
//!   board's point for a body's place is its picture's top left;
//! - every draw of a placed body is inside the window, when the game's own
//!   picture is;
//! - every draw of a body moved as the body did;
//! - where two bodies of one lane overlap on the board, the one the board
//!   paints later is painted later. Not of a camera's view: there the
//!   nearer is in front.
//!
//! A camera that moves passes things by (`#+ view camera`), so none has to
//! stay inside its window, and a place so far across on no lane has no point
//! of the board's.

use super::depth::{Fields, Where};
use super::{ART_SUB, Art, ArtDraw, Holds, Painter};
use crate::place::{self, Placing};
use crate::view::Framed;
use crate::{Draw, Present};

/// Which rule a frame breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    NoPlace,
    NoLane,
    BoardPoint,
    OutOfWindow,
    Part,
    Order,
}

impl Rule {
    /// The rule's name in the check's JSON.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Rule::NoPlace => "no_place",
            Rule::NoLane => "no_lane",
            Rule::BoardPoint => "board_point",
            Rule::OutOfWindow => "out_of_window",
            Rule::Part => "part",
            Rule::Order => "order",
        }
    }
}

/// One thing wrong with a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub rule: Rule,
    /// The body's number in the scene, and the picture it shows.
    pub body: usize,
    pub pic: u32,
    /// The numbers it was found by, in words.
    pub says: String,
}

/// A look's view and the same look without it, made once for every frame.
pub struct Check {
    plain: Art,
}

/// The box a draw covers, its transform done, `[x0, y0, x1, y1]` in
/// sixteenths.
fn bounds(d: &ArtDraw) -> [i64; 4] {
    let [x0, y0, x1, y1] = [d.x, d.y, d.x + d.w, d.y + d.h];
    let Some([a, b, c, e, tx, ty]) = d.transform else {
        return [x0, y0, x1, y1];
    };
    let mut out = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for (sx, sy) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        let (px, py) = (sx * d.w, sy * d.h);
        let two = 2 * place::ONE;
        let x = place::round((x0 + x1) * place::ONE + a * px + c * py, two) + tx;
        let y = place::round((y0 + y1) * place::ONE + b * px + e * py, two) + ty;
        out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    }
    out
}

fn overlap(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn px(v: [i64; 4]) -> String {
    let p = |n: i64| format!("{}", n as f64 / ART_SUB as f64);
    format!("{},{} to {},{}", p(v[0]), p(v[1]), p(v[2]), p(v[3]))
}

impl Check {
    #[must_use]
    pub fn new(art: &Art) -> Self {
        Check {
            plain: art.without_view(),
        }
    }

    /// What is wrong with the frame `f` of `art`, drawn as
    /// [`Painter::frame_by`] draws it. Nothing on a screen no placing view
    /// draws.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn frame(
        &self,
        painter: &Painter,
        art: &Art,
        p: &Present,
        f: &Framed,
        height: u32,
        counters: Holds,
        fields: Fields,
    ) -> Vec<Fault> {
        let s = &*art.rested(&f.scene);
        let mut out = Vec::new();
        if !art.places(s.level) {
            return out;
        }
        let puts = painter.puts(art, p, f, counters, fields);
        let board = painter.frame_by(&self.plain, p, f, height, counters, fields);
        let placed = painter.frame_by(art, p, f, height, counters, fields);
        let of = |draws: &[ArtDraw], i: usize| -> Vec<(usize, ArtDraw)> {
            draws
                .iter()
                .enumerate()
                .filter(|(_, d)| d.by == Some(i))
                .map(|(n, d)| (n, d.clone()))
                .collect()
        };
        let window = [
            0,
            0,
            i64::from(f.window.w) * ART_SUB,
            i64::from(height) * ART_SUB,
        ];
        let inside = |b: [i64; 4]| {
            b[0] >= window[0] && b[1] >= window[1] && b[2] <= window[2] && b[3] <= window[3]
        };
        // Each placed body: its lane, its box on the board, and when each
        // of the two frames paints it first.
        let mut stood: Vec<(usize, i64, [i64; 4], usize, usize)> = Vec::new();
        for (i, b) in s.bodies.iter().enumerate() {
            let Some(b) = b else { continue };
            let was = of(&board.draws, i);
            if was.is_empty() {
                continue;
            }
            let mut fault = |rule, says: String| {
                out.push(Fault {
                    rule,
                    body: i,
                    pic: b.pic,
                    says,
                });
            };
            let Some(put) = puts[i] else {
                if !art.depth.drawn_over(b.pic) {
                    fault(
                        Rule::NoPlace,
                        "it has no place it can read, and is not listed as drawn over".into(),
                    );
                }
                continue;
            };
            if put.to == Where::NoLane {
                fault(
                    Rule::NoLane,
                    format!("its lane is {}, which the view has not got", put.at.lane),
                );
                continue;
            }
            if put.owner == i && put.at.across.is_none() && !art.rules.depth.board.is_empty() {
                match place::screen(&art.rules.depth.board, put.at) {
                    Err(_) => fault(
                        Rule::BoardPoint,
                        format!("the board's lanes have no lane {}", put.at.lane),
                    ),
                    Ok([x, y]) if [x, y] != [b.x, b.y] => fault(
                        Rule::BoardPoint,
                        format!(
                            "the board's point for lane {}, distance {}, height {} is {x},{y}, and its picture is at {},{}",
                            put.at.lane, put.at.distance, put.at.height, b.x, b.y
                        ),
                    ),
                    Ok(_) => {}
                }
            }
            let now = of(&placed.draws, i);
            let mut want: Vec<ArtDraw> = was.iter().map(|(_, d)| d.clone()).collect();
            want.retain_mut(|d| put.carry(d));
            // A picture by the angle it is seen from is no picture the board's
            // side has.
            if art.depth.has_angles(b.pic) {
                want.clear();
                want.extend(now.iter().map(|(_, d)| d.clone()));
            }
            if let Some(k) =
                (0..want.len().max(now.len())).find(|&k| want.get(k) != now.get(k).map(|(_, d)| d))
            {
                fault(
                    Rule::Part,
                    format!(
                        "draw {} of it is not where its body's place takes it",
                        k + 1
                    ),
                );
            }
            if !matches!(art.rules.depth.placing, Some(Placing::Camera(_)))
                && inside(own_box(p, b, f))
                && let Some((_, d)) = now.iter().find(|(_, d)| !inside(bounds(d)))
            {
                fault(
                    Rule::OutOfWindow,
                    format!(
                        "at lane {}, distance {}, height {} it is drawn at {}, not inside the window",
                        put.at.lane,
                        put.at.distance,
                        put.at.height,
                        px(bounds(d))
                    ),
                );
            }
            if put.owner == i
                && let (Some((a, d)), Some((z, _))) = (was.first(), now.first())
            {
                stood.push((i, put.at.lane, bounds(d), *a, *z));
            }
        }
        // From a camera one lane's bodies are apart by their distance, and
        // the nearer is in front whatever the board does.
        if art
            .rules
            .depth
            .placing
            .as_ref()
            .is_some_and(Placing::on_window)
        {
            return out;
        }
        for (k, a) in stood.iter().enumerate() {
            for b in &stood[k + 1..] {
                if a.1 == b.1 && overlap(a.2, b.2) && (a.3 < b.3) != (a.4 < b.4) {
                    let (over, under) = if a.3 < b.3 { (b, a) } else { (a, b) };
                    out.push(Fault {
                        rule: Rule::Order,
                        body: over.0,
                        pic: s.bodies[over.0].map_or(0, |d| d.pic),
                        says: format!(
                            "the board paints it over body {} on lane {}, and the view under it",
                            under.0, over.1
                        ),
                    });
                }
            }
        }
        out
    }
}

/// The box of the game's own picture in the window, in sixteenths.
fn own_box(p: &Present, b: &Draw, f: &Framed) -> [i64; 4] {
    let [w, h] = p
        .pictures
        .get(b.pic as usize)
        .map_or([0, 0], |x| x.size.map(i64::from));
    let (x, y) = (b.x - f.window.x, b.y - f.window.y);
    [x, y, x + w, y + h].map(|v| v * ART_SUB)
}
