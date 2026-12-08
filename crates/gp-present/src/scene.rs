//! A scene a look adds to a game (docs/formats/theme.md, "Scenes"):
//! pictures in layers, figures that cycle their frames, layers that slide
//! and a roll of text in the look's own letters, played by the shell with
//! the game held, as the settings screen holds it. The simulation never
//! reads a scene and a scene never reads the simulation: frame N of a scene
//! is the same picture whatever the game is doing.
//!
//! A look names a scene in its rules, `#+ scene NAME FILE [settings
//! TITLE...]` ([`crate::art::SceneRule`]), and may say when it starts by
//! itself, `#+ scene_when NAME ...` ([`crate::art::SceneWhen`], tested by a
//! [`Starter`]). The file is text, `gp-scene 1` on its first line and one
//! line each after it; `#` starts a note. Places and sizes are in game
//! pixels of the screen, speeds in sixteenths of a pixel a scene frame.
//!
//! - `clear R G B`: the colour under every layer (black without it).
//! - `before FRAMES`: the frames before the roll starts to move.
//! - `still X Y W H FILE`: a picture of the look's folder in a box.
//! - `cycle X Y W H FILE:FRAMES...`: pictures in a box, each held `FRAMES`
//!   scene frames (1 or more), over and over.
//! - `figure X Y N PICTURE:FRAMES... [flip]`: the look's picture of a game
//!   picture, the art, size and offset of its plain `pic` line, drawn `N`
//!   times that size (1 to 16) with the game picture's top left at `X Y`,
//!   cycling as `cycle` does; `flip` mirrors each picture where it is drawn.
//! - `slide X Y W H VX VY FILE [tile]`: a picture that moves `VX`, `VY`
//!   sixteenths of a pixel each frame from `X Y` (not both 0). Alone it
//!   leaves the screen by one edge and comes back by the other; with `tile`
//!   it repeats at its own size along the way it moves, with no gap.
//! - `roll LEFT RIGHT SPEED [scale=N] [gap=G]`, once: the text's lines are
//!   centred between `LEFT` and `RIGHT`, start under the screen's bottom
//!   edge once `before` frames have passed, and move up `SPEED` sixteenths
//!   of a pixel each frame (1 or more); the letters are drawn `N` times
//!   their size (1 to 16, 1 without it) with `G` pixels between lines (0
//!   without it).
//! - `text WORDS...`: a line of the roll, after the `roll` line; `text`
//!   alone is an empty line. Each character is drawn by the plain `pic`
//!   line of its letter's name ([`letter_name`]); a space is a gap of one
//!   letter.
//!
//! The `still`, `cycle`, `figure` and `slide` lines are layers, painted in
//! the order of their lines, the first at the back; the roll is painted
//! over them all. A scene ends when the last line of its roll has left the
//! top of the screen, or after `before` frames when it has no text
//! ([`Playing::length`]); a runtime ends it sooner on any button.
//!
//! [`Scene::read`] reads the file. [`Scene::playing`] resolves it against
//! a look (its art files by number, its `pic` lines), and
//! [`Playing::draws`] gives frame N's draws as [`ArtDraw`]s, the form
//! [`crate::art::Painter::frame`] gives, so a runtime paints a scene with
//! the code that paints a frame. Whole numbers only.

use crate::art::room::{cycle_at, cycle_steps};
use crate::art::{ART_SUB, ArtDraw, Holds, SceneWhen, Src};

/// The scene file's first line.
pub const SCENE_HEADER: &str = "gp-scene 1";

/// The most times its size a figure or the roll's letters are drawn.
pub const MAX_TIMES: i64 = 16;

/// One layer of a scene, with the number of its line in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layer {
    /// `still` (one step) and `cycle`: files in the box `[x, y, w, h]`,
    /// each held its frames.
    Cycle {
        rect: [i64; 4],
        steps: Vec<(String, u64)>,
        line: usize,
    },
    /// `figure`: the look's pictures of game pictures, `times` their size,
    /// the game picture's top left at `at`.
    Figure {
        at: [i64; 2],
        times: i64,
        steps: Vec<(String, u64)>,
        flip: bool,
        line: usize,
    },
    /// `slide`: a file in the box `[x, y, w, h]`, moved `v` sixteenths of a
    /// pixel each frame.
    Slide {
        rect: [i64; 4],
        v: [i64; 2],
        file: String,
        tile: bool,
        line: usize,
    },
}

