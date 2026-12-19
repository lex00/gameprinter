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
//!   scene frames (1 or more), over and over. `-:FRAMES` is a step that
//!   shows nothing, here and in a `figure`.
//! - `figure X Y N PICTURE:FRAMES... [flip]`: the look's picture of a game
//!   picture, the art, size and offset of its plain `pic` line, drawn `N`
//!   times that size (1 to 16) with the game picture's top left at `X Y`,
//!   cycling as `cycle` does; `flip` mirrors each picture where it is drawn.
//! - `slide X Y W H VX VY FILE [tile]`: a picture that moves `VX`, `VY`
//!   sixteenths of a pixel each frame from `X Y` (not both 0). Alone it
//!   leaves the screen by one edge and comes back by the other; with `tile`
//!   it repeats at its own size along the way it moves, with no gap.
//! - `roll LEFT RIGHT SPEED [scale=N] [small=N] [gap=G] [back=R,G,B,A]
//!   [pad=P] [hold=FRAMES]`, once: the text's lines are centred between
//!   `LEFT` and `RIGHT`, start under the screen's bottom edge once `before`
//!   frames have passed, and move up `SPEED` sixteenths of a pixel each
//!   frame (1 or more). The letters of a `text` line are drawn `scale`
//!   times their size and those of a `small` line `small` times (1 to 16;
//!   `scale` is 1 without it and `small` is `scale`), with `G` pixels
//!   between lines (0 without it). With `back` a box of that colour, `A`
//!   of 255 opaque, is drawn behind each block of text (the lines between
//!   two empty ones), as wide as its widest line and `P` pixels more on
//!   every side (4 without it), under the letters and over the layers.
//!   With `hold` the roll stops when its last block is at the middle of
//!   the screen's height and the scene ends `FRAMES` frames later.
//! - `text WORDS...`: a line of the roll, after the `roll` line; `text`
//!   alone is an empty line. Each character is drawn by the plain `pic`
//!   line of its letter's name ([`letter_name`]); a space is a gap of one
//!   letter.
//! - `small WORDS...`: a line of the roll at the `small` size.
//! - `tune LATCH=VALUE...`, once: bytes the scene's first frame writes to
//!   the latches (0 to 3) of the game's sound board, in order, as the
//!   game's own requests reach it, so the board's own program plays one of
//!   the game's tunes from the player's own romset while the scene plays
//!   ([`Tune`]). A VALUE is a byte (`0` to `255`, or `0x` hex), `ROWS:N`
//!   (number N, counted from 0, of the game's lifted `byte-rows` asset
//!   ROWS, as a hook's `ext_rows` reads it), or `^MASK` (the byte the latch
//!   holds with MASK's bits turned over). The file names where a byte is,
//!   never the byte of a romset.
//!
//! The `still`, `cycle`, `figure` and `slide` lines are layers, painted in
//! the order of their lines, the first at the back; the roll is painted
//! over them all. A scene ends when the last line of its roll has left the
//! top of the screen (or its `hold` is over), or after `before` frames
//! when it has no text ([`Playing::length`]); a runtime ends it sooner on
//! any button.
//!
//! [`Scene::read`] reads the file. [`Scene::playing`] resolves it against
//! a look (its art files by number, its `pic` lines), and
//! [`Playing::draws`] gives frame N's draws as [`ArtDraw`]s, the form
//! [`crate::art::Painter::frame`] gives, so a runtime paints a scene with
//! the code that paints a frame. Whole numbers only.

use crate::art::room::cycle_at;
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
    /// The size of a `small` line's letters; `scale` with no `small=`.
    pub small: i64,
    pub gap: i64,
    /// The colour and opacity of the box behind each block of text.
    pub back: Option<[u8; 4]>,
    /// The box's pixels past its text on every side.
    pub pad: i64,
    /// The frames the last block stays at the middle of the screen before
    /// the scene ends; None, the roll leaves by the top.
    pub hold: Option<u64>,
    pub lines: Vec<(usize, String)>,
    /// The lines of the file that are `small` ones.
    pub small_lines: Vec<usize>,
    pub line: usize,
}

