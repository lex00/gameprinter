//! A theme's font files and what is written in them (GitHub issue 335).
//!
//! - `#+ font NAME FILE`: a font file of the theme's (TrueType or
//!   OpenType), by a name of the theme's. The runtime gives its bytes with
//!   [`Art::set_font`]; until then nothing is written in it.
//! - `#+ font_licence NAME WORDS...`: what lets the theme carry it: the
//!   licence, whose it is and where it is from. No painter reads it; `gp
//!   theme look fonts` refuses a font with none.
//! - `#+ type WHAT NAME SIZE RRGGBB [left|center|right]`: what is written
//!   in that font, how large (an em, in game pixels, to a sixteenth), in
//!   what colour and how it is lined up. WHAT is `hud` or `hud:N` (the
//!   model's HUD fields, or the Nth from 0), `screen` (the text of
//!   `present.screens`), `text` or `text:NAME` (the model's
//!   `present.text`). The one that names it wins, then the last.
//!
//! What no line covers is drawn as in a theme with no font: a field in the
//! HUD's letters, and a `present.text` not at all.
//!
//! Each letter is a draw of its own ([`Src::Letter`]), at a size and a place
//! of whole canvas pixels, so a painter puts the letter's picture there one
//! pixel to one. A line in the level stands where the view puts it and is
//! set at the size the view gives it there: it is drawn at that size and
//! never stretched. Words are over everything of the game but the HUD.

use super::depth::Seen;
use super::{ART_SUB, Art, ArtDraw, ArtFrame, Src};
use crate::font::{Font, LARGEST, QUARTER};
use crate::place::{ONE, Point};
use crate::view::Framed;
use crate::words::{Align, Of, On, Said};
use crate::{Present, Scene};

/// `#+ font`, with its `#+ font_licence`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontRule {
    pub name: String,
    pub file: String,
    pub licence: Option<String>,
}

/// What a `#+ type` line is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Fields,
    Field(usize),
    Screens,
    Texts,
    Text(String),
}

/// `#+ type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeRule {
    pub what: What,
    pub font: String,
    /// In sixteenths of a game pixel.
    pub size: i64,
    pub color: [u8; 3],
    pub align: Option<Align>,
}

/// A theme's fonts and what is written in them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeRules {
    pub fonts: Vec<FontRule>,
    pub types: Vec<TypeRule>,
}