/// The roll of text: where it is, how fast it moves, and its lines, each
/// with the number of its line in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roll {
    pub left: i64,
    pub right: i64,
    /// Sixteenths of a pixel a frame, 1 or more.
    pub speed: i64,
    pub scale: i64,
    pub gap: i64,
    pub lines: Vec<(usize, String)>,
    pub line: usize,
}

/// A scene file, as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scene {
    pub clear: [u8; 3],
    pub before: u64,
    pub layers: Vec<Layer>,
    pub roll: Option<Roll>,
}

/// The name of the picture that draws character `c` in a roll: `letter-C`
/// for an ASCII letter or digit, else `letter-xHHH`, its code in hex, the
/// names a board's text gives its letters. A space has none: it is a gap.
#[must_use]
pub fn letter_name(c: char) -> String {
    if c.is_ascii_alphanumeric() {
        format!("letter-{c}")
    } else {
        format!("letter-x{:03x}", c as u32)
    }
}

/// A string as JSON.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The scenes a look's rules name, as JSON for a runtime that reads their
/// files: `[[name, file, title], ...]`, the title the one of its row on the
/// settings screen, or null with none.
#[must_use]
pub fn rules_json(rules: &crate::art::ArtRules) -> String {
    let rows: Vec<String> = rules
        .scenes
        .iter()
        .map(|s| {
            format!(
                "[{},{},{}]",
                json_str(&s.name),
                json_str(&s.file),
                s.settings
                    .as_deref()
                    .map_or_else(|| "null".to_owned(), json_str)
            )
        })
        .collect();
    format!("[{}]", rows.join(","))
}

/// A list of file names as JSON.
#[must_use]
pub fn files_json(files: &[String]) -> String {
    let rows: Vec<String> = files.iter().map(|f| json_str(f)).collect();
    format!("[{}]", rows.join(","))
}

/// A scene's frame ([`crate::art::Art::scene_frame`]) as JSON, in the
/// shape a runtime reads a game frame of a large-art look in: `size`,
/// `scale`, `clear`, `draws` (each `[["art", file], x, y, w, h, flip_x,
/// flip_y, alpha, [], clip]`) and a null `backdrop`.
#[must_use]
pub fn frame_json(f: &crate::art::ArtFrame) -> String {
    let ints = |v: &[i64]| {
        let s: Vec<String> = v.iter().map(i64::to_string).collect();
        format!("[{}]", s.join(","))
    };
    let draws: Vec<String> = f
        .draws
        .iter()
        .filter_map(|d| {
            let Src::Art(i) = d.src else {
                return None;
            };
            Some(format!(
                "[[\"art\",{i}],{},{},{},{},{},{},{},[],{}]",
                d.x,
                d.y,
                d.w,
                d.h,
                d.flip_x,
                d.flip_y,
                d.alpha,
                d.clip.map_or_else(|| "null".to_owned(), |c| ints(&c))
            ))
        })
        .collect();
    format!(
        "{{\"size\":[{},{}],\"scale\":{},\"clear\":[{},{},{}],\"draws\":[{}],\"backdrop\":null}}",
        f.size[0],
        f.size[1],
        f.scale,
        f.clear[0],
        f.clear[1],
        f.clear[2],
        draws.join(",")
    )
}

impl Scene {
    /// Reads a scene file. A line it can't read is refused with its number
    /// and its words, and the scene with it.
    pub fn read(text: &str) -> Result<Scene, String> {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(SCENE_HEADER) {
            return Err(format!("not a scene (no `{SCENE_HEADER}` line)"));
        }
        let mut s = Scene::default();
        for (n, line) in lines.enumerate() {
            let line = line.trim();
            let w: Vec<&str> = line.split_whitespace().collect();
            s.line(&w, line, n + 2)
                .map_err(|()| format!("scene line {}: `{line}`", n + 2))?;
        }
        Ok(s)
    }

