//! The words a model puts on the picture (feature `present.text`; GitHub
//! issue 335) and those its HUD fields and screens hold, as a frame has
//! them: what each says now and where it stands. How they look, in which
//! font, how large and in what colour, is the theme's
//! ([`crate::art::typeface`]).

use gp_sim::World;
use gp_sim::spec::Guard;

/// How a line is lined up on its place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    /// The align a word names.
    #[must_use]
    pub fn of(word: &str) -> Option<Align> {
        match word {
            "left" => Some(Align::Left),
            "center" => Some(Align::Center),
            "right" => Some(Align::Right),
            _ => None,
        }
    }
}

/// A number words show or are picked by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    /// A counter, by the spec's index.
    Counter(usize),
    /// One of the body's words, 0 to 3, which its hook writes.
    Word(u8),
    /// What made the newest press: 0 the keys, 1 a gamepad, 2 a finger
    /// ([`gp_sim::input::Kind`]). Not the game's state.
    InputKind,
}

impl Value {
    fn read(self, w: &World, body: Option<usize>) -> i64 {
        match self {
            Value::Counter(k) => w.counters.get(k).copied().unwrap_or(0),
            Value::Word(k) => body
                .and_then(|b| w.bodies.get(b)?.ext.get(usize::from(k)).copied())
                .unwrap_or(0),
            Value::InputKind => w.input_kind.code(),
        }
    }
}

/// A part of a line of words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Words(String),
    /// A number, padded with 0 to this many digits.
    Value(Value, u32),
}

/// Where a text's `at` is from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum From {
    /// The screen's top left.
    #[default]
    Screen,
    /// The level's top left.
    Level,
    /// The place of each body in play of this kind, by the spec's index.
    Body(usize),
}

/// Words the model puts on the picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    /// The name a theme gives it a font by.
    pub name: String,
    pub at: [i32; 2],
    pub from: From,
    /// Its bodies have no picture of their own: they are these words.
    pub alone: bool,
    pub align: Align,
    pub lines: Vec<Vec<Part>>,
    /// Which line shows, from 0; one past the lines shows none. None: the
    /// first.
    pub pick: Option<Value>,
    pub when: Vec<Guard>,
}

impl Text {
    /// What it says now, on `body` when it stands on one.
    pub(crate) fn says(&self, w: &World, body: Option<usize>) -> Option<String> {
        let shown = self.when.iter().all(|g| {
            g.cmp
                .holds(w.counters.get(g.counter).copied().unwrap_or(0), g.value)
        });
        let line = self.pick.map_or(0, |v| v.read(w, body));
        let line = self.lines.get(usize::try_from(line).ok()?)?;
        shown.then(|| {
            line.iter()
                .map(|p| match p {
                    Part::Words(t) => t.clone(),
                    Part::Value(v, digits) => {
                        let v = v.read(w, body);
                        let sign = if v < 0 { "-" } else { "" };
                        format!("{sign}{:0>1$}", v.unsigned_abs(), *digits as usize)
                    }
                })
                .collect()
        })
    }
}

/// A screen's text as its picture holds it (core `present.screens_text`):
/// the first character's column and row in tiles, and the words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenWords {
    pub at: [u32; 2],
    pub text: String,
}

/// Which words a frame's [`Said`] are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// A HUD field, by its number in the model, whose own letters are
    /// these of [`crate::Scene::hud`].
    Field(usize, [usize; 2]),
    /// A screen's text, by its number on the screen, held in the screen's
    /// picture.
    Screen(usize),
    /// A text of the model ([`Text`]), by number.
    Text(usize),
}

/// Where a frame's words are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    /// From the screen's top left.
    Screen,
    /// In the level.
    Level,
    /// In the level, on this body, which has this place.
    Body(usize, [i64; 2]),
}

/// Words on a frame: what they say and the point they are lined up on, in
/// game pixels. A field's and a screen's stand in a row of tiles: the top
/// left of a box `wide` across and 8 high. Any other's is on the line the
/// letters stand on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub of: Of,
    pub words: String,
    pub on: On,
    pub at: [i64; 2],
    pub wide: i64,
    pub align: Align,
}

/// The words of the model's texts now.
pub(crate) fn said(texts: &[Text], w: &World) -> Vec<Said> {
    let mut out = Vec::new();
    for (n, t) in texts.iter().enumerate() {
        let at = t.at.map(i64::from);
        let mut say = |body: Option<usize>, on: On, at: [i64; 2]| {
            if let Some(words) = t.says(w, body) {
                out.push(Said {
                    of: Of::Text(n),
                    words,
                    on,
                    at,
                    wide: 0,
                    align: t.align,
                });
            }
        };
        match t.from {
            From::Screen => say(None, On::Screen, at),
            From::Level => say(None, On::Level, at),
            From::Body(kind) => {
                for (i, b) in w.bodies.iter().enumerate() {
                    if b.kind == kind && b.active() {
                        let own = [b.x.floor(), b.y.floor()];
                        say(Some(i), On::Body(i, own), [own[0] + at[0], own[1] + at[1]]);
                    }
                }
            }
        }
    }
    out
}
