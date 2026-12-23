//! Particles: many small pictures or dots, each worked out from numbers
//! alone (GitHub issue 337), so a replay, the page and the tools show the
//! same ones frame for frame. Whole numbers only, and nothing here is kept
//! between frames.
//!
//! - [`Styled`]: the four styles of a theme's `particles` effect
//!   (docs/formats/theme.md), over the screen or around bodies, worked out
//!   from the game's frame ([`drawn`]).
//! - [`Emitter`]: a burst's particles, worked out from the frame and the
//!   place of the event that started it ([`Burst`]) and the emitter's seed.
//!
//! Either gives draws of the frame's list ([`ArtDraw`]): a box of a colour
//! or a picture, with its strength.

use gp_sim::fx::FRAC_BITS;
use gp_sim::trig::{cos, sin};
use gp_sim::{Fx, Spec, World};

use crate::Present;
use crate::art::{ART_SUB, ArtDraw, Src};
use crate::view::Window;

/// The longest a particle of a burst lives, in frames.
pub const MOST_LIFE: i64 = 600;

/// The most particles one burst has.
pub const MOST_COUNT: u32 = 256;

/// The most bursts kept at once: past it the oldest goes.
pub const MOST_BURSTS: usize = 64;

/// The most particles of bursts one frame draws: the newest bursts first.
pub const MOST_DRAWN: usize = 4096;

/// The fastest a particle goes, in [`SPEED`]ths of a game pixel a frame.
pub const MOST_SPEED: i64 = 64 * SPEED;

/// Parts of a game pixel a speed and a pull are in.
pub const SPEED: i64 = 256;

/// A hash of three numbers to 24 bits: the same everywhere, from 32-bit
/// whole numbers.
#[must_use]
pub fn hash24(seed: u32, i: u32, salt: u32) -> u32 {
    let mut x = seed
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(i.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(salt.wrapping_mul(0xC2B2_AE35));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x >> 8
}

/// Bits of [`hash24`]'s number.
const UNIT: u32 = 24;

/// `n` times a [`hash24`] number taken as a part of one.
fn part(hash: i64, n: i64) -> i64 {
    (hash * n) >> UNIT
}

/// A box of one colour, in sixteenths of a game pixel.
fn dot(color: [u8; 3], [x, y, w, h]: [i64; 4], alpha: i64) -> ArtDraw {
    let mut d = ArtDraw::new(Src::Fill(color), x, y, w, h);
    d.alpha = alpha.clamp(0, 255) as u8;
    d
}

/// How the particles of a theme's `particles` effect move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Slow drifting dots that blink, over the screen or around a body.
    Fireflies,
    /// Falling dots that sway.
    Snow,
    /// Fast slanted streaks.
    Rain,
    /// Short-lived dots thrown up from a body's feet.
    Sparks,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Fireflies, Style::Snow, Style::Rain, Style::Sparks];
}

/// A theme's `particles` effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Styled {
    pub style: Style,
    pub color: [u8; 3],
    pub count: u32,
    pub seed: u32,
}

/// A `particles` effect of the look, and what it follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Follow {
    pub styled: Styled,
    /// The spec's kinds whose bodies it is around. None: over the screen.
    pub kinds: Option<Vec<usize>>,
}

/// `num / den` in 32 fractional bits, for a number that grows by it a
/// frame.
const fn q32(num: i64, den: i64) -> i64 {
    ((num << 32) + den / 2) / den
}

/// Radians a frame as turns in 32 fractional bits: `n` thousandths over a
/// whole turn, 6283.185307 of them.
const fn turns(n: i64) -> i64 {
    q32(n * 1_000_000, 6_283_185_307)
}