    fn line(&mut self, w: &[&str], whole: &str, line: usize) -> Result<(), ()> {
        let int = |s: &str| s.parse::<i64>().map_err(|_| ());
        let rect = |x: &str, y: &str, ww: &str, h: &str| -> Result<[i64; 4], ()> {
            let r = [int(x)?, int(y)?, int(ww)?, int(h)?];
            (r[2] > 0 && r[3] > 0).then_some(r).ok_or(())
        };
        let file = |f: &str| crate::art::inside(f).then(|| f.to_owned()).ok_or(());
        let times = |s: &str| {
            int(s)
                .ok()
                .filter(|n| (1..=MAX_TIMES).contains(n))
                .ok_or(())
        };
        match w {
            [] => {}
            [c, ..] if c.starts_with('#') => {}
            ["clear", r, g, b] => {
                let c = |s: &str| s.parse::<u8>().map_err(|_| ());
                self.clear = [c(r)?, c(g)?, c(b)?];
            }
            ["before", n] => self.before = n.parse().map_err(|_| ())?,
            ["still", x, y, ww, h, f] => self.layers.push(Layer::Cycle {
                rect: rect(x, y, ww, h)?,
                steps: vec![(file(f)?, 1)],
                line,
            }),
            ["cycle", x, y, ww, h, steps @ ..] => {
                let steps = cycle_steps(steps)?;
                if steps.iter().any(|(f, _)| !crate::art::inside(f)) {
                    return Err(());
                }
                self.layers.push(Layer::Cycle {
                    rect: rect(x, y, ww, h)?,
                    steps,
                    line,
                });
            }
            ["figure", x, y, n, steps @ ..] => {
                let (steps, flip) = match steps {
                    [most @ .., "flip"] => (most, true),
                    all => (all, false),
                };
                self.layers.push(Layer::Figure {
                    at: [int(x)?, int(y)?],
                    times: times(n)?,
                    steps: cycle_steps(steps)?,
                    flip,
                    line,
                });
            }
            ["slide", x, y, ww, h, vx, vy, f, rest @ ..] => {
                let tile = match rest {
                    [] => false,
                    ["tile"] => true,
                    _ => return Err(()),
                };
                let v = [int(vx)?, int(vy)?];
                if v == [0, 0] {
                    return Err(());
                }
                self.layers.push(Layer::Slide {
                    rect: rect(x, y, ww, h)?,
                    v,
                    file: file(f)?,
                    tile,
                    line,
                });
            }
            ["roll", left, right, speed, rest @ ..] if self.roll.is_none() => {
                let mut roll = Roll {
                    left: int(left)?,
                    right: int(right)?,
                    speed: int(speed)?,
                    scale: 1,
                    gap: 0,
                    lines: Vec::new(),
                    line,
                };
                for o in rest {
                    match o.split_once('=') {
                        Some(("scale", n)) => roll.scale = times(n)?,
                        Some(("gap", n)) => roll.gap = int(n).ok().filter(|g| *g >= 0).ok_or(())?,
                        _ => return Err(()),
                    }
                }
                if roll.left >= roll.right || roll.speed < 1 {
                    return Err(());
                }
                self.roll = Some(roll);
            }
            ["text", ..] => {
                // The words as written, their own spaces kept between them.
                let said = whole["text".len()..].trim();
                self.roll
                    .as_mut()
                    .ok_or(())?
                    .lines
                    .push((line, said.to_owned()));
            }
            _ => return Err(()),
        }
        Ok(())
    }