fn word(n: &str) -> bool {
    !n.is_empty()
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn color(w: &str) -> Result<[u8; 3], ()> {
    if w.len() != 6 || !w.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(());
    }
    let n = u32::from_str_radix(w, 16).map_err(|_| ())?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// A size in game pixels, to a sixteenth, as sixteenths.
fn size(w: &str) -> Result<i64, ()> {
    let v: f64 = w.parse().map_err(|_| ())?;
    let n = (v * ART_SUB as f64).round();
    if (1.0..=512.0 * ART_SUB as f64).contains(&n) {
        Ok(n as i64)
    } else {
        Err(())
    }
}

impl TypeRules {
    /// Reads a line's words; false for another line's.
    pub(super) fn line(&mut self, w: &[&str]) -> Result<bool, ()> {
        match w {
            ["font", name, file] if word(name) && super::inside(file) => {
                if self.font(name).is_some() {
                    return Err(());
                }
                self.fonts.push(FontRule {
                    name: (*name).to_owned(),
                    file: (*file).to_owned(),
                    licence: None,
                });
            }
            ["font_licence", name, words @ ..] if !words.is_empty() => {
                let f = self.fonts.iter_mut().find(|f| f.name == *name).ok_or(())?;
                f.licence = Some(words.join(" "));
            }
            ["type", what, font, s, c, rest @ ..] => {
                let what = match (*what, what.split_once(':')) {
                    ("hud", _) => What::Fields,
                    ("screen", _) => What::Screens,
                    ("text", _) => What::Texts,
                    (_, Some(("hud", n))) => What::Field(n.parse().map_err(|_| ())?),
                    (_, Some(("text", n))) if word(n) => What::Text(n.to_owned()),
                    _ => return Err(()),
                };
                let align = match rest {
                    [] => None,
                    [a] => Some(Align::of(a).ok_or(())?),
                    _ => return Err(()),
                };
                // A font is named before it is written in.
                self.font(font).ok_or(())?;
                self.types.push(TypeRule {
                    what,
                    font: (*font).to_owned(),
                    size: size(s)?,
                    color: color(c)?,
                    align,
                });
            }
            ["font" | "font_licence" | "type", ..] => return Err(()),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn font(&self, name: &str) -> Option<usize> {
        self.fonts.iter().position(|f| f.name == name)
    }

    /// The line that says how words of the model are written.
    #[must_use]
    pub fn rule(&self, p: &Present, of: Of) -> Option<&TypeRule> {
        let name = |n: usize| p.texts.get(n).map_or("", |t| t.name.as_str());
        let last = |by: &dyn Fn(&What) -> bool| self.types.iter().rev().find(|t| by(&t.what));
        match of {
            Of::Field(n, _) => {
                last(&|w| *w == What::Field(n)).or_else(|| last(&|w| *w == What::Fields))
            }
            Of::Screen(_) => last(&|w| *w == What::Screens),
            Of::Text(n) => last(&|w| matches!(w, What::Text(t) if t == name(n)))
                .or_else(|| last(&|w| *w == What::Texts)),
        }
    }
}

/// The place a rule's `text:NAME` gives a text of the model, for a `#+
/// place` line.
#[must_use]
pub fn place_name(name: &str) -> String {
    format!("text:{name}")
}

/// A row of tiles' baseline from its top: the last row of an 8 by 8 letter
/// is left clear under it.
const BASELINE: i64 = 7;

impl Art {
    /// Takes the bytes of the font the rules name `name`.
    pub fn set_font(&mut self, name: &str, font: Font) -> Result<(), String> {
        let n = self
            .rules
            .typeface
            .font(name)
            .ok_or_else(|| format!("the look names no font `{name}`"))?;
        self.fonts.resize(self.rules.typeface.fonts.len(), None);
        self.fonts[n] = Some(font);
        Ok(())
    }

    /// Font `n` of the look, by its place among its `#+ font` lines, once
    /// given.
    #[must_use]
    pub fn font(&self, n: u32) -> Option<&Font> {
        self.fonts.get(n as usize).and_then(Option::as_ref)
    }

    /// The scale letters are drawn for: the one the painter draws at
    /// ([`Art::canvas`]), else the look's own.
    fn canvas_scale(&self) -> i64 {
        i64::from(self.canvas.unwrap_or(self.rules.scale).clamp(1, 16))
    }

    /// The words of the frame the look writes in a font, each with its line
    /// and the font.
    fn written<'a>(
        &'a self,
        p: &'a Present,
        s: &'a Scene,
    ) -> impl Iterator<Item = (&'a Said, &'a TypeRule, u32, &'a Font)> {
        s.said.iter().filter_map(|t| {
            let r = self.rules.typeface.rule(p, t.of)?;
            let n = self.rules.typeface.font(&r.font)? as u32;
            Some((t, r, n, self.font(n)?))
        })
    }

    /// By the scene's HUD draws: a letter of a field the look writes in a
    /// font, which is not drawn as the HUD's.
    pub(super) fn lettered(&self, p: &Present, s: &Scene) -> Vec<bool> {
        let mut out = vec![false; s.hud.len()];
        for (t, ..) in self.written(p, s) {
            if let Of::Field(_, [from, to]) = t.of {
                out[from..to].fill(true);
            }
        }
        out
    }

    /// Draws the frame's words: with `hud`, the fields' and those from the
    /// screen's corner; without, those in the level and a screen's own.
    pub(super) fn write(
        &self,
        p: &Present,
        f: &Framed,
        seen: &Seen,
        hud: bool,
        out: &mut ArtFrame,
    ) {
        if self.fonts.is_empty() || f.scene.said.is_empty() {
            return;
        }
        let s = &f.scene;
        let win = f.window;
        let u = ART_SUB;
        let room = seen.room;
        let puts = if hud {
            Vec::new()
        } else {
            self.depth.puts(&self.rules.depth, seen)
        };
        for (t, r, n, font) in self.written(p, s) {
            let over = matches!(t.of, Of::Field(..))
                || (t.on == On::Screen && matches!(t.of, Of::Text(_)));
            if over != hud {
                continue;
            }
            let align = r.align.unwrap_or(t.align);
            let corner = if hud {
                [win.hud[0] - win.x, win.hud[1] - win.y]
            } else {
                room
            };
            // A screen's own words are in its picture: its backdrop over
            // their tiles, unless the theme draws the screen itself.
            if matches!(t.of, Of::Screen(_))
                && s.level
                    .is_some_and(|l| !self.draws(l) && self.stage(l).is_none())
            {
                out.draws.push(ArtDraw::new(
                    Src::Fill(s.clear),
                    (t.at[0] + corner[0]) * u,
                    (t.at[1] + corner[1]) * u,
                    t.wide * u,
                    8 * u,
                ));
            }
            // The point the line is lined up on, on its baseline.
            let mut at = match t.of {
                Of::Text(_) => t.at,
                _ => [
                    t.at[0]
                        + match align {
                            Align::Left => 0,
                            Align::Center => t.wide / 2,
                            Align::Right => t.wide,
                        },
                    t.at[1] + BASELINE,
                ],
            }
            .into_iter()
            .zip(corner)
            .map(|(a, c)| (a + c) * u);
            let mut at = [at.next().unwrap_or(0), at.next().unwrap_or(0)];
            let mut scale = ONE;
            if let (Of::Text(k), false) = (t.of, hud) {
                // Where it stands in the level, and the offset from there.
                let own = match t.on {
                    On::Body(_, own) => own,
                    _ => t.at,
                };
                let name = p.texts.get(k).map_or("", |x| x.name.as_str());
                let by_body = |i: usize| puts.get(i).copied().flatten();
                let (from, to) = match (
                    self.depth.text_point(&self.rules.depth, seen, name, t),
                    t.on,
                ) {
                    (Some(to), _) => ([(own[0] + room[0]) * u, (own[1] + room[1]) * u], to),
                    (None, On::Body(i, _)) => match by_body(i).map(|x| (x.from, x.to)) {
                        Some((from, super::depth::Where::At(to))) => (from, Some(to)),
                        Some((_, super::depth::Where::Hidden)) => continue,
                        _ => (at, Some(still(at))),
                    },
                    _ => (at, Some(still(at))),
                };
                let Some(to) = to else {
                    continue;
                };
                scale = to.scale;
                for (k, to) in [to.x, to.y].into_iter().enumerate() {
                    at[k] = to + crate::place::round((at[k] - from[k]) * scale, ONE);
                }
            }
            let by = match t.on {
                On::Body(i, _) => Some(i),
                _ => None,
            };
            let ink = Ink {
                font: n,
                color: r.color,
                by,
            };
            self.line(
                font,
                &t.words,
                at,
                crate::place::round(r.size * scale, ONE),
                align,
                ink,
                out,
            );
        }
    }

    /// One line of words on the frame, lined up on `at` of its baseline,
    /// `size` to an em, both in sixteenths of a game pixel.
    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        font: &Font,
        words: &str,
        at: [i64; 2],
        size: i64,
        align: Align,
        ink: Ink,
        out: &mut ArtFrame,
    ) {
        let k = self.canvas_scale();
        let quarters = crate::place::round(size * k * QUARTER, ART_SUB);
        if quarters < 1 {
            return;
        }
        let size = u32::try_from(quarters).unwrap_or(LARGEST).min(LARGEST);
        // From sixteenths of a game pixel to 64ths of a canvas pixel.
        let x = at[0] * k * 4;
        let y = crate::place::round(at[1] * k, ART_SUB);
        let (_, set) = font.line(words, size, |wide| {
            x - match align {
                Align::Left => 0,
                Align::Center => wide / 2,
                Align::Right => wide,
            }
        });
        // A whole canvas pixel as the least sixteenth in it: a painter that
        // rounds down has the pixel again.
        let sub = |c: i64| -(-c * ART_SUB).div_euclid(k);
        let window = out.size.map(|v| i64::from(v) * k);
        for g in set {
            let top = y + g.y;
            if g.x + g.w <= 0 || top + g.h <= 0 || g.x >= window[0] || top >= window[1] {
                continue;
            }
            let src = Src::Letter {
                font: ink.font,
                ch: g.ch,
                size,
                color: ink.color,
            };
            let mut d = ArtDraw::new(src, sub(g.x), sub(top), sub(g.w), sub(g.h));
            d.by = ink.by;
            out.draws.push(d);
        }
    }
}

/// How a line's letters are drawn.
#[derive(Clone, Copy)]
struct Ink {
    font: u32,
    color: [u8; 3],
    by: Option<usize>,
}

/// A point at its own size.
fn still(at: [i64; 2]) -> Point {
    Point {
        x: at[0],
        y: at[1],
        scale: ONE,
    }
}

#[cfg(test)]
mod tests;