impl Styled {
    /// Its particles at `frame` in the boxes (x, y, width and height in game
    /// pixels) it is over: the bodies' it follows, or the one of the screen.
    /// Each is on whole game pixels.
    #[must_use]
    pub fn draws(&self, frame: u64, boxes: &[[i64; 4]], follows: bool) -> Vec<ArtDraw> {
        let t = (frame % 1_000_000) as i64;
        // Places below are in raw fixed point (16 bits).
        let one = Fx::ONE.0;
        let wave = |rate: i64, phase: i64| sin(Fx(((t * rate) >> 16) + (phase >> (UNIT - 16)))).0;
        let mut out = Vec::new();
        for (b, &[bx, by, bw, bh]) in (0u32..).zip(boxes) {
            let (bw, bh) = (bw.max(1), bh.max(1));
            for i in 0..self.count {
                let k = i.wrapping_add(b.wrapping_mul(1000));
                let [u, v, w] = [1, 2, 3].map(|s| i64::from(hash24(self.seed, k, s)));
                let (x, y, h, alpha) = match self.style {
                    Style::Fireflies => {
                        let r = if follows { 12 } else { 0 };
                        let (ww, hh) = ((bw + 2 * r) * one, (bh + 2 * r) * one);
                        let quarter = 1 << (UNIT - 2);
                        (
                            (part(u, ww) + 6 * wave(turns(20), w)).rem_euclid(ww) - r * one,
                            (part(v, hh) + 4 * wave(turns(17), u + quarter)).rem_euclid(hh)
                                - r * one,
                            1,
                            255 * (one + wave(turns(50), w)) / (2 * one),
                        )
                    }
                    Style::Snow => (
                        (part(u, bw * one) + 3 * wave(turns(30), w)).rem_euclid(bw * one),
                        (part(v, bh * one) + ((t * (q32(3, 10) + part(w, q32(4, 10)))) >> 16))
                            .rem_euclid(bh * one),
                        1,
                        230,
                    ),
                    Style::Rain => (
                        (part(u, bw * one) - t * one).rem_euclid(bw * one),
                        (part(v, bh * one) + ((t * (q32(3, 1) + part(w, q32(2, 1)))) >> 16))
                            .rem_euclid(bh * one),
                        4,
                        153,
                    ),
                    Style::Sparks => {
                        let life = 30 * one;
                        let age = (t * one + part(w, life)).rem_euclid(life);
                        (
                            part(u, bw * one) + part(v, age * 6 / 10) - age * 3 / 10,
                            bh * one - age * 8 / 10 - part(v, age) + age * age / one / 50,
                            1,
                            255 - 255 * age / life,
                        )
                    }
                };
                let px = |q: i64| (q >> FRAC_BITS) * ART_SUB;
                out.push(dot(
                    self.color,
                    [
                        bx * ART_SUB + px(x),
                        by * ART_SUB + px(y),
                        ART_SUB,
                        h * ART_SUB,
                    ],
                    alpha,
                ));
            }
        }
        out
    }
}

/// The particles of the look's `particles` effects on this frame, placed in
/// the window: `camera` is the scene's. A look with none has none.
#[must_use]
pub fn drawn(p: &Present, spec: &Spec, w: &World, camera: [i64; 2], win: &Window) -> Vec<ArtDraw> {
    let [cx, cy] = [camera[0] - win.x, camera[1] - win.y];
    let view = spec
        .cameras
        .first()
        .map_or(p.screen.size.map(i64::from), |c| c.size);
    let mut out = Vec::new();
    for f in &p.emitters {
        let boxes: Vec<[i64; 4]> = match &f.kinds {
            None => vec![[cx, cy, view[0], view[1]]],
            Some(kinds) => w
                .bodies
                .iter()
                .filter(|b| b.active() && kinds.contains(&b.kind))
                .map(|b| {
                    let [bw, bh] = spec.kinds[b.kind].size.map(Fx::floor);
                    [b.x.floor() - win.x, b.y.floor() - win.y, bw, bh]
                })
                .collect(),
        };
        out.extend(f.styled.draws(w.frame, &boxes, f.kinds.is_some()));
    }
    out
}

/// A burst an event started, as a frame's scene holds it: which effect of
/// the presentation, where, and how long ago. What it looks like is the
/// look's ([`Emitter`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Burst {
    /// By index into [`Present::effects`].
    pub effect: usize,
    /// The game's frame its event fired on, and how many bursts started on
    /// that frame before it: with the emitter's seed, what tells two bursts
    /// apart.
    pub frame: u64,
    pub nth: u32,
    /// Frames since, not counting those a state froze the world on.
    pub age: u32,
    /// Where it started, in world pixels.
    pub at: [i64; 2],
    /// The event's entity, by index into the world's bodies as it fired.
    pub entity: Option<usize>,
}

impl Burst {
    /// What names it among the others of its game.
    pub(crate) fn key(&self) -> (u64, u32) {
        (self.frame, self.nth)
    }
}

/// What a burst's particles are and how they fly. Speeds are in [`SPEED`]ths
/// of a game pixel a frame, angles in degrees, 0 to the right and 90 down,
/// clockwise as a game's own (docs/game-maths.md). A pair is a range each
/// particle takes its own from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emitter {
    pub name: String,
    pub count: u32,
    /// Frames each lives.
    pub life: [i64; 2],
    pub speed: [i64; 2],
    pub angle: [i64; 2],
    /// Added to the speed down on each frame.
    pub pull: i64,
    /// The frames at the end of its life over which each fades out; 0 none.
    pub fade: i64,
    pub seed: u32,
    /// Each one's width and height, in game pixels.
    pub size: [i64; 2],
    pub shows: Shows,
}

/// What each particle of a burst is drawn as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    Color([u8; 3]),
    /// A picture of the look's.
    Art(String),
}