    /// The files of the look's folder the layers name, each once, in the
    /// order given, with the line that first names it.
    #[must_use]
    pub fn files(&self) -> Vec<(&str, usize)> {
        let mut out: Vec<(&str, usize)> = Vec::new();
        for l in &self.layers {
            let (named, line): (Vec<&str>, usize) = match l {
                Layer::Cycle { steps, line, .. } => {
                    (steps.iter().map(|(f, _)| f.as_str()).collect(), *line)
                }
                Layer::Slide { file, line, .. } => (vec![file.as_str()], *line),
                Layer::Figure { .. } => continue,
            };
            for f in named {
                if !out.iter().any(|(x, _)| *x == f) {
                    out.push((f, line));
                }
            }
        }
        out
    }

    /// The game pictures the figures and the roll's letters are drawn by,
    /// each once, in the order given, with the line that first names it:
    /// each needs a plain `pic` line in the look's rules.
    #[must_use]
    pub fn pictures(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for l in &self.layers {
            if let Layer::Figure { steps, line, .. } = l {
                for (p, _) in steps {
                    if !out.iter().any(|(x, _)| x == p) {
                        out.push((p.clone(), *line));
                    }
                }
            }
        }
        for (line, c) in self.letters() {
            let n = letter_name(c);
            if !out.iter().any(|(x, _)| *x == n) {
                out.push((n, line));
            }
        }
        out
    }

    /// Each character the roll draws (no space), with its text's line.
    pub fn letters(&self) -> impl Iterator<Item = (usize, char)> + '_ {
        self.roll.iter().flat_map(|r| {
            r.lines
                .iter()
                .flat_map(|(line, t)| t.chars().filter(|c| *c != ' ').map(|c| (*line, c)))
        })
    }

    /// The scene against a look: `file` gives an art file's number
    /// ([`crate::art::Art::files`]) and `pic` the art of a game picture's
    /// plain `pic` line. What the look hasn't got is drawn as nothing.
    #[must_use]
    pub fn playing(
        &self,
        file: &dyn Fn(&str) -> Option<u32>,
        pic: &dyn Fn(&str) -> Option<Art>,
    ) -> Playing {
        let layers = self
            .layers
            .iter()
            .map(|l| match l {
                Layer::Cycle { rect, steps, .. } => LayerAt::Cycle {
                    rect: *rect,
                    steps: steps.clone(),
                    files: steps.iter().map(|(f, _)| file(f)).collect(),
                },
                Layer::Figure {
                    at,
                    times,
                    steps,
                    flip,
                    ..
                } => LayerAt::Figure {
                    at: *at,
                    times: *times,
                    steps: steps.clone(),
                    arts: steps.iter().map(|(p, _)| pic(p)).collect(),
                    flip: *flip,
                },
                Layer::Slide {
                    rect,
                    v,
                    file: f,
                    tile,
                    ..
                } => LayerAt::Slide {
                    rect: *rect,
                    v: *v,
                    file: file(f),
                    tile: *tile,
                },
            })
            .collect();
        let roll = self.roll.as_ref().map(|r| {
            let lines: Vec<Vec<Option<Art>>> = r
                .lines
                .iter()
                .map(|(_, t)| {
                    t.chars()
                        .map(|c| (c != ' ').then(|| pic(&letter_name(c))).flatten())
                        .collect()
                })
                .collect();
            // A letter's cell: the largest of the letters the text uses.
            let mut cell = [0i64; 2];
            for a in lines.iter().flatten().flatten() {
                cell = [cell[0].max(a.size[0]), cell[1].max(a.size[1])];
            }
            RollAt {
                left: r.left,
                right: r.right,
                speed: r.speed,
                scale: r.scale,
                gap: r.gap,
                cell,
                lines,
            }
        });
        Playing {
            clear: self.clear,
            before: self.before,
            layers,
            roll,
        }
    }
}