impl Roll {
    /// The times its size the letters of the text on line `line` of the
    /// file are drawn.
    #[must_use]
    pub fn scale_of(&self, line: usize) -> i64 {
        if self.small_lines.contains(&line) {
            self.small
        } else {
            self.scale
        }
    }
}

/// The step of a `cycle` or a `figure` that shows nothing.
pub const NOTHING: &str = "-";

/// A scene's cycle as its line gives it, `NAME:FRAMES...`: each name and
/// the frames it holds (1 or more), `-` for nothing, and one name at least
/// that is something.
fn steps_of(steps: &[&str]) -> Result<Vec<(String, u64)>, ()> {
    let mut out = Vec::new();
    for s in steps {
        let (p, n) = s.rsplit_once(':').ok_or(())?;
        let n: u64 = n.parse().map_err(|_| ())?;
        if p.is_empty() || n == 0 {
            return Err(());
        }
        out.push((p.to_owned(), n));
    }
    if out.iter().all(|(p, _)| p == NOTHING) {
        return Err(());
    }
    Ok(out)
}

/// A byte a scene's `tune` line writes to a latch of the game's sound
/// board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuneByte {
    /// This byte.
    Byte(u8),
    /// Number `index` (from 0) of the game's lifted `byte-rows` asset
    /// `rows`, every row's numbers in order: read from the player's own
    /// romset where the scene plays.
    Row { rows: String, index: usize },
    /// The byte the latch holds as the scene starts, these bits turned
    /// over: a board whose program hears a request by a bit that turns.
    Turn(u8),
}

/// A scene's `tune` line: what the scene's first frame writes to the
/// game's sound board, each a latch (0 to 3) and its byte, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tune {
    pub writes: Vec<(u8, TuneByte)>,
    pub line: usize,
}

impl Tune {
    /// The `byte-rows` assets the line reads, each with the highest
    /// number it reads of it.
    #[must_use]
    pub fn rows(&self) -> Vec<(&str, usize)> {
        let mut out: Vec<(&str, usize)> = Vec::new();
        for (_, b) in &self.writes {
            if let TuneByte::Row { rows, index } = b {
                match out.iter_mut().find(|(r, _)| r == rows) {
                    Some(o) => o.1 = o.1.max(*index),
                    None => out.push((rows, *index)),
                }
            }
        }
        out
    }
}

/// A number of a scene line, decimal or `0x` hex.
fn number(s: &str) -> Result<u64, ()> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16).map_err(|_| ()),
        None => s.parse().map_err(|_| ()),
    }
}

/// One `LATCH=VALUE` of a `tune` line.
fn tune_write(w: &str) -> Result<(u8, TuneByte), ()> {
    let (latch, value) = w.split_once('=').ok_or(())?;
    let latch = u8::try_from(number(latch)?).map_err(|_| ())?;
    if latch > 3 {
        return Err(());
    }
    let byte = |s: &str| u8::try_from(number(s)?).map_err(|_| ());
    let value = if let Some(mask) = value.strip_prefix('^') {
        TuneByte::Turn(byte(mask)?)
    } else if let Some((rows, index)) = value.split_once(':') {
        let named = !rows.is_empty()
            && rows
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !named {
            return Err(());
        }
        TuneByte::Row {
            rows: rows.to_owned(),
            index: usize::try_from(number(index)?).map_err(|_| ())?,
        }
    } else {
        TuneByte::Byte(byte(value)?)
    };
    Ok((latch, value))
}