impl Emitter {
    /// What is wrong with its numbers, one line each.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut range = |what: &str, [a, b]: [i64; 2], from: i64, to: i64| {
            if a > b || a < from || b > to {
                out.push(format!(
                    "{what} is {a} to {b}; it is a range in {from} to {to}"
                ));
            }
        };
        let n = i64::from(self.count);
        range("count", [n, n], 1, MOST_COUNT.into());
        range("life", self.life, 1, MOST_LIFE);
        range("speed", self.speed, 0, MOST_SPEED);
        range("angle", self.angle, -720, 720);
        range("pull", [self.pull; 2], -MOST_SPEED, MOST_SPEED);
        range("fade", [self.fade; 2], 0, MOST_LIFE);
        for v in self.size {
            range("size", [v, v], 1, 256);
        }
        out
    }

    /// Reads a `#+ emitter` line's words after `emitter`: `NAME COUNT LIFE
    /// LIFE SPEED SPEED ANGLE ANGLE PULL FADE SEED W H color=RRGGBB|art=FILE`.
    pub(crate) fn read(w: &[&str]) -> Result<Emitter, ()> {
        let [
            name,
            count,
            l0,
            l1,
            s0,
            s1,
            a0,
            a1,
            pull,
            fade,
            seed,
            sw,
            sh,
            shows,
        ] = w
        else {
            return Err(());
        };
        let int = |s: &str| s.parse::<i64>().map_err(|_| ());
        let e = Emitter {
            name: (*name).to_owned(),
            count: count.parse().map_err(|_| ())?,
            life: [int(l0)?, int(l1)?],
            speed: [int(s0)?, int(s1)?],
            angle: [int(a0)?, int(a1)?],
            pull: int(pull)?,
            fade: int(fade)?,
            seed: seed.parse().map_err(|_| ())?,
            size: [int(sw)?, int(sh)?],
            shows: match shows.split_once('=') {
                Some(("color", c)) => Shows::Color(rgb(c).ok_or(())?),
                Some(("art", f)) if !f.is_empty() => Shows::Art(f.to_owned()),
                _ => return Err(()),
            },
        };
        if e.problems().is_empty() {
            Ok(e)
        } else {
            Err(())
        }
    }

    /// The line [`Emitter::read`] reads, after `#+ emitter `.
    #[must_use]
    pub fn words(&self) -> String {
        let shows = match &self.shows {
            Shows::Color([r, g, b]) => format!("color={r:02x}{g:02x}{b:02x}"),
            Shows::Art(f) => format!("art={f}"),
        };
        format!(
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {shows}",
            self.name,
            self.count,
            self.life[0],
            self.life[1],
            self.speed[0],
            self.speed[1],
            self.angle[0],
            self.angle[1],
            self.pull,
            self.fade,
            self.seed,
            self.size[0],
            self.size[1],
        )
    }

    /// The particles of burst `b` still alive, each drawn as `src` with the
    /// middle of its box at the burst's place, `room` the world's corner in
    /// the window (game pixels), and where it has flown from there.
    #[must_use]
    pub fn draws(&self, b: &Burst, src: Src, room: [i64; 2]) -> Vec<ArtDraw> {
        let t = i64::from(b.age);
        // The event's frame and its number that frame, into the seed.
        let salt = (b.frame as u32) ^ ((b.frame >> 32) as u32) ^ b.nth.rotate_left(20);
        let seed = self.seed ^ (hash24(salt, b.nth, 7) << 8) ^ hash24(salt, b.nth, 8);
        let of = |hash: u32, [from, to]: [i64; 2]| from + part(hash.into(), to - from + 1);
        let mut out = Vec::new();
        for i in 0..self.count {
            let h = |salt: u32| hash24(seed, i, salt);
            let left = of(h(3), self.life) - t;
            if left <= 0 {
                continue;
            }
            // The angle in turns, to a 65536th.
            let [from, to] = self.angle.map(|d| d * Fx::ONE.0 / 360);
            let angle = Fx(from + part(h(1).into(), to - from));
            let speed = of(h(2), self.speed);
            // To sixteenths of a pixel, down to the whole one below.
            let flown = |along: Fx| (speed * t * along.0) >> (FRAC_BITS + 4);
            let fell = (self.pull * t * (t - 1) / 2).div_euclid(SPEED / ART_SUB);
            let [w, high] = self.size.map(|v| v * ART_SUB);
            let mut d = ArtDraw::new(
                src,
                (b.at[0] + room[0]) * ART_SUB + flown(cos(angle)) - w / 2,
                (b.at[1] + room[1]) * ART_SUB + flown(sin(angle)) + fell - high / 2,
                w,
                high,
            );
            if left < self.fade {
                d.alpha = (255 * left / self.fade) as u8;
            }
            out.push(d);
        }
        out
    }
}

/// A colour as `RRGGBB`.
fn rgb(s: &str) -> Option<[u8; 3]> {
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

#[cfg(test)]
#[path = "particles_tests.rs"]
mod tests;