/// The art of a game picture's plain `pic` line: its file's number, its
/// size and its offset, in game pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Art {
    pub file: u32,
    pub size: [i64; 2],
    pub offset: [i64; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LayerAt {
    Cycle {
        rect: [i64; 4],
        steps: Vec<(String, u64)>,
        files: Vec<Option<u32>>,
    },
    Figure {
        at: [i64; 2],
        times: i64,
        steps: Vec<(String, u64)>,
        arts: Vec<Option<Art>>,
        flip: bool,
    },
    Slide {
        rect: [i64; 4],
        v: [i64; 2],
        file: Option<u32>,
        tile: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RollAt {
    left: i64,
    right: i64,
    speed: i64,
    scale: i64,
    gap: i64,
    cell: [i64; 2],
    /// Each line's characters: a letter's art, or None for a space and for
    /// a letter the look has no picture of.
    lines: Vec<Vec<Option<Art>>>,
}

impl RollAt {
    /// A line's height with the gap under it, in pixels.
    fn pitch(&self) -> i64 {
        self.cell[1] * self.scale + self.gap
    }
}

/// A scene resolved against a look, ready to give its frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playing {
    pub clear: [u8; 3],
    pub before: u64,
    layers: Vec<LayerAt>,
    roll: Option<RollAt>,
}

/// `v` brought into `0..period` (`period` over 0).
fn wrap(v: i64, period: i64) -> i64 {
    v.rem_euclid(period.max(1))
}

impl Playing {
    /// How many frames the scene lasts on a screen `size` pixels: `before`
    /// frames, then the roll until its last line has left the top.
    #[must_use]
    pub fn length(&self, size: [i64; 2]) -> u64 {
        let rolled = self
            .roll
            .as_ref()
            .filter(|r| !r.lines.is_empty())
            .map_or(0, |r| {
                let all = (size[1] + r.lines.len() as i64 * r.pitch() - r.gap) * ART_SUB;
                (all.max(0) as u64).div_ceil(r.speed.max(1) as u64)
            });
        self.before + rolled
    }

    /// Whether the scene is over by frame `frame`.
    #[must_use]
    pub fn ended(&self, frame: u64, size: [i64; 2]) -> bool {
        frame >= self.length(size)
    }

    /// Frame `frame`'s draws on a screen `size` pixels, the first at the
    /// back: each layer in the order of its line, then the roll.
    #[must_use]
    pub fn draws(&self, frame: u64, size: [i64; 2]) -> Vec<ArtDraw> {
        let u = ART_SUB;
        let f = frame as i64;
        let mut out = Vec::new();
        for l in &self.layers {
            match l {
                LayerAt::Cycle { rect, steps, files } => {
                    if let Some(file) = files.get(cycle_at(steps, frame)).copied().flatten() {
                        let [x, y, w, h] = *rect;
                        out.push(ArtDraw::new(Src::Art(file), x * u, y * u, w * u, h * u));
                    }
                }
                LayerAt::Figure {
                    at,
                    times,
                    steps,
                    arts,
                    flip,
                } => {
                    if let Some(a) = arts.get(cycle_at(steps, frame)).copied().flatten() {
                        let mut d = ArtDraw::new(
                            Src::Art(a.file),
                            (at[0] + a.offset[0] * times) * u,
                            (at[1] + a.offset[1] * times) * u,
                            a.size[0] * times * u,
                            a.size[1] * times * u,
                        );
                        d.flip_x = *flip;
                        out.push(d);
                    }
                }
                LayerAt::Slide {
                    rect,
                    v,
                    file,
                    tile,
                } => {
                    let Some(file) = *file else { continue };
                    let [x, y, w, h] = rect.map(|n| n * u);
                    let (sw, sh) = (size[0] * u, size[1] * u);
                    // Along a way it moves: where the first copy is, the
                    // step to the next, and where the copies stop.
                    let along = |at: i64, len: i64, v: i64, screen: i64| -> (i64, i64, i64) {
                        if v == 0 {
                            (at, 1, at + 1)
                        } else if *tile {
                            (wrap(at + v * f, len) - len, len, screen)
                        } else {
                            let p = screen + len;
                            (wrap(at + v * f + len, p) - len, p, screen)
                        }
                    };
                    let (x0, xs, x1) = along(x, w, v[0], sw);
                    let (y0, ys, y1) = along(y, h, v[1], sh);
                    let mut dy = y0;
                    while dy < y1 {
                        let mut dx = x0;
                        while dx < x1 {
                            out.push(ArtDraw::new(Src::Art(file), dx, dy, w, h));
                            dx += xs;
                        }
                        dy += ys;
                    }
                }
            }
        }
        if let Some(r) = &self.roll {
            let moved = r.speed * (f - self.before as i64).max(0);
            let (cw, ch) = (r.cell[0] * r.scale * u, r.cell[1] * r.scale * u);
            for (k, line) in r.lines.iter().enumerate() {
                let y = size[1] * u + k as i64 * r.pitch() * u - moved;
                if y + ch <= 0 || y >= size[1] * u {
                    continue;
                }
                let x0 = r.left * u + ((r.right - r.left) * u - line.len() as i64 * cw) / 2;
                for (i, a) in line.iter().enumerate() {
                    let Some(a) = a else { continue };
                    out.push(ArtDraw::new(
                        Src::Art(a.file),
                        x0 + i as i64 * cw + a.offset[0] * r.scale * u,
                        y + a.offset[1] * r.scale * u,
                        a.size[0] * r.scale * u,
                        a.size[1] * r.scale * u,
                    ));
                }
            }
        }
        out
    }

    /// The width in pixels the roll gives each character of a line, and
    /// the width between its `LEFT` and `RIGHT`: a line of more characters
    /// than fit is drawn past them. None with no roll.
    #[must_use]
    pub fn roll_widths(&self) -> Option<(i64, i64)> {
        self.roll
            .as_ref()
            .map(|r| (r.cell[0] * r.scale, r.right - r.left))
    }
}

/// The start rules of a look's scenes (`#+ scene_when`), tested once after
/// each game frame on the model's counters, outside the simulation: it
/// reads the counters and writes nothing the game reads.
///
/// A rule is an edge. With `after A then B` it fires on a frame where
/// every test of B holds and every test of A held on the frame before;
/// without `after`, on a frame where every test holds and not all of them
/// held on the frame before. The first frame after [`Starter::forget`]
/// (power-on, a load, a rewind) has no frame before it, so nothing fires
/// there. A rule with `once` fires no more than once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Starter {
    rules: Vec<SceneWhen>,
    /// By rule: whether it was ready on the frame before (its `after`
    /// tests held, or without them its own tests did not all hold). None:
    /// there is no frame before.
    ready: Option<Vec<bool>>,
    /// The scenes whose `once` rules have fired.
    fired: Vec<String>,
}

impl Starter {
    #[must_use]
    pub fn new(rules: &[SceneWhen]) -> Starter {
        Starter {
            rules: rules.to_vec(),
            ready: None,
            fired: Vec::new(),
        }
    }

    /// These rules, with what `old` has fired already still fired: a look
    /// loaded again doesn't play a `once` scene again.
    #[must_use]
    pub fn keeping(mut self, old: &Starter) -> Starter {
        self.fired = old.fired.clone();
        self
    }

    /// Whether it has any rule to test.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The next frame has no frame before it.
    pub fn forget(&mut self) {
        self.ready = None;
    }

    /// Tests the rules on the frame just stepped, `holds` answering each
    /// test: the scene to start now, the first rule's that fires.
    pub fn step(&mut self, holds: Holds) -> Option<String> {
        let all = |t: &[(String, String, i64)]| t.iter().all(|(c, cmp, v)| holds(c, cmp, *v));
        let mut next = Vec::with_capacity(self.rules.len());
        let mut start = None;
        for (i, r) in self.rules.iter().enumerate() {
            let now = all(&r.then);
            let was = self.ready.as_ref().is_some_and(|v| v[i]);
            if now && was && start.is_none() && !(r.once && self.fired.contains(&r.name)) {
                start = Some(r.name.clone());
            }
            next.push(if r.after.is_empty() {
                !now
            } else {
                all(&r.after)
            });
        }
        self.ready = Some(next);
        if let Some(name) = &start
            && !self.fired.contains(name)
        {
            self.fired.push(name.clone());
        }
        start
    }
}

#[cfg(test)]
mod tests;
