//! Letters drawn from a font file (GitHub issue 335): each letter at a size
//! is a small picture of how much of each pixel it covers, made here, so
//! every painter puts the same picture on the frame and none asks the
//! browser for a font. The pixels are the same natively and in wasm.

use std::sync::Arc;

/// A size's parts: a letter's size is in quarters of a canvas pixel.
pub const QUARTER: i64 = 4;
/// The largest letter drawn, in quarters of a canvas pixel.
pub const LARGEST: u32 = 1024 * 4;
/// A pen's place is in this many parts of a canvas pixel.
const PEN: i64 = 64;

/// A font file, read. Two are equal when they are one reading of a file.
#[derive(Clone)]
pub struct Font(Arc<fontdue::Font>);

impl PartialEq for Font {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl Eq for Font {}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Font({})", self.0.name().unwrap_or("no name"))
    }
}

/// A letter at a size: what each pixel is covered, 0 to 255, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub w: u32,
    pub h: u32,
    pub cover: Vec<u8>,
}

/// A letter of a line, its picture's top left from the line's start on its
/// baseline, in canvas pixels, and the picture's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Set {
    pub ch: char,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// `size` in quarters of a canvas pixel as the library takes it.
fn px(size: u32) -> f32 {
    size.clamp(1, LARGEST) as f32 / QUARTER as f32
}

impl Font {
    /// Reads a TrueType or OpenType file.
    pub fn read(bytes: &[u8]) -> Result<Font, String> {
        let settings = fontdue::FontSettings {
            // Curves are cut for letters up to this many pixels: a banner's
            // stay round.
            scale: 160.0,
            ..fontdue::FontSettings::default()
        };
        fontdue::Font::from_bytes(bytes, settings)
            .map(|f| Font(Arc::new(f)))
            .map_err(|e| format!("not a font file this reads: {e}"))
    }

    /// The font's own name, when the file has one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.0.name()
    }

    /// Whether it has a letter for `c`. One it hasn't is drawn as the
    /// font's box for a missing letter.
    #[must_use]
    pub fn has(&self, c: char) -> bool {
        self.0.has_glyph(c)
    }

    /// The letter's picture at `size`.
    #[must_use]
    pub fn letter(&self, c: char, size: u32) -> Letter {
        let (m, cover) = self.0.rasterize(c, px(size));
        Letter {
            w: m.width as u32,
            h: m.height as u32,
            cover,
        }
    }

    /// How far a line's letters may reach over its baseline and under it at
    /// `size`, as the font says, in 64ths of a canvas pixel: the same for
    /// every line, whatever its letters.
    #[must_use]
    pub fn tall(&self, size: u32) -> [i64; 2] {
        let part = |v: f32| (v * PEN as f32).round() as i64;
        let em = px(size);
        // A font that doesn't say takes an em, a fifth of it under.
        self.0
            .horizontal_line_metrics(em)
            .map_or([part(em * 0.8), part(em * 0.2)], |m| {
                [part(m.ascent), part(-m.descent)]
            })
    }

    /// A line of words set at `size`: how wide it is, in 64ths of a canvas
    /// pixel, and a pen's way to each letter with something to draw. The
    /// letters stand on whole pixels when the line's start does, `from`
    /// 64ths past one.
    #[must_use]
    pub fn line(&self, words: &str, size: u32, from: impl Fn(i64) -> i64) -> (i64, Vec<Set>) {
        let px = px(size);
        let part = |v: f32| (v * PEN as f32).round() as i64;
        let mut pen = 0;
        let mut last = None;
        let mut at = Vec::new();
        for ch in words.chars() {
            if let Some(l) = last {
                pen += self.0.horizontal_kern(l, ch, px).map_or(0, part);
            }
            let m = self.0.metrics(ch, px);
            at.push((ch, pen, m));
            pen += part(m.advance_width);
            last = Some(ch);
        }
        let start = from(pen);
        let set = at
            .into_iter()
            .filter(|(_, _, m)| m.width > 0 && m.height > 0)
            .map(|(ch, p, m)| Set {
                ch,
                x: (start + p + PEN / 2).div_euclid(PEN) + i64::from(m.xmin),
                y: -(i64::from(m.ymin) + m.height as i64),
                w: m.width as i64,
                h: m.height as i64,
            })
            .collect();
        (pen, set)
    }
}