/// A scene file, as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scene {
    pub clear: [u8; 3],
    pub before: u64,
    pub layers: Vec<Layer>,
    pub roll: Option<Roll>,
    /// Its `tune` line, if it has one.
    pub tune: Option<Tune>,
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
/// flip_y, alpha, [], clip]`, or `["fill", [r, g, b]]` for the box behind
/// a block of the roll's text) and a null `backdrop`.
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
            let src = match d.src {
                Src::Art(i) => format!("[\"art\",{i}]"),
                Src::Fill(c) => format!("[\"fill\",[{},{},{}]]", c[0], c[1], c[2]),
                _ => return None,
            };
            Some(format!(
                "[{src},{},{},{},{},{},{},{},[],{}{}]",
                d.x,
                d.y,
                d.w,
                d.h,
                d.flip_x,
                d.flip_y,
                d.alpha,
                d.clip.map_or_else(|| "null".to_owned(), |c| ints(&c)),
                d.more_json()
            ))
        })
        .collect();
    format!(
        "{{\"size\":[{},{}],\"scale\":{}{},\"clear\":[{},{},{}],\"draws\":[{}],\"backdrop\":null}}",
        f.size[0],
        f.size[1],
        f.scale,
        f.draw_json(),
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
                let steps = steps_of(steps)?;
                if steps
                    .iter()
                    .any(|(f, _)| f != NOTHING && !crate::art::inside(f))
                {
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
                    steps: steps_of(steps)?,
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
                    small: 0,
                    gap: 0,
                    back: None,
                    pad: 4,
                    hold: None,
                    lines: Vec::new(),
                    small_lines: Vec::new(),
                    line,
                };
                let least = |n: &str| int(n).ok().filter(|g| *g >= 0).ok_or(());
                for o in rest {
                    match o.split_once('=') {
                        Some(("scale", n)) => roll.scale = times(n)?,
                        Some(("small", n)) => roll.small = times(n)?,
                        Some(("gap", n)) => roll.gap = least(n)?,
                        Some(("pad", n)) => roll.pad = least(n)?,
                        Some(("hold", n)) => roll.hold = Some(n.parse().map_err(|_| ())?),
                        Some(("back", c)) => {
                            let c: Vec<u8> = c
                                .split(',')
                                .map(|x| x.parse::<u8>().map_err(|_| ()))
                                .collect::<Result<_, _>>()?;
                            roll.back = Some(c.try_into().map_err(|_| ())?);
                        }
                        _ => return Err(()),
                    }
                }
                if roll.small == 0 {
                    roll.small = roll.scale;
                }
                if roll.left >= roll.right || roll.speed < 1 {
                    return Err(());
                }
                self.roll = Some(roll);
            }
            ["tune", writes @ ..] if self.tune.is_none() && !writes.is_empty() => {
                self.tune = Some(Tune {
                    writes: writes
                        .iter()
                        .map(|w| tune_write(w))
                        .collect::<Result<_, _>>()?,
                    line,
                });
            }
            [kind @ ("text" | "small"), ..] => {
                // The words as written, their own spaces kept between them.
                let said = whole[kind.len()..].trim();
                let roll = self.roll.as_mut().ok_or(())?;
                roll.lines.push((line, said.to_owned()));
                if *kind == "small" {
                    roll.small_lines.push(line);
                }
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
                if f != NOTHING && !out.iter().any(|(x, _)| *x == f) {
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
                    if p != NOTHING && !out.iter().any(|(x, _)| x == p) {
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
                    files: steps
                        .iter()
                        .map(|(f, _)| (f != NOTHING).then(|| file(f)).flatten())
                        .collect(),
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
                    arts: steps
                        .iter()
                        .map(|(p, _)| (p != NOTHING).then(|| pic(p)).flatten())
                        .collect(),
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
            // Each line's top from the first line's, in pixels: a line
            // is as high as its own letters, with the gap under it.
            let scales: Vec<i64> = r.lines.iter().map(|(n, _)| r.scale_of(*n)).collect();
            let mut tops = Vec::with_capacity(lines.len());
            let mut y = 0;
            for k in &scales {
                tops.push(y);
                y += cell[1] * k + r.gap;
            }
            RollAt {
                left: r.left,
                right: r.right,
                speed: r.speed,
                gap: r.gap,
                back: r.back,
                pad: r.pad,
                hold: r.hold,
                cell,
                scales,
                tops,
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
    gap: i64,
    back: Option<[u8; 4]>,
    pad: i64,
    hold: Option<u64>,
    cell: [i64; 2],
    /// Each line's times its letters' size, and its top from the first
    /// line's, in pixels.
    scales: Vec<i64>,
    tops: Vec<i64>,
    /// Each line's characters: a letter's art, or None for a space and for
    /// a letter the look has no picture of.
    lines: Vec<Vec<Option<Art>>>,
}

impl RollAt {
    /// Line `k`'s height in pixels, without the gap under it.
    fn high(&self, k: usize) -> i64 {
        self.cell[1] * self.scales[k]
    }

    /// The whole text's height in pixels.
    fn all(&self) -> i64 {
        self.tops
            .last()
            .map_or(0, |t| t + self.high(self.lines.len() - 1))
    }

    /// The blocks of text, each its first and last line: the lines with no
    /// empty line between them.
    fn blocks(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut open = false;
        for (k, l) in self.lines.iter().enumerate() {
            if l.is_empty() {
                open = false;
            } else if open {
                out.last_mut().expect("a block is open").1 = k;
            } else {
                out.push((k, k));
                open = true;
            }
        }
        out
    }

    /// How far the roll moves in all, in sixteenths of a pixel, on a
    /// screen `high` pixels: until its last line has left the top, or with
    /// a `hold` until its last block is at the middle of the screen.
    fn way(&self, high: i64) -> i64 {
        let u = ART_SUB;
        match (self.hold, self.blocks().last()) {
            (Some(_), Some((a, b))) => {
                let middle = (self.tops[*a] + self.tops[*b] + self.high(*b)) * u / 2;
                (high * u / 2 + middle).max(0)
            }
            _ => ((high + self.all()) * u).max(0),
        }
    }

    /// The frames the roll takes on a screen `high` pixels, its hold with
    /// them.
    fn frames(&self, high: i64) -> u64 {
        if self.lines.is_empty() {
            return 0;
        }
        (self.way(high) as u64).div_ceil(self.speed.max(1) as u64) + self.hold.unwrap_or(0)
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
    /// frames, then the roll until its last line has left the top, or
    /// with a `hold` until its last block has stayed at the middle.
    #[must_use]
    pub fn length(&self, size: [i64; 2]) -> u64 {
        let rolled = self.roll.as_ref().map_or(0, |r| r.frames(size[1]));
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
            let moved = (r.speed * (f - self.before as i64).max(0)).min(r.way(size[1]));
            let top = |k: usize| (size[1] + r.tops[k]) * u - moved;
            // A line's left edge and its width, in sixteenths.
            let across = |k: usize| {
                let w = r.lines[k].len() as i64 * r.cell[0] * r.scales[k] * u;
                (r.left * u + ((r.right - r.left) * u - w) / 2, w)
            };
            let seen = |y: i64, h: i64| y + h > 0 && y < size[1] * u;
            if let Some([cr, cg, cb, alpha]) = r.back {
                for (a, b) in r.blocks() {
                    let (y0, y1) = (top(a) - r.pad * u, top(b) + (r.high(b) + r.pad) * u);
                    if !seen(y0, y1 - y0) {
                        continue;
                    }
                    let x0 = (a..=b).map(|k| across(k).0).min().unwrap_or(0) - r.pad * u;
                    let x1 = (a..=b)
                        .map(|k| across(k).0 + across(k).1)
                        .max()
                        .unwrap_or(0)
                        + r.pad * u;
                    let mut d = ArtDraw::new(Src::Fill([cr, cg, cb]), x0, y0, x1 - x0, y1 - y0);
                    d.alpha = alpha;
                    out.push(d);
                }
            }
            for (k, line) in r.lines.iter().enumerate() {
                let (y, times) = (top(k), r.scales[k]);
                if !seen(y, r.high(k) * u) {
                    continue;
                }
                let (x0, _) = across(k);
                let cw = r.cell[0] * times * u;
                for (i, a) in line.iter().enumerate() {
                    let Some(a) = a else { continue };
                    out.push(ArtDraw::new(
                        Src::Art(a.file),
                        x0 + i as i64 * cw + a.offset[0] * times * u,
                        y + a.offset[1] * times * u,
                        a.size[0] * times * u,
                        a.size[1] * times * u,
                    ));
                }
            }
        }
        out
    }

    /// A letter's cell in pixels before the roll's scales, the largest of
    /// the letters its text uses, and the width between its `LEFT` and
    /// `RIGHT`: a line of more characters than fit is drawn past them.
    /// None with no roll.
    #[must_use]
    pub fn roll_widths(&self) -> Option<(i64, i64)> {
        self.roll.as_ref().map(|r| (r.cell[0], r.right - r.left))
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
