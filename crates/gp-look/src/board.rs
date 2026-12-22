//! An arcade model drawn as its board draws its picture
//! (docs/formats/board-art.md): a level's `present.board` gives the
//! background tile layer (a whole screen of the board's tiles) and the
//! board's 64 colours, and each body whose entity has a `board_sprite` is
//! an entry of the board's sprite RAM, its picture and flags read from the
//! body's words or fixed by the model, placed where the board draws an
//! entry whose bytes are the body's position. The picture is then made by
//! the board's own drawing, `gp_arcade::video::draw`, with the tiles and
//! sprites the player's lift holds: its layering, priorities, colour banks
//! and placement are the board's, and nothing here decodes a pixel again.
//!
//! Everything comes from the model and the lifted folder; nothing is read
//! from the original's RAM. A model that names none of this draws as
//! before (by tile kind on an arcade lift).

use std::collections::BTreeMap;
use std::path::Path;

use gp_arcade::video::{self, Gfx};
use gp_assets::arcade::{ArcadeAsset, ArcadeMap, Format};
use gp_model::Model;
use gp_model::model::{AssetKind, BoardSource};
use gp_sim::{Spec, World};

/// The sprite RAM's entries on the 91490 board's sprite board (0x200
/// bytes of four).
pub const ENTRIES: usize = 128;

/// The board's picture's size: [`Picture::pens`] is this wide and high.
pub const WIDTH: usize = video::WIDTH;
pub const HEIGHT: usize = video::HEIGHT;

/// A model's board art, read once from its lifted folder.
#[derive(Clone)]
pub struct BoardArt {
    gfx: Gfx,
    /// By the spec's level index: its look, or None for a level with no
    /// `present.board` (drawn as before).
    levels: Vec<Option<LevelBoard>>,
    /// By the spec's kind index: its board sprite, or None.
    kinds: Vec<Option<KindSprite>>,
    /// The spec's kind names, by index.
    kind_names: Vec<String>,
    /// The spec's counter names, by index, as a theme's `counter_off`
    /// names them.
    counter_names: Vec<String>,
    /// By the spec's level index: its spawns and its `drop_removed` (core
    /// `level.drop_removed`), for the sprite lag ([`SpriteLag`]).
    drops: Vec<(usize, Option<u32>)>,
    /// Whether the model's positions are the board's own units (its state
    /// mapping's `board_units`): top left, y down, each unit
    /// [`video::UNIT`] screen pixels, so a body's sprite entry holds the
    /// bytes that draw it there ([`video::sprite_bytes`]). Otherwise they
    /// are the sprite RAM's bytes as they are.
    board_units: bool,
    /// Whether the board's sprites are a frame behind its state (the
    /// model's `present.board.sprites_lag`, 1 by default): drawn from the
    /// frame before's bodies by whoever draws frames in turn
    /// ([`SpriteLag`]).
    sprites_lag: bool,
    /// The romset the lift was made from (`source.toml`), None when it
    /// doesn't say: a theme's rooms are built on the sets they name.
    set: Option<String>,
    /// What the picture plays (the spec's [`gp_sim::board::Board`]):
    /// clips, the extra sprites' keys, pools, groups, the screen a
    /// counter picks and the cycles played.
    play: gp_sim::board::Board,
    /// For `present.board.screen_by`: each `board-screen` slot one of its
    /// addresses names, as (address, slot, video RAM).
    picked: Vec<(u32, String, Vec<u8>)>,
}

#[derive(Clone)]
struct LevelBoard {
    /// The level's own look.
    base: Look,
    /// Its other looks (`looks`), each with the counter tests that choose
    /// it: the first whose tests all hold is drawn.
    looks: Vec<(Vec<Test>, Look)>,
    /// Counters drawn as digits (`counters`).
    numbers: Vec<Number>,
    /// Counters drawn as one tile repeated (`repeats`).
    repeats: Vec<Repeat>,
    /// Strings drawn while counters say so (`texts`).
    texts: Vec<Text>,
}

/// A screen and its colours.
#[derive(Clone)]
struct Look {
    /// The `board-screen` slot its screen is, None for a look with none.
    screen: Option<String>,
    /// For a screen several of the level's looks show (a title lit letter
    /// by letter by its colours): this look's own name, the slot and its
    /// place among them from 1 (`screen_title-3`), the base look first.
    stage: Option<String>,
    /// Video RAM as the board reads it: 960 cells of two bytes, low first.
    videoram: Vec<u8>,
    /// The 64 colours as 0xRRGGBB.
    palette: [u32; 64],
    /// No sprite drawn (`sprites_off`).
    sprites_off: bool,
}

/// A counter test (a `Guard`), its counter by its index in the spec.
#[derive(Clone, Copy)]
struct Test {
    counter: usize,
    cmp: gp_model::model::Cmp,
    value: i64,
}

/// A comparison as a rule writes it (`==`), as the model's `when` reads it.
fn cmp_of(s: &str) -> Option<gp_model::model::Cmp> {
    use gp_model::model::Cmp;
    Some(match s {
        "<" => Cmp::Lt,
        "<=" => Cmp::Le,
        "==" => Cmp::Eq,
        "!=" => Cmp::Ne,
        ">=" => Cmp::Ge,
        ">" => Cmp::Gt,
        _ => return None,
    })
}

impl Test {
    fn all(tests: &[Test], w: &World) -> bool {
        tests.iter().all(|t| {
            w.counters
                .get(t.counter)
                .is_some_and(|v| t.cmp.holds(*v, t.value))
        })
    }
}

/// A counter drawn as digits: the cell of its first digit, each digit's
/// tile code and the cells' high byte, lifted.
#[derive(Clone)]
struct Number {
    counter: usize,
    /// The counter's name, as a theme names its digits.
    name: String,
    plus: i64,
    cell: usize,
    digits: usize,
    codes: [u8; 10],
    high: u8,
    zeros: bool,
    when: Vec<Test>,
}

impl Number {
    /// The name a theme gives the cell this counter draws for digit `d`:
    /// [`counter_name`], except that a one-digit counter holding the
    /// character code of a letter it draws through that letter's tile
    /// (a high score's initials: the counter is 65 for A, its `plus`
    /// takes it to the table's first cell, and the tile drawn is A's) is
    /// named by the letter, as a text's letters are ([`letter_name`]), so
    /// a theme's letter pictures draw it too.
    fn digit_name(&self, d: u8) -> String {
        let code = self.codes[usize::from(d) % 10];
        let word = [code, self.high];
        if self.digits == 1
            && i64::from(code) == i64::from(d) - self.plus
            && (word[1] & 3) == 0
            && code.is_ascii_uppercase()
        {
            return letter_name(word);
        }
        counter_name(&self.name, Some(d))
    }

    /// The letter slot of digit `d` (kit-letter-slots): the name a text
    /// writing the digit's tile gives it ([`letter_name`]), whose picture
    /// draws the digit where the theme has none of [`Number::digit_name`].
    fn digit_letter(&self, d: u8) -> String {
        letter_name([self.codes[usize::from(d) % 10], self.high])
    }
}

/// A string drawn while counters say so: each character's cell and word.
#[derive(Clone)]
struct Text {
    /// Its slot, as a theme's `text_say` names it.
    name: String,
    /// Each character's cell and its two bytes.
    cells: Vec<(usize, [u8; 2])>,
    when: Vec<Test>,
}

/// A counter drawn as a tile repeated: the cells it takes, in order.
#[derive(Clone)]
struct Repeat {
    counter: usize,
    /// The counter's name, as a theme names its tile.
    name: String,
    plus: i64,
    cells: Vec<usize>,
    word: [u8; 2],
    when: Vec<Test>,
}

#[derive(Clone, Copy)]
enum Byte {
    /// A byte of a body's `ext` word: (word, byte).
    Word(usize, u32),
    Number(u8),
}

impl Byte {
    /// A plain source's byte; one beyond a word or a number is read from
    /// the board's play, and stands as 0 here.
    fn of(b: &BoardSource) -> Self {
        match (b.word, b.number) {
            (Some(w), _) => Byte::Word(w as usize, b.byte),
            (None, n) => Byte::Number(n.unwrap_or(0) as u8),
        }
    }

    fn read(self, body: &gp_sim::world::Body) -> u8 {
        match self {
            Byte::Word(w, k) => body
                .ext
                .get(w)
                .map_or(0, |v| ((*v >> (8 * k.min(7))) & 0xff) as u8),
            Byte::Number(n) => n,
        }
    }
}

#[derive(Clone)]
struct KindSprite {
    picture: Byte,
    flags: Option<Byte>,
    flip_when_facing_left: bool,
    /// Its other sprites (`board_sprite.extra`).
    extra: Vec<ExtraSprite>,
    /// The frames none of them is drawn (`board_sprite.hidden`): a byte
    /// of the body's words, and the bit of it that hides them (None: any).
    hidden: Option<(Byte, Option<u32>)>,
    /// The frames after which the game empties the object
    /// (`board_sprite.gone_next`): read as `hidden` on a frame drawn from
    /// the frame before's bodies, ignored on one drawn from its own
    /// ([`BoardArt::own_frame`]). As `hidden`, (word, byte) and its bit.
    gone_next: Option<(usize, u32, Option<u32>)>,
}

/// One of a body's other sprites: its place from the body's, its picture
/// and flags.
#[derive(Clone, Copy)]
struct ExtraSprite {
    offset: [i32; 2],
    picture: Byte,
    flags: Option<Byte>,
    flip_when_facing_left: bool,
}

impl KindSprite {
    /// Whether the board leaves the body's sprites out this frame.
    fn hides(&self, body: &gp_sim::world::Body) -> bool {
        let set = |byte: Byte, bit: Option<u32>| {
            let v = byte.read(body);
            bit.map_or(v != 0, |k| v >> k.min(7) & 1 == 1)
        };
        self.hidden.is_some_and(|(byte, bit)| set(byte, bit))
            || self
                .gone_next
                .is_some_and(|(w, k, bit)| set(Byte::Word(w, k), bit))
    }

    /// The body with its `gone_next` cleared: as a frame drawn from its own
    /// bodies shows it. A byte with no bit is cleared whole.
    fn clear_gone_next(&self, body: &mut gp_sim::world::Body) -> bool {
        let Some((w, k, bit)) = self.gone_next else {
            return false;
        };
        let Some(v) = body.ext.get_mut(w) else {
            return false;
        };
        let mask = bit.map_or(0xff, |b| 1 << b.min(7)) << (8 * k.min(7));
        let had = *v & mask != 0;
        *v &= !mask;
        had
    }

    /// The entry's position bytes for a body at (x, y) in its own units.
    fn bytes(board_units: bool, x: i64, y: i64) -> (i64, i64) {
        if board_units {
            let (x, y) = video::sprite_bytes(x as i32, y as i32);
            (i64::from(x), i64::from(y))
        } else {
            (x.rem_euclid(256), y.rem_euclid(256))
        }
    }
}

impl LevelBoard {
    /// The look the world's counters choose: the first of `looks` whose
    /// tests all hold, else the level's own.
    fn look(&self, w: &World) -> &Look {
        self.looks
            .iter()
            .find(|(t, _)| Test::all(t, w))
            .map_or(&self.base, |(_, l)| l)
    }

    /// The look's video RAM with the counters drawn into it: the screen's
    /// own cells where a counter draws nothing.
    #[cfg(test)]
    fn cells<'a>(&self, videoram: &'a [u8], w: &World) -> std::borrow::Cow<'a, [u8]> {
        self.cells_with(videoram, w, None).0
    }

    /// [`LevelBoard::cells`], and each cell a counter drew, in order: those
    /// `omit` names (by that order) left as the screen has them.
    fn cells_with<'a>(
        &self,
        videoram: &'a [u8],
        w: &World,
        omit: Option<&[bool]>,
    ) -> (std::borrow::Cow<'a, [u8]>, Vec<CellDrawn>) {
        if self.numbers.is_empty() && self.repeats.is_empty() && self.texts.is_empty() {
            return (std::borrow::Cow::Borrowed(videoram), Vec::new());
        }
        let mut v = videoram.to_vec();
        // Every cell written this frame, in the order written: a counter's
        // digits, a repeat's tiles, a text's letters.
        let mut puts: Vec<(usize, [u8; 2], CellDrawn)> = Vec::new();
        let mut put = |cell: usize,
                       word: [u8; 2],
                       name: String,
                       text: Option<(usize, usize)>,
                       counter: Option<usize>| {
            // A counter's cell falls back to the letter its tile is.
            let letter = counter.map(|_| letter_name(word)).filter(|l| *l != name);
            puts.push((
                cell,
                word,
                CellDrawn {
                    name,
                    cell,
                    text,
                    counter,
                    letter,
                },
            ));
        };
        let value = |counter: usize, plus: i64| {
            w.counters
                .get(counter)
                .copied()
                .unwrap_or(0)
                .saturating_add(plus)
                .max(0)
        };
        for n in self.numbers.iter().filter(|n| Test::all(&n.when, w)) {
            let mut x = value(n.counter, n.plus) as u64;
            // The last digits, least first.
            let mut digits = vec![0u8; n.digits];
            for d in digits.iter_mut().rev() {
                *d = (x % 10) as u8;
                x /= 10;
            }
            let first = if n.zeros {
                0
            } else {
                digits[..n.digits - 1]
                    .iter()
                    .position(|d| *d != 0)
                    .unwrap_or(n.digits - 1)
            };
            for (k, d) in digits.iter().enumerate().skip(first) {
                put(
                    n.cell + k,
                    [n.codes[*d as usize], n.high],
                    n.digit_name(*d),
                    None,
                    Some(n.counter),
                );
            }
        }
        for r in self.repeats.iter().filter(|r| Test::all(&r.when, w)) {
            let count = value(r.counter, r.plus) as usize;
            for &cell in r.cells.iter().take(count) {
                put(
                    cell,
                    r.word,
                    counter_name(&r.name, None),
                    None,
                    Some(r.counter),
                );
            }
        }
        for (ti, t) in self
            .texts
            .iter()
            .enumerate()
            .filter(|(_, t)| Test::all(&t.when, w))
        {
            for (ci, &(cell, word)) in t.cells.iter().enumerate() {
                put(cell, word, letter_name(word), Some((ti, ci)), None);
            }
        }
        // A cell written again shows its last word, as the board's video
        // RAM does: only that write is drawn and named, in the order of
        // those last writes. `omit` goes by that order, so it is asked of
        // the last write alone: an earlier write to the cell is never laid
        // in the video RAM, where a later write left to the theme would
        // otherwise leave the earlier one's word showing.
        let mut last = std::collections::HashMap::new();
        for (k, (cell, ..)) in puts.iter().enumerate() {
            last.insert(*cell, k);
        }
        let mut drawn = Vec::new();
        for (k, (cell, word, d)) in puts.into_iter().enumerate() {
            if last.get(&cell) != Some(&k) {
                continue;
            }
            let left =
                cell < 960 && omit.is_some_and(|o| o.get(drawn.len()).copied().unwrap_or(false));
            if !left && let Some(c) = v.get_mut(cell * 2..cell * 2 + 2) {
                c.copy_from_slice(&word);
            }
            if cell < 960 {
                drawn.push(d);
            }
        }
        (std::borrow::Cow::Owned(v), drawn)
    }
}

/// A counter's cell drawn this frame: the name a theme gives its picture
/// ([`counter_name`]) and the cell (row times 32 plus column).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellDrawn {
    pub name: String,
    pub cell: usize,
    /// For a text's letter: the text (its place in the level's texts) and
    /// the letter's place in it.
    pub text: Option<(usize, usize)>,
    /// For a counter's digit or tile: the counter (the spec's index).
    pub counter: Option<usize>,
    /// For a counter's digit or tile: its letter slot, the name a text
    /// writing the same tile gives it (`letter-7`, [`letter_name`]), when
    /// that isn't `name` already. A theme with no picture of `name` draws
    /// the cell with this one's (kit-letter-slots).
    pub letter: Option<String>,
}

/// A board sprite's colour bank as a theme and the theme tools number it
/// (row bank-from-the-character): the low two bits of the sprite entry's
/// flags as the program writes them, 0 to 3, the bank
/// `names.toml`'s `[most]` and `[first]` flags show. The board itself
/// draws with those bits inverted ([`BoardArt::sprite_rgba`]'s colour
/// `!flags & 3`); every banked name, `gp theme fit --bank` and
/// `[[art.cast]] bank` go by this number, never by the inverted one.
/// The board's own rule ([`gp_arcade::board::BoardSpec::bank_of`]).
#[must_use]
pub fn bank_of(flags: u8) -> u8 {
    gp_arcade::board::MCR_91490.bank_of(flags)
}

/// The name of a board sprite's picture in one colour bank,
/// `sprite-ENTITY-CODE@BANK` ([`bank_of`]). A theme gives it to draw a
/// code one way in one bank and another way in another (two characters
/// drawn with the same codes); the page draws it where the theme has it,
/// else the plain [`sprite_name`].
#[must_use]
pub fn banked_name(entity: &str, code: u16, bank: u8) -> String {
    gp_arcade::board::MCR_91490.banked_name(entity, code, bank)
}

/// [`banked_name`] of a sprite drawn with these flags.
#[must_use]
pub fn banked_sprite_name(entity: &str, code: u16, flags: u8) -> String {
    banked_name(entity, code, bank_of(flags))
}

/// The name a theme gives a sprite of the board: its entity and its
/// picture code (0 to 511) in hex, `sprite-mug-4d`: the board's own
/// naming ([`gp_arcade::board::BoardSpec::sprite_name`]), which the kit
/// and every theme record go by.
#[must_use]
pub fn sprite_name(entity: &str, code: u16) -> String {
    gp_arcade::board::MCR_91490.sprite_name(entity, code)
}

/// By body: the figure it is part of on this frame ([`gp_present::Scene`]'s
/// `figure`). A body of one sprite whose picture a `#+ with` rule names
/// (`held`) is a part another body draws beside it (a mug's half the board
/// draws as its own entity beside each drinker): it is part of the figure
/// of the nearest body with a sprite touching it, one that isn't such a part
/// too; every other body is a figure of its own. `names_of` gives each
/// body's pictures the theme draws, `boxes` the top left corner of each of
/// its sprites (row drinkers-share-the-mug-half-picture).
#[must_use]
pub fn part_figures(
    names_of: &[Vec<String>],
    boxes: &[Vec<[i64; 2]>],
    held: &dyn Fn(&str) -> bool,
) -> Vec<usize> {
    part_figures_by(names_of, boxes, held, &|_, _| false)
}

/// [`part_figures`], where a part goes with the nearest touching body
/// `fits` (`fits(part, body)`: that body shows a picture one of the part's
/// own `#+ with` rules names), and only when none does with the nearest
/// touching body. So a part is taken for the figure its rule is written
/// for while another body passes nearer to it (GitHub issue 262: a kicked
/// mug falling past a bartender's legs took them from his torso). Parts
/// touching each other that one's rules name the other of, where no body
/// that is no part fits them, are one figure, numbered by its first body:
/// a figure whose every sprite a cell of its own draws under `#+ with`
/// lines (GitHub issue 261: a torso held to the legs of another pose and
/// the legs to it).
#[must_use]
pub fn part_figures_by(
    names_of: &[Vec<String>],
    boxes: &[Vec<[i64; 2]>],
    held: &dyn Fn(&str) -> bool,
    fits: &dyn Fn(usize, usize) -> bool,
) -> Vec<usize> {
    let [sw, sh] = SPRITE_SIZE.map(i64::from);
    let part: Vec<bool> = names_of
        .iter()
        .zip(boxes)
        .map(|(names, at)| names.len() == 1 && at.len() == 1 && held(&names[0]))
        .collect();
    let touch = |b: usize, o: usize| {
        let [x, y] = boxes[b][0];
        boxes[o]
            .iter()
            .filter(|q| (q[0] - x).abs() <= sw && (q[1] - y).abs() <= sh)
            .map(|q| (q[0] - x).pow(2) + (q[1] - y).pow(2))
            .min()
    };
    let n = names_of.len();
    // Each part's nearest touching body that is no part and that its own
    // with rules name a picture of.
    let fitting: Vec<Option<usize>> = (0..n)
        .map(|b| {
            if !part[b] {
                return None;
            }
            (0..n)
                .filter(|&o| o != b && !part[o] && fits(b, o))
                .filter_map(|o| touch(b, o).map(|d| (d, o)))
                .min()
                .map(|(_, o)| o)
        })
        .collect();
    // Parts touching each other whose with rules name each other's
    // pictures are one figure, where no body that is no part holds them
    // (a figure whose every sprite a cell of its own draws under `#+ with`
    // lines: a torso held to its legs and the legs to the torso, GitHub
    // issue 261): by the group's first body.
    let mut group: Vec<usize> = (0..n).collect();
    fn root(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i];
        }
        i
    }
    for b in (0..n).filter(|&b| part[b]) {
        for o in (0..n).filter(|&o| o != b && part[o]) {
            if (fits(b, o) || fits(o, b)) && touch(b, o).is_some() {
                let (rb, ro) = (root(&mut group, b), root(&mut group, o));
                group[rb.max(ro)] = rb.min(ro);
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| root(&mut group, i)).collect();
    (0..n)
        .map(|b| {
            if !part[b] {
                return b;
            }
            if let Some(o) = fitting[b] {
                return o;
            }
            let mates: Vec<usize> = (0..n)
                .filter(|&o| o != b && part[o] && roots[o] == roots[b])
                .collect();
            if !mates.is_empty() {
                return mates.iter().find_map(|&o| fitting[o]).unwrap_or(roots[b]);
            }
            (0..n)
                .filter(|&o| o != b && !part[o])
                .filter_map(|o| touch(b, o).map(|d| (d, o)))
                .min()
                .map_or(b, |(_, o)| o)
        })
        .collect()
}

/// By the picture a `#+ with` rule draws: every picture its lines name
/// that the figure shows (counted `NAME*N` or not; not one counted at an
/// offset, `NAME*N+DX`, which any figure's bodies may show), each a plain
/// name or a banked one as written.
#[must_use]
pub fn with_names(
    rules: &gp_present::art::ArtRules,
) -> BTreeMap<&str, std::collections::BTreeSet<&str>> {
    let mut out: BTreeMap<&str, std::collections::BTreeSet<&str>> = BTreeMap::new();
    for o in &rules.with_figure {
        out.entry(o.rule.build()).or_default().extend(
            o.pictures
                .iter()
                .zip(&o.at)
                .filter(|(_, at)| at.is_none())
                .map(|(p, _)| p.as_str()),
        );
    }
    out
}

/// A board sprite's picture name in one colour bank
/// ([`banked_sprite_name`], `sprite-ENTITY-CODE@BANK`, BANK 0 to 3): its
/// plain name and the bank. None for any other name.
#[must_use]
pub fn split_banked(name: &str) -> Option<(&str, u8)> {
    let (base, bank) = name.rsplit_once('@')?;
    let bank = match bank {
        "0" => 0,
        "1" => 1,
        "2" => 2,
        "3" => 3,
        _ => return None,
    };
    base.starts_with("sprite-").then_some((base, bank))
}

/// The name a theme gives a counter's cell: `counter-score-7` for a digit
/// of a counter drawn as digits, `counter-lives` for the tile a counter
/// drawn as a tile repeated repeats.
#[must_use]
pub fn counter_name(counter: &str, digit: Option<u8>) -> String {
    match digit {
        Some(d) => format!("counter-{counter}-{d}"),
        None => format!("counter-{counter}"),
    }
}

/// The name a theme gives a text's letter: the tile a text draws, by the
/// character it stands for when it is a letter or a digit (`letter-A`,
/// `letter-7`, the text's byte being the tile's code), else by the tile's
/// code in hex (`letter-x2e`). One picture a letter redraws every text the
/// game writes with it.
#[must_use]
pub fn letter_name(word: [u8; 2]) -> String {
    let c = char::from(word[0]);
    if (word[1] & 3) == 0 && (c.is_ascii_uppercase() || c.is_ascii_digit()) {
        format!("letter-{c}")
    } else {
        format!(
            "letter-x{:03x}",
            u16::from(word[0]) | (u16::from(word[1] & 3) << 8)
        )
    }
}

/// A screen's, a sprite's and a counter cell's size in the board's
/// picture's pixels: what a theme's sizes and places are in.
pub const SCREEN_SIZE: [u32; 2] = [WIDTH as u32, HEIGHT as u32];
pub const SPRITE_SIZE: [u32; 2] = [32, 32];
pub const CELL_SIZE: [u32; 2] = [16, 16];

/// One body the board draws: its index, its kind (the spec's index), its
/// rectangle on the screen (left, top, width, height), the picture code
/// its sprite entry draws (0 to 511: byte 2, and bit 3 of byte 1) and the
/// entry's flags (byte 1: colour bank, flips), and the entry of sprite
/// RAM it takes (0 to 127: a later entry is drawn over an earlier one).
/// `extra` is which of the body's other sprites it is
/// (`board_sprite.extra`), None for the body's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    pub body: usize,
    pub extra: Option<usize>,
    pub kind: usize,
    pub entry: usize,
    pub rect: [i64; 4],
    pub code: u16,
    pub flags: u8,
}

/// The board's picture of a frame: each pixel's pen (0 to 63, with
/// `gp_arcade::video::SPRITE_BIT` where a sprite drew it, or
/// [`TRANSPARENT`] where a theme draws the screen), the 64 colours, the
/// bodies drawn, the look's screen slot and the counters' cells drawn.
pub struct Picture {
    pub pens: Vec<u8>,
    pub palette: [u32; 64],
    /// Each sprite drawn, by its entry of sprite RAM, the first drawn
    /// (under the rest) first.
    pub drawn: Vec<Drawn>,
    pub screen: Option<String>,
    /// The look's own name for its screen when several looks show it
    /// (`screen_title-3`), which a theme can draw in place of the screen's.
    pub stage: Option<String>,
    pub cells: Vec<CellDrawn>,
    /// Pixels a theme's `#+ recolor` draws in its own colours: each by its
    /// place in `pens` and its colour, None for nothing (what is under it
    /// shows).
    pub recolor: Vec<(u32, Option<[u8; 3]>)>,
}

/// A pen in [`Picture::pens`] that draws nothing: the screen's pixels
/// where a theme draws the screen itself (no board pen is 0x40).
pub const TRANSPARENT: u8 = 0x40;

/// What a theme draws itself, which the board then leaves out of its
/// picture: bodies by index, the screen, the counters' cells by their
/// order in [`Picture::cells`].
#[derive(Debug, Clone, Default)]
pub struct Omit {
    pub bodies: Vec<bool>,
    pub screen: bool,
    pub cells: Vec<bool>,
    /// Single sprites of a body left out, the rest of it drawn: `(body,
    /// None)` its own sprite, `(body, Some(n))` its extra sprite `n` (a mug
    /// a customer holds, which a theme draws while the board draws the
    /// customer).
    pub parts: Vec<(usize, Option<usize>)>,
}

/// Whether the model names any board art: a level's `present.board` or an
/// entity's `board_sprite`.
pub fn names_board(model: &Model) -> bool {
    model
        .entities
        .values()
        .any(|e| e.core.board_sprite.is_some())
        || model
            .levels
            .values()
            .any(|l| l.core.present.as_ref().is_some_and(|p| p.board.is_some()))
}

/// The lifted arcade asset a slot of `kind` names, from the map.
fn slot_asset<'a>(
    model: &Model,
    map: &'a ArcadeMap,
    slot: &str,
    kind: AssetKind,
) -> Result<&'a ArcadeAsset, String> {
    let s = model
        .assets
        .get(slot)
        .ok_or(format!("the model has no asset slot `{slot}`"))?;
    if s.kind != kind {
        return Err(format!("asset slot `{slot}` isn't of kind {}", kind.name()));
    }
    let from = s.from.as_ref().ok_or(format!(
        "asset slot `{slot}` has no `from`, so nothing fills it"
    ))?;
    if from.source != map.source {
        return Err(format!(
            "asset slot `{slot}` is filled from `{}`, but the lifted assets are `{}`'s",
            from.source, map.source
        ));
    }
    let a = map
        .assets
        .iter()
        .find(|a| a.name == from.asset)
        .ok_or(format!(
            "asset slot `{slot}` names `{}`, which the asset map doesn't have",
            from.asset
        ))?;
    if !kind.takes(a.format.name()) {
        return Err(format!(
            "asset slot `{slot}` names `{}`, which is {}, not {}",
            from.asset,
            a.format.name(),
            kind.map_format()
        ));
    }
    Ok(a)
}

/// A `byte-rows` table's lifted file read back: its rows.
fn read_rows(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let t: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    let bad = || "`rows` isn't a list of rows of bytes".to_owned();
    t.get("rows")
        .and_then(toml::Value::as_array)
        .ok_or_else(bad)?
        .iter()
        .map(|r| {
            r.as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|b| {
                    b.as_integer()
                        .and_then(|b| u8::try_from(b).ok())
                        .ok_or_else(bad)
                })
                .collect()
        })
        .collect()
}

/// Keeps the one slot of a board region the model names: a second
/// differing one is refused.
fn one(have: &mut Option<String>, slot: &str, what: &str) -> Result<(), String> {
    match have {
        Some(s) if s != slot => Err(format!(
            "the board has one {what} region, and the model names two {what} slots, `{s}` and `{slot}`"
        )),
        _ => {
            *have = Some(slot.to_owned());
            Ok(())
        }
    }
}

/// Reads a lifted file by its name in the lifted folder: its bytes, or
/// why not. [`BoardArt::load`] reads the folder on disk; the page's player
/// hands over the files the lift stored in the browser
/// ([`BoardArt::load_with`]).
pub type Read<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

/// An `mcr-tiles` or `mcr-sprites` asset's pictures, by their index in
/// the board's region (those before `first` blank), at least `at_least`
/// of them.
fn pictures<const N: usize>(
    read: Read,
    a: &ArcadeAsset,
    side: u32,
    at_least: usize,
) -> Result<Vec<[u8; N]>, String> {
    let file = a.file();
    let bytes = read(&file)?;
    let (w, _) = a.image_size();
    let px =
        gp_assets::chr::read_png(&bytes, a.image_size()).map_err(|e| format!("{file}: {e}"))?;
    let first = a.first as usize;
    let mut out = vec![[0u8; N]; (first + a.count as usize).max(at_least)];
    for k in 0..a.count {
        let (cx, cy) = ((k % a.per_row) * side, (k / a.per_row) * side);
        let pic = &mut out[first + k as usize];
        for y in 0..side {
            for x in 0..side {
                pic[(y * side + x) as usize] = px[((cy + y) * w + cx + x) as usize] & 0x0f;
            }
        }
    }
    Ok(out)
}

impl BoardArt {
    /// The board art of `model` from the lifted folder `dir`, or None
    /// when the model names none or the folder isn't an arcade lift.
    pub fn load(model: &Model, spec: &Spec, dir: &Path) -> Result<Option<Self>, String> {
        Self::load_with(model, spec, &|name: &str| {
            let f = dir.join(name);
            std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))
        })
    }

    /// The lifted files the board art of `model` reads, by their names in
    /// the lifted folder `dir` (the map first): what a player that has no
    /// folder (the page's) is handed for [`BoardArt::load_with`]. Empty
    /// when the model names no board art.
    pub fn files(model: &Model, spec: &Spec, dir: &Path) -> Result<Vec<String>, String> {
        let names = std::cell::RefCell::new(Vec::<String>::new());
        Self::load_with(model, spec, &|name: &str| {
            let f = dir.join(name);
            let bytes = std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            let mut n = names.borrow_mut();
            if !n.iter().any(|x| x == name) {
                n.push(name.to_owned());
            }
            Ok(bytes)
        })?;
        Ok(names.into_inner())
    }

    /// [`BoardArt::load`] with the lifted files read by `read`, by their
    /// names in the lifted folder.
    pub fn load_with(model: &Model, spec: &Spec, read_file: Read) -> Result<Option<Self>, String> {
        if !names_board(model) {
            return Ok(None);
        }
        let map_file = gp_interp::lifted::MAP_FILE;
        let text =
            String::from_utf8(read_file(map_file)?).map_err(|e| format!("{map_file}: {e}"))?;
        if !gp_assets::arcade::is_arcade(&text) {
            return Err(format!(
                "{map_file}: board art is drawn from an arcade lift, and this one is an NES map"
            ));
        }
        let map = ArcadeMap::parse(&text).map_err(|e| format!("{map_file}: {e}"))?;
        let read = |a: &ArcadeAsset| {
            let file = a.file();
            String::from_utf8(read_file(&file)?).map_err(|e| format!("{file}: {e}"))
        };

        // One tiles slot and one sprites slot draw everything: the board
        // has one of each region.
        let (mut ts, mut ss) = (None::<String>, None::<String>);
        let mut levels = Vec::with_capacity(spec.levels.len());
        let mut screens: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut rows_of: BTreeMap<String, Vec<Vec<u8>>> = BTreeMap::new();
        // A `rows` slot's byte, read once a slot.
        let mut row_byte = |slot: &str, row: u32, column: u32| -> Result<u8, String> {
            if !rows_of.contains_key(slot) {
                let a = slot_asset(model, &map, slot, AssetKind::Rows)?;
                let rows = read_rows(&read(a)?).map_err(|e| format!("{}: {e}", a.file()))?;
                rows_of.insert(slot.to_owned(), rows);
            }
            rows_of[slot]
                .get(row as usize)
                .and_then(|r| r.get(column as usize))
                .copied()
                .ok_or_else(|| format!("`{slot}` has no byte {column} in row {row}"))
        };
        let mut screen_of = |sc: &str| -> Result<Vec<u8>, String> {
            if let Some(v) = screens.get(sc) {
                return Ok(v.clone());
            }
            let a = slot_asset(model, &map, sc, AssetKind::BoardScreen)?;
            let cells = gp_assets::arcade::read_screen(&read(a)?)
                .map_err(|e| format!("{}: {e}", a.file()))?;
            let mut v: Vec<u8> = cells.iter().flat_map(|c| c.to_le_bytes()).collect();
            v.resize(0x800, 0);
            screens.insert(sc.to_owned(), v.clone());
            Ok(v)
        };
        let counter = |name: &str| {
            spec.counters
                .index_of(name)
                .ok_or_else(|| format!("no counter named `{name}`"))
        };
        let tests = |when: &[gp_model::model::Guard]| -> Result<Vec<Test>, String> {
            when.iter()
                .map(|g| {
                    Ok(Test {
                        counter: counter(&g.counter)?,
                        cmp: g.cmp,
                        value: g.value,
                    })
                })
                .collect()
        };
        for l in &spec.levels {
            let look = model
                .levels
                .get(&l.name)
                .and_then(|m| m.core.present.as_ref())
                .and_then(|p| p.board.as_ref());
            let Some(look) = look else {
                levels.push(None);
                continue;
            };
            let at = |e: String| format!("levels.{}.present.board: {e}", l.name);
            if let Some(t) = &look.tiles {
                one(&mut ts, t, "tiles").map_err(at)?;
            }
            // A look: the palette and the writes over it, in order, and
            // the screen.
            let mut make = |palette: &str,
                            writes: &[&[gp_model::model::PaletteWrite]],
                            screen: Option<&str>|
             -> Result<Look, String> {
                let pal = slot_asset(model, &map, palette, AssetKind::BoardPalette)?;
                let mut nine: Vec<u16> = gp_assets::arcade::read_palette(&read(pal)?)
                    .map_err(|e| format!("{}: {e}", pal.file()))?;
                for (i, pw) in writes.iter().flat_map(|w| w.iter()).enumerate() {
                    let v = row_byte(&pw.slot, pw.row, pw.column)
                        .map_err(|e| format!("palette_writes[{i}]: {e}"))?;
                    // mcr_paletteram9_w: the byte, and the address's low
                    // bit as the ninth.
                    if let Some(c) = nine.get_mut(pw.at as usize / 2) {
                        *c = u16::from(v) | (u16::from(pw.at as u8 & 1) << 8);
                    }
                }
                let mut colors = [0u32; 64];
                for (p, c) in colors.iter_mut().zip(&nine) {
                    *p = video::color_9bit(*c);
                }
                let videoram = match screen {
                    Some(sc) => screen_of(sc)?,
                    None => vec![0; 0x800],
                };
                Ok(Look {
                    screen: screen.map(str::to_owned),
                    stage: None,
                    videoram,
                    palette: colors,
                    sprites_off: false,
                })
            };
            let base = make(
                &look.palette,
                &[&look.palette_writes],
                look.screen.as_deref(),
            )
            .map_err(at)?;
            let mut looks = Vec::with_capacity(look.looks.len());
            for (i, o) in look.looks.iter().enumerate() {
                let at_o = |e: String| at(format!("looks[{i}]: {e}"));
                // A look with a palette of its own loads it afresh, as a
                // program that loads its colours again: only its own
                // writes go over it.
                let writes: &[&[gp_model::model::PaletteWrite]] = match &o.palette {
                    Some(_) => &[&o.palette_writes],
                    None => &[&look.palette_writes, &o.palette_writes],
                };
                if o.clear && o.screen.is_some() {
                    return Err(at_o(
                        "a look that clears the tile layer names no screen".into(),
                    ));
                }
                // A look that clears the tile layer draws no screen: tile
                // 0 everywhere, as the level with none.
                let screen = if o.clear {
                    None
                } else {
                    o.screen.as_deref().or(look.screen.as_deref())
                };
                let mut made = make(
                    o.palette.as_deref().unwrap_or(&look.palette),
                    writes,
                    screen,
                )
                .map_err(at_o)?;
                made.sprites_off = o.sprites_off;
                looks.push((tests(&o.when).map_err(at_o)?, made));
            }
            let mut numbers = Vec::with_capacity(look.counters.len());
            for (i, n) in look.counters.iter().enumerate() {
                let at_n = |e: String| at(format!("counters[{i}]: {e}"));
                let mut codes = [0u8; 10];
                for (d, c) in codes.iter_mut().enumerate() {
                    *c = if n.table {
                        row_byte(&n.tile.slot, n.tile.row, n.tile.column + d as u32)
                            .map_err(at_n)?
                    } else {
                        row_byte(&n.tile.slot, n.tile.row, n.tile.column)
                            .map_err(at_n)?
                            .wrapping_add(d as u8)
                    };
                }
                numbers.push(Number {
                    counter: counter(&n.counter).map_err(at_n)?,
                    name: n.counter.clone(),
                    plus: n.plus,
                    cell: (n.at[1] * 32 + n.at[0]) as usize,
                    digits: n.digits.clamp(1, 10) as usize,
                    codes,
                    high: row_byte(&n.high.slot, n.high.row, n.high.column).map_err(at_n)?,
                    zeros: n.zeros,
                    when: tests(&n.when).map_err(at_n)?,
                });
            }
            let mut repeats = Vec::with_capacity(look.repeats.len());
            for (i, r) in look.repeats.iter().enumerate() {
                let at_r = |e: String| at(format!("repeats[{i}]: {e}"));
                let [sx, sy] = r.step.unwrap_or([1, 0]);
                let cells = (0..i64::from(r.most))
                    .map(|k| {
                        (
                            i64::from(r.at[0]) + i64::from(sx) * k,
                            i64::from(r.at[1]) + i64::from(sy) * k,
                        )
                    })
                    .filter(|(x, y)| (0..32).contains(x) && (0..30).contains(y))
                    .map(|(x, y)| (y * 32 + x) as usize)
                    .collect();
                repeats.push(Repeat {
                    counter: counter(&r.counter).map_err(at_r)?,
                    name: r.counter.clone(),
                    plus: r.plus,
                    cells,
                    word: [
                        row_byte(&r.tile.slot, r.tile.row, r.tile.column).map_err(at_r)?,
                        row_byte(&r.high.slot, r.high.row, r.high.column).map_err(at_r)?,
                    ],
                    when: tests(&r.when).map_err(at_r)?,
                });
            }
            let mut texts = Vec::with_capacity(look.texts.len());
            for (i, t) in look.texts.iter().enumerate() {
                let at_t = |e: String| at(format!("texts[{i}]: {e}"));
                let high = row_byte(&t.high.slot, t.high.row, t.high.column).map_err(at_t)?;
                let mut cells = Vec::new();
                for k in 0..32u32 {
                    let Ok(b) = row_byte(&t.text.slot, t.text.row, t.text.column + k) else {
                        break;
                    };
                    if b == 0 {
                        break;
                    }
                    let (x, y) = (t.at[0] + k, t.at[1]);
                    if x < 32 && y < 30 {
                        cells.push(((y * 32 + x) as usize, [if b == 0x20 { 0 } else { b }, high]));
                    }
                }
                texts.push(Text {
                    name: t.text.slot.clone(),
                    cells,
                    when: tests(&t.when).map_err(at_t)?,
                });
            }
            // A screen several looks show: each look's own name for it.
            let mut base = base;
            {
                let mut all: Vec<&mut Look> = std::iter::once(&mut base)
                    .chain(looks.iter_mut().map(|(_, l)| l))
                    .collect();
                let mut seen: BTreeMap<String, usize> = BTreeMap::new();
                for l in &all {
                    if let Some(sc) = &l.screen {
                        *seen.entry(sc.clone()).or_default() += 1;
                    }
                }
                let mut at: BTreeMap<String, usize> = BTreeMap::new();
                for l in &mut all {
                    if let Some(sc) = l.screen.clone()
                        && seen.get(&sc).copied().unwrap_or(0) > 1
                    {
                        let k = at.entry(sc.clone()).or_default();
                        *k += 1;
                        l.stage = Some(format!("{sc}-{k}"));
                    }
                }
            }
            levels.push(Some(LevelBoard {
                base,
                looks,
                numbers,
                repeats,
                texts,
            }));
        }
        let kinds = spec
            .kinds
            .iter()
            .map(|k| {
                let Some(b) = model
                    .entities
                    .get(&k.name)
                    .and_then(|e| e.core.board_sprite.as_ref())
                else {
                    return Ok(None);
                };
                one(&mut ss, &b.slot, "sprites")
                    .map_err(|e| format!("entities.{}.board_sprite: {e}", k.name))?;
                Ok(Some(KindSprite {
                    picture: Byte::of(&b.picture),
                    flags: b.flags.as_ref().map(Byte::of),
                    flip_when_facing_left: b.flip_when_facing_left,
                    extra: b
                        .extra
                        .iter()
                        .map(|e| ExtraSprite {
                            offset: [e.offset[0].fixed(), e.offset[1].fixed()],
                            picture: Byte::of(&e.picture),
                            flags: e.flags.as_ref().map(Byte::of),
                            flip_when_facing_left: e.flip_when_facing_left,
                        })
                        .collect(),
                    hidden: b
                        .hidden
                        .as_ref()
                        .map(|h| (Byte::Word(h.word as usize, h.byte), h.bit)),
                    gone_next: b
                        .gone_next
                        .as_ref()
                        .map(|h| (h.word as usize, h.byte, h.bit)),
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        // Feature `present.board.screen_by`: the screens its addresses
        // name, each read as a look's screen is.
        let mut picked = Vec::new();
        if let Some(by) = &spec.board.screen_by {
            for (slot, s) in &model.assets {
                if s.kind != AssetKind::BoardScreen {
                    continue;
                }
                let a = slot_asset(model, &map, slot, AssetKind::BoardScreen)
                    .map_err(|e| format!("present.board.screen_by: {e}"))?;
                if by.words.contains(&a.offset)
                    && !picked.iter().any(|p: &(u32, _, _)| p.0 == a.offset)
                {
                    let v = screen_of(slot).map_err(|e| format!("present.board.screen_by: {e}"))?;
                    picked.push((a.offset, slot.clone(), v));
                }
            }
        }
        // The board indexes 1024 tiles; a sprite's number wraps at the
        // region's sprites.
        let tiles = match ts.as_deref() {
            Some(t) => {
                let a = slot_asset(model, &map, t, AssetKind::BoardTiles)?;
                if a.format != Format::McrTiles {
                    return Err(format!("slot `{t}` isn't mcr-tiles"));
                }
                pictures::<64>(read_file, a, 8, 1024)?
            }
            None => vec![[0; 64]; 1024],
        };
        let sprites = match ss.as_deref() {
            Some(s) => {
                let a = slot_asset(model, &map, s, AssetKind::BoardSprites)?;
                pictures::<1024>(read_file, a, 32, 1)?
            }
            None => vec![[0; 1024]; 1],
        };
        Ok(Some(Self {
            gfx: Gfx { tiles, sprites },
            levels,
            kinds,
            kind_names: spec.kinds.iter().map(|k| k.name.clone()).collect(),
            counter_names: spec.counters.names().map(str::to_owned).collect(),
            drops: spec
                .levels
                .iter()
                .map(|l| (l.spawns.len(), l.drop_removed))
                .collect(),
            board_units: false,
            sprites_lag: gp_model::model::PresentBoard::sprites_lag_of(model),
            // The romset the lift is of, as its `source.toml` says; a lift
            // without one (or one the page didn't hand over) says none.
            set: read_file(gp_assets::arcade::SOURCE_FILE)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|t| t.parse::<toml::Table>().ok())
                .and_then(|t| t.get("set")?.as_str().map(str::to_owned)),
            play: spec.board.clone(),
            picked,
        }))
    }

    /// The romset the lift was made from (its `source.toml`'s `set`),
    /// which a theme's `#+ room ... sets=` is held to. None when the lift
    /// doesn't say.
    #[must_use]
    pub fn set(&self) -> Option<&str> {
        self.set.as_deref()
    }

    /// The art for a model whose positions are the board's own units
    /// (`on`, its state mapping's `board_units`) or the sprite RAM's bytes.
    #[must_use]
    pub fn in_board_units(mut self, on: bool) -> Self {
        self.board_units = on;
        self
    }

    /// Whether it reads positions as the board's own units.
    #[must_use]
    pub fn board_units(&self) -> bool {
        self.board_units
    }

    /// Whether the board's sprites are a frame behind its state (the
    /// model's `present.board.sprites_lag`), so a frame played in turn
    /// draws its sprites from the frame before's bodies ([`SpriteLag`]).
    #[must_use]
    pub fn sprites_lag(&self) -> bool {
        self.sprites_lag
    }

    /// Whether the board draws level `level` (the spec's index).
    pub fn draws_level(&self, level: usize) -> bool {
        self.levels.get(level).is_some_and(Option::is_some)
    }

    /// Whether bodies of kind `kind` are the board's sprites.
    pub fn draws_kind(&self, kind: usize) -> bool {
        self.kinds.get(kind).is_some_and(Option::is_some)
    }

    /// The world a frame drawn from its own bodies (no frame before: a
    /// clip's frame 0, a loaded state, a jump) is drawn with: its bodies'
    /// `board_sprite.gone_next` cleared, as the board's sprite RAM for that
    /// frame was copied before the game emptied them. None when no body has
    /// it set, to draw `w` as it is.
    #[must_use]
    pub fn own_frame(&self, w: &World) -> Option<World> {
        let mut out: Option<World> = None;
        for (i, b) in w.bodies.iter().enumerate() {
            let Some(Some(k)) = self.kinds.get(b.kind) else {
                continue;
            };
            let mut nb = *b;
            if k.clear_gone_next(&mut nb) {
                out.get_or_insert_with(|| w.clone()).bodies[i] = nb;
            }
        }
        out
    }

    /// The board's picture of the world's frame, or None when its level
    /// has no board look. `shown` says by body whether the body is drawn
    /// this frame (alive and in the level, as the scene has it); `rank`
    /// gives each body's entry of sprite RAM (`present.sprite_order`, as
    /// the scene ranks it; `u32::MAX` for none). A body with no entry, or
    /// whose entry another body has, takes the lowest free one, so it is
    /// drawn under the others.
    pub fn draw(&self, w: &World, shown: &[bool], rank: &[u32]) -> Option<Picture> {
        self.draw_omitting(w, shown, rank, &Omit::default())
    }

    /// [`BoardArt::draw`] with what a theme draws itself left out
    /// (`omit`): those bodies' sprite entries, the counters' cells (the
    /// screen's own words there), and with the screen every pixel no
    /// sprite drew as [`TRANSPARENT`], but for the counters' cells still
    /// drawn, whose pixels of colour 0 in their bank are transparent and
    /// the rest kept. `drawn` and `cells` still list everything, as the
    /// frame would draw it whole. Omitting nothing draws [`BoardArt::draw`]'s
    /// picture, pen for pen.
    pub fn draw_omitting(
        &self,
        w: &World,
        shown: &[bool],
        rank: &[u32],
        omit: &Omit,
    ) -> Option<Picture> {
        self.make(w, shown, rank, omit, true)
    }

    /// What [`BoardArt::draw`] would draw, without its pixels: `pens` is
    /// empty, and `drawn`, `screen` and `cells` are the frame's. For a tool
    /// that only asks which pictures a frame shows.
    pub fn layout(&self, w: &World, shown: &[bool], rank: &[u32]) -> Option<Picture> {
        self.make(w, shown, rank, &Omit::default(), false)
    }

    fn make(
        &self,
        w: &World,
        shown: &[bool],
        rank: &[u32],
        omit: &Omit,
        paint: bool,
    ) -> Option<Picture> {
        let level = self.levels.get(w.level)?.as_ref()?;
        let look = level.look(w);
        let mut ram = vec![0u8; ENTRIES * 4];
        let mut taken = [false; ENTRIES];
        let mut at: Vec<(usize, usize)> = Vec::new();
        let mut later = Vec::new();
        for (i, b) in w.bodies.iter().enumerate() {
            // A look with its sprites off draws none: the bodies stay in
            // play, the board shows only its tile layer. A body whose
            // sprite is hidden this frame takes no entry either, as a
            // program that copies nothing of an object it still places.
            if look.sprites_off
                || !shown.get(i).copied().unwrap_or(false)
                || !self.draws_kind(b.kind)
                || matches!(self.kinds.get(b.kind), Some(Some(k)) if k.hides(b))
            {
                continue;
            }
            match rank.get(i).copied().map(|r| r as usize) {
                Some(r) if r < ENTRIES && !taken[r] => {
                    taken[r] = true;
                    at.push((i, r));
                }
                _ => later.push(i),
            }
        }
        for i in later {
            if let Some(r) = taken.iter().position(|t| !t) {
                taken[r] = true;
                at.push((i, r));
            }
        }
        let mut drawn = Vec::new();
        // The bodies' other sprites, placed once every body has its own
        // entry: (body, which, the entry it wants, its entry's bytes).
        let mut extras: Vec<(usize, usize, usize, [u8; 4])> = Vec::new();
        for (i, r) in at {
            let b = &w.bodies[i];
            let Some(Some(k)) = self.kinds.get(b.kind) else {
                continue;
            };
            // The entry's bytes: the position's own, or in the board's
            // units those that draw the sprite there.
            let (x, y) = KindSprite::bytes(self.board_units, b.x.floor(), b.y.floor());
            let play = self.play.kinds.get(b.kind);
            let mut shown_extras = 0;
            // By pool: how many of the body's sprites its block holds.
            let mut pooled: Vec<(usize, usize)> = Vec::new();
            for (n, e) in k.extra.iter().enumerate() {
                let keys = play.and_then(|p| p.extras.get(n));
                let picture = keys.map_or_else(|| e.picture.read(b), |x| x.picture.read(w, b));
                // How many are drawn: one while its picture is set, or
                // what its keys say (a test, a hidden state, a repeat).
                let count = match keys {
                    Some(x) => x.count(w, i),
                    None => usize::from(picture != 0),
                };
                if count == 0 {
                    continue;
                }
                let mut flags = match keys {
                    Some(x) => x.flags.as_ref().map_or(0, |f| f.read(w, b)),
                    None => e.flags.map_or(0, |f| f.read(b)),
                };
                if e.flip_when_facing_left && b.facing_left {
                    flags ^= 0x10;
                }
                // The body it is placed from: its own, or its anchor's.
                let from = keys
                    .and_then(|x| x.placed_from(w, i))
                    .map_or(b, |j| &w.bodies[j]);
                let offset = keys.map_or(e.offset, |x| x.offset(w, b));
                let step = keys
                    .and_then(|x| x.repeat.as_ref())
                    .map_or([0, 0], |r| r.step);
                for c in 0..count as i32 {
                    let (ex, ey) = KindSprite::bytes(
                        self.board_units,
                        from.x.floor() + i64::from(offset[0] + c * step[0]),
                        from.y.floor() + i64::from(offset[1] + c * step[1]),
                    );
                    // A y of its own is the entry's byte as it is.
                    let ey = keys
                        .and_then(|x| x.y.as_ref())
                        .map_or(ey, |y| i64::from(y.read(w, b)) + i64::from(c * step[1]));
                    // In its pool's block, the k-th of the body's sprites
                    // there the k-th entry of the block; else the k-th one
                    // drawn wants the k-th entry after the body's.
                    let block = keys
                        .and_then(|x| x.pool)
                        .and_then(|p| Some((p, self.play.block_of(w, i, p)?)));
                    let want = match block {
                        Some((p, first)) => {
                            let at = match pooled.iter_mut().find(|q| q.0 == p) {
                                Some(q) => {
                                    q.1 += 1;
                                    q.1 - 1
                                }
                                None => {
                                    pooled.push((p, 1));
                                    0
                                }
                            };
                            first + at
                        }
                        None => {
                            shown_extras += 1;
                            r + shown_extras
                        }
                    };
                    extras.push((i, n, want, [ey as u8, flags, picture, ex as u8]));
                }
            }
            // Feature `sprite.board.values`: its picture and flags as the
            // board's play reads them, when it plays.
            let mut flags = match play.filter(|p| p.picture.is_some()) {
                Some(p) => p.flags.as_ref().map_or(0, |f| f.read(w, b)),
                None => k.flags.map_or(0, |f| f.read(b)),
            };
            let mut picture = play
                .and_then(|p| p.picture.as_ref())
                .map_or_else(|| k.picture.read(b), |s| s.read(w, b));
            // Feature `sprite.board.clips`: the picture its clip is on.
            if let Some(f) = play.and_then(|p| p.frame(w, i)) {
                picture = f.picture.read(w, b);
                if let Some(fl) = &f.flags {
                    flags = fl.read(w, b);
                }
                if f.flip {
                    flags ^= 0x10;
                }
            }
            if k.flip_when_facing_left && b.facing_left {
                flags ^= 0x10;
            }
            if !omit.bodies.get(i).copied().unwrap_or(false) && !omit.parts.contains(&(i, None)) {
                ram[r * 4..r * 4 + 4].copy_from_slice(&[y as u8, flags, picture, x as u8]);
            }
            let (px, py) = video::sprite_place(x as i32, y as i32);
            let u = i64::from(video::UNIT);
            let code = (u16::from(picture) + 256 * u16::from((flags >> 3) & 1))
                % self.gfx.sprites.len().max(1) as u16;
            drawn.push(Drawn {
                body: i,
                extra: None,
                kind: b.kind,
                entry: r,
                rect: [i64::from(px) * u, i64::from(py) * u, 32, 32],
                code,
                flags,
            });
        }
        // The other sprites, each in the entry after its body's own (the
        // k-th drawn one k+1 after) as the program copies it there, else
        // in the lowest entry still free, in the bodies' order; with every
        // entry taken they aren't drawn.
        for (i, n, want, bytes) in extras {
            let r = if want < ENTRIES && !taken[want] {
                want
            } else if let Some(r) = taken.iter().position(|t| !t) {
                r
            } else {
                break;
            };
            taken[r] = true;
            if !omit.bodies.get(i).copied().unwrap_or(false) && !omit.parts.contains(&(i, Some(n)))
            {
                ram[r * 4..r * 4 + 4].copy_from_slice(&bytes);
            }
            let [y, flags, picture, x] = bytes;
            let (px, py) = video::sprite_place(i32::from(x), i32::from(y));
            let u = i64::from(video::UNIT);
            let code = (u16::from(picture) + 256 * u16::from((flags >> 3) & 1))
                % self.gfx.sprites.len().max(1) as u16;
            drawn.push(Drawn {
                body: i,
                extra: Some(n),
                kind: w.bodies[i].kind,
                entry: r,
                rect: [i64::from(px) * u, i64::from(py) * u, 32, 32],
                code,
                flags,
            });
        }
        // Feature `present.board.groups`: objects that are no body, each
        // in its entry from the group's first, numbered after the bodies.
        let mut object = w.bodies.len();
        for g in &self.play.groups {
            for (k, bytes) in g.objects(w).iter().enumerate() {
                let (i, r) = (object, g.entry + k);
                object += 1;
                if look.sprites_off || r >= ENTRIES || taken[r] {
                    continue;
                }
                taken[r] = true;
                if !omit.bodies.get(i).copied().unwrap_or(false) && !omit.parts.contains(&(i, None))
                {
                    ram[r * 4..r * 4 + 4].copy_from_slice(bytes);
                }
                let [y, flags, picture, x] = *bytes;
                let (px, py) = video::sprite_place(i32::from(x), i32::from(y));
                let u = i64::from(video::UNIT);
                let code = (u16::from(picture) + 256 * u16::from((flags >> 3) & 1))
                    % self.gfx.sprites.len().max(1) as u16;
                drawn.push(Drawn {
                    body: i,
                    extra: None,
                    kind: g.kind,
                    entry: r,
                    rect: [i64::from(px) * u, i64::from(py) * u, 32, 32],
                    code,
                    flags,
                });
            }
        }
        // In sprite RAM's order, as the board draws them and as the
        // original's sprites are listed (row
        // look-where-model-list-in-body-order: listed by body, a model's
        // list read as another draw order than the original's).
        drawn.sort_by_key(|d| d.entry);
        let omit_cells = (!omit.cells.is_empty()).then_some(omit.cells.as_slice());
        // Feature `present.board.screen_by`: the screen a counter picks,
        // in place of the look's.
        let by = self
            .play
            .screen_by
            .as_ref()
            .and_then(|s| s.address(w))
            .and_then(|a| self.picked.iter().find(|p| p.0 == a));
        let (screen, stage, base) = match by {
            Some((_, slot, v)) => (Some(slot.clone()), None, v),
            None => (look.screen.clone(), look.stage.clone(), &look.videoram),
        };
        let (videoram, cells) = level.cells_with(base, w, omit_cells);
        // Feature `level.board.cycles.played`: the colours its cycles have
        // written, over the look's.
        let mut palette = look.palette;
        for (c, st) in self
            .play
            .cycles
            .get(w.level)
            .into_iter()
            .flatten()
            .zip(&w.board.cycles)
        {
            for (at, colour) in c.writes(*st) {
                if let Some(p) = palette.get_mut(at as usize / 2) {
                    *p = video::color_9bit(u16::from(colour) | (u16::from(at as u8 & 1) << 8));
                }
            }
        }
        if !paint {
            return Some(Picture {
                pens: Vec::new(),
                palette,
                drawn,
                screen,
                stage,
                cells,
                recolor: Vec::new(),
            });
        }
        let mut pens = vec![0u8; video::WIDTH * video::HEIGHT];
        video::draw(&self.gfx, &videoram, &ram, false, &mut pens);
        if omit.screen {
            let mut kept = vec![false; 960];
            for (k, c) in cells.iter().enumerate() {
                if !omit.cells.get(k).copied().unwrap_or(false) {
                    kept[c.cell] = true;
                }
            }
            for (i, p) in pens.iter_mut().enumerate() {
                // A sprite's own pixels stay the board's; where a sprite's
                // mask hides what is under it, the theme's room shows (a
                // door the guests come out of).
                if *p & video::SPRITE_BIT != 0 {
                    continue;
                }
                let cell = (i / video::WIDTH / 16) * 32 + (i % video::WIDTH) / 16;
                if !(kept.get(cell).copied().unwrap_or(false) && *p & 0x0f != 0) {
                    *p = TRANSPARENT;
                }
            }
        }
        Some(Picture {
            pens,
            palette,
            drawn,
            screen,
            stage,
            cells,
            recolor: Vec::new(),
        })
    }

    /// Every name a theme may give a picture the board draws, each with
    /// its size in the board's picture's pixels: each `board-screen` slot
    /// a level's look shows (by its slot name), each board-drawn entity's
    /// sprite at every picture code the lift's sprites hold
    /// ([`sprite_name`]), and each counter's digits or tile
    /// ([`counter_name`]). The names come from the model and the count of
    /// the lift's sprites only: nothing of a picture.
    #[must_use]
    pub fn names(&self) -> Vec<(String, [u32; 2])> {
        let mut out: Vec<(String, [u32; 2])> = Vec::new();
        let add = |n: String, size: [u32; 2], out: &mut Vec<(String, [u32; 2])>| {
            if !out.iter().any(|(x, _)| *x == n) {
                out.push((n, size));
            }
        };
        for l in self.levels.iter().flatten() {
            let looks = std::iter::once(&l.base).chain(l.looks.iter().map(|(_, x)| x));
            for x in looks {
                if let Some(sc) = &x.screen {
                    add(sc.clone(), SCREEN_SIZE, &mut out);
                }
                if let Some(st) = &x.stage {
                    add(st.clone(), SCREEN_SIZE, &mut out);
                }
            }
        }
        let codes = self.gfx.sprites.len() as u16;
        for (k, ks) in self.kinds.iter().enumerate() {
            if ks.is_none() {
                continue;
            }
            for c in 0..codes {
                add(sprite_name(&self.kind_names[k], c), SPRITE_SIZE, &mut out);
            }
        }
        // Each sprite in each colour bank ([`banked_name`]): unique by
        // their `@`, so pushed without the search.
        for (k, ks) in self.kinds.iter().enumerate() {
            if ks.is_none() {
                continue;
            }
            for c in 0..codes {
                for bank in 0..4u8 {
                    out.push((banked_name(&self.kind_names[k], c, bank), SPRITE_SIZE));
                }
            }
        }
        for l in self.levels.iter().flatten() {
            for n in &l.numbers {
                for d in 0..10 {
                    add(n.digit_name(d), CELL_SIZE, &mut out);
                }
            }
            for r in &l.repeats {
                add(counter_name(&r.name, None), CELL_SIZE, &mut out);
            }
            for t in &l.texts {
                for &(_, word) in &t.cells {
                    add(letter_name(word), CELL_SIZE, &mut out);
                }
            }
        }
        // Each counter's letter slots, after the texts' letters: a theme's
        // letter pictures draw its cells where it names none of their own.
        for letter in self.counter_letters().into_values() {
            add(letter, CELL_SIZE, &mut out);
        }
        out
    }

    /// Each counter cell's name ([`counter_name`]) and its letter slot
    /// (kit-letter-slots): the letter picture that draws the cell where a
    /// theme has no picture of the cell's own name, the tile's name as a
    /// text writing it gives it ([`letter_name`]). A cell already named by
    /// its letter (a high score's initials) isn't listed.
    #[must_use]
    pub fn counter_letters(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for l in self.levels.iter().flatten() {
            for n in &l.numbers {
                for d in 0..10 {
                    let (name, letter) = (n.digit_name(d), n.digit_letter(d));
                    if name != letter {
                        out.entry(name).or_insert(letter);
                    }
                }
            }
            for r in &l.repeats {
                out.entry(counter_name(&r.name, None))
                    .or_insert_with(|| letter_name(r.word));
            }
        }
        out
    }

    /// The board's named pictures as a presentation a large-art look
    /// resolves its rules against ([`gp_present::art::Art::new`]): the
    /// pictures [`BoardArt::names`] gives, in its order, on a screen the
    /// size of the board's picture.
    #[must_use]
    pub fn present(&self) -> gp_present::Present {
        gp_present::Present {
            screen: gp_present::Screen {
                size: SCREEN_SIZE,
                aspect: [1, 1],
                overscan: [0; 4],
                sprite_limit: None,
                x_wraps: false,
            },
            pictures: self
                .names()
                .into_iter()
                .map(|(file, size)| gp_present::Picture { file, size })
                .collect(),
            ..gp_present::Present::default()
        }
    }

    /// A screen's cells as a theme's rooms read them
    /// (`gp_present::art::room`): its 32 by 30 cells of 16 pixels, each
    /// one's tile code, colour bank and priority from the screen's word,
    /// and the colours of its tile's 64 pixels in the colours of the first
    /// look that shows the screen (the level's own, then its `looks`). None
    /// for a screen no look shows. All of it from the player's lift.
    #[must_use]
    pub fn screen_cells(&self, screen: &str) -> Option<gp_present::art::room::Cells> {
        let look = self.levels.iter().flatten().find_map(|l| {
            std::iter::once(&l.base)
                .chain(l.looks.iter().map(|(_, x)| x))
                .find(|x| x.screen.as_deref() == Some(screen))
        })?;
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        let cells = (0..960)
            .map(|i| {
                let v = &look.videoram;
                let word = u16::from(v[i * 2]) | (u16::from(v[i * 2 + 1]) << 8);
                let bank = ((word >> 12) & 3) as u8;
                let tile = word & 0x3ff;
                let colors = self.gfx.tiles[usize::from(tile) % self.gfx.tiles.len()]
                    .iter()
                    .map(|&pix| rgb(look.palette[usize::from(bank * 16 + (pix & 0x0f)) & 0x3f]))
                    .collect();
                gp_present::art::room::Cell {
                    tile,
                    bank,
                    prio: ((word >> 14) & 3) as u8,
                    colors,
                    flip: [word & 0x400 != 0, word & 0x800 != 0],
                }
            })
            .collect();
        Some(gp_present::art::room::Cells {
            cols: 32,
            rows: 30,
            size: CELL_SIZE[0] as i64,
            cells,
        })
    }

    /// A picture of the board's, as the frame's sprite of `kind` with
    /// `code` and `flags` draws it on its own, 32 by 32 RGBA: for a
    /// person's own contact sheet of the codes an entity shows, from their
    /// own lift. Its colours are the level's first look's.
    #[must_use]
    /// A sprite's pens (0 to 15), as `#+ recolor` names them.
    pub fn sprite_pens(&self, code: u16) -> Option<Vec<u8>> {
        self.gfx
            .sprites
            .get(code as usize % self.gfx.sprites.len().max(1))
            .map(|s| s.to_vec())
    }

    pub fn sprite_rgba(&self, level: usize, code: u16, flags: u8) -> Option<Vec<[u8; 4]>> {
        let l = self.levels.get(level)?.as_ref()?;
        let sprite = self
            .gfx
            .sprites
            .get(code as usize % self.gfx.sprites.len())?;
        let color = ((!flags & 3) << 4) & 0x30;
        Some(
            sprite
                .iter()
                .map(|&v| {
                    let pix = color | v;
                    if pix & 0x07 == 0 {
                        [0, 0, 0, 0]
                    } else {
                        let c = l.base.palette[(pix & 0x3f) as usize];
                        [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
                    }
                })
                .collect(),
        )
    }
}

/// The board's named pictures ([`BoardArt::present`]) of the model a
/// bundle's bytes hold (as `gp_load` takes them), its lifted files read by
/// `read`: what a large-art theme for an arcade game names. None for a
/// model that names no board art.
pub fn present_of(bundle: &[u8], read: Read) -> Result<Option<gp_present::Present>, String> {
    let b = gp_interp::lifted::Bundle::from_bytes(bundle)?;
    let model = b.parse_model()?;
    let spec = gp_interp::compile::compile(&model, &b.assets)?;
    Ok(BoardArt::load_with(&model, &spec, read)?.map(|a| a.present()))
}

/// An arcade model's board art and what drawing a frame needs besides the
/// world: for a player whose game runs somewhere else (the page's game
/// module, in its Worker) and hands over each frame's canonical state and
/// which bodies it shows. Each body's sprite entry comes from the
/// presentation (`present.sprite_order`) as the scene ranks it, the
/// world's own data, so it is the game's; whether a body shows this frame
/// depends on its animation, which only the game's player holds, so the
/// caller says.
pub struct Companion {
    spec: Spec,
    present: gp_present::Present,
    art: BoardArt,
    /// The board's one-frame sprite lag ([`SpriteLag`]), over the frames
    /// the page hands over in turn.
    lag: std::sync::Mutex<SpriteLag>,
}

/// The MCR board's one-frame sprite lag (issue #42): the game copies its
/// objects into sprite RAM as a frame starts, before it moves them, so the
/// board's picture of a frame shows the objects as they stood a frame
/// before, while its background is the frame's own. A model's state is
/// the game's, so its picture is drawn from a world whose bodies are the
/// frame before's and the rest this frame's; the rules never see it.
///
/// Kept by whoever draws the frames in turn. Each frame is told by the
/// world's `frame`: the next frame moves the lag on, the same frame again
/// draws the same (a page drawing a frame both bare and in a theme), and
/// any other (a jump, a loaded state, the first frame) draws the frame's
/// own bodies, there being no frame before, with their
/// `board_sprite.gone_next` cleared ([`BoardArt::own_frame`]): so a hook
/// that sets it on a loaded state shows the objects on that frame and
/// hides them on the next, as the board does when the game empties them
/// as the loaded frame ends. A loaded state whose frame before is known
/// (a clip's start, the original's frame before it translated) is told it
/// first ([`SpriteLag::before_start`]) and draws its sprites from it as
/// the next frame does from its frame before.
#[derive(Debug, Default)]
pub struct SpriteLag {
    /// The last frame seen, its bodies and which of them it showed.
    now: Option<(u64, Vec<gp_sim::world::Body>, Vec<bool>)>,
    /// The frame before it, the same.
    before: Option<(u64, Vec<gp_sim::world::Body>, Vec<bool>)>,
    /// The last frame seen's counts of turns (`BoardState::turns`, feature
    /// `sprite.board.clips.turns`), and the frame before's: a clip on
    /// turns picks its picture by the count as it stood with the bodies
    /// drawn. None where there is no frame before.
    turns_now: Vec<[u32; 2]>,
    turns_before: Option<Vec<[u32; 2]>>,
    /// Core `level.drop_removed`: the bodies the last frame seen dropped as
    /// it started, by their index in the frame before. They are taken out of
    /// that frame's bodies too (being removed, the board drew nothing of
    /// them), so the lagged bodies keep the indices of the frame's own; a
    /// painter kept by the lagged bodies drops the same ([`Self::dropped`]).
    dropped: Vec<usize>,
    /// The frame before a loaded start, given by [`Self::before_start`]:
    /// its bodies and which it showed, the frame before of the next frame
    /// seen that isn't the last one's next.
    start: Option<(Vec<gp_sim::world::Body>, Vec<bool>)>,
}

impl SpriteLag {
    /// The frame before a loaded state's, its bodies and which of them it
    /// showed (the original's frame before a clip's start, translated): the
    /// next frame seen that doesn't follow the last one draws its sprites
    /// from these, as the board draws the loaded frame's from the objects
    /// its sprite RAM was given a frame before, in place of the frame's own
    /// (row clip-frame-0-sprites-a-frame-ahead-at-a-loaded-start).
    pub fn before_start(&mut self, bodies: Vec<gp_sim::world::Body>, shown: Vec<bool>) {
        self.start = Some((bodies, shown));
    }

    /// The bodies the last frame seen dropped as it started ([`SpriteLag`]),
    /// by their index in the frame before; empty on most frames.
    #[must_use]
    pub fn dropped(&self) -> &[usize] {
        &self.dropped
    }

    /// The world and shown bodies to draw `w`'s frame with on `art`: `w`
    /// with the frame before's bodies and their `shown`; with no frame
    /// before, `w` as [`BoardArt::own_frame`] gives it; None to draw `w`
    /// and `shown` as they are. A board whose sprites aren't behind its
    /// state (`present.board.sprites_lag = 0`) draws every frame from its
    /// own bodies, as [`BoardArt::own_frame`] gives them.
    pub fn lagged(
        &mut self,
        art: &BoardArt,
        w: &World,
        shown: &[bool],
    ) -> Option<(World, Vec<bool>)> {
        if !art.sprites_lag {
            return art.own_frame(w).map(|w| (w, shown.to_vec()));
        }
        let seen = self.now.as_ref().map(|n| n.0);
        if seen != Some(w.frame) {
            let start = self.start.take();
            self.before = if seen.is_some_and(|f| f + 1 == w.frame) {
                self.turns_before = Some(std::mem::take(&mut self.turns_now));
                self.now.take()
            } else {
                // A start's frame before came with no counts: the frame's
                // own stand.
                self.turns_before = None;
                start.map(|(bodies, shown)| (w.frame.wrapping_sub(1), bodies, shown))
            };
            self.dropped.clear();
            if let (Some((_, bodies, shown)), Some(&(spawns, at_least))) =
                (self.before.as_mut(), art.drops.get(w.level))
            {
                let gone = gp_sim::systems::removed_to_drop_in(spawns, at_least, bodies);
                gp_sim::systems::drop_at(bodies, &gone);
                gp_sim::systems::drop_at(shown, &gone);
                if let Some(turns) = self.turns_before.as_mut() {
                    gp_sim::systems::drop_at(turns, &gone);
                }
                self.dropped = gone;
            }
            self.now = Some((w.frame, w.bodies.clone(), shown.to_vec()));
            self.turns_now.clone_from(&w.board.turns);
        }
        let Some((_, bodies, shown)) = self.before.as_ref() else {
            return art.own_frame(w).map(|w| (w, shown.to_vec()));
        };
        let mut l = w.clone();
        l.bodies.clone_from(bodies);
        if let Some(turns) = &self.turns_before {
            l.board.turns.clone_from(turns);
        }
        Some((l, shown.clone()))
    }
}

impl Companion {
    /// From the model bundle the game was loaded from (its bytes, as
    /// `gp_load` takes them, profile switches and all), the presentation
    /// text (`assets/present.txt`) and the lifted files `read` gives by
    /// name. None for a model that names no board art.
    pub fn open(bundle: &[u8], present_text: &str, read: Read) -> Result<Option<Self>, String> {
        let b = gp_interp::lifted::Bundle::from_bytes(bundle)?;
        let model = b.parse_model()?;
        let spec = gp_interp::compile::compile(&model, &b.assets)?;
        let present = gp_present::text::read(present_text)?;
        Ok(BoardArt::load_with(&model, &spec, read)?.map(|art| Self {
            spec,
            present,
            art,
            lag: std::sync::Mutex::new(SpriteLag::default()),
        }))
    }

    /// The world and shown bodies the frame whose canonical state is
    /// `state` is drawn with: its sprites a frame late ([`SpriteLag`]).
    fn lagged(&self, state: &[u8], shown: &[bool]) -> Result<(World, Vec<bool>), String> {
        let w = World::from_canonical(&self.spec, state)?;
        let mut lag = self
            .lag
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(lag
            .lagged(&self.art, &w, shown)
            .unwrap_or_else(|| (w, shown.to_vec())))
    }

    /// The board's picture of the frame whose canonical state is `state`
    /// (`gp_sim::World::canonical`), the bodies `shown` by body (the game's
    /// scene: those it draws this frame), its sprites those of the frame
    /// before when that was the last handed over ([`SpriteLag`]). None on
    /// a level without board art.
    pub fn frame(&self, state: &[u8], shown: &[bool]) -> Result<Option<Picture>, String> {
        let (w, shown) = self.lagged(state, shown)?;
        let scene = gp_present::Animator::new().scene(&self.present, &self.spec, &w);
        Ok(self.art.draw(&w, &shown, &scene.rank))
    }

    /// The board's art, for its names and themes.
    #[must_use]
    pub fn art(&self) -> &BoardArt {
        &self.art
    }

    /// Reads the model's positions as the board's own units (`on`, its
    /// state mapping's `board_units`) or as the sprite RAM's bytes, which
    /// is how it opens.
    pub fn set_board_units(&mut self, on: bool) {
        self.art.board_units = on;
    }

    /// [`Companion::frame`] drawn in `theme` ([`BoardArt::themed`]).
    pub fn themed(
        &self,
        theme: &mut BoardTheme,
        state: &[u8],
        shown: &[bool],
    ) -> Result<Option<Themed>, String> {
        let w = World::from_canonical(&self.spec, state)?;
        let mut lag = self
            .lag
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(self
            .art
            .themed_lagged(theme, &mut lag, &self.present, &self.spec, &w, shown))
    }
}

impl BoardArt {
    /// [`BoardArt::themed`] of a frame played in turn, as the page draws
    /// it ([`Companion::themed`]): its sprites a frame late (`lag`, kept by
    /// the caller over the frames), the painter keeping to its bodies
    /// across a drop of removed ones, ranked by the scene of the lagged
    /// world. For a tool that plays clips natively (`gp theme look
    /// coverage`).
    pub fn themed_lagged(
        &self,
        theme: &mut BoardTheme,
        lag: &mut SpriteLag,
        present: &gp_present::Present,
        spec: &Spec,
        w: &World,
        shown: &[bool],
    ) -> Option<Themed> {
        let (w, shown) = lag
            .lagged(self, w, shown)
            .unwrap_or_else(|| (w.clone(), shown.to_vec()));
        // The painter keeps to its bodies across a drop of removed ones
        // (core `level.drop_removed`), on the frame it steps on to.
        if theme.last.is_some_and(|l| l + 1 == w.frame) {
            theme.painter.drop_bodies(lag.dropped());
        }
        let scene = gp_present::Animator::new().scene(present, spec, &w);
        // The fields of the bodies the frame is drawn with: the lagged
        // ones (GitHub issue 310).
        let fields = |i: usize, name: &str| gp_interp::state::body_field(spec, &w, i, name);
        self.themed_by(theme, &w, &shown, &scene.rank, &fields)
    }
}

/// A large-art theme over the board's pictures (docs/formats/board-art.md,
/// "Themes"): the rules of `gp_present::art`, the same reader and painter
/// an NES game's theme is drawn with, resolved against the board's named
/// pictures ([`BoardArt::present`]). It keeps the painter's memory from
/// frame to frame (a picture's age for `timed`, the props' bursts).
pub struct BoardTheme {
    pub art: gp_present::art::Art,
    present: gp_present::Present,
    index: BTreeMap<String, u32>,
    painter: gp_present::art::Painter,
    /// The game frame the painter last stepped on.
    last: Option<u64>,
    /// The rooms the theme built (`#+ room`), each over a screen the board
    /// shows, from the screen's cells in the player's lift.
    pub rooms: Vec<BuiltRoom>,
    /// The counters the theme leaves out (`#+ counter_off`), each with
    /// the tests that must hold, by the spec's counter indices. A rule
    /// naming a counter the model hasn't got is passed over.
    counter_off: Vec<(usize, Vec<Test>)>,
    /// The check of a view that places ([`BoardTheme::check_view`]), and
    /// what it found wrong with the last frame drawn.
    check: Option<gp_present::art::faults::Check>,
    pub view_faults: Vec<gp_present::art::faults::Fault>,
    /// While it is checked: how many bodies the view had a place for in the
    /// last frame drawn, None on a screen it does not place.
    pub placed: Option<u64>,
}

impl BoardTheme {
    /// Holds every frame drawn from here on to the theme's view: what is
    /// out of place is in `view_faults` after each (`gp theme view check`;
    /// GitHub issue 310).
    pub fn check_view(&mut self) {
        self.check = Some(gp_present::art::faults::Check::new(&self.art));
    }

    /// A picture's name, by its number in the theme's presentation.
    #[must_use]
    pub fn picture(&self, pic: u32) -> Option<&str> {
        self.present
            .pictures
            .get(pic as usize)
            .map(|p| p.file.as_str())
    }

    /// The room rules (`#+ room_fill`, `room_run`, `room_box`, `room_at`) whose class
    /// found no cell on a screen `shown` takes, so they draw nothing
    /// there: each rule's line, its class and those screens, by line.
    #[must_use]
    pub fn empty_rooms(&self, shown: &dyn Fn(&str) -> bool) -> Vec<(usize, String, Vec<String>)> {
        let mut out: Vec<(usize, String, Vec<String>)> = Vec::new();
        for built in self.rooms.iter().filter(|b| shown(&b.screen)) {
            let room = &self.art.rules.rooms[built.room];
            for (place, cells) in room.places.iter().zip(&built.cells) {
                if *cells > 0 {
                    continue;
                }
                match out.iter_mut().find(|(l, _, _)| *l == place.line) {
                    Some(o) => o.2.push(built.screen.clone()),
                    None => out.push((place.line, place.class.clone(), vec![built.screen.clone()])),
                }
            }
        }
        out.sort();
        out
    }
}

/// A room a theme built over one of the board's screens: the screen's
/// slot and picture number, its room's number in the rules' `rooms`, and
/// the cells each of the room's rules found (by its place in the room's
/// `places`). A rule that found none draws nothing on that screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltRoom {
    pub screen: String,
    pub pic: u32,
    pub room: usize,
    pub cells: Vec<usize>,
}

/// A frame drawn in a theme: the board's picture with what the theme
/// draws itself left out ([`BoardArt::draw_omitting`]), and the theme's
/// draws, in the board's picture's pixels (in sixteenths, as
/// [`gp_present::art::ArtDraw`] has them). The board's picture is painted
/// before `frame.draws[board_at..]`: over the theme's screen, under its
/// sprites.
pub struct Themed {
    pub picture: Picture,
    pub frame: gp_present::art::ArtFrame,
    pub board_at: usize,
    /// By `picture.drawn`: whether the board still draws that sprite (the
    /// theme left it the game's own), for a tool that asks what of a frame
    /// the theme covers (`gp theme look coverage`). Empty where nobody
    /// asked.
    pub kept: Vec<bool>,
    /// By `picture.cells`: whether the board still draws that counter's
    /// digit or text's letter (the theme left it the game's own, or has no
    /// picture for it), for the same tool. Empty where nobody asked.
    pub kept_cells: Vec<bool>,
}

impl BoardArt {
    /// A large-art theme's rules (`gp-art 1`) read and resolved against the
    /// board's named pictures. A rule naming a picture the board hasn't
    /// got is passed over, as on the NES; rules that draw none of them are
    /// refused, as a theme made for another game.
    pub fn theme(&self, text: &str) -> Result<BoardTheme, String> {
        self.theme_seeded(text, 0)
    }

    /// [`BoardArt::theme`], its rooms' piece alternatives (`a|b`) picked
    /// by `seed` (the page gives a new one each time it loads a theme).
    pub fn theme_seeded(&self, text: &str, seed: u64) -> Result<BoardTheme, String> {
        let rules = gp_present::art::ArtRules::read(text)?;
        let present = self.present();
        let mut art = gp_present::art::Art::new(rules, &present)?;
        art.room_seed = seed;
        // A room drawn on other sets' tile codes (`sets=`) isn't built on
        // this lift's screen, which keeps the board's own picture.
        art.room_set = self.set.clone();
        // Each room over its screen's cells, as the board has them.
        let mut rooms = Vec::new();
        for (pic, room) in art.room_screens(&present) {
            let screen = present.pictures[pic as usize].file.clone();
            if let Some(cells) = self.screen_cells(&screen) {
                let found = art.build_room(&present, pic, &cells)?;
                rooms.push(BuiltRoom {
                    screen,
                    pic,
                    room,
                    cells: found,
                });
            }
        }
        // A banked name (`NAME@BANK`) is in the index only where the theme
        // draws that picture by it: every other sprite keeps its plain
        // name's picture and rules (owner 2026-11-29: with every banked
        // name indexed, each sprite took a banked picture the theme
        // hasn't got, and the mugs lost theirs). Every line that draws a
        // picture names it: `pic`, `timed` and `also`, plain, in a region
        // (`#+ in`), on a screen (`#+ on`), in a figure (`#+ with`) or by the
        // model's counters (`#+ when`), and every name of a sprite's lines
        // (`#+ sprite_anchor`, `#+ sprite_input`); a banked name only a recolour
        // or a `held`/`face` line gives keeps the code's own picture (row
        // colour-bank-hand-in-on-one-numbering).
        let r = &art.rules;
        let banked: std::collections::BTreeSet<&str> = (r.pics.iter().map(|p| p.build.as_str()))
            .chain(r.timed.iter().map(|t| t.build.as_str()))
            .chain(r.also.iter().map(|a| a.build.as_str()))
            .chain(r.region_pics.iter().map(|(_, p)| p.build.as_str()))
            .chain(r.region_timed.iter().map(|(_, t)| t.build.as_str()))
            .chain(r.on_screen.iter().map(|o| o.rule.build()))
            .chain(r.with_figure.iter().map(|o| o.rule.build()))
            .chain(r.when_counters.iter().map(|o| o.rule.build()))
            // A sprite's anchors and the pictures its inputs look for
            // (`#+ sprite_anchor`, `#+ sprite_input`): a banked one is told
            // from the code's other banks only by its own name.
            .chain(r.sprites.iter().flat_map(|s| s.builds()))
            .filter(|b| b.contains('@'))
            .collect();
        let index = present
            .pictures
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.file.contains('@') || banked.contains(p.file.as_str()))
            .map(|(i, p)| (p.file.clone(), i as u32))
            .collect();
        let counter = |name: &str| self.counter_names.iter().position(|n| n == name);
        let counter_off = art
            .rules
            .counter_off
            .iter()
            .filter_map(|r| {
                let when = r
                    .when
                    .iter()
                    .map(|(c, cmp, value)| {
                        Some(Test {
                            counter: counter(c)?,
                            cmp: cmp_of(cmp)?,
                            value: *value,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some((counter(&r.counter)?, when))
            })
            .collect();
        Ok(BoardTheme {
            art,
            present,
            index,
            painter: gp_present::art::Painter::new(),
            last: None,
            rooms,
            counter_off,
            check: None,
            view_faults: Vec::new(),
            placed: None,
        })
    }

    /// `#+ show_through LOWER... under UPPER...` on a themed frame's
    /// `draws`: for each sprite of `full` a rule names as lower, under a
    /// sprite it names as upper in a later entry (drawn over it, so the
    /// theme paints the upper one's picture after), both drawn by the
    /// theme (`scene_of`, the scene's body each is), the lower one's
    /// picture is drawn again right after the upper one's, cut to each
    /// box of screen pixels where the board shows the lower sprite through
    /// the upper one ([`BoardArt::see_through`]). Row
    /// bonus-can-top-hidden-behind-the-bartender: the board's man was
    /// drawn over the can, its top showing through his sprite's hole; his
    /// new picture had none, and hid it.
    fn show_through(
        &self,
        rules: &[gp_present::art::ShowThrough],
        full: &Picture,
        scene_of: &[Option<usize>],
        draws: &mut Vec<gp_present::art::ArtDraw>,
    ) {
        use gp_present::art::{ART_SUB, Of, Src};
        if rules.is_empty() {
            return;
        }
        let named = |d: &Drawn, list: &[String]| {
            let e = &self.kind_names[d.kind];
            let (banked, plain) = (
                banked_sprite_name(e, d.code, d.flags),
                sprite_name(e, d.code),
            );
            list.iter().any(|x| *x == banked || *x == plain)
        };
        let art_of = |draws: &[gp_present::art::ArtDraw], s: usize| {
            draws
                .iter()
                .position(|a| a.of == Of::Body(s) && matches!(a.src, Src::Art(_)))
        };
        let u = ART_SUB;
        let mut again: Vec<(usize, Vec<gp_present::art::ArtDraw>)> = Vec::new();
        let order = by_body(&full.drawn);
        for &lk in &order {
            let lo = &full.drawn[lk];
            let Some(ls) = scene_of.get(lk).copied().flatten() else {
                continue;
            };
            for &uk in &order {
                let up = &full.drawn[uk];
                let Some(us) = scene_of.get(uk).copied().flatten() else {
                    continue;
                };
                if up.entry <= lo.entry
                    || !rules
                        .iter()
                        .any(|r| named(lo, &r.lower) && named(up, &r.upper))
                {
                    continue;
                }
                let (Some(li), Some(ui)) = (art_of(draws, ls), art_of(draws, us)) else {
                    continue;
                };
                let cuts: Vec<_> = self
                    .see_through(lo, up)
                    .into_iter()
                    .filter_map(|[x, y, w, h]| {
                        let mut a = draws[li].clone();
                        let [mut x0, mut y0, mut x1, mut y1] =
                            [x * u, y * u, (x + w) * u, (y + h) * u];
                        if let Some([cx, cy, cw, ch]) = a.clip {
                            (x0, y0) = (x0.max(cx), y0.max(cy));
                            (x1, y1) = (x1.min(cx + cw), y1.min(cy + ch));
                        }
                        a.clip = Some([x0, y0, x1 - x0, y1 - y0]);
                        (x1 > x0 && y1 > y0).then_some(a)
                    })
                    .collect();
                if !cuts.is_empty() {
                    again.push((ui + 1, cuts));
                }
            }
        }
        // From the last place back, so each place still stands.
        again.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        for (at, cuts) in again {
            draws.splice(at..at, cuts);
        }
    }

    /// Where the board shows sprite `lo` through sprite `up`, drawn over
    /// it: the screen pixels where `up`'s sprite is see-through (colour
    /// number 0, which claims nothing) and `lo`'s draws (a colour number
    /// with any of its low three bits, as `gp_arcade::video::draw` has
    /// it), as boxes `[x, y, w, h]`, each row's runs merged down with the
    /// same run in the rows after it.
    fn see_through(&self, lo: &Drawn, up: &Drawn) -> Vec<[i64; 4]> {
        let pen = |d: &Drawn, x: i64, y: i64| -> Option<u8> {
            let (sx, sy) = (x - d.rect[0], y - d.rect[1]);
            if !(0..32).contains(&sx) || !(0..32).contains(&sy) {
                return None;
            }
            let sprite = self.gfx.sprites.get(usize::from(d.code))?;
            let tx = if d.flags & 0x10 != 0 { 31 - sx } else { sx };
            let ty = if d.flags & 0x20 != 0 { 31 - sy } else { sy };
            sprite.get((ty * 32 + tx) as usize).copied()
        };
        let shows =
            |x: i64, y: i64| pen(up, x, y) == Some(0) && pen(lo, x, y).is_some_and(|v| v & 7 != 0);
        let (x0, x1) = (
            lo.rect[0].max(up.rect[0]),
            (lo.rect[0] + 32).min(up.rect[0] + 32),
        );
        let (y0, y1) = (
            lo.rect[1].max(up.rect[1]),
            (lo.rect[1] + 32).min(up.rect[1] + 32),
        );
        pixel_boxes([x0, y0, x1, y1], shows)
    }

    /// The screen pixels a sprite's mask pixels cover (colour number 8:
    /// they draw nothing and keep the sprites of earlier entries out, as
    /// `gp_arcade::video::draw` has it), on the screen, as boxes `[x, y,
    /// w, h]` merged as [`BoardArt::see_through`]'s are, with no ring.
    /// For a `#+ mask_sprite ... edge=art` sprite (`edge`): the mask's
    /// pixels more than a game pixel from its edge (all of whose eight
    /// neighbours are mask pixels too), then the ring of screen pixels
    /// within a game pixel of the edge, inside the mask or out (a mask
    /// pixel among its neighbours, itself included).
    fn mask_edge_boxes(&self, d: &Drawn, edge: bool) -> (Vec<[i64; 4]>, Vec<[i64; 4]>) {
        let Some(sprite) = self.gfx.sprites.get(usize::from(d.code)) else {
            return (Vec::new(), Vec::new());
        };
        let hides = |x: i64, y: i64| {
            let (sx, sy) = (x - d.rect[0], y - d.rect[1]);
            if !(0..32).contains(&sx) || !(0..32).contains(&sy) {
                return false;
            }
            let tx = if d.flags & 0x10 != 0 { 31 - sx } else { sx };
            let ty = if d.flags & 0x20 != 0 { 31 - sy } else { sy };
            sprite
                .get((ty * 32 + tx) as usize)
                .is_some_and(|v| v & 0x0f == 8)
        };
        let round =
            |x: i64, y: i64| (-1..=1).flat_map(move |j| (-1..=1).map(move |i| (x + i, y + j)));
        let inner = |x: i64, y: i64| round(x, y).all(|(a, b)| hides(a, b));
        let near = |x: i64, y: i64| round(x, y).any(|(a, b)| hides(a, b));
        let [x, y] = [d.rect[0], d.rect[1]];
        let within = |g: i64| {
            [
                (x - g).max(0),
                (y - g).max(0),
                (x + 32 + g).min(WIDTH as i64),
                (y + 32 + g).min(HEIGHT as i64),
            ]
        };
        if !edge {
            return (pixel_boxes(within(0), hides), Vec::new());
        }
        (
            pixel_boxes(within(0), inner),
            pixel_boxes(within(1), |x, y| near(x, y) && !inner(x, y)),
        )
    }

    /// `#+ mask_sprite PICTURE...` on a themed frame's `draws`: for each
    /// sprite of `full` a rule names, the theme's screen (`draws`' own
    /// draw of the level: a room, with its sliding and reacting pieces, or
    /// the theme's picture of the screen) drawn again, cut to each box of
    /// the sprite's mask pixels, at the sprite's place in the board's
    /// order: after the theme's bodies of earlier entries and before those
    /// of later ones (`scene_of`, the scene's body each sprite is). The
    /// board hides an earlier sprite there and shows a later one, so the
    /// theme does the same; on a frame the board draws no such sprite
    /// nothing is hidden. A mask with no themed body under it in the
    /// board's order adds nothing. Written for a theme whose room's front
    /// boxes, drawn on every frame over every body in whole cells, cut the
    /// guests standing in a doorway the board shows whole. On a screen
    /// drawn by place, the room drawn again is its stage and its placed
    /// pieces (`level_of`, the screen; GitHub issue 306).
    #[allow(clippy::too_many_arguments)]
    fn mask_sprites(
        &self,
        art: &gp_present::art::Art,
        level_of: Option<u32>,
        full: &Picture,
        scene_of: &[Option<usize>],
        frame: u64,
        holds: impl Fn(&str, &str, i64) -> bool + Copy,
        draws: &mut Vec<gp_present::art::ArtDraw>,
    ) {
        use gp_present::art::{ART_SUB, Of, Src};
        let names = &art.rules.mask_sprite;
        if names.is_empty() {
            return;
        }
        let level = draws
            .iter()
            .find(|d| d.of == Of::Level && !matches!(d.src, Src::Own(_)))
            .cloned();
        // On a screen drawn by place, its placed pieces are the room too
        // (GitHub issue 306).
        let files = art.piece_files(level_of);
        let pieces: Vec<gp_present::art::ArtDraw> = draws
            .iter()
            .filter(|d| {
                d.of == Of::Other
                    && d.clip.is_none()
                    && matches!(d.src, Src::Art(f) if files.contains(&f))
            })
            .cloned()
            .collect();
        if level.is_none() && pieces.is_empty() {
            return;
        }
        // By scene body: the entry of the sprite it is drawn for.
        let mut entry_of: Vec<Option<usize>> = Vec::new();
        for (k, s) in scene_of.iter().enumerate() {
            if let Some(s) = *s {
                if entry_of.len() <= s {
                    entry_of.resize(s + 1, None);
                }
                entry_of[s] = Some(full.drawn[k].entry);
            }
        }
        let entry = |d: &gp_present::art::ArtDraw| match d.of {
            Of::Body(s) => entry_of.get(s).copied().flatten(),
            _ => None,
        };
        let u = ART_SUB;
        let mut again: Vec<(usize, usize, Vec<gp_present::art::ArtDraw>)> = Vec::new();
        for m in &full.drawn {
            let e = &self.kind_names[m.kind];
            let (banked, plain) = (
                banked_sprite_name(e, m.code, m.flags),
                sprite_name(e, m.code),
            );
            if !names.iter().any(|n| *n == banked || *n == plain) {
                continue;
            }
            // Nothing of the theme's drawn before it: nothing to hide.
            let Some(last) = draws
                .iter()
                .rposition(|d| entry(d).is_some_and(|x| x < m.entry))
            else {
                continue;
            };
            // Before the first body of a later entry; else after the last
            // body and the pictures drawn with it (its `also` overlays).
            let at = draws
                .iter()
                .position(|d| entry(d).is_some_and(|x| x > m.entry))
                .unwrap_or_else(|| {
                    let mut at = last + 1;
                    while draws.get(at).is_some_and(|d| {
                        matches!(d.of, Of::Body(_))
                            || (d.of == Of::Other
                                && matches!(d.src, Src::Art(_))
                                && d.clip.is_none())
                    }) {
                        at += 1;
                    }
                    at
                });
            let mut cuts = Vec::new();
            let edge = art
                .rules
                .mask_edge
                .iter()
                .any(|n| *n == banked || *n == plain);
            let (boxes, ring) = self.mask_edge_boxes(m, edge);
            let whole = |clip: [i64; 4], cuts: &mut Vec<gp_present::art::ArtDraw>| {
                if let Some(level) = &level {
                    let mut d = level.clone();
                    d.clip = Some(clip);
                    cuts.push(d);
                    if let Src::Stage(l) = level.src {
                        let origin = [level.x / u, level.y / u];
                        cuts.extend(art.moving_draws(l, frame, origin, Some(clip)));
                        cuts.extend(art.live_draws(l, frame, origin, Some(clip), holds));
                    }
                }
                for p in &pieces {
                    let mut d = p.clone();
                    d.clip = Some(clip);
                    cuts.push(d);
                }
            };
            for [x, y, w, h] in boxes {
                whole([x * u, y * u, w * u, h * u], &mut cuts);
            }
            // Near the edge, the room's top piece there alone, its own
            // clear pixels cutting at the art's scale; the whole room where
            // the top draw is no whole piece.
            for [x, y, w, h] in ring {
                let clip = [x * u, y * u, w * u, h * u];
                let top = match level.as_ref().map(|l| (l.src, [l.x / u, l.y / u])) {
                    Some((Src::Stage(l), origin)) if pieces.is_empty() => {
                        art.top_piece_draws(l, origin, clip)
                    }
                    _ => None,
                };
                match top {
                    Some(top) => cuts.extend(top),
                    None => whole(clip, &mut cuts),
                }
            }
            if !cuts.is_empty() {
                again.push((at, m.entry, cuts));
            }
        }
        // From the last place back, so each place still stands; at one
        // place the later entry first, so it ends up after the earlier.
        again.sort_by_key(|(at, e, _)| std::cmp::Reverse((*at, *e)));
        for (at, _, cuts) in again {
            draws.splice(at..at, cuts);
        }
    }

    /// The pixels `#+ recolor` gives its colours: of each sprite the board
    /// draws whose name a rule gives, each pixel of a colour number the
    /// rule names that the board drew from that sprite (its pen there).
    fn recolored(
        &self,
        rules: &[gp_present::art::Recolor],
        pic: &Picture,
        omit: &Omit,
        has_pic: &dyn Fn(&str) -> bool,
    ) -> Vec<(u32, Option<[u8; 3]>)> {
        let mut out = Vec::new();
        if rules.is_empty() || pic.pens.is_empty() {
            return out;
        }
        for d in &pic.drawn {
            if omit.bodies.get(d.body).copied().unwrap_or(false) {
                continue;
            }
            let name = sprite_name(&self.kind_names[d.kind], d.code);
            let banked = banked_sprite_name(&self.kind_names[d.kind], d.code, d.flags);
            let Some(sprite) = self.gfx.sprites.get(usize::from(d.code)) else {
                continue;
            };
            // Every rule for the picture, each in its own box: the banked
            // name's where the theme names the banked picture at all (in a
            // rule or a picture), else the plain name's.
            let of_bank = has_pic(&banked) || rules.iter().any(|r| r.build == banked);
            for rule in rules.iter().filter(|r| {
                if of_bank {
                    r.build == banked
                } else {
                    r.build == name
                }
            }) {
                let color = ((!d.flags & 3) << 4) & 0x30;
                let (hf, vf) = (d.flags & 0x10 != 0, d.flags & 0x20 != 0);
                for y in 0..32usize {
                    for x in 0..32usize {
                        let (tx, ty) = (if hf { 31 - x } else { x }, if vf { 31 - y } else { y });
                        let v = sprite[ty * 32 + tx];
                        if let Some([x0, y0, x1, y1]) = rule.area
                            && !((x0 as usize..=x1 as usize).contains(&tx)
                                && (y0 as usize..=y1 as usize).contains(&ty))
                        {
                            continue;
                        }
                        let Some((_, rgb)) = rule.colors.iter().find(|(n, _)| *n == v) else {
                            continue;
                        };
                        let (sx, sy) = (d.rect[0] + x as i64, d.rect[1] + y as i64);
                        if !(0..video::WIDTH as i64).contains(&sx)
                            || !(0..video::HEIGHT as i64).contains(&sy)
                        {
                            continue;
                        }
                        let at = sy as usize * video::WIDTH + sx as usize;
                        if pic.pens[at] == (color | v) | video::SPRITE_BIT {
                            out.push((at as u32, *rgb));
                        }
                    }
                }
            }
        }
        out
    }

    /// By body: whether every pixel its sprites draw has the colour the
    /// screen has there without sprites, so the board shows nothing of it
    /// (a body with no sprite drawn is not unseen, nor one with a mask
    /// pixel, which hides the sprites under it).
    fn unseen(&self, w: &World, full: &Picture, bare: Option<&Picture>) -> Vec<bool> {
        let n = bodies_of(w, &full.drawn);
        let Some(bare) = bare else {
            return vec![false; n];
        };
        let rgb = |pen: u8| full.palette[usize::from(pen & 0x3f)];
        let mut seen = vec![false; n];
        let mut any = vec![false; n];
        for d in &full.drawn {
            let Some(sprite) = self.gfx.sprites.get(usize::from(d.code)) else {
                continue;
            };
            any[d.body] = true;
            let color = ((!d.flags & 3) << 4) & 0x30;
            let (hf, vf) = (d.flags & 0x10 != 0, d.flags & 0x20 != 0);
            for y in 0..32usize {
                for x in 0..32usize {
                    let (tx, ty) = (if hf { 31 - x } else { x }, if vf { 31 - y } else { y });
                    let pix = color | sprite[ty * 32 + tx];
                    if pix & 0x0f == 0 {
                        continue;
                    }
                    // A mask pixel draws nothing but hides the sprites
                    // under it (a door the guests come out of): it shows.
                    if pix & 0x07 == 0 {
                        seen[d.body] = true;
                        continue;
                    }
                    let (sx, sy) = (d.rect[0] + x as i64, d.rect[1] + y as i64);
                    if !(0..video::WIDTH as i64).contains(&sx)
                        || !(0..video::HEIGHT as i64).contains(&sy)
                    {
                        continue;
                    }
                    let under = bare.pens[sy as usize * video::WIDTH + sx as usize];
                    if rgb(pix) != rgb(under) {
                        seen[d.body] = true;
                    }
                }
            }
        }
        (0..n).map(|b| any[b] && !seen[b]).collect()
    }

    /// The frame drawn in `theme`, or None when its level has no board
    /// look. A frame whose pictures the theme draws none of is
    /// [`BoardArt::draw`]'s picture as it is, with `board_at` 0 and the
    /// theme's other draws (props, drift) after it. The painter steps once
    /// for each new game frame (`w.frame`), and starts over when the
    /// frame goes anywhere but one on (a seek, a load).
    ///
    /// With no fields of the bodies: a place that reads one leaves its body
    /// drawn in its turn ([`BoardArt::themed_by`]).
    pub fn themed(
        &self,
        theme: &mut BoardTheme,
        w: &World,
        shown: &[bool],
        rank: &[u32],
    ) -> Option<Themed> {
        self.themed_by(theme, w, shown, rank, &|_, _| None)
    }

    /// [`BoardArt::themed`] with the bodies' fields (`fields`, a field of
    /// `w`'s body of that number), which a theme's places read (`#+ place
    /// BUILD field:NAME ...`; GitHub issue 310).
    pub fn themed_by(
        &self,
        theme: &mut BoardTheme,
        w: &World,
        shown: &[bool],
        rank: &[u32],
        fields: gp_present::art::depth::Fields,
    ) -> Option<Themed> {
        use gp_present::art::{ArtDraw, Of, Src};
        let full = self.draw(w, shown, rank)?;
        let n = bodies_of(w, &full.drawn);
        let pic = |name: &str| theme.index.get(name).copied();
        // A body the board draws in the colours already under it (a tap
        // kept in place on a screen that hides it) shows nothing there:
        // neither the theme nor the board draws it.
        // The screen with no sprites: what shows under a body, for the
        // bodies the board shows nothing of and for a recolour's nothing.
        let bare = self.draw_omitting(
            w,
            shown,
            rank,
            &Omit {
                bodies: vec![true; n],
                ..Omit::default()
            },
        );
        let unseen = self.unseen(w, &full, bare.as_ref());
        let mut bodies = vec![None; n];
        let mut order = vec![u32::MAX; n];
        // By body: which of its sprites the theme draws (the last named),
        // and its other sprites the theme draws too (a guest's head and the
        // hand on his mug, owner 2026-11-29: with one picture a body, the
        // head snapped back to the board's), each a draw after the bodies.
        let mut chosen: Vec<Option<Option<usize>>> = vec![None; n];
        let mut more: Vec<(usize, Option<usize>, gp_present::Draw, u32)> = Vec::new();
        // By body: the names of the sprites the theme draws for it, and
        // where each of its sprites is drawn.
        let mut names_of: Vec<Vec<String>> = vec![Vec::new(); n];
        let mut boxes: Vec<Vec<[i64; 2]>> = vec![Vec::new(); n];
        // By sprite of `full.drawn`: the scene's body the painter draws it
        // as, when the theme draws it (`#+ show_through` finds its draw).
        let mut scene_of: Vec<Option<usize>> = vec![None; full.drawn.len()];
        let mut chosen_at: Vec<Option<usize>> = vec![None; n];
        for k in by_body(&full.drawn) {
            let d = &full.drawn[k];
            if unseen.get(d.body).copied().unwrap_or(false) {
                continue;
            }
            if let Some(v) = boxes.get_mut(d.body) {
                v.push([d.rect[0], d.rect[1]]);
            }
            let entity = &self.kind_names[d.kind];
            let named = Some(banked_sprite_name(entity, d.code, d.flags))
                .filter(|b| pic(b).is_some())
                .unwrap_or_else(|| sprite_name(entity, d.code));
            if let (Some(p), Some(b)) = (pic(&named), bodies.get_mut(d.body)) {
                names_of[d.body].push(named);
                if let (Some(Some(prev)), Some(prev_part)) = (b.as_ref().map(Some), chosen[d.body])
                {
                    if let Some(j) = chosen_at[d.body] {
                        scene_of[j] = Some(n + more.len());
                    }
                    more.push((d.body, prev_part, *prev, order[d.body]));
                }
                chosen[d.body] = Some(d.extra);
                chosen_at[d.body] = Some(k);
                *b = Some(gp_present::Draw {
                    pic: p,
                    x: d.rect[0],
                    y: d.rect[1],
                    flip_x: d.flags & 0x10 != 0,
                    flip_y: d.flags & 0x20 != 0,
                });
                // A later entry is drawn over an earlier one: the scene's
                // paint order puts the lower rank last.
                order[d.body] = (ENTRIES - d.entry) as u32;
            }
        }
        for (b, at) in chosen_at.iter().enumerate() {
            if let Some(k) = at {
                scene_of[*k] = Some(b);
            }
        }
        // Every counter cell by its name; one the names lack is drawn by
        // the board. A text the theme words its own way (`#+ text_say`)
        // takes its letters from those words, and one it centres
        // (`#+ text_center`) moves as a line.
        let texts = self
            .levels
            .get(w.level)
            .and_then(Option::as_ref)
            .map_or(&[][..], |l| &l.texts[..]);
        let rules = &theme.art.rules;
        let said = |ti: usize| {
            texts
                .get(ti)
                .and_then(|t| rules.text_say.iter().find(|(slot, _)| *slot == t.name))
                .map(|(_, words)| words.as_bytes())
        };
        let names: Vec<(String, bool)> = full
            .cells
            .iter()
            .map(
                |c| match c.text.and_then(|(ti, ci)| said(ti).map(|w| (w, ci))) {
                    Some((w, ci)) => (letter_name([w.get(ci).copied().unwrap_or(b' '), 0]), true),
                    None => (c.name.clone(), false),
                },
            )
            .collect();
        // Each text line's move, in pixels: its letters (not its spaces)
        // centred between a rule's columns when all its cells lie there.
        let mut shift: BTreeMap<(usize, usize), i64> = BTreeMap::new();
        if !rules.text_center.is_empty() {
            let mut lines: BTreeMap<(usize, usize), (i64, i64, i64, i64)> = BTreeMap::new();
            for (c, (name, _)) in full.cells.iter().zip(&names) {
                let Some((ti, _)) = c.text else { continue };
                let (col, row) = ((c.cell % 32) as i64, c.cell / 32);
                let e = lines
                    .entry((ti, row))
                    .or_insert((col, col, i64::MAX, i64::MIN));
                e.0 = e.0.min(col);
                e.1 = e.1.max(col);
                if name != "letter-x020" {
                    e.2 = e.2.min(col);
                    e.3 = e.3.max(col);
                }
            }
            for (k, (lo, hi, first, last)) in lines {
                if first > last {
                    continue;
                }
                let row = k.1 as i64;
                if let Some([x0, x1, _, _]) = rules
                    .text_center
                    .iter()
                    .find(|[x0, x1, y0, y1]| *x0 <= lo && hi <= *x1 && (*y0..=*y1).contains(&row))
                {
                    shift.insert(k, ((x0 + x1) - (first + last)) * 8);
                }
            }
        }
        // The counters the theme leaves off this frame (`#+ counter_off`):
        // their cells drawn by neither, so the screen under them shows.
        let off: Vec<usize> = theme
            .counter_off
            .iter()
            .filter(|(_, when)| Test::all(when, w))
            .map(|(c, _)| *c)
            .collect();
        let mut cells = Vec::new();
        let mut cell_of = Vec::new();
        let mut unnamed = vec![false; full.cells.len()];
        for (k, (c, (name, own_words))) in full.cells.iter().zip(&names).enumerate() {
            if c.counter.is_some_and(|i| off.contains(&i)) {
                continue;
            }
            // A counter's cell the theme names no picture for is drawn by
            // its letter slot's picture, where the theme has one
            // (kit-letter-slots): the theme's letters draw its numbers.
            let drawn = |n: &str| pic(n).filter(|p| theme.art.draws(*p));
            let Some(p) = drawn(name)
                .or_else(|| c.letter.as_deref().and_then(drawn))
                .or_else(|| pic(name))
            else {
                // A worded line's letter the theme has no picture for (a
                // space) is drawn by neither.
                unnamed[k] = !own_words;
                continue;
            };
            let dx = c
                .text
                .and_then(|(ti, _)| shift.get(&(ti, c.cell / 32)))
                .copied()
                .unwrap_or(0);
            cells.push(gp_present::Draw {
                pic: p,
                x: (c.cell % 32) as i64 * 16 + dx,
                y: (c.cell / 32) as i64 * 16,
                flip_x: false,
                flip_y: false,
            });
            cell_of.push(k);
        }
        // A look's own stage of its screen, when the theme draws that
        // stage; else the screen's.
        let level = full
            .stage
            .as_deref()
            .filter(|st| theme.art.rules.pics.iter().any(|p| p.build == *st))
            .or(full.screen.as_deref())
            .and_then(pic);
        // Each of a body's other sprites is a figure with the body, so a
        // `#+ with` rule of a part every guest shares holds by the guest.
        // A picture a `with` line counts (`NAME*N`, a drink's bands) is a
        // part of the figure beside it too, so the line counts it there.
        let with_rules: std::collections::BTreeSet<&str> = theme
            .art
            .rules
            .with_figure
            .iter()
            .flat_map(|o| {
                std::iter::once(o.rule.build()).chain(
                    o.pictures
                        .iter()
                        .zip(o.counts.iter().zip(&o.at))
                        .filter(|(_, (n, at))| **n > 0 && at.is_none())
                        .map(|(p, _)| p.as_str()),
                )
            })
            .collect();
        // A part goes with a touching figure that shows a picture one of
        // its own `with` rules names, before a nearer one that shows none
        // (GitHub issue 262).
        let named_with = with_names(&theme.art.rules);
        let fits = |b: usize, o: usize| {
            names_of[b]
                .first()
                .and_then(|p| named_with.get(p.as_str()))
                .is_some_and(|want| {
                    names_of[o].iter().any(|n| {
                        want.contains(n.as_str())
                            || split_banked(n).is_some_and(|(plain, _)| want.contains(plain))
                    })
                })
        };
        let mut figure =
            part_figures_by(&names_of, &boxes, &|name| with_rules.contains(name), &fits);
        for (b, _, d, o) in &more {
            bodies.push(Some(*d));
            order.push(*o);
            figure.push(figure[*b]);
        }
        let all = bodies.len();
        // Another sprite of a body has that body's fields and its place.
        let owner: Vec<usize> = (0..n).chain(more.iter().map(|(b, ..)| *b)).collect();
        let owners = owner.clone();
        let fields = |i: usize, name: &str| fields(*owners.get(i)?, name);
        let scene = gp_present::Scene {
            words: true,
            owner,
            level,
            cells,
            behind: vec![false; all],
            front: vec![false; all],
            name_table: vec![false; all],
            bodies,
            rank: order,
            figure,
            ..gp_present::Scene::default()
        };
        let one_on = theme.last.is_some_and(|l| l + 1 == w.frame);
        if theme.last != Some(w.frame) {
            if !one_on {
                theme.painter = gp_present::art::Painter::new();
            }
            theme.painter.step(&theme.art, &scene);
            theme.last = Some(w.frame);
        }
        let framed = gp_present::view::Framed {
            scene,
            window: gp_present::view::Window {
                x: 0,
                y: 0,
                w: SCREEN_SIZE[0],
                h: SCREEN_SIZE[1],
                view_x: 0,
                wall: 0,
                hud: [0, 0],
            },
            alpha: vec![255; all],
            ..gp_present::view::Framed::default()
        };
        // A test of the model's counters, as a `#+ when` line and a
        // `#+ room_react_when` line write it.
        let holds = |c: &str, cmp: &str, v: i64| {
            let at = self.counter_names.iter().position(|n| n == c);
            at.and_then(|i| w.counters.get(i))
                .is_some_and(|x| gp_present::art::cmp_holds(cmp, *x, v))
        };
        let by_view = theme.art.places(framed.scene.level);
        let f = theme.painter.frame_by(
            &theme.art,
            &theme.present,
            &framed,
            SCREEN_SIZE[1],
            &holds,
            &fields,
        );
        if let Some(check) = &theme.check {
            theme.placed = by_view.then(|| {
                let puts = theme
                    .painter
                    .puts(&theme.art, &theme.present, &framed, &holds, &fields);
                puts.iter().flatten().count() as u64
            });
            theme.view_faults = check.frame(
                &theme.painter,
                &theme.art,
                &theme.present,
                &framed,
                SCREEN_SIZE[1],
                &holds,
                &fields,
            );
        }
        // What the board still draws: what the theme left as the game's own.
        let mut keep_body = vec![false; all];
        let mut keep_cell = unnamed;
        let mut keep_screen = false;
        for d in &f.draws {
            if !matches!(d.src, Src::Own(_)) {
                continue;
            }
            match d.of {
                Of::Body(i) => keep_body[i] = true,
                Of::Cell(k) => keep_cell[cell_of[k]] = true,
                Of::Level => keep_screen = true,
                Of::Other => {}
            }
        }
        let mut omit = Omit {
            bodies: vec![false; n],
            screen: level.is_some() && !keep_screen,
            cells: keep_cell.iter().map(|k| !k).collect(),
            parts: Vec::new(),
        };
        let kept_cells = keep_cell;
        // A body the theme names no picture for stays the board's. One the
        // theme draws is left out whole when that is its only sprite; with
        // more (a customer holding a mug) only the sprite the theme draws
        // is left out, and the board draws the rest.
        let mut sprites = vec![0usize; n];
        for d in &full.drawn {
            sprites[d.body] += 1;
        }
        for i in 0..n {
            // Each of its sprites the theme draws, the chosen one and any
            // more, each judged on its own: one the theme leaves to the
            // board (no art for it) doesn't keep the others on the board
            // (owner 2026-11-29: a guest's head drawn twice, his new one
            // and the board's, beside a hand with no picture).
            let mut drawn_here: Vec<Option<usize>> = Vec::new();
            if framed_named(&framed.scene, i)
                && !keep_body[i]
                && let Some(part) = chosen[i]
            {
                drawn_here.push(part);
            }
            drawn_here.extend(
                more.iter()
                    .enumerate()
                    .filter(|(k, (b, ..))| *b == i && !keep_body[n + k])
                    .map(|(_, (_, part, ..))| *part),
            );
            if drawn_here.is_empty() {
                omit.bodies[i] = unseen[i];
            } else if drawn_here.len() >= sprites[i] {
                omit.bodies[i] = true;
            } else {
                omit.parts.extend(drawn_here.into_iter().map(|p| (i, p)));
            }
        }
        let mut draws: Vec<ArtDraw> = Vec::with_capacity(f.draws.len());
        let mut board_at = 0;
        // The pieces drawn under the bodies (`#+ under`), as this game
        // frame has them: after the screen, before the bodies.
        let mut under = Some(if by_view {
            // A view that places moves each with its body, and draws it
            // just under him (below).
            Vec::new()
        } else {
            theme
                .art
                .under_draws(&framed.scene.bodies, framed.scene.level, w.frame, [0, 0])
        });
        for d in f.draws.iter() {
            match (d.of, d.src) {
                // The screen is the board's, in its picture: over that.
                (Of::Level, Src::Own(_)) => {
                    board_at = draws.len();
                    draws.extend(under.take().into_iter().flatten());
                }
                (Of::Level, _) => {
                    draws.push(d.clone());
                    // The room's pieces that change (`#+ room_react`), as
                    // this game frame and the model's counters show them.
                    if let Src::Stage(l) = d.src {
                        let u = gp_present::art::ART_SUB;
                        // Its pieces that slide (`#+ room_scroll`) and
                        // what lies over them, as this game frame has them.
                        draws.extend(theme.art.moving_draws(l, w.frame, [d.x / u, d.y / u], None));
                        draws.extend(theme.art.live_draws(
                            l,
                            w.frame,
                            [d.x / u, d.y / u],
                            None,
                            holds,
                        ));
                    }
                    // Over the theme's screen, under the board's picture.
                    draws.extend(under.take().into_iter().flatten());
                    board_at = draws.len();
                }
                // The room over the bodies in its front boxes, after the
                // board's picture, with its sliding and reacting pieces
                // there as under the bodies.
                (_, Src::Stage(l)) if d.clip.is_some() => {
                    draws.push(d.clone());
                    let u = gp_present::art::ART_SUB;
                    let at = [d.x / u, d.y / u];
                    draws.extend(theme.art.moving_draws(l, w.frame, at, d.clip));
                    draws.extend(theme.art.live_draws(l, w.frame, at, d.clip, holds));
                }
                // The board's own pictures are in its picture.
                (_, Src::Own(_) | Src::Tint(..) | Src::Stage(_) | Src::Backdrop) => {}
                _ => draws.push(d.clone()),
            }
        }
        // No screen drawn: first over the board's picture.
        if let Some(under) = under {
            draws.splice(board_at..board_at, under);
        }
        if by_view {
            theme.painter.under_placed(
                &theme.art,
                &theme.present,
                &framed,
                w.frame,
                &holds,
                &fields,
                &mut draws,
            );
        } else {
            self.show_through(&theme.art.rules.show_through, &full, &scene_of, &mut draws);
            // A mask is the board's own: it holds on every screen, one
            // drawn by place too (GitHub issue 306), and not where a view
            // places the bodies away from it (GitHub issue 310).
            self.mask_sprites(
                &theme.art,
                framed.scene.level,
                &full,
                &scene_of,
                w.frame,
                holds,
                &mut draws,
            );
        }
        let mut picture = if omit.screen
            || omit.bodies.iter().any(|b| *b)
            || omit.cells.iter().any(|c| *c)
            || !omit.parts.is_empty()
        {
            self.draw_omitting(w, shown, rank, &omit)?
        } else {
            full
        };
        picture.recolor = self.recolored(&theme.art.rules.recolor, &picture, &omit, &|n: &str| {
            theme.index.contains_key(n)
        });
        // A recolour's nothing shows what is under it: the theme's room
        // where the theme draws the screen, else the board's own screen
        // there (a screen a theme leaves the board's, as a title's).
        if !omit.screen
            && let Some(bare) = &bare
        {
            for (at, c) in &mut picture.recolor {
                if c.is_none()
                    && let Some(&pen) = bare.pens.get(*at as usize)
                {
                    let v = bare.palette[usize::from(pen & 0x3f)];
                    *c = Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
                }
            }
        }
        let kept = picture
            .drawn
            .iter()
            .map(|d| {
                !omit.bodies.get(d.body).copied().unwrap_or(false)
                    && !omit.parts.contains(&(d.body, d.extra))
            })
            .collect();
        Some(Themed {
            picture,
            frame: gp_present::art::ArtFrame { draws, ..f },
            board_at,
            kept,
            kept_cells,
        })
    }

    /// The slot of text `text` of level `level` (its place in the level's
    /// texts, as [`CellDrawn::text`] gives it), as a theme's `text_say`
    /// names it.
    #[must_use]
    pub fn text_name(&self, level: usize, text: usize) -> Option<&str> {
        self.levels
            .get(level)?
            .as_ref()?
            .texts
            .get(text)
            .map(|t| t.name.as_str())
    }
}

/// The places in `drawn` (sprite RAM's order) by body, each body's own
/// sprite before its other ones: the order a theme picks a body's
/// pictures in.
/// The pixels of the rectangle `[x0, y0, x1, y1]` (ends not included)
/// where `on` holds, as boxes `[x, y, w, h]`: each row's runs, merged down
/// with the same run in the rows after it.
fn pixel_boxes(r: [i64; 4], on: impl Fn(i64, i64) -> bool) -> Vec<[i64; 4]> {
    let [x0, y0, x1, y1] = r;
    let mut boxes: Vec<[i64; 4]> = Vec::new();
    for y in y0..y1 {
        let mut x = x0;
        while x < x1 {
            if !on(x, y) {
                x += 1;
                continue;
            }
            let from = x;
            while x < x1 && on(x, y) {
                x += 1;
            }
            match boxes
                .iter_mut()
                .find(|b| b[0] == from && b[2] == x - from && b[1] + b[3] == y)
            {
                Some(b) => b[3] += 1,
                None => boxes.push([from, y, x - from, 1]),
            }
        }
    }
    boxes
}

/// How many bodies a picture draws by: the world's, and after them each
/// object of a group (`present.board.groups`), which is no body.
fn bodies_of(w: &World, drawn: &[Drawn]) -> usize {
    drawn
        .iter()
        .map(|d| d.body + 1)
        .max()
        .unwrap_or(0)
        .max(w.bodies.len())
}

fn by_body(drawn: &[Drawn]) -> Vec<usize> {
    let mut k: Vec<usize> = (0..drawn.len()).collect();
    k.sort_by_key(|&k| (drawn[k].body, drawn[k].extra));
    k
}

/// Whether the scene has a picture for body `i` (its sprite named).
fn framed_named(s: &gp_present::Scene, i: usize) -> bool {
    s.bodies.get(i).is_some_and(Option::is_some)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up arcade lift: 1024 tiles, tile 1 all value 5; 4 sprites,
    /// sprite 0 all value 5, sprite 1 a mask on its left half, sprite 2 all value 3, sprite 3 all value 2; a screen of tile 1 in colour bank 1; a
    /// palette whose entry n is n. No game's bytes.
    fn lift(dir: &Path) {
        let map = "schema = 1\nplatform = \"arcade\"\nsource = \"cab\"\nsets = [\"cab\"]\n\n\
                   [[asset]]\nname = \"tiles\"\nformat = \"mcr-tiles\"\nregion = \"gfx1\"\ncount = 1024\nper_row = 32\n\n\
                   [[asset]]\nname = \"sprites\"\nformat = \"mcr-sprites\"\nregion = \"gfx2\"\ncount = 4\nper_row = 4\n\n\
                   [[asset]]\nname = \"stage\"\nformat = \"mcr-screen\"\nregion = \"maincpu\"\noffset = 0\n\n\
                   [[asset]]\nname = \"colors\"\nformat = \"mcr-palette\"\nregion = \"maincpu\"\noffset = 0\n";
        std::fs::write(dir.join("assets.toml"), map).unwrap();
        let png = |w: u32, h: u32, px: &[u8]| {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Indexed);
            e.set_depth(png::BitDepth::Eight);
            e.set_palette((0..=255u8).flat_map(|i| [i; 3]).collect::<Vec<_>>());
            let mut wr = e.write_header().unwrap();
            wr.write_image_data(px).unwrap();
            wr.finish().unwrap();
            out
        };
        let (tw, th) = (32 * 8, 32 * 8);
        let mut t = vec![0u8; (tw * th) as usize];
        for y in 0..8 {
            for x in 8..16 {
                t[y * tw as usize + x] = 5;
            }
        }
        std::fs::write(dir.join("tiles.png"), png(tw, th, &t)).unwrap();
        let (sw, sh) = (4 * 32, 32);
        let mut s = vec![0u8; (sw * sh) as usize];
        for y in 0..32 {
            for x in 64..96 {
                s[y * sw as usize + x] = 3;
            }
            // Sprite 1: its left half a mask (value 8: it draws nothing
            // and shows the tile through).
            for x in 32..48 {
                s[y * sw as usize + x] = 8;
            }
            // Sprite 3: value 2, for a second body.
            for x in 96..128 {
                s[y * sw as usize + x] = 2;
            }
            // Sprite 0: value 5, the screen's own colour in bank 1 (with
            // flags 2): drawn there, it shows nothing.
            for x in 0..32 {
                s[y * sw as usize + x] = 5;
            }
        }
        std::fs::write(dir.join("sprites.png"), png(sw, sh, &s)).unwrap();
        let row = vec!["0x1001"; 32].join(", ");
        let rows = vec![format!("[{row}]"); 30].join(",\n");
        std::fs::write(dir.join("stage.toml"), format!("rows = [{rows}]\n")).unwrap();
        let colors: Vec<String> = (0..64).map(|n| n.to_string()).collect();
        std::fs::write(
            dir.join("colors.toml"),
            format!("colors = [{}]\n", colors.join(", ")),
        )
        .unwrap();
    }

    const MODEL: &str = r#"
[model]
schema = "0.4"
name = "cab"
title = "Cab"
description = "A made-up arcade game"
source = "cab"
view = "side"
frame_rate = "30"
systems = ["rules", "entity_states", "counters", "spawn", "platformer.player", "platformer.enemies", "platformer.contact", "exits", "camera"]
start_level = "main"

[model.extensions]
platformer = "0.4"

[input]
device = "arcade"

[input.actions]
left = "left"

[assets.tiles]
kind = "board-tiles"
role = "graphics"
[assets.tiles.from]
source = "cab"
asset = "tiles"

[assets.sprites]
kind = "board-sprites"
role = "graphics"
[assets.sprites.from]
source = "cab"
asset = "sprites"

[assets.stage]
kind = "board-screen"
role = "layout"
[assets.stage.from]
source = "cab"
asset = "stage"

[assets.colors]
kind = "board-palette"
role = "palettes"
[assets.colors.from]
source = "cab"
asset = "colors"

[entities.player]
role = "player"
size = [16, 16]

[entities.player.hitbox]
x = 0
y = 0
w = 16
h = 16

[entities.player.board_sprite]
slot = "sprites"
picture = { word = 1, byte = 1 }
flags = { word = 1 }

[levels.main]
description = "A screen"
empty = true
size = [32, 30]
tile_size = 16

[levels.main.present.board]
palette = "colors"
tiles = "tiles"
screen = "stage"

[[levels.main.spawn]]
entity = "player"
x = 53
y = 191
"#;

    /// The board's own drawing makes the picture: the screen's tiles in
    /// their colour bank, and the body as a sprite entry (its picture and
    /// flags from its word) where gp-arcade's test draws one with these
    /// bytes, over the tiles, in the board's colour bank.
    #[test]
    fn a_body_and_its_stage_are_the_boards() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        // Every check but evidence, which a made-up model hasn't got.
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(names_board(&model));
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path())
            .unwrap()
            .expect("the model names board art");
        let mut w = World::default();
        // Flags 0x03 (colour bank !3 & 3 = 0, pens 0x00 to 0x0f),
        // picture 2: ext[1] = flags | picture << 8.
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        assert!(art.draws_kind(0) && art.draws_level(0));
        let p = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(
            p.drawn,
            vec![Drawn {
                body: 0,
                extra: None,
                kind: 0,
                entry: 0,
                rect: [100, 100, 32, 32],
                code: 2,
                flags: 3,
            }]
        );
        let at = |x: usize, y: usize| p.pens[y * video::WIDTH + x];
        // The tile layer: tile 1, value 5, colour bank 1.
        assert_eq!(at(0, 0), 16 + 5);
        // The sprite: value 3 in colour bank 0 (flags 3: !3 & 3 = 0).
        assert_eq!(at(100, 100), 0x03 | video::SPRITE_BIT);
        assert_eq!(at(99, 100), 16 + 5);
        assert_eq!(p.palette[21], video::color_9bit(21));
        // Not shown: only the tiles.
        let p = art.draw(&w, &[false], &[u32::MAX]).unwrap();
        assert_eq!(at_of(&p, 100, 100), 16 + 5);
    }

    /// The files the art reads are named, and the art read from them in
    /// memory (as the page's player hands them over) draws the same.
    #[test]
    fn the_art_read_from_its_files_in_memory_draws_the_same() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let files = BoardArt::files(&model, &spec, dir.path()).unwrap();
        assert_eq!(
            files,
            [
                "assets.toml",
                "colors.toml",
                "stage.toml",
                "tiles.png",
                "sprites.png"
            ]
        );
        let held: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|f| (f.clone(), std::fs::read(dir.path().join(f)).unwrap()))
            .collect();
        let mem = BoardArt::load_with(&model, &spec, &|n: &str| {
            held.get(n).cloned().ok_or(format!("{n}: not handed over"))
        })
        .unwrap()
        .unwrap();
        let disk = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::default();
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let (a, b) = (
            mem.draw(&w, &[true], &[u32::MAX]).unwrap(),
            disk.draw(&w, &[true], &[u32::MAX]).unwrap(),
        );
        assert!(a.pens == b.pens && a.palette == b.palette);
        // A file not handed over is named.
        let e = BoardArt::load_with(&model, &spec, &|n: &str| {
            if n == "tiles.png" {
                Err(format!("{n}: not handed over"))
            } else {
                Ok(held[n].clone())
            }
        })
        .err()
        .unwrap();
        assert!(e.contains("tiles.png"), "{e}");
    }

    /// The companion draws from the bundle, the presentation and a
    /// world's canonical state what the art draws from the world.
    #[test]
    fn the_companion_draws_a_frame_from_its_state_as_the_art_does() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let bundle = gp_interp::lifted::Bundle::new(&model, lifted).to_bytes();
        let present = crate::present::art(&model, &spec, dir.path())
            .unwrap()
            .present_text();
        let read = |n: &str| std::fs::read(dir.path().join(n)).map_err(|e| e.to_string());
        let c = Companion::open(&bundle, &present, &read).unwrap().unwrap();
        let mut w = World::power_on(&spec);
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let shown = vec![true; w.bodies.len()];
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let want = art.draw(&w, &shown, &vec![u32::MAX; shown.len()]).unwrap();
        let got = c.frame(&w.canonical(), &shown).unwrap().unwrap();
        assert!(got.pens == want.pens && got.palette == want.palette);
        assert_eq!(got.drawn, want.drawn);
        // Not shown by the game: not drawn.
        let none = c
            .frame(&w.canonical(), &vec![false; shown.len()])
            .unwrap()
            .unwrap();
        assert!(none.drawn.is_empty());
        // In the board's units, the same body at (50, 50) draws the same
        // frame once the companion is told so.
        let mut c = c;
        c.set_board_units(true);
        for b in &mut w.bodies {
            (b.x, b.y) = (gp_sim::Fx::from_int(50), gp_sim::Fx::from_int(50));
        }
        let marked = c.frame(&w.canonical(), &shown).unwrap().unwrap();
        assert!(marked.pens == want.pens && marked.drawn == want.drawn);
    }

    /// The board's sprite lag (issue #42): over frames handed over in
    /// turn, a frame's sprites are those of the frame before, drawn the
    /// same however often the frame is asked for; a jump draws the frame's
    /// own, and so does a frame with no frame before.
    #[test]
    fn the_companion_draws_each_frames_sprites_as_they_were_a_frame_before() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let bundle = gp_interp::lifted::Bundle::new(&model, lifted).to_bytes();
        let present = crate::present::art(&model, &spec, dir.path())
            .unwrap()
            .present_text();
        let read = |n: &str| std::fs::read(dir.path().join(n)).map_err(|e| e.to_string());
        let c = Companion::open(&bundle, &present, &read).unwrap().unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::power_on(&spec);
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let at = |w: &World, x: i64, frame: u64| {
            let mut w = w.clone();
            w.frame = frame;
            w.bodies[0].x = gp_sim::Fx::from_int(x);
            w
        };
        let own = |w: &World| art.draw(w, &[true], &[u32::MAX]).unwrap();
        let (f10, f11, f40) = (at(&w, 53, 10), at(&w, 93, 11), at(&w, 133, 40));
        // No frame before: the frame's own.
        let got = c.frame(&f10.canonical(), &[true]).unwrap().unwrap();
        assert_eq!(got.drawn, own(&f10).drawn);
        // The next frame: the body where it stood a frame before, twice.
        for _ in 0..2 {
            let got = c.frame(&f11.canonical(), &[true]).unwrap().unwrap();
            assert_eq!(got.drawn, own(&f10).drawn);
            assert!(got.pens == own(&f10).pens);
        }
        assert_ne!(own(&f10).drawn, own(&f11).drawn);
        // A jump: the frame's own again.
        let got = c.frame(&f40.canonical(), &[true]).unwrap().unwrap();
        assert_eq!(got.drawn, own(&f40).drawn);
        // A body the game didn't show a frame before isn't drawn now.
        let mut lag = SpriteLag::default();
        assert!(lag.lagged(&art, &f10, &[false]).is_none());
        let (lw, shown) = lag.lagged(&art, &f11, &[true]).unwrap();
        assert_eq!((lw.bodies[0].x, shown), (f10.bodies[0].x, vec![false]));
    }

    /// A board whose sprites aren't behind its state (the model's
    /// `present.board.sprites_lag = 0`) draws every frame played in turn
    /// from its own bodies, a loaded start told its frame before too; with
    /// none given, or 1, a frame late (issue #42).
    #[test]
    fn a_board_with_no_sprite_lag_draws_each_frames_own_bodies() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let lagged = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        assert!(lagged.sprites_lag(), "the default is a frame late");
        let with = |n: u32| {
            let text = format!("{MODEL}\n[present.board]\nsprites_lag = {n}\n");
            let model = Model::parse(&text).unwrap();
            let said = gp_model::validate::validate(&model);
            assert!(
                !said.iter().any(|p| p.path.contains("sprites_lag")
                    && p.message != "no evidence covers this fact"),
                "{said:?}"
            );
            assert!(model.features_used().contains("present.board.sprites_lag"));
            BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap()
        };
        assert!(with(1).sprites_lag());
        let two = Model::parse(&format!("{MODEL}\n[present.board]\nsprites_lag = 2\n")).unwrap();
        assert!(
            gp_model::validate::validate(&two)
                .iter()
                .any(|p| p.path == "present.board.sprites_lag"
                    && p.message != "no evidence covers this fact"),
            "0 or 1 frames"
        );
        let own = with(0);
        assert!(!own.sprites_lag());
        let mut w = World::power_on(&spec);
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let at = |x: i64, frame: u64| {
            let mut w = w.clone();
            w.frame = frame;
            w.bodies[0].x = gp_sim::Fx::from_int(x);
            w
        };
        let (f9, f10, f11) = (at(53, 9), at(93, 10), at(133, 11));
        let drawn = |art: &BoardArt, lag: &mut SpriteLag, w: &World| {
            lag.lagged(art, w, &[true])
                .map_or(w.bodies[0].x, |(l, _)| l.bodies[0].x)
        };
        for (art, behind) in [(&lagged, true), (&own, false)] {
            let mut lag = SpriteLag::default();
            lag.before_start(f9.bodies.clone(), vec![true]);
            let want = |before: &World, now: &World| if behind { before } else { now }.bodies[0].x;
            assert_eq!(drawn(art, &mut lag, &f10), want(&f9, &f10));
            assert_eq!(drawn(art, &mut lag, &f11), want(&f10, &f11));
        }
    }

    /// A loaded start told its frame before (row
    /// clip-frame-0-sprites-a-frame-ahead-at-a-loaded-start) draws its
    /// sprites from it, as the board's sprite RAM holds them on the loaded
    /// frame, and goes on a frame late from there; told nothing, it draws
    /// its own. The frame before is used once: a later jump draws its own.
    #[test]
    fn a_loaded_start_told_its_frame_before_draws_that_frames_sprites() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::power_on(&spec);
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let at = |x: i64, frame: u64| {
            let mut w = w.clone();
            w.frame = frame;
            w.bodies[0].x = gp_sim::Fx::from_int(x);
            w
        };
        let (f9, f10, f11, f40) = (at(53, 9), at(93, 10), at(133, 11), at(173, 40));
        let mut lag = SpriteLag::default();
        lag.before_start(f9.bodies.clone(), vec![true]);
        let (lw, shown) = lag.lagged(&art, &f10, &[true]).unwrap();
        assert_eq!((lw.bodies[0].x, shown), (f9.bodies[0].x, vec![true]));
        // The same frame again draws the same; the next, the start's own.
        let (lw, _) = lag.lagged(&art, &f10, &[true]).unwrap();
        assert_eq!(lw.bodies[0].x, f9.bodies[0].x);
        let (lw, _) = lag.lagged(&art, &f11, &[true]).unwrap();
        assert_eq!(lw.bodies[0].x, f10.bodies[0].x);
        // Drawn: the lagged world, or None for the frame's own.
        let drawn = |lag: &mut SpriteLag, w: &World| {
            lag.lagged(&art, w, &[true])
                .map_or(w.bodies[0].x, |(l, _)| l.bodies[0].x)
        };
        // A jump with nothing told: its own bodies.
        assert_eq!(drawn(&mut lag, &f40), f40.bodies[0].x);
        // Told nothing at a start: its own, as before.
        assert_eq!(drawn(&mut SpriteLag::default(), &f10), f10.bodies[0].x);
    }

    /// The same made-up scene drawn twice: once with its positions the
    /// sprite RAM's bytes (an unmarked model, as one arcade port's is today), once
    /// in the board's own units (a mapping's `board_units`), top left and
    /// y down. The board's picture, what it lists as drawn and a theme's
    /// draw of a sprite are the same, pen for pen and pixel for pixel.
    #[test]
    fn a_scene_in_board_units_draws_as_the_same_scene_in_the_rams_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (_, raw, raw_w) = two_bodies(dir.path());
        assert!(!raw.board_units(), "unmarked: the RAM's bytes");
        let units = raw.clone().in_board_units(true);
        // The bytes (53, 191) and (153, 191) are the board's (50, 50) and
        // (150, 50): x - 3 and 241 - y.
        let mut w = raw_w.clone();
        for (b, x) in w.bodies.iter_mut().zip([50, 150]) {
            b.x = gp_sim::Fx::from_int(x);
            b.y = gp_sim::Fx::from_int(50);
        }
        let (shown, rank) = (&[true, true], &[u32::MAX; 2]);
        let a = raw.draw(&raw_w, shown, rank).unwrap();
        let b = units.draw(&w, shown, rank).unwrap();
        assert!(
            a.pens == b.pens && a.palette == b.palette,
            "the same picture"
        );
        assert_eq!(a.drawn, b.drawn);
        assert_eq!(b.drawn[0].rect, [100, 100, 32, 32]);
        assert_eq!(b.drawn[1].rect, [300, 100, 32, 32]);
        // Each unit is two screen pixels: the body's place doubled.
        assert_eq!(at_of(&b, 100, 100), 0x03 | video::SPRITE_BIT);
        let rules = "gp-art 1\npic sprite-player-02 mug.png 40 40 -4 -4\n";
        let (mut ta, mut tb) = (raw.theme(rules).unwrap(), units.theme(rules).unwrap());
        let ta = raw.themed(&mut ta, &raw_w, shown, rank).unwrap();
        let tb = units.themed(&mut tb, &w, shown, rank).unwrap();
        assert!(ta.picture.pens == tb.picture.pens);
        assert_eq!(ta.frame.draws.len(), 1);
        let (da, db) = (&ta.frame.draws[0], &tb.frame.draws[0]);
        assert_eq!([da.x, da.y, da.w, da.h], [db.x, db.y, db.w, db.h]);
        // A body at the board's edges wraps as the entry's bytes do: (-3,
        // 241) is the bytes (0, 0), as the bytes (0, 0) are placed.
        let mut edge = w.clone();
        edge.bodies[0].x = gp_sim::Fx::from_int(-3);
        edge.bodies[0].y = gp_sim::Fx::from_int(241);
        let mut edge_raw = raw_w.clone();
        edge_raw.bodies[0].x = gp_sim::Fx::from_int(0);
        edge_raw.bodies[0].y = gp_sim::Fx::from_int(0);
        let (a, b) = (
            raw.draw(&edge_raw, shown, rank).unwrap(),
            units.draw(&edge, shown, rank).unwrap(),
        );
        assert!(a.pens == b.pens && a.drawn == b.drawn);
    }

    fn at_of(p: &Picture, x: usize, y: usize) -> u8 {
        p.pens[y * video::WIDTH + x]
    }

    /// The made-up model with another look chosen by a counter and three
    /// counters drawn as tiles, and the lift with the `rows` table they
    /// read: digit 0's code 0x30, the high byte 0x30, a colour byte 0x77
    /// and the lives' tile 0x10. No game's bytes.
    fn with_looks_and_counters(dir: &Path) -> (Model, Spec, BoardArt) {
        with_looks_and(dir, "")
    }

    /// [`with_looks_and_counters`] with `more` (more of the level's board
    /// tables) before its spawns.
    fn with_looks_and(dir: &Path, more: &str) -> (Model, Spec, BoardArt) {
        lift(dir);
        let map = std::fs::read_to_string(dir.join("assets.toml")).unwrap()
            + "\n[[asset]]\nname = \"codes\"\nformat = \"byte-rows\"\nregion = \"maincpu\"\noffset = 0\ncount = 1\nwidth = 4\n\n\
               [[asset]]\nname = \"stage2\"\nformat = \"mcr-screen\"\nregion = \"maincpu\"\noffset = 0\n\n\
               [[asset]]\nname = \"words\"\nformat = \"byte-rows\"\nregion = \"maincpu\"\noffset = 0\ncount = 1\nwidth = 6\n";
        std::fs::write(dir.join("assets.toml"), map).unwrap();
        std::fs::write(dir.join("codes.toml"), "rows = [[48, 48, 119, 16]]\n").unwrap();
        std::fs::write(dir.join("words.toml"), "rows = [[72, 73, 32, 74, 0, 75]]\n").unwrap();
        let row = vec!["0x0001"; 32].join(", ");
        let rows = vec![format!("[{row}]"); 30].join(",\n");
        std::fs::write(dir.join("stage2.toml"), format!("rows = [{rows}]\n")).unwrap();
        let text = MODEL.replace(
            "[[levels.main.spawn]]",
            &(more.to_owned()
                + r#"[[levels.main.present.board.looks]]
when = [{ counter = "bar", cmp = "==", value = 1 }]
screen = "stage2"
palette_writes = [{ at = 0x2A, slot = "codes", column = 2 }]

[[levels.main.present.board.counters]]
counter = "score"
at = [2, 1]
digits = 4
tile = { slot = "codes" }
high = { slot = "codes", column = 1 }

[[levels.main.present.board.counters]]
counter = "cleared"
plus = 1
at = [29, 27]
digits = 2
zeros = true
tile = { slot = "codes" }
high = { slot = "codes", column = 1 }
when = [{ counter = "bar", cmp = "<", value = 3 }]

[[levels.main.present.board.texts]]
text = { slot = "words" }
at = [4, 5]
high = { slot = "codes", column = 1 }
when = [{ counter = "bar", cmp = "==", value = 2 }]

[[levels.main.present.board.repeats]]
counter = "lives"
plus = -1
at = [8, 2]
step = [-1, 0]
most = 3
tile = { slot = "codes", column = 3 }
high = { slot = "codes", column = 1 }

[[levels.main.spawn]]"#),
        ) + r#"
[assets.codes]
kind = "rows"
role = "graphics"
[assets.codes.from]
source = "cab"
asset = "codes"

[assets.words]
kind = "rows"
role = "graphics"
[assets.words.from]
source = "cab"
asset = "words"

[assets.stage2]
kind = "board-screen"
role = "layout"
[assets.stage2.from]
source = "cab"
asset = "stage2"

[counters.bar]
[counters.score]
[counters.cleared]
[counters.lives]
"#;
        let model = Model::parse(&text).unwrap();
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        let used = model.features_used();
        assert!(used.contains("level.board.looks") && used.contains("level.board.counters"));
        let lifted = gp_interp::Lifted::read_dir(dir, &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir).unwrap().unwrap();
        (model, spec, art)
    }

    /// A look is chosen by the counters as each frame is drawn: the level
    /// stays and its bodies with it.
    #[test]
    fn a_counter_chooses_the_screen_and_colours_each_frame() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let bar = spec.counters.index_of("bar").unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        let p = art.draw(&w, &[], &[]).unwrap();
        // The level's own: tile 1 in colour bank 1, colour 21 as loaded.
        assert_eq!(at_of(&p, 0, 0), 16 + 5);
        assert_eq!(p.palette[21], video::color_9bit(21));
        w.counters[bar] = 1;
        let p = art.draw(&w, &[], &[]).unwrap();
        // The other look: its screen's tile 1 in colour bank 0, and the
        // byte 0x77 written at 0x2A (colour 21, ninth bit 0).
        assert_eq!(at_of(&p, 0, 0), 5);
        assert_eq!(p.palette[21], video::color_9bit(0x77));
        w.counters[bar] = 2;
        assert_eq!(at_of(&art.draw(&w, &[], &[]).unwrap(), 0, 0), 16 + 5);
    }

    /// A look that clears the tile layer draws tile 0 everywhere, in
    /// colour bank 0, while its counters choose it; a look can't both
    /// clear and name a screen.
    #[test]
    fn a_look_that_clears_draws_no_tiles() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "[[levels.main.spawn]]",
            "[[levels.main.present.board.looks]]\nwhen = [{ counter = \"bar\", cmp = \"==\", value = 1 }]\nclear = true\n\n[[levels.main.spawn]]",
        ) + "\n[counters.bar]\n";
        let model = Model::parse(&text).unwrap();
        assert!(model.features_used().contains("level.board.looks.clear"));
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        assert_eq!(at_of(&art.draw(&w, &[], &[]).unwrap(), 0, 0), 16 + 5);
        w.counters[spec.counters.index_of("bar").unwrap()] = 1;
        let p = art.draw(&w, &[], &[]).unwrap();
        assert_eq!(at_of(&p, 0, 0), 0);
        assert_eq!(p.screen, None);
        let both = Model::parse(&text.replace("clear = true", "clear = true\nscreen = \"stage\""))
            .unwrap();
        let err = BoardArt::load(&both, &spec, dir.path()).err().unwrap();
        assert!(err.contains("clears the tile layer"), "{err}");
    }

    /// A look with its sprites off draws no sprite while its counters
    /// choose it, the body still in the world, and its tile layer as
    /// before; the next frame its counters don't hold draws the sprite.
    #[test]
    fn a_look_with_its_sprites_off_draws_none() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "[[levels.main.spawn]]",
            "[[levels.main.present.board.looks]]\nwhen = [{ counter = \"bar\", cmp = \"==\", value = 1 }]\nsprites_off = true\n\n[[levels.main.spawn]]",
        ) + "\n[counters.bar]\n";
        let model = Model::parse(&text).unwrap();
        assert!(
            model
                .features_used()
                .contains("level.board.looks.sprites_off")
        );
        let said: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(said.is_empty(), "{said:?}");
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        let with = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(with.drawn.len(), 1);
        w.counters[spec.counters.index_of("bar").unwrap()] = 1;
        let off = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        assert!(off.drawn.is_empty());
        assert!(off.pens.iter().all(|p| p & video::SPRITE_BIT == 0));
        assert_eq!(at_of(&off, 0, 0), at_of(&with, 0, 0));
        assert_eq!(off.screen, with.screen);
        assert_eq!(w.bodies.len(), 1);
    }

    /// A body's other sprite takes the entry after the body's own, else
    /// the lowest entry free after every body's own, at its offset, while
    /// its picture isn't 0.
    #[test]
    fn a_bodys_other_sprite_is_drawn_while_its_picture_is_set() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\n\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\nflags = { number = 3 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(model.features_used().contains("sprite.board.extra"));
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::default();
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 0, 0],
            ..Default::default()
        });
        assert_eq!(art.draw(&w, &[true], &[u32::MAX]).unwrap().drawn.len(), 1);
        w.bodies[0].ext[2] = 1;
        let p = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        let (px, py) = video::sprite_place(69, 191);
        let u = i64::from(video::UNIT);
        assert_eq!(
            p.drawn[1],
            Drawn {
                body: 0,
                extra: Some(0),
                kind: 0,
                entry: 1,
                rect: [i64::from(px) * u, i64::from(py) * u, 32, 32],
                code: 1,
                flags: 3,
            }
        );
        assert_eq!(p.drawn[0].extra, None);
        // A theme naming only the other sprite's picture (1) draws that
        // one; the board still draws the body's own (2), not the other.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic sprite-player-01 mug.png 32 32 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        let own = video::SPRITE_BIT | 3;
        assert!(
            t.picture.pens.contains(&own),
            "the body's own sprite is drawn"
        );
        let arts = t
            .frame
            .draws
            .iter()
            .filter(|d| matches!(d.src, gp_present::art::Src::Art(_)))
            .count();
        assert_eq!(arts, 1);
        let other = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        let (x, y) = (
            other.drawn[1].rect[0] as usize + 31,
            other.drawn[1].rect[1] as usize + 31,
        );
        assert_ne!(
            t.picture.pens[y * video::WIDTH + x] & video::SPRITE_BIT,
            video::SPRITE_BIT,
            "the other sprite is left to the theme"
        );
        // A theme naming both of the body's pictures (a guest's head and
        // the hand on his mug) draws both, and the board neither.
        let mut both = art
            .theme("gp-art 1\nscale 2\npic sprite-player-01 mug.png 32 32 0 0\npic sprite-player-02 head.png 32 32 0 0\n")
            .unwrap();
        let t = art.themed(&mut both, &w, &[true], &[u32::MAX]).unwrap();
        let arts = t
            .frame
            .draws
            .iter()
            .filter(|d| matches!(d.src, gp_present::art::Src::Art(_)))
            .count();
        assert_eq!(arts, 2, "both pictures are the theme's");
        // A theme naming only the body's own picture (2), its other sprite
        // (1, drawn after it) having none: the theme draws 2 and the board
        // only 1, never 2 under the theme's.
        let mut own_only = art
            .theme("gp-art 1\nscale 2\npic sprite-player-02 head.png 32 32 0 0\n")
            .unwrap();
        let t = art.themed(&mut own_only, &w, &[true], &[u32::MAX]).unwrap();
        assert!(
            !t.picture.pens.contains(&(video::SPRITE_BIT | 3)) || {
                let other = art.draw(&w, &[true], &[u32::MAX]).unwrap();
                let r = other.drawn[0].rect;
                (0..32).all(|dy| {
                    (0..32).all(|dx| {
                        let (x, y) = ((r[0] + dx) as usize, (r[1] + dy) as usize);
                        x >= video::WIDTH
                            || y >= video::HEIGHT
                            || t.picture.pens[y * video::WIDTH + x] & video::SPRITE_BIT == 0
                            || other.drawn[1].rect[0] <= r[0] + dx
                                && r[0] + dx < other.drawn[1].rect[0] + 32
                    })
                })
            },
            "the board draws none of the sprite the theme draws"
        );
        let arts = t
            .frame
            .draws
            .iter()
            .filter(|d| matches!(d.src, gp_present::art::Src::Art(_)))
            .count();
        assert_eq!(arts, 1, "the theme draws its one picture");
        assert!(
            !t.picture.pens.iter().any(|p| p & video::SPRITE_BIT != 0),
            "the board draws none of the body"
        );
        // A body in entry 5 has its other sprite in entry 6, the one after
        // its own, above every entry below; with 6 taken by another body
        // it goes to the lowest free one.
        let p = art.draw(&w, &[true], &[5]).unwrap();
        assert_eq!((p.drawn[0].entry, p.drawn[1].entry), (5, 6));
        w.bodies.push(w.bodies[0]);
        w.bodies[1].ext[2] = 0;
        let p = art.draw(&w, &[true, true], &[5, 6]).unwrap();
        let entries: Vec<_> = p.drawn.iter().map(|d| (d.body, d.extra, d.entry)).collect();
        assert_eq!(entries, [(0, Some(0), 0), (0, None, 5), (1, None, 6)]);
    }

    /// The board lists the sprites it draws in sprite RAM's order, as the
    /// original's are listed, not by body: a body ranked later in the
    /// bodies but in a lower entry is listed first, and a body's other
    /// sprite put in the lowest free entry comes before its own (row
    /// look-where-model-list-in-body-order).
    #[test]
    fn the_boards_drawn_list_follows_sprite_ram_entries() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\n\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let body = |x: i64, extra: i64| gp_sim::world::Body {
            x: gp_sim::Fx::from_int(x),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, extra, 0],
            ..Default::default()
        };
        let mut w = World::default();
        // Body 0 in entry 9, body 1 in entry 2, body 2 in entry 10 with its
        // other sprite wanting 11, taken by body 3: it goes to entry 0.
        w.bodies
            .extend([body(53, 0), body(90, 0), body(120, 1), body(150, 0)]);
        let p = art.layout(&w, &[true; 4], &[9, 2, 10, 11]).unwrap();
        let listed: Vec<_> = p.drawn.iter().map(|d| (d.entry, d.body, d.extra)).collect();
        assert_eq!(
            listed,
            [
                (0, 2, Some(0)),
                (2, 1, None),
                (9, 0, None),
                (10, 2, None),
                (11, 3, None)
            ]
        );
        // The painted picture lists them the same way.
        let drawn = art.draw(&w, &[true; 4], &[9, 2, 10, 11]).unwrap().drawn;
        assert_eq!(drawn, p.drawn);
    }

    /// A body whose `hidden` bit is set draws none of its sprites, its
    /// own or its other ones, and takes no entry, while it stays where it
    /// is; another body keeps its entry; with the bit clear it is drawn
    /// as before.
    #[test]
    fn a_body_hidden_by_its_word_draws_no_board_sprite_that_frame() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\nhidden = { word = 3, byte = 1, bit = 2 }\n\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(model.features_used().contains("sprite.board.hidden"));
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let body = gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0203, 1, 0],
            ..Default::default()
        };
        let mut w = World::default();
        w.bodies.push(body);
        w.bodies.push(body);
        w.bodies[1].ext[2] = 0;
        let seen = |w: &World| {
            let p = art.draw(w, &[true, true], &[0, 1]).unwrap();
            p.drawn
                .iter()
                .map(|d| (d.body, d.extra, d.entry))
                .collect::<Vec<_>>()
        };
        assert_eq!(seen(&w), [(0, None, 0), (1, None, 1), (0, Some(0), 2)]);
        // Another bit of the byte, or the bit in another byte, hides nothing.
        w.bodies[0].ext[3] = 0x0300 | 0x04;
        assert_eq!(seen(&w).len(), 3);
        w.bodies[0].ext[3] = 0x0400;
        assert_eq!(seen(&w), [(1, None, 1)]);
        let hidden = art.draw(&w, &[true, true], &[0, 1]).unwrap();
        let lone = art.draw(&w, &[false, true], &[0, 1]).unwrap();
        assert_eq!(hidden.pens, lone.pens, "drawn as if the body weren't shown");
        assert_eq!((w.bodies[0].x, w.bodies[0].y), (body.x, body.y));
        // Without `bit`, any bit of the byte hides it.
        let text = text.replace(
            "hidden = { word = 3, byte = 1, bit = 2 }",
            "hidden = { word = 3, byte = 1 }",
        );
        let model = Model::parse(&text).unwrap();
        let art2 = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        w.bodies[0].ext[3] = 0x0100;
        let p = art2.draw(&w, &[true, true], &[0, 1]).unwrap();
        assert_eq!(p.drawn.len(), 1);
        w.bodies[0].ext[3] = 0x00ff;
        let p = art2.draw(&w, &[true, true], &[0, 1]).unwrap();
        assert_eq!(p.drawn.len(), 3);
        // A bit past 7 is refused.
        let bad = Model::parse(&text.replace(
            "hidden = { word = 3, byte = 1 }",
            "hidden = { word = 3, bit = 8 }",
        ))
        .unwrap();
        assert!(
            gp_model::validate::validate(&bad)
                .iter()
                .any(|p| p.message == "`bit` is 0 to 7")
        );
    }

    /// A body whose `gone_next` bit is set is left out of the next frame's
    /// picture, drawn from this frame's bodies, but still drawn on a frame
    /// drawn from its own: a loaded state whose hook sets it shows the
    /// body on the loaded frame and none of it on the next (a clip
    /// starting on the game's last frame before it empties its objects).
    /// `hidden` beside it still hides the loaded frame.
    #[test]
    fn a_body_gone_next_shows_on_the_loaded_frame_and_not_the_next() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\nhidden = { word = 3, byte = 4, bit = 0 }\ngone_next = { word = 3, byte = 7, bit = 6 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(model.features_used().contains("sprite.board.gone_next"));
        // The bundle gp theme look sheet builds reads the model back with
        // it: the bundle's reader is this same board sprite.
        let read = crate::bundle(&model, dir.path())
            .unwrap()
            .parse_model()
            .unwrap();
        assert_eq!(read, model);
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        const GONE: i64 = 1 << 62;
        const HIDDEN: i64 = 1 << 32;
        let at = |frame: u64, ext3: i64| World {
            frame,
            bodies: vec![gp_sim::world::Body {
                x: gp_sim::Fx::from_int(53),
                y: gp_sim::Fx::from_int(191),
                alive: true,
                ext: [0, 0x0203, 0, ext3],
                ..Default::default()
            }],
            ..Default::default()
        };
        // Frames drawn in turn, as a lockstep draws them: how many sprites
        // each one's picture has.
        let run = |frames: &[World]| {
            let mut lag = SpriteLag::default();
            frames
                .iter()
                .map(|w| {
                    let (dw, shown) = lag
                        .lagged(&art, w, &[true])
                        .unwrap_or_else(|| (w.clone(), vec![true]));
                    art.draw(&dw, &shown, &[u32::MAX]).unwrap().drawn.len()
                })
                .collect::<Vec<_>>()
        };
        // Loaded on frame 10 with gone_next set (the hook's loaded), the
        // step of 11 clearing it: shown on 10, gone on 11, back on 12.
        assert_eq!(run(&[at(10, GONE), at(11, 0), at(12, 0)]), [1, 0, 1]);
        // In play the same: set on 11, gone on 12.
        assert_eq!(run(&[at(10, 0), at(11, GONE), at(12, 0)]), [1, 1, 0]);
        // A jump is drawn from its own bodies too.
        assert_eq!(run(&[at(10, 0), at(40, GONE), at(41, 0)]), [1, 1, 0]);
        // `hidden` on the loaded frame hides it there and on the next.
        assert_eq!(run(&[at(10, HIDDEN), at(11, HIDDEN), at(12, 0)]), [0, 0, 0]);
        assert_eq!(run(&[at(10, HIDDEN), at(11, 0), at(12, 0)]), [0, 0, 1]);
        // Drawn alone, a frame with gone_next set is hidden: own_frame is
        // what clears it, and leaves a world with none set as it is.
        assert_eq!(
            art.draw(&at(10, GONE), &[true], &[u32::MAX])
                .unwrap()
                .drawn
                .len(),
            0
        );
        assert!(art.own_frame(&at(10, HIDDEN)).is_none());
        assert_eq!(
            art.own_frame(&at(10, GONE | HIDDEN)).unwrap().bodies[0].ext[3],
            HIDDEN
        );
        // A byte past 7 is refused.
        let bad = Model::parse(&text.replace(
            "gone_next = { word = 3, byte = 7, bit = 6 }",
            "gone_next = { word = 3, byte = 8 }",
        ))
        .unwrap();
        assert!(
            gp_model::validate::validate(&bad)
                .iter()
                .any(|p| p.message == "`byte` is 0 to 7" && p.path.ends_with("gone_next"))
        );
    }

    /// A string drawn while its counter test holds, a byte a cell up to
    /// its zero byte, a space as tile 0, as a game's text routine writes
    /// one.
    #[test]
    fn a_text_is_drawn_while_its_counters_say_so() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        let level = art.levels[0].as_ref().unwrap();
        let cell = |v: &[u8], x: usize, y: usize| {
            let i = (y * 32 + x) * 2;
            u16::from_le_bytes([v[i], v[i + 1]])
        };
        let screen = level.look(&w).videoram.clone();
        let v = level.cells(&level.look(&w).videoram, &w).into_owned();
        assert_eq!(
            cell(&v, 4, 5),
            cell(&screen, 4, 5),
            "not drawn while bar is 0"
        );
        w.counters[spec.counters.index_of("bar").unwrap()] = 2;
        let v = level.cells(&level.look(&w).videoram, &w).into_owned();
        assert_eq!(cell(&v, 4, 5), 0x3048);
        assert_eq!(cell(&v, 5, 5), 0x3049);
        assert_eq!(cell(&v, 6, 5), 0x3000, "a space is tile 0");
        assert_eq!(cell(&v, 7, 5), 0x304A);
        assert_eq!(cell(&v, 8, 5), cell(&screen, 8, 5), "the zero byte ends it");
    }

    /// Counters drawn as digits and as a tile repeated, over the screen's
    /// own cells, as a game's vblank writes its score and lives.
    #[test]
    fn counters_are_drawn_as_tiles_over_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("score")] = 120;
        w.counters[c("cleared")] = 0;
        w.counters[c("lives")] = 3;
        let level = art.levels[0].as_ref().unwrap();
        let cell = |v: &[u8], x: usize, y: usize| {
            let i = (y * 32 + x) * 2;
            u16::from_le_bytes([v[i], v[i + 1]])
        };
        let v = level.cells(&level.look(&w).videoram, &w).into_owned();
        // " 120": the leading zero left as the screen has it.
        assert_eq!(cell(&v, 2, 1), 0x1001);
        assert_eq!(
            [cell(&v, 3, 1), cell(&v, 4, 1), cell(&v, 5, 1)],
            [0x3031, 0x3032, 0x3030]
        );
        // The level number: cleared plus 1, with its zero.
        assert_eq!([cell(&v, 29, 27), cell(&v, 30, 27)], [0x3030, 0x3031]);
        // Two lives besides the one in play, leftward from (8, 2).
        assert_eq!(
            [cell(&v, 8, 2), cell(&v, 7, 2), cell(&v, 6, 2)],
            [0x3010, 0x3010, 0x1001]
        );
        // A score of 0 draws its last digit; too many digits shows the last.
        w.counters[c("score")] = 0;
        w.counters[c("bar")] = 3;
        let v = level.cells(&level.look(&w).videoram, &w).into_owned();
        assert_eq!([cell(&v, 4, 1), cell(&v, 5, 1)], [0x1001, 0x3030]);
        // `when` no longer holds: the level number isn't drawn.
        assert_eq!(cell(&v, 30, 27), 0x1001);
        w.counters[c("score")] = 123_456;
        let v = level.cells(&level.look(&w).videoram, &w).into_owned();
        assert_eq!(cell(&v, 2, 1), 0x3033);
        // No counters drawn: the screen as it is, not copied.
        let mut bare = level.clone();
        bare.numbers.clear();
        bare.repeats.clear();
        bare.texts.clear();
        assert!(matches!(
            bare.cells(&bare.base.videoram, &w),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    /// Wrong uses are named in plain words by the model's check.
    #[test]
    fn a_look_or_counter_used_wrongly_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let (model, _, _) = with_looks_and_counters(dir.path());
        let mut bad = model.clone();
        let b = bad
            .levels
            .get_mut("main")
            .unwrap()
            .core
            .present
            .as_mut()
            .unwrap();
        let b = b.board.as_mut().unwrap();
        b.looks[0].when.clear();
        b.looks.push(gp_model::model::BoardLookWhen {
            when: vec![gp_model::model::Guard {
                counter: "nope".into(),
                cmp: gp_model::model::Cmp::Eq,
                value: 0,
            }],
            palette: None,
            screen: None,
            clear: false,
            sprites_off: false,
            palette_writes: Vec::new(),
        });
        b.counters[0].at = [30, 1];
        b.repeats[0].step = Some([-5, 0]);
        let said: Vec<String> = gp_model::validate::validate(&bad)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .map(|p| format!("{}: {}", p.path, p.message))
            .collect();
        let has = |s: &str| said.iter().any(|m| m.contains(s));
        assert!(
            has("looks[0].when: a look is chosen by its counter tests"),
            "{said:?}"
        );
        assert!(has("looks[1].when: no counter named `nope`"), "{said:?}");
        assert!(has("looks[1]: the look changes nothing"), "{said:?}");
        assert!(
            has("counters[0].digits: cell (33, 1) is off the board"),
            "{said:?}"
        );
        assert!(
            has("repeats[0].most: cell (-2, 2) is off the board"),
            "{said:?}"
        );
    }

    /// The made-up model's art and a world of two bodies: picture 2 at
    /// (53, 191) and picture 3 at (153, 191), both in colour bank 0.
    fn two_bodies(dir: &Path) -> (Spec, BoardArt, World) {
        lift(dir);
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir, &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir).unwrap().unwrap();
        let mut w = World::default();
        for (x, ext) in [(53, 0x0203), (153, 0x0303)] {
            w.bodies.push(gp_sim::world::Body {
                x: gp_sim::Fx::from_int(x),
                y: gp_sim::Fx::from_int(191),
                alive: true,
                ext: [0, ext, 0, 0],
                ..Default::default()
            });
        }
        (spec, art, w)
    }

    /// GitHub issue 310: on a board, a place reads a field of the body the
    /// frame is drawn with, which is the frame before's. Two made-up bodies
    /// whose speed is their distance: each is drawn where the last frame's
    /// speed puts it, and the check of the view reads the same.
    #[test]
    fn a_board_s_place_reads_the_fields_of_the_lagged_bodies() {
        use gp_present::art::{ART_SUB, Src, faults::Rule};
        let dir = tempfile::tempdir().unwrap();
        let (spec, art, mut w) = two_bodies(dir.path());
        let mut theme = art
            .theme(
                "gp-art 1\nscale 6\n\
                 pic sprite-player-02 a/one.png 32 32 0 0\n\
                 pic sprite-player-03 a/two.png 32 32 0 0\n\
                 #+ view oblique 100 200 1024 0 0 -40960 0 -1024 more 0\n\
                 #+ place sprite-player-02 0 field:vx 0\n\
                 #+ place sprite-player-03 field:nothing_like_it 0 0\n",
            )
            .unwrap();
        assert!(
            theme.art.rules.skipped.is_empty(),
            "{:?}",
            theme.art.rules.skipped
        );
        theme.check_view();
        let present = art.present();
        let mut lag = SpriteLag::default();
        let mut xs = Vec::new();
        for vx in [10, 60, 90] {
            w.frame += 1;
            w.bodies[0].vx = gp_sim::Fx::from_int(vx);
            let t = art
                .themed_lagged(&mut theme, &mut lag, &present, &spec, &w, &[true, true])
                .unwrap();
            let d = t
                .frame
                .draws
                .iter()
                .find(
                    |d| matches!(d.src, Src::Art(k) if theme.art.files[k as usize] == "a/one.png"),
                )
                .unwrap();
            assert_eq!(d.y, (200 - 32) * ART_SUB);
            xs.push(d.x / ART_SUB + 16 - 100);
            // The second body's place reads a field no body has: drawn in
            // its turn, and named.
            let found: Vec<Rule> = theme.view_faults.iter().map(|f| f.rule).collect();
            assert_eq!(found, [Rule::NoPlace]);
            assert_eq!(
                theme.picture(theme.view_faults[0].pic),
                Some("sprite-player-03")
            );
        }
        assert_eq!(xs[1..], [10, 60]);
    }

    /// A banked name (`NAME@BANK`, the flags' low two bits) is drawn in
    /// its bank from any line that draws a picture, not only `pic`: a
    /// `timed` line, a screen's `#+ on` line; in another
    /// bank the code's own picture holds (row
    /// colour-bank-hand-in-on-one-numbering).
    #[test]
    fn a_banked_name_is_drawn_from_every_line_that_draws_it() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies.truncate(1);
        // The art files a body of `ext` (code << 8 | flags) is drawn by.
        let drawn = |text: &str, ext: i64| -> Vec<String> {
            let mut w = w.clone();
            w.bodies[0].ext[1] = ext;
            let mut theme = art.theme(text).unwrap();
            let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
            t.frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(k) => Some(theme.art.files[k as usize].clone()),
                    _ => None,
                })
                .collect()
        };
        let plain = "pic sprite-player-02 plain.png 32 32 0 0\n";
        for banked in [
            "timed sprite-player-02@3 0 100000 banked.png 32 32 0 0\n",
            "#+ on stage pic sprite-player-02@3 banked.png 32 32 0 0\n",
        ] {
            let text = format!("gp-art 1\n{plain}{banked}");
            // Flags 3 and 0x13 (flipped) are bank 3: the banked picture.
            assert_eq!(drawn(&text, 0x0203), ["banked.png"], "{banked}");
            assert_eq!(drawn(&text, 0x0213), ["banked.png"], "{banked}");
            // Flags 2 are bank 2: the code's own.
            assert_eq!(drawn(&text, 0x0202), ["plain.png"], "{banked}");
        }
        // A banked name only a recolour gives keeps the code's own art.
        let text = format!("gp-art 1\n{plain}#+ recolor sprite-player-02@3 3=-\n");
        assert_eq!(drawn(&text, 0x0203), ["plain.png"]);
    }

    /// `#+ when COUNTER CMP VALUE... pic ...` draws a sprite by its own
    /// picture on the frames the model's counters pass its tests, and by
    /// the plain line's on every other frame; a counter the model hasn't
    /// got holds no test.
    #[test]
    fn a_sprites_picture_is_chosen_by_the_models_counters() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, mut w) = two_bodies(dir.path());
        w.bodies.truncate(1);
        // The same game with a counter.
        let model = Model::parse(&(MODEL.to_owned() + "\n[counters.bar]\n")).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        w.counters = vec![0; spec.counters.len()];
        let bar = spec.counters.index_of("bar").unwrap();
        let text = "gp-art 1\npic sprite-player-02 plain.png 32 32 0 0\n\
                    #+ when bar == 2 pic sprite-player-02 second.png 32 32 0 0\n\
                    #+ when bar >= 3 pic sprite-player-02 third.png 32 32 0 0\n\
                    #+ when nothing_like_it == 0 pic sprite-player-02 never.png 32 32 0 0\n";
        let mut theme = art.theme(text).unwrap();
        let mut drawn = |bar_at: i64| -> Vec<String> {
            w.counters[bar] = bar_at;
            w.frame += 1;
            let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
            t.frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(k) => Some(theme.art.files[k as usize].clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(drawn(0), ["plain.png"]);
        assert_eq!(drawn(2), ["second.png"]);
        assert_eq!(drawn(3), ["third.png"]);
        assert_eq!(drawn(1), ["plain.png"]);
    }

    /// The names a theme may use: the screen by its slot, each sprite
    /// code of the board-drawn entity, each counter's digits and tile.
    #[test]
    fn a_theme_names_the_boards_pictures_from_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let all: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        // Each sprite in each colour bank too, after the plain names.
        assert!(all.iter().any(|n| n == "sprite-player-01@3"));
        let names: Vec<&String> = all.iter().filter(|n| !n.contains('@')).collect();
        assert_eq!(
            names,
            [
                "stage",
                "sprite-player-00",
                "sprite-player-01",
                "sprite-player-02",
                "sprite-player-03"
            ]
        );
        let dir = tempfile::tempdir().unwrap();
        let (_, _, art) = with_looks_and_counters(dir.path());
        let names = art.names();
        let has = |n: &str, size: [u32; 2]| names.iter().any(|(x, s)| x == n && *s == size);
        assert!(has("stage", SCREEN_SIZE) && has("stage2", SCREEN_SIZE));
        assert!(has("sprite-player-03", SPRITE_SIZE));
        assert!(has("counter-score-0", CELL_SIZE) && has("counter-score-9", CELL_SIZE));
        assert!(has("counter-cleared-5", CELL_SIZE) && has("counter-lives", CELL_SIZE));
        assert!(!names.iter().any(|(n, _)| n == "counter-lives-0"));
        assert_eq!(sprite_name("mug", 0x4d), "sprite-mug-4d");
        assert_eq!(sprite_name("mug", 0x14d), "sprite-mug-14d");
    }

    /// A theme that replaces nothing the frame shows draws the board's
    /// picture as it is, pen for pen, and only that.
    #[test]
    fn a_theme_that_replaces_nothing_draws_the_board_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, w) = two_bodies(dir.path());
        let plain = art.draw(&w, &[true, true], &[u32::MAX; 2]).unwrap();
        // It names a code no body shows, and the other screen.
        let mut theme = art
            .theme("gp-art 1\npic sprite-player-01 a.png 32 32 0 0\n")
            .unwrap();
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert!(t.picture.pens == plain.pens && t.picture.palette == plain.palette);
        assert_eq!(t.picture.drawn, plain.drawn);
        assert!(t.frame.draws.is_empty() && t.board_at == 0);
        assert_eq!(t.frame.size, SCREEN_SIZE);
        // A theme for another game's pictures is refused, as on the NES.
        assert!(
            art.theme("gp-art 1\npic frame-1-0.png a.png 8 8 0 0\n")
                .is_err()
        );
    }

    /// A themed sprite is drawn by the theme where the board drew it, and
    /// left out of the board's picture; an unthemed one is unchanged.
    #[test]
    fn a_themed_sprite_is_the_themes_where_the_boards_was() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, w) = two_bodies(dir.path());
        let plain = art.draw(&w, &[true, true], &[u32::MAX; 2]).unwrap();
        let mut theme = art
            .theme("gp-art 1\npic sprite-player-02 mug.png 40 40 -4 -4\n")
            .unwrap();
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        let u = gp_present::art::ART_SUB;
        // The board's picture first (the screen is the board's), then the art
        // at the first body's rectangle (100, 100), moved and sized.
        assert_eq!(t.board_at, 0);
        assert_eq!(t.frame.draws.len(), 1);
        let d = &t.frame.draws[0];
        assert_eq!(d.src, gp_present::art::Src::Art(0));
        assert_eq!([d.x, d.y, d.w, d.h], [96 * u, 96 * u, 40 * u, 40 * u]);
        let at = |p: &Picture, x: usize, y: usize| p.pens[y * video::WIDTH + x];
        // Where the first sprite was, the screen's tile.
        assert_eq!(at(&plain, 100, 100), 0x03 | video::SPRITE_BIT);
        assert_eq!(at(&t.picture, 100, 100), 16 + 5);
        // The second body (picture 3, at 300) is the board's, unchanged.
        let second = plain.drawn[1].rect;
        assert_eq!(second, [300, 100, 32, 32]);
        assert_eq!(at(&t.picture, 300, 100), 0x02 | video::SPRITE_BIT);
        for y in 0..video::HEIGHT {
            for x in 0..video::WIDTH {
                if !(100..132).contains(&x) || !(100..132).contains(&y) {
                    assert_eq!(at(&t.picture, x, y), at(&plain, x, y), "{x},{y}");
                }
            }
        }
        // `drawn` still lists both, as the frame has them.
        assert_eq!(t.picture.drawn, plain.drawn);
    }

    /// A themed screen: the board's picture keeps only its sprites, over
    /// the theme's screen, and a body the theme names nothing for stays.
    #[test]
    fn a_themed_screen_is_drawn_under_the_boards_sprites() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, w) = two_bodies(dir.path());
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n")
            .unwrap();
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert_eq!(t.frame.scale, 2);
        assert_eq!(t.frame.draw, 2);
        assert_eq!(t.frame.draws.len(), 1);
        assert_eq!(t.frame.draws[0].of, gp_present::art::Of::Level);
        assert_eq!(t.board_at, 1);
        // The scale the theme asks to be drawn at goes with the frame.
        let mut asks = art
            .theme("gp-art 1\nscale 8\n#+ draw_scale 4\npic stage saloon.png 512 480 0 0\n")
            .unwrap();
        let t4 = art
            .themed(&mut asks, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert_eq!((t4.frame.scale, t4.frame.draw), (8, 4));
        let at = |x: usize, y: usize| t.picture.pens[y * video::WIDTH + x];
        assert_eq!(at(0, 0), TRANSPARENT);
        assert_eq!(at(100, 100), 0x03 | video::SPRITE_BIT);
        assert_eq!(at(300, 100), 0x02 | video::SPRITE_BIT);
    }

    /// Under a themed screen, a board sprite's mask (it draws nothing and
    /// hides the sprites under it, as a door hides the guests coming out
    /// of it) shows the theme's room, never the board's screen.
    #[test]
    fn a_sprites_mask_shows_the_themes_room() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies.truncate(1);
        w.bodies[0].ext[1] = 0x0103;
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert!(t.picture.pens.iter().all(|p| *p == TRANSPARENT));
    }

    /// A body the board draws in the colours the screen already has under
    /// it shows nothing, so a theme naming its picture doesn't draw it
    /// either; drawn in other colours, the theme does.
    #[test]
    fn a_body_the_board_shows_nothing_of_isnt_themed() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies.truncate(1);
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic sprite-player-00 tap.png 32 32 0 0\npic sprite-player-03 hero.png 32 32 0 0\n")
            .unwrap();
        let arts = |t: &Themed| {
            t.frame
                .draws
                .iter()
                .filter(|d| matches!(d.src, gp_present::art::Src::Art(_)))
                .count()
        };
        // Picture 0 in bank 1 (flags 2): the screen's own pen 21 at every pixel.
        w.bodies[0].ext[1] = 0x0002;
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(arts(&t), 0);
        assert_eq!(
            t.picture.pens,
            art.draw(&w, &[false], &[u32::MAX]).unwrap().pens
        );
        // Picture 3: value 2, other than the screen's.
        w.bodies[0].ext[1] = 0x0302;
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(arts(&t), 1);
        // Picture 1: only mask pixels, which draw nothing but hide the
        // sprites under them, so it shows: the board keeps it.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n")
            .unwrap();
        w.bodies[0].ext[1] = 0x0102;
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        let plain = art.draw(&w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(t.picture.drawn.len(), plain.drawn.len());
        let bare = art.draw(&w, &[false], &[u32::MAX]);
        assert!(!art.unseen(&w, &plain, bare.as_ref())[0]);
    }

    /// `#+ recolor` gives a picture's pixels of a colour number the theme's
    /// colour, where the board drew them, and leaves the rest the board's.
    #[test]
    fn a_recolor_gives_a_pictures_colour_the_themes() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies.truncate(1);
        // Picture 3: all value 2.
        w.bodies[0].ext[1] = 0x0302;
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n#+ recolor sprite-player-03 2=c08040 7=ffffff\n")
            .unwrap();
        assert_eq!(theme.art.rules.recolor[0].build, "sprite-player-03");
        assert_eq!(
            theme.art.rules.recolor[0].colors,
            vec![(2, Some([0xc0, 0x80, 0x40])), (7, Some([255, 255, 255]))]
        );
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(t.picture.recolor.len(), 32 * 32);
        assert!(
            t.picture
                .recolor
                .iter()
                .all(|(_, c)| *c == Some([0xc0, 0x80, 0x40]))
        );
        // `2=-`: drawn as nothing.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n#+ recolor sprite-player-03 2=-\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert!(t.picture.recolor.iter().all(|(_, c)| c.is_none()));
        // With the screen left the board's (no picture for it), nothing
        // shows the board's screen there: tile 1 in bank 1, pen 21.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic sprite-player-02 x.png 32 32 0 0\n#+ recolor sprite-player-03 2=-\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        let screen = art.draw(&w, &[false], &[u32::MAX]).unwrap();
        let v = screen.palette[usize::from(screen.pens[0] & 0x3f)];
        assert!(!t.picture.recolor.is_empty());
        assert!(
            t.picture
                .recolor
                .iter()
                .all(|(_, c)| *c == Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
        );
        // `box=0,0,7,3`: only those of its pixels, 8 by 4.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n#+ recolor sprite-player-03 box=0,0,7,3 2=-\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(t.picture.recolor.len(), 32);
        // Two rules for one picture, each in its box: both hold.
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n#+ recolor sprite-player-03 box=0,0,7,3 2=-\n#+ recolor sprite-player-03 box=0,4,7,7 2=ffffff\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert_eq!(t.picture.recolor.len(), 64);
        // Another picture: no rule names it.
        w.bodies[0].ext[1] = 0x0202;
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        assert!(t.picture.recolor.is_empty());
    }

    /// On a look that clears the screen and writes its colour 0 (a screen
    /// between lives, its words on one colour), a recolour's nothing shows
    /// that written colour where no room of the theme's is drawn, never
    /// black (recolor-none-shows-screen).
    #[test]
    fn a_recolors_nothing_shows_a_cleared_screens_written_colour() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and(
            dir.path(),
            "[[levels.main.present.board.looks]]\n\
             when = [{ counter = \"bar\", cmp = \"==\", value = 3 }]\n\
             clear = true\n\
             palette_writes = [{ at = 0, slot = \"codes\", column = 2 }]\n\n",
        );
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[spec.counters.index_of("bar").unwrap()] = 3;
        // Picture 3 (all value 2) at (153, 191): the board's (100, 100).
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(153),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            ext: [0, 0x0303, 0, 0],
            ..Default::default()
        });
        let screen = art.draw(&w, &[false], &[u32::MAX]).unwrap();
        // The cleared screen: tile 0 in colour bank 0, colour 0 as written.
        assert_eq!(at_of(&screen, 100, 100), 0);
        assert_eq!(screen.palette[0], video::color_9bit(0x77));
        let v = screen.palette[0];
        assert_ne!(v, 0, "the written colour is not black");
        let mut theme = art
            .theme("gp-art 1\nscale 2\npic sprite-player-02 x.png 32 32 0 0\n#+ recolor sprite-player-03 2=-\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[true], &[u32::MAX]).unwrap();
        // No screen of the theme's is drawn: the board's picture is first.
        assert!(
            !t.frame
                .draws
                .iter()
                .any(|d| d.of == gp_present::art::Of::Level)
        );
        assert_eq!(t.picture.recolor.len(), 32 * 32);
        let rgb = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        assert!(t.picture.recolor.iter().all(|(_, c)| *c == Some(rgb)));
    }

    /// A board game's model has no palettes of its own, so its look is
    /// drawn by tile kind; its levels still keep the sprite table's order,
    /// which ranks the board's sprites (a body takes its entry from it).
    #[test]
    fn a_board_games_look_keeps_the_sprite_order() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "[[levels.main.spawn]]",
            "[levels.main.present.sprite_order.player]\nat = 87\nstep = 1\n\n[[levels.main.spawn]]",
        );
        let model = Model::parse(&text).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = crate::present::art(&model, &spec, dir.path()).unwrap();
        let player = spec.kinds.iter().position(|k| k.name == "player").unwrap();
        let o = art.present.levels[0].order[player].as_ref().unwrap();
        assert_eq!((o.at, o.step), (87, 1));
    }

    /// A counter's digit drawn by the theme: the cell is the screen's own
    /// in the board's picture, and the theme's digit goes there.
    #[test]
    fn a_themed_counter_digit_is_drawn_in_its_cell() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("score")] = 120;
        let plain = art.draw(&w, &[], &[]).unwrap();
        assert!(
            plain
                .cells
                .iter()
                .any(|x| x.name == "counter-score-2" && x.cell == 32 + 4)
        );
        let mut theme = art
            .theme("gp-art 1\npic counter-score-2 two.png 16 16 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let u = gp_present::art::ART_SUB;
        assert_eq!(t.frame.draws.len(), 1);
        let d = &t.frame.draws[0];
        assert_eq!([d.x, d.y], [4 * 16 * u, 16 * u]);
        // The digit 2's cell (4, 1): the screen's tile 1 in bank 1 now, the
        // digit 1 beside it still the board's.
        let at = |p: &Picture, x: usize, y: usize| p.pens[y * video::WIDTH + x];
        assert_eq!(at(&t.picture, 4 * 16, 16), 16 + 5);
        assert_eq!(at(&t.picture, 3 * 16, 16), at(&plain, 3 * 16, 16));
    }

    /// kit-letter-slots: a theme with the letters 0 to 9 and no counter
    /// pictures draws every counter's digits with those letters (the
    /// digits' tiles are the letters'), and a counter picture it does name
    /// still draws its own digit. A counter's tile no letter picture is
    /// stays the board's.
    #[test]
    fn a_themes_letters_draw_its_counters() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("score")] = 120;
        w.counters[c("lives")] = 3;
        let names: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        for d in 0..10 {
            assert!(names.contains(&format!("letter-{d}")), "{names:?}");
        }
        let letters = art.counter_letters();
        assert_eq!(letters["counter-score-7"], "letter-7");
        assert_eq!(letters["counter-cleared-0"], "letter-0");
        let font: String = (0..10)
            .map(|d| format!("pic letter-{d} l{d}.png 16 16 0 0\n"))
            .collect();
        let drawn = |theme_text: &str| {
            let mut theme = art.theme(theme_text).unwrap();
            let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
            let u = gp_present::art::ART_SUB;
            let mut out: Vec<((i64, i64), String)> = t
                .frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(f) => Some((
                        (d.x / u / 16, d.y / u / 16),
                        theme.art.files[f as usize].clone(),
                    )),
                    _ => None,
                })
                .collect();
            out.sort();
            (out, t.picture)
        };
        let (cells, picture) = drawn(&format!("gp-art 1\n{font}"));
        // The score's 1, 2, 0 in cells 3 to 5 of row 1; the levels cleared,
        // 01 with its zero, in cells 29 and 30 of row 27.
        let want: Vec<((i64, i64), String)> = [
            ((3, 1), "l1.png"),
            ((4, 1), "l2.png"),
            ((5, 1), "l0.png"),
            ((29, 27), "l0.png"),
            ((30, 27), "l1.png"),
        ]
        .into_iter()
        .map(|(at, f)| (at, f.to_owned()))
        .collect();
        assert_eq!(cells, want);
        // The board's digits are left out under the theme's, and the
        // lives' marks (a tile no letter is) are the board's still.
        let plain = art.draw(&w, &[], &[]).unwrap();
        let at = |p: &Picture, x: usize, y: usize| p.pens[y * video::WIDTH + x];
        assert_ne!(
            at(&picture, 4 * 16 + 5, 16 + 7),
            at(&plain, 4 * 16 + 5, 16 + 7)
        );
        for x in 0..16 {
            for y in 0..16 {
                assert_eq!(
                    at(&picture, 7 * 16 + x, 2 * 16 + y),
                    at(&plain, 7 * 16 + x, 2 * 16 + y)
                );
            }
        }
        // Unless the theme says otherwise: its own picture of the score's 2.
        let (cells, _) = drawn(&format!(
            "gp-art 1\n{font}pic counter-score-2 two.png 16 16 0 0\n"
        ));
        assert!(cells.contains(&((4, 1), "two.png".to_owned())), "{cells:?}");
        assert!(cells.contains(&((3, 1), "l1.png".to_owned())), "{cells:?}");
    }

    /// `#+ counter_off COUNTER when ...` leaves a counter's cells to the
    /// screen, drawn by neither the theme nor the board, while its tests
    /// hold (a second player's score while there is none), and draws them
    /// as before when they don't. A rule naming a counter the model hasn't
    /// got is passed over; one that can't be read is skipped.
    #[test]
    fn a_counter_the_theme_turns_off_is_drawn_by_neither() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("score")] = 120;
        let plain = art.draw(&w, &[], &[]).unwrap();
        let rules = "gp-art 1\npic counter-score-2 two.png 16 16 0 0\n\
                     #+ counter_off score when lives == 0\n\
                     #+ counter_off nothing_like_it\n\
                     #+ counter_off score when lives =\n";
        let mut theme = art.theme(rules).unwrap();
        assert_eq!(theme.art.rules.counter_off.len(), 2);
        assert_eq!(theme.art.rules.skipped.len(), 1);
        let at = |p: &Picture, x: usize, y: usize| p.pens[y * video::WIDTH + x];
        // No lives: the score's three digits are the screen's tile 1 in
        // bank 1, and the theme draws no digit.
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        assert!(t.frame.draws.is_empty());
        for x in 3..=5 {
            assert_eq!(at(&t.picture, x * 16, 16), 16 + 5, "cell ({x}, 1)");
        }
        assert_ne!(at(&plain, 3 * 16, 16), 16 + 5);
        // Lives again: the theme's 2 and the board's 1 and 0.
        w.counters[c("lives")] = 3;
        w.frame = 1;
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        assert_eq!(t.frame.draws.len(), 1);
        assert_eq!(at(&t.picture, 3 * 16, 16), at(&plain, 3 * 16, 16));
        assert_eq!(at(&t.picture, 5 * 16, 16), at(&plain, 5 * 16, 16));
    }

    /// `#+ text_center` moves a text line so its letters sit centred
    /// between the rule's columns (only in its rows when it names them); `#+ text_say` words a text the theme's
    /// way, in its own cells, a space drawn by neither theme nor board.
    #[test]
    fn a_theme_centres_and_words_a_text() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[spec.counters.index_of("bar").unwrap()] = 2;
        let font = "gp-art 1\npic letter-H h.png 16 16 0 0\npic letter-I i.png 16 16 0 0\npic letter-J j.png 16 16 0 0\n";
        let u = gp_present::art::ART_SUB;
        let at = |t: &Themed| -> Vec<(i64, i64)> {
            t.frame.draws.iter().map(|d| (d.x / u, d.y / u)).collect()
        };
        // "HI J" from column 4: letters 4 to 7, centred between 0 and 31.
        let mut theme = art.theme(&format!("{font}#+ text_center 0 31\n")).unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let shift = (31 - (4 + 7)) * 8;
        assert!(at(&t).contains(&(4 * 16 + shift, 5 * 16)), "{:?}", at(&t));
        // With rows given, a line outside them stays where the game put it
        // (the text is in row 5); one inside them moves.
        let mut theme = art
            .theme(&format!("{font}#+ text_center 0 31 6 9\n"))
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        assert!(at(&t).contains(&(4 * 16, 5 * 16)), "{:?}", at(&t));
        let mut theme = art
            .theme(&format!("{font}#+ text_center 0 31 3 5\n"))
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        assert!(at(&t).contains(&(4 * 16 + shift, 5 * 16)), "{:?}", at(&t));
        // Worded "IJ": I and J in the first two cells, the rest drawn by
        // neither (the board's own letters left out).
        let mut theme = art.theme(&format!("{font}#+ text_say words IJ\n")).unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let files: Vec<String> = t
            .frame
            .draws
            .iter()
            .filter_map(|d| match d.src {
                gp_present::art::Src::Art(f) => Some(theme.art.files[f as usize].clone()),
                _ => None,
            })
            .collect();
        assert_eq!(files, ["i.png", "j.png"]);
        let px = |x: usize, y: usize| t.picture.pens[y * video::WIDTH + x];
        let plain = art.draw(&w, &[], &[]).unwrap();
        // The H's cell isn't the board's H any more.
        assert_ne!(
            px(4 * 16 + 5, 5 * 16 + 7),
            plain.pens[(5 * 16 + 7) * video::WIDTH + 4 * 16 + 5]
        );
    }

    /// A screen two looks show has a name for each look, and a theme that
    /// draws one of those stages draws it on that look only.
    #[test]
    fn a_screen_shown_by_two_looks_has_a_stage_each() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and(
            dir.path(),
            "[[levels.main.present.board.looks]]\nwhen = [{ counter = \"bar\", cmp = \"==\", value = 3 }]\nscreen = \"stage2\"\n\n",
        );
        let names: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        assert!(
            names.contains(&"stage2-1".to_owned()) && names.contains(&"stage2-2".to_owned()),
            "{names:?}"
        );
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        let bar = spec.counters.index_of("bar").unwrap();
        let text = "gp-art 1\npic stage2 any.png 512 480 0 0\npic stage2-2 two.png 512 480 0 0\n";
        let file = |w: &World| {
            let mut theme = art.theme(text).unwrap();
            let t = art.themed(&mut theme, w, &[], &[]).unwrap();
            t.frame
                .draws
                .iter()
                .find_map(|d| match d.src {
                    gp_present::art::Src::Art(f) => Some(theme.art.files[f as usize].clone()),
                    _ => None,
                })
                .unwrap()
        };
        w.counters[bar] = 3;
        let first = file(&w);
        w.counters[bar] = 1;
        let second = file(&w);
        assert_ne!(first, second);
        assert!([first.as_str(), second.as_str()].contains(&"two.png"));
    }

    /// Two texts on the same cells (one message giving way to the next):
    /// a cell lists only the letter written last, as the board shows it.
    #[test]
    fn a_cell_written_twice_lists_its_last_letter() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[spec.counters.index_of("bar").unwrap()] = 2;
        let level = art.levels[0].as_ref().unwrap();
        let mut twice = level.clone();
        let again = twice.texts[0].clone();
        twice.texts.push(Text {
            cells: again
                .cells
                .iter()
                .map(|&(c, _)| (c, [b'Q', 0x30]))
                .collect(),
            ..again
        });
        let (_, cells) = twice.cells_with(&level.look(&w).videoram, &w, None);
        let at = 5 * 32 + 4;
        let here: Vec<&str> = cells
            .iter()
            .filter(|c| c.cell == at)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(here, ["letter-Q"]);
    }

    /// A later text's space blanks an earlier text's letter in a themed
    /// draw too: the cells a theme draws are left out of the video RAM by
    /// the order of the last writes, so an earlier write to a cell is never
    /// laid there when the later one is the theme's or a space.
    #[test]
    fn a_later_space_blanks_an_earlier_letter_when_a_theme_draws_the_letters() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[spec.counters.index_of("bar").unwrap()] = 2;
        let level = art.levels[0].as_ref().unwrap();
        let mut twice = level.clone();
        let again = twice.texts[0].clone();
        let at = again.cells[0].0;
        // The same line again, later, with a space where its first letter was.
        twice.texts.push(Text {
            cells: again
                .cells
                .iter()
                .enumerate()
                .map(|(k, &(c, w))| (c, if k == 0 { [b' ', 0x30] } else { w }))
                .collect(),
            ..again
        });
        let ram = &level.look(&w).videoram;
        let (_, cells) = twice.cells_with(ram, &w, None);
        let space = letter_name([b' ', 0x30]);
        // A theme with a picture for every letter and none for a space.
        let omit: Vec<bool> = cells.iter().map(|c| c.name != space).collect();
        let (v, drawn) = twice.cells_with(ram, &w, Some(&omit));
        assert_eq!(drawn, cells);
        assert_eq!(
            &v[at * 2..at * 2 + 2],
            &[b' ', 0x30],
            "the space, not the earlier letter"
        );
        // And each letter the theme draws is left as the screen has it.
        for c in cells.iter().filter(|c| c.name != space) {
            assert_eq!(
                &v[c.cell * 2..c.cell * 2 + 2],
                &ram[c.cell * 2..c.cell * 2 + 2],
                "{}",
                c.name
            );
        }
    }

    /// A text's letters are named by the character each stands for, so one
    /// picture a letter redraws every text written with it; a theme that
    /// draws a letter draws it in that letter's cell.
    #[test]
    fn a_theme_draws_a_texts_letters_by_name() {
        assert_eq!(letter_name([b'H', 0x30]), "letter-H");
        assert_eq!(letter_name([b'7', 0x30]), "letter-7");
        assert_eq!(letter_name([b'.', 0x30]), "letter-x02e");
        assert_eq!(letter_name([b'H', 0x31]), "letter-x148");
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let names: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        assert!(names.contains(&"letter-H".to_owned()) && names.contains(&"letter-J".to_owned()));
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[spec.counters.index_of("bar").unwrap()] = 2;
        let mut theme = art
            .theme("gp-art 1\npic letter-H h.png 16 16 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let u = gp_present::art::ART_SUB;
        assert!(
            t.frame
                .draws
                .iter()
                .any(|d| [d.x, d.y] == [4 * 16 * u, 5 * 16 * u])
        );
    }

    /// A one-digit counter that holds a letter's character code and draws
    /// it through that letter's tile (a high score's initials: 65 for
    /// A, plus -65, a table of A to J) is named by the letter, as a text's
    /// letters are, so a theme's letter pictures draw it; one whose value
    /// isn't the tile's code keeps its digit names.
    #[test]
    fn a_counter_of_letters_is_named_by_its_letters() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, mut art) = with_looks_and_counters(dir.path());
        let bar = spec.counters.index_of("bar").unwrap();
        let mut codes = [0u8; 10];
        for (d, c) in codes.iter_mut().enumerate() {
            *c = b'A' + d as u8;
        }
        let letters = Number {
            counter: bar,
            name: "table_1_a".into(),
            plus: -65,
            cell: 2 * 32 + 10,
            digits: 1,
            codes,
            high: 0x30,
            zeros: false,
            when: Vec::new(),
        };
        // The same tiles counted from 0: not the letters' codes.
        let digits = Number {
            name: "level".into(),
            plus: 0,
            cell: 3 * 32 + 10,
            ..letters.clone()
        };
        {
            let level = art.levels[0].as_mut().unwrap();
            level.numbers.push(letters);
            level.numbers.push(digits);
        }
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[bar] = i64::from(b'C');
        let level = art.levels[0].as_ref().unwrap();
        let (_, cells) = level.cells_with(&level.look(&w).videoram, &w, None);
        let at = |cell: usize| {
            cells
                .iter()
                .find(|c| c.cell == cell)
                .map(|c| c.name.clone())
        };
        assert_eq!(at(2 * 32 + 10).as_deref(), Some("letter-C"));
        let names: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        for n in ["letter-A", "letter-J", "counter-level-0", "counter-level-9"] {
            assert!(names.contains(&n.to_owned()), "{n}: {names:?}");
        }
        assert!(
            !names.iter().any(|n| n.starts_with("counter-table_1_a")),
            "{names:?}"
        );
        // The theme's letter C draws the initial's cell.
        let mut theme = art
            .theme("gp-art 1\npic letter-C c.png 16 16 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let u = gp_present::art::ART_SUB;
        assert!(
            t.frame
                .draws
                .iter()
                .any(|d| [d.x, d.y] == [10 * 16 * u, 2 * 16 * u])
        );
    }

    /// A theme that draws other cells, and none of a text's letters,
    /// leaves the letters the board's: the words still show.
    #[test]
    fn a_text_stays_the_boards_under_a_theme_of_other_cells() {
        let dir = tempfile::tempdir().unwrap();
        let (_, spec, art) = with_looks_and_counters(dir.path());
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("score")] = 120;
        w.counters[c("bar")] = 2;
        let plain = art.draw(&w, &[], &[]).unwrap();
        assert!(plain.cells.iter().any(|x| x.name.starts_with("letter-")));
        let mut theme = art
            .theme("gp-art 1\npic counter-score-2 two.png 16 16 0 0\n")
            .unwrap();
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let at = |p: &Picture, x: usize, y: usize| p.pens[y * video::WIDTH + x];
        for col in 4..8 {
            for (dx, dy) in [(0, 0), (5, 7), (11, 3)] {
                let (x, y) = (col * 16 + dx, 5 * 16 + dy);
                assert_eq!(at(&t.picture, x, y), at(&plain, x, y), "cell ({col}, 5)");
            }
        }
        // The frame says which cells the board still draws, for `gp theme
        // look coverage` (row coverage-rooms-and-text): the digit 2 the
        // theme's, every letter and other digit the board's.
        assert_eq!(t.kept_cells.len(), t.picture.cells.len());
        for (c, kept) in t.picture.cells.iter().zip(&t.kept_cells) {
            assert_eq!(*kept, c.name != "counter-score-2", "{}", c.name);
        }
        let text = t.picture.cells.iter().find_map(|c| c.text).unwrap().0;
        assert!(art.text_name(w.level, text).is_some());
    }

    /// A `timed` rule counts the frames a body has shown its picture, one
    /// step a game frame however often the frame is drawn, and a seek
    /// starts it over.
    #[test]
    fn a_timed_rule_counts_game_frames() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        let mut theme = art
            .theme("gp-art 1\npic sprite-player-02 b.png 32 32 0 0\ntimed sprite-player-02 0 2 a.png 32 32 0 0\n")
            .unwrap();
        let file = |theme: &mut BoardTheme, w: &World| {
            let t = art.themed(theme, w, &[true, true], &[u32::MAX; 2]).unwrap();
            match t.frame.draws[0].src {
                gp_present::art::Src::Art(f) => theme.art.files[f as usize].clone(),
                s => panic!("{s:?}"),
            }
        };
        let mut seen = Vec::new();
        for f in 0..4 {
            w.frame = f;
            seen.push(file(&mut theme, &w));
            // Drawn twice: the same frame.
            assert_eq!(file(&mut theme, &w), *seen.last().unwrap());
        }
        assert_eq!(seen, ["a.png", "a.png", "b.png", "b.png"]);
        w.frame = 40;
        assert_eq!(file(&mut theme, &w), "a.png");
    }

    /// An `also` picture's range counts the frames a `timed` rule counts:
    /// those a body has shown its picture, one step a game frame however
    /// often the frame is drawn, and a seek starts it over. The body's own
    /// picture is drawn throughout.
    #[test]
    fn an_also_pictures_range_counts_game_frames() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        let mut theme = art
            .theme(
                "gp-art 1\npic sprite-player-02 b.png 32 32 0 0\n\
                 also sprite-player-02 a.png 8 8 0 0 to=2\n\
                 also sprite-player-02 c.png 8 8 0 0 from=2\n",
            )
            .unwrap();
        let files = |theme: &mut BoardTheme, w: &World| {
            let t = art.themed(theme, w, &[true, true], &[u32::MAX; 2]).unwrap();
            let mut out = Vec::new();
            for d in &t.frame.draws {
                if let gp_present::art::Src::Art(f) = d.src {
                    out.push(theme.art.files[f as usize].clone());
                }
            }
            out
        };
        let mut seen = Vec::new();
        for f in 0..4 {
            w.frame = f;
            seen.push(files(&mut theme, &w));
            // Drawn twice: the same frame.
            assert_eq!(files(&mut theme, &w), *seen.last().unwrap());
        }
        let (early, late) = (["b.png", "a.png"], ["b.png", "c.png"]);
        assert_eq!(seen, [early, early, late, late]);
        w.frame = 40;
        assert_eq!(files(&mut theme, &w), early);
    }

    /// A room built from the theme's pieces on the screen's own cells: a
    /// counter where the lift's screen has cells of colour bank 2, the
    /// back wall on the rest, drawn as the stage under the board's
    /// sprites, and the board's own screen left out.
    #[test]
    fn a_room_is_built_on_the_screens_own_cells() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, w) = two_bodies(dir.path());
        // Row 10, columns 4 to 19: tile 0 in colour bank 2.
        let mut rows = Vec::new();
        for y in 0..30 {
            let row: Vec<&str> = (0..32)
                .map(|x| {
                    if y == 10 && (4..20).contains(&x) {
                        "0x2000"
                    } else {
                        "0x1001"
                    }
                })
                .collect();
            rows.push(format!("[{}]", row.join(", ")));
        }
        std::fs::write(
            dir.path().join("stage.toml"),
            format!("rows = [{}]\n", rows.join(",\n")),
        )
        .unwrap();
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let cells = art.screen_cells("stage").unwrap();
        let wall = &cells.cells[0];
        assert_eq!((wall.tile, wall.bank, wall.colors.len()), (1, 1, 64));
        let c = art.levels[0].as_ref().unwrap().base.palette[16 + 5];
        assert_eq!(wall.colors[0], [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        assert_eq!(cells.cells[10 * 32 + 4].bank, 2);
        assert!(art.screen_cells("nothing").is_none());
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece top top.png 64 32\nstage_piece brick brick.png 64 64\n\
                    #+ room stage\n#+ room_cells counter bank=2\n#+ room_cells back !counter\n\
                    #+ room_cells sky b>r+200\n\
                    #+ room_fill back brick\n#+ room_run counter - top -\n#+ room_fill sky brick\n\
                    #+ room_front 0 0 3 2\n";
        let mut theme = art.theme(text).unwrap();
        assert!(theme.art.rules.skipped.is_empty());
        assert_eq!(theme.rooms.len(), 1);
        assert_eq!(theme.rooms[0].screen, "stage");
        // The back wall, the counter, and nothing of the sky.
        assert_eq!(theme.rooms[0].cells, [960 - 16, 16, 0]);
        // The check's list: the sky's rule, line 12, on the screen shown.
        assert_eq!(
            theme.empty_rooms(&|_| true),
            [(12, "sky".to_owned(), vec!["stage".to_owned()])]
        );
        assert!(theme.empty_rooms(&|s| s != "stage").is_empty());
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        let pic = theme.rooms[0].pic;
        assert_eq!(t.frame.draws[0].src, gp_present::art::Src::Stage(pic));
        assert_eq!(t.frame.draws[0].of, gp_present::art::Of::Level);
        assert_eq!(t.board_at, 1);
        // `#+ room_front 0 0 3 2`: the room again after the board's
        // picture (its sprites), cut to columns 0 to 3 and rows 0 to 2.
        let front = &t.frame.draws[1];
        assert_eq!(front.src, gp_present::art::Src::Stage(pic));
        let u = gp_present::art::ART_SUB;
        assert_eq!(front.clip, Some([0, 0, 4 * 16 * u, 3 * 16 * u]));
        let at = |x: usize, y: usize| t.picture.pens[y * video::WIDTH + x];
        assert_eq!(at(0, 0), TRANSPARENT);
        assert_eq!(at(100, 100), 0x03 | video::SPRITE_BIT);
        // The counter's run: the top (64 by 32, so 64 wide at the row's 32
        // stage pixels) across columns 4 to 20, cut there.
        let st = theme.art.stage(pic).unwrap();
        let tops: Vec<_> = st
            .draws
            .iter()
            .filter(|d| d.src == gp_present::art::stage::StageSrc::Piece(0))
            .collect();
        assert_eq!(tops.len(), 8);
        assert!(
            tops.iter()
                .all(|d| d.clip == Some([4 * 32, 10 * 32, 16 * 32, 32]))
        );
    }

    /// A room painted offline as the page shows it (room-preview-offline):
    /// the board's own screen from its cells on the left, the room on the
    /// right at its stage's scale, each piece where its rule lays it and a
    /// `#+ room_react` piece as the frame asked for shows it; and a themed
    /// frame's draws, painted offline (`paint::draws`), show the same room
    /// from the same painter `gp theme look coverage --look` uses
    /// (`paint::stage`), not a flat colour.
    #[test]
    fn a_room_is_painted_beside_the_boards_screen() {
        let dir = tempfile::tempdir().unwrap();
        let (_, _, w) = two_bodies(dir.path());
        let mut rows = Vec::new();
        for y in 0..30 {
            let row: Vec<&str> = (0..32)
                .map(|x| {
                    if y == 10 && (4..20).contains(&x) {
                        "0x2000"
                    } else {
                        "0x1001"
                    }
                })
                .collect();
            rows.push(format!("[{}]", row.join(", ")));
        }
        std::fs::write(
            dir.path().join("stage.toml"),
            format!("rows = [{}]\n", rows.join(",\n")),
        )
        .unwrap();
        let (brick, top, lamp, dark) = ([200, 40, 40], [40, 40, 200], [40, 200, 40], [220, 220, 0]);
        for (name, [r, g, b]) in [
            ("brick", brick),
            ("top", top),
            ("lamp", lamp),
            ("dark", dark),
        ] {
            let mut p = gp_theme::pix::Rgba::new(2, 2);
            p.pixels.fill([r, g, b, 255]);
            std::fs::write(dir.path().join(format!("{name}.png")), p.png()).unwrap();
        }
        let model = Model::parse(MODEL).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece top top.png 64 32\nstage_piece brick brick.png 64 64\n\
                    stage_piece lamp lamp.png 16 16\nstage_piece dark dark.png 16 16\n\
                    #+ room stage\n#+ room_cells counter bank=2\n#+ room_cells back !counter\n\
                    #+ room_fill back brick\n#+ room_run counter - top -\n\
                    #+ room_react counter 0 0 lamp:4 dark:4\n";
        let mut theme = art.theme(text).unwrap();
        assert!(theme.art.rules.skipped.is_empty());
        let built = theme.rooms[0].clone();
        let mut pics = crate::paint::Pictures::new(dir.path());
        let img = crate::paint::room(&art, &theme, &built, 0, &mut pics).unwrap();
        // Two screens of 512 by 480 at the stage's scale 2.
        assert_eq!((img.width, img.height), (2048, 960));
        let rgb = |x: u32, y: u32| {
            let c = img.get(x, y);
            [c[0], c[1], c[2]]
        };
        // Left: the board's own screen, its first cell's first pixel.
        let cells = art.screen_cells("stage").unwrap();
        assert_eq!(rgb(0, 0), cells.cells[0].colors[0]);
        // Right: the back wall's brick, the counter's top across columns 4
        // to 19 of row 10, and a lamp at each counter cell's corner.
        assert_eq!(rgb(1024 + 10, 10), brick);
        assert_eq!(rgb(1024 + 300, 340), top);
        assert_eq!(rgb(1024 + 4 * 32 + 2, 10 * 32 + 2), lamp);
        assert_eq!(rgb(1024 + 3 * 32 + 2, 10 * 32 + 2), brick);
        // Four frames on, the lamp's cycle shows its other piece.
        let later = crate::paint::room(&art, &theme, &built, 4, &mut pics).unwrap();
        let c = later.get(1024 + 4 * 32 + 2, 10 * 32 + 2);
        assert_eq!([c[0], c[1], c[2]], dark);

        // The themed frame's room, painted at the board's own pixels.
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        let mut frame = gp_theme::pix::Rgba::new(SCREEN_SIZE[0], SCREEN_SIZE[1]);
        crate::paint::draws(
            &mut frame,
            [0, 0],
            1,
            &t.frame.draws[..t.board_at],
            &theme.art,
            t.frame.backdrop,
            &mut pics,
        );
        let c = frame.get(5, 5);
        assert_eq!([c[0], c[1], c[2]], brick);
        let c = frame.get(150, 170);
        assert_eq!([c[0], c[1], c[2]], top);
    }

    /// A room is built on the romsets its `sets=` names
    /// (theme-rooms-on-other-sets): two sets draw a screen with other codes,
    /// and a room sorted by one set's codes, laid on the other's, would
    /// find none of its cells there and leave holes. On a set no room
    /// names the board's own screen shows; a room for that set takes it,
    /// every cell with its piece; a lift that names no set builds neither.
    #[test]
    fn a_room_is_built_only_on_the_sets_it_was_drawn_on() {
        let lift_of = |set: Option<&str>, counter: &str, wall: &str| {
            let dir = tempfile::tempdir().unwrap();
            let (_, _, w) = two_bodies(dir.path());
            let rows: Vec<String> = (0..30)
                .map(|y| {
                    let row: Vec<&str> = (0..32)
                        .map(|x| {
                            if y == 10 && (4..20).contains(&x) {
                                counter
                            } else {
                                wall
                            }
                        })
                        .collect();
                    format!("[{}]", row.join(", "))
                })
                .collect();
            std::fs::write(
                dir.path().join("stage.toml"),
                format!("rows = [{}]\n", rows.join(",\n")),
            )
            .unwrap();
            if let Some(s) = set {
                std::fs::write(
                    dir.path().join(gp_assets::arcade::SOURCE_FILE),
                    format!("set = {s:?}\nidentity = \"made-up\"\n"),
                )
                .unwrap();
            }
            let model = Model::parse(MODEL).unwrap();
            let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
            let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
            let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
            // The page hands the set's file over with the rest.
            if set.is_some() {
                let files = BoardArt::files(&model, &spec, dir.path()).unwrap();
                assert!(
                    files.iter().any(|f| f == gp_assets::arcade::SOURCE_FILE),
                    "{files:?}"
                );
            }
            (art, w)
        };
        // The first set: the counter tile 0, the wall tile 1; the second
        // draws the same screen with tiles 2 and 3.
        let (first, w) = lift_of(Some("hilltop"), "0x2000", "0x1001");
        let (second, _) = lift_of(Some("hilltop2"), "0x2002", "0x1003");
        let (unsaid, _) = lift_of(None, "0x2000", "0x1001");
        assert_eq!(first.set(), Some("hilltop"));
        assert_eq!(unsaid.set(), None);
        let head = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece top top.png 64 32\nstage_piece brick brick.png 64 64\n";
        let first_room = "#+ room stage sets=hilltop\n#+ room_cells counter tile=0\n\
                          #+ room_cells back tile=1\n#+ room_fill back brick\n\
                          #+ room_run counter - top -\n";
        let second_room = "#+ room stage sets=hilltop2\n#+ room_cells counter tile=2\n\
                           #+ room_cells back tile=3\n#+ room_fill back brick\n\
                           #+ room_run counter - top -\n";
        // On its own set: every cell is the wall's or the counter's (by
        // rule: the wall's fill, then the counter's run).
        let only_first = format!("{head}{first_room}");
        let t = first.theme(&only_first).unwrap();
        assert_eq!(t.rooms.len(), 1);
        assert_eq!(t.rooms[0].cells, [960 - 16, 16]);
        // On the other set it isn't built: the board's own screen is drawn.
        let mut t = second.theme(&only_first).unwrap();
        assert!(t.rooms.is_empty(), "{:?}", t.rooms);
        let f = second
            .themed(&mut t, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert!(
            !f.frame
                .draws
                .iter()
                .any(|d| matches!(d.src, gp_present::art::Src::Stage(_))),
            "{:?}",
            f.frame.draws
        );
        assert!(f.picture.pens.iter().all(|p| *p != TRANSPARENT));
        // With a room for the second set, each set takes its own, whole.
        let both = format!("{head}{first_room}{second_room}");
        let t = second.theme(&both).unwrap();
        assert_eq!((t.rooms.len(), t.rooms[0].room), (1, 1));
        assert_eq!(t.rooms[0].cells, [960 - 16, 16]);
        assert!(t.empty_rooms(&|_| true).is_empty());
        let t = first.theme(&both).unwrap();
        assert_eq!((t.rooms.len(), t.rooms[0].room), (1, 0));
        assert_eq!(t.rooms[0].cells, [960 - 16, 16]);
        // A lift that names no set builds no room tied to sets.
        assert!(unsaid.theme(&both).unwrap().rooms.is_empty());
    }

    /// A room's `#+ room_react` piece is drawn over the room and under the
    /// board's picture, at its place from its cell, its picture picked on
    /// each frame: the cycle by the game's frame number (the same for the
    /// same frame), and the `#+ room_react_when` piece on the frames the
    /// model's counters hold its test.
    #[test]
    fn a_room_piece_cycles_and_shows_its_picture_while_the_counters_say() {
        let dir = tempfile::tempdir().unwrap();
        let (model, _, _) = with_looks_and_counters(dir.path());
        // One cell of tile 0 in colour bank 2 at column 10, row 5.
        let rows: Vec<String> = (0..30)
            .map(|y| {
                let row: Vec<&str> = (0..32)
                    .map(|x| {
                        if (x, y) == (10, 5) {
                            "0x2000"
                        } else {
                            "0x1001"
                        }
                    })
                    .collect();
                format!("[{}]", row.join(", "))
            })
            .collect();
        std::fs::write(
            dir.path().join("stage.toml"),
            format!("rows = [{}]\n", rows.join(",\n")),
        )
        .unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece left left.png 32 32\nstage_piece right right.png 32 32\n\
                    stage_piece oh oh.png 32 32\n\
                    #+ room stage\n#+ room_cells trophy bank=2\n\
                    #+ room_react trophy 4 -8 left:2 right:3\n\
                    #+ room_react_when oh lives == 0 cleared == 1\n";
        let mut theme = art.theme(text).unwrap();
        assert!(
            theme.art.rules.skipped.is_empty(),
            "{:?}",
            theme.art.rules.skipped
        );
        assert_eq!(theme.rooms[0].cells, [1]);
        let c = |n: &str| spec.counters.index_of(n).unwrap();
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        w.counters[c("lives")] = 3;
        let u = gp_present::art::ART_SUB;
        let shown = |theme: &mut BoardTheme, w: &World| {
            let t = art.themed(theme, w, &[], &[]).unwrap();
            assert_eq!(t.board_at, 2);
            let d = &t.frame.draws[1];
            assert_eq!(
                (d.x, d.y, d.w, d.h),
                ((160 + 4) * u, (80 - 8) * u, 16 * u, 16 * u)
            );
            let gp_present::art::Src::Art(f) = d.src else {
                panic!("{:?}", d.src)
            };
            theme.art.files[f as usize].clone()
        };
        let mut seen = Vec::new();
        for f in 0..6 {
            w.frame = f;
            seen.push(shown(&mut theme, &w));
        }
        assert_eq!(
            seen,
            [
                "left.png",
                "left.png",
                "right.png",
                "right.png",
                "right.png",
                "left.png"
            ]
        );
        // The same frame again, from a theme loaded fresh: the same picture.
        w.frame = 3;
        let mut again = art.theme(text).unwrap();
        assert_eq!(shown(&mut again, &w), "right.png");
        // A life lost (no lives, while `cleared` is 1): the "oh" on every frame.
        w.counters[c("lives")] = 0;
        w.counters[c("cleared")] = 1;
        for f in 6..12 {
            w.frame = f;
            assert_eq!(shown(&mut theme, &w), "oh.png", "frame {f}");
        }
        w.counters[c("cleared")] = 0;
        w.frame = 12;
        assert_eq!(shown(&mut theme, &w), "right.png");
    }

    /// A `#+ room_front` box over a `#+ room_react` piece paints the piece
    /// again over the bodies, after the room there, cut to the box, with
    /// the picture it shows under them; a box away from it paints it not.
    #[test]
    fn a_front_box_paints_the_rooms_reacting_piece_over_the_bodies() {
        let dir = tempfile::tempdir().unwrap();
        let (model, _, _) = with_looks_and_counters(dir.path());
        // One cell of tile 0 in colour bank 2 at column 10, row 5.
        let rows: Vec<String> = (0..30)
            .map(|y| {
                let row: Vec<&str> = (0..32)
                    .map(|x| {
                        if (x, y) == (10, 5) {
                            "0x2000"
                        } else {
                            "0x1001"
                        }
                    })
                    .collect();
                format!("[{}]", row.join(", "))
            })
            .collect();
        std::fs::write(
            dir.path().join("stage.toml"),
            format!("rows = [{}]\n", rows.join(",\n")),
        )
        .unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        // The piece's box: 16 by 16 at (164, 72); the first front box,
        // columns 11 to 12 and rows 4 to 5, keeps its right 4 pixels.
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece left left.png 32 32\nstage_piece right right.png 32 32\n\
                    #+ room stage\n#+ room_cells trophy bank=2\n\
                    #+ room_react trophy 4 -8 left:2 right:3\n\
                    #+ room_front 11 4 12 5\n#+ room_front 0 0 1 1\n";
        let mut theme = art.theme(text).unwrap();
        assert!(
            theme.art.rules.skipped.is_empty(),
            "{:?}",
            theme.art.rules.skipped
        );
        let w = World {
            counters: vec![0; spec.counters.len()],
            frame: 2,
            ..Default::default()
        };
        let t = art.themed(&mut theme, &w, &[], &[]).unwrap();
        let pic = theme.rooms[0].pic;
        let u = gp_present::art::ART_SUB;
        let file = |d: &gp_present::art::ArtDraw| match d.src {
            gp_present::art::Src::Art(f) => theme.art.files[f as usize].clone(),
            s => panic!("{s:?}"),
        };
        // Under the bodies: the room, then the piece.
        assert_eq!(t.board_at, 2);
        assert_eq!(file(&t.frame.draws[1]), "right.png");
        // Over them: each front box's room, the first with the piece after
        // it, cut to the box.
        let over = &t.frame.draws[2..];
        let srcs: Vec<_> = over.iter().map(|d| d.src).collect();
        assert_eq!(srcs.len(), 3, "{srcs:?}");
        assert_eq!(over[0].src, gp_present::art::Src::Stage(pic));
        assert_eq!(over[0].clip, Some([176 * u, 64 * u, 32 * u, 32 * u]));
        assert_eq!(file(&over[1]), "right.png");
        assert_eq!(
            (over[1].x, over[1].y, over[1].w, over[1].h),
            (164 * u, 72 * u, 16 * u, 16 * u)
        );
        assert_eq!(over[1].clip, Some([176 * u, 72 * u, 4 * u, 16 * u]));
        assert_eq!(over[2].src, gp_present::art::Src::Stage(pic));
    }

    /// A `#+ under` piece is drawn once under each body of its entity, by
    /// the body's box, the piece its cycle has on the game's frame: over a
    /// screen the theme draws and under the board's picture, and where the
    /// screen is the board's, over that picture and under the theme's
    /// bodies. A `#+ on` line holds only on its screens.
    #[test]
    fn an_under_piece_is_drawn_between_the_screen_and_the_bodies() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        let pieces =
            "stage 2 0 0 0 0 0 0\nstage_piece d0 d0.png 48 16\nstage_piece d1 d1.png 40 12\n";
        let u = gp_present::art::ART_SUB;
        let seen = |theme: &BoardTheme, t: &Themed| -> Vec<(String, [i64; 4])> {
            t.frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(f) => {
                        Some((theme.art.files[f as usize].clone(), [d.x, d.y, d.w, d.h]))
                    }
                    _ => None,
                })
                .collect()
        };
        // The bodies' boxes are 32 square at (100, 100) and (300, 100).
        let d0 = |x: i64| {
            (
                "d0.png".to_owned(),
                [(x + 16 - 12) * u, 134 * u, 24 * u, 8 * u],
            )
        };
        let d1 = |x: i64| {
            (
                "d1.png".to_owned(),
                [(x + 16 - 10) * u, 134 * u, 20 * u, 6 * u],
            )
        };
        // A screen the theme draws: the screen, the pieces, then the
        // board's picture with the bodies.
        let text = format!(
            "gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n{pieces}#+ under player 0 2 d0:2 d1:1\n"
        );
        let mut theme = art.theme(&text).unwrap();
        assert!(theme.art.rules.skipped.is_empty());
        let mut files = Vec::new();
        for f in 0..4 {
            w.frame = f;
            let t = art
                .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
                .unwrap();
            assert_eq!(t.frame.draws[0].of, gp_present::art::Of::Level);
            assert_eq!(t.board_at, 3, "frame {f}");
            let s = seen(&theme, &t);
            let want = if f == 2 {
                [d1(100), d1(300)]
            } else {
                [d0(100), d0(300)]
            };
            assert_eq!(s[1..], want, "frame {f}");
            files.push(s[1].0.clone());
        }
        assert_eq!(files, ["d0.png", "d0.png", "d1.png", "d0.png"]);
        // The same frame from a theme loaded fresh: the same picture.
        w.frame = 2;
        let mut again = art.theme(&text).unwrap();
        let t = art
            .themed(&mut again, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert_eq!(seen(&again, &t)[1..], [d1(100), d1(300)]);
        // The board's own screen: its picture first, then the pieces, then
        // the body the theme draws.
        w.frame = 0;
        let text = format!(
            "gp-art 1\nscale 2\npic sprite-player-02 mug.png 40 40 -4 -4\n{pieces}#+ under player 0 2 d0:2 d1:1\n"
        );
        let mut theme = art.theme(&text).unwrap();
        let t = art
            .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
            .unwrap();
        assert_eq!(t.board_at, 0);
        let s = seen(&theme, &t);
        assert_eq!(s[..2], [d0(100), d0(300)]);
        assert_eq!(s[2].0, "mug.png");
        assert_eq!(s.len(), 3);
        // On another screen only: none here. On this one: both.
        for (screen, n) in [("stage9", 0), ("stage", 2)] {
            let text = format!(
                "gp-art 1\nscale 2\npic stage saloon.png 512 480 0 0\n{pieces}#+ on {screen} under player 0 2 d0:2 d1:1\n"
            );
            let mut theme = art.theme(&text).unwrap();
            let t = art
                .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
                .unwrap();
            assert_eq!(t.frame.draws.len(), 1 + n, "{screen}");
            assert_eq!(t.board_at, 1 + n, "{screen}");
        }
    }

    /// A room's `#+ room_scroll` piece is drawn after the room and before
    /// the board's picture, cut to the cell it was laid on, and slid by
    /// the game's frame number: the same frame, the same draw.
    #[test]
    fn a_scrolled_room_piece_slides_with_the_games_frames() {
        let dir = tempfile::tempdir().unwrap();
        let (model, _, _) = with_looks_and_counters(dir.path());
        // One cell of tile 0 in colour bank 2 at column 10, row 5.
        let rows: Vec<String> = (0..30)
            .map(|y| {
                let row: Vec<&str> = (0..32)
                    .map(|x| {
                        if (x, y) == (10, 5) {
                            "0x2000"
                        } else {
                            "0x1001"
                        }
                    })
                    .collect();
                format!("[{}]", row.join(", "))
            })
            .collect();
        std::fs::write(
            dir.path().join("stage.toml"),
            format!("rows = [{}]\n", rows.join(",\n")),
        )
        .unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece clouds clouds.png 64 32\n\
                    #+ room stage\n#+ room_cells sky bank=2\n\
                    #+ room_fill sky clouds\n#+ room_scroll clouds 3 2\n";
        let mut theme = art.theme(text).unwrap();
        assert!(
            theme.art.rules.skipped.is_empty(),
            "{:?}",
            theme.art.rules.skipped
        );
        let mut w = World {
            counters: vec![0; spec.counters.len()],
            ..Default::default()
        };
        // Stage pixels are 2 to a screen pixel, 8 parts each.
        let k = gp_present::art::ART_SUB / 2;
        let shown = |theme: &mut BoardTheme, w: &World| {
            let t = art.themed(theme, w, &[], &[]).unwrap();
            let at = t.board_at;
            let d: Vec<_> = t.frame.draws[1..at].to_vec();
            for d in &d {
                assert!(matches!(d.src, gp_present::art::Src::Art(_)), "{d:?}");
                assert_eq!((d.y, d.w, d.h), (160 * k, 64 * k, 32 * k));
                assert_eq!(d.clip, Some([320 * k, 160 * k, 32 * k, 32 * k]));
            }
            d.iter().map(|d| d.x).collect::<Vec<_>>()
        };
        // The cell (16 screen pixels square) is stage pixels 320 to 352,
        // where a tile of the layer starts.
        assert_eq!(shown(&mut theme, &w), [320 * k]);
        w.frame = 1;
        assert_eq!(shown(&mut theme, &w), [320 * k]);
        // One slide: the tile 3 to the right, and the copy a width to its
        // left fills the cell's first 3.
        w.frame = 2;
        assert_eq!(shown(&mut theme, &w), [(323 - 64) * k, 323 * k]);
        // 11 slides on the tile has left the cell: the copy alone.
        w.frame = 22;
        assert_eq!(shown(&mut theme, &w), [(353 - 64) * k]);
        let mut again = art.theme(text).unwrap();
        assert_eq!(shown(&mut again, &w), [(353 - 64) * k]);
    }

    #[test]
    fn a_model_with_no_board_art_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let model = Model::parse(
            &MODEL
                .replace("[entities.player.board_sprite]\nslot = \"sprites\"\npicture = { word = 1, byte = 1 }\nflags = { word = 1 }\n", "")
                .replace("[levels.main.present.board]\npalette = \"colors\"\ntiles = \"tiles\"\nscreen = \"stage\"\n", ""),
        )
        .unwrap();
        assert!(!names_board(&model));
        lift(dir.path());
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        assert!(BoardArt::load(&model, &spec, dir.path()).unwrap().is_none());
    }

    /// One colour bank numbering (row bank-from-the-character): a sprite
    /// whose flags' low bits are 3 is bank 3 in its banked name, whatever
    /// its other bits, the bank `names.toml`'s flags show; the board draws
    /// that bank with the bits inverted.
    #[test]
    fn a_sprites_colour_bank_is_its_flags_low_bits() {
        assert_eq!([0x03, 0x02, 0x13, 0x30, 0x09].map(bank_of), [3, 2, 3, 0, 1]);
        assert_eq!(banked_sprite_name("guest", 0x1e, 0x13), "sprite-guest-1e@3");
        assert_eq!(banked_name("guest", 0x1e, 3), "sprite-guest-1e@3");
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let names: Vec<String> = art.names().into_iter().map(|(n, _)| n).collect();
        for b in 0..4 {
            assert!(names.contains(&format!("sprite-player-01@{b}")), "bank {b}");
        }
        assert!(!names.iter().any(|n| n.ends_with("@4")));
    }

    /// A themed frame says, by sprite drawn, which the board still draws:
    /// a body with two sprites whose theme names one keeps the other the
    /// board's; a body whose one sprite the theme names keeps none; one it
    /// names nothing of keeps all. Played in turn (`themed_lagged`) the
    /// sprites are a frame late, as the page draws them (row
    /// theme-coverage-over-clips).
    #[test]
    fn a_themed_frame_says_which_sprites_the_board_still_draws() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\n\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\nflags = { number = 3 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::default();
        w.bodies.push(gp_sim::world::Body {
            x: gp_sim::Fx::from_int(53),
            y: gp_sim::Fx::from_int(191),
            alive: true,
            // Its own sprite picture 2, its other sprite picture 1.
            ext: [0, 0x0203, 1, 0],
            ..Default::default()
        });
        let kept = |pics: &str, w: &World| {
            let mut theme = art.theme(&format!("gp-art 1\nscale 2\n{pics}")).unwrap();
            let t = art.themed(&mut theme, w, &[true], &[u32::MAX]).unwrap();
            assert_eq!(t.kept.len(), t.picture.drawn.len());
            t.picture
                .drawn
                .iter()
                .zip(&t.kept)
                .map(|(d, k)| (d.code, *k))
                .collect::<Vec<_>>()
        };
        let other = "pic sprite-player-01 mug.png 32 32 0 0\n";
        let own = "pic sprite-player-02 body.png 32 32 0 0\n";
        assert_eq!(
            kept(other, &w),
            [(2, true), (1, false)],
            "only the named one is the theme's"
        );
        let mut alone = w.clone();
        alone.bodies[0].ext[2] = 0;
        assert_eq!(
            kept(own, &alone),
            [(2, false)],
            "its one sprite is the theme's"
        );
        assert_eq!(kept(other, &alone), [(2, true)], "nothing of it is named");

        // Played in turn: the second frame's sprite stands where the body
        // stood on the first.
        let present = art.present();
        let mut theme = art.theme(&format!("gp-art 1\nscale 2\n{own}")).unwrap();
        let mut lag = SpriteLag::default();
        alone.frame = 1;
        let first = art
            .themed_lagged(&mut theme, &mut lag, &present, &spec, &alone, &[true])
            .unwrap();
        let mut next = alone.clone();
        next.frame = 2;
        next.bodies[0].x = gp_sim::Fx::from_int(80);
        let second = art
            .themed_lagged(&mut theme, &mut lag, &present, &spec, &next, &[true])
            .unwrap();
        assert_eq!(second.picture.drawn[0].rect, first.picture.drawn[0].rect);
        assert_ne!(
            art.draw(&next, &[true], &[u32::MAX]).unwrap().drawn[0].rect,
            first.picture.drawn[0].rect
        );
        assert_eq!(second.kept, [false]);
    }

    /// A body showing sprite 1 (its left half a mask, its right half
    /// see-through) over one showing sprite 2 (solid), both themed: with
    /// `#+ show_through sprite-player-02 under sprite-player-01`, the
    /// theme's 2 is drawn again after the theme's 1, cut to the half of
    /// the box where the board shows 2 through 1, the right half, or the
    /// left with 1 mirrored; never where the mask is, nor when 2 is drawn
    /// over 1, nor without the rule (row
    /// bonus-can-top-hidden-behind-the-bartender).
    #[test]
    fn a_lower_sprite_shows_through_where_the_boards_upper_one_is_see_through() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        // Both at (53, 191), drawn at (100, 100): 2 first, 1 over it.
        w.bodies[1].x = w.bodies[0].x;
        w.bodies[1].ext[1] = 0x0103;
        let pics =
            "pic sprite-player-02 can.png 32 32 0 0\npic sprite-player-01 man.png 32 32 0 0\n";
        let rule = "#+ show_through sprite-player-02 under sprite-player-01\n";
        let drawn = |w: &World, rules: &str, rank: &[u32]| -> Vec<(String, Option<[i64; 4]>)> {
            let mut theme = art.theme(&format!("gp-art 1\n{pics}{rules}")).unwrap();
            let t = art.themed(&mut theme, w, &[true, true], rank).unwrap();
            t.frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(k) => {
                        Some((theme.art.files[k as usize].clone(), d.clip))
                    }
                    _ => None,
                })
                .collect()
        };
        let u = gp_present::art::ART_SUB;
        let s = |f: &str| f.to_owned();
        let right = Some([116 * u, 100 * u, 16 * u, 32 * u]);
        assert_eq!(
            drawn(&w, rule, &[u32::MAX; 2]),
            [
                (s("can.png"), None),
                (s("man.png"), None),
                (s("can.png"), right)
            ],
            "the can again, over the man, where the board's man is see-through"
        );
        assert_eq!(
            drawn(&w, "", &[u32::MAX; 2]),
            [(s("can.png"), None), (s("man.png"), None)],
            "without the rule, as before"
        );
        // The man first (entry 0), the can over him: nothing to show.
        assert_eq!(
            drawn(&w, rule, &[1, 0]),
            [(s("man.png"), None), (s("can.png"), None)],
            "a lower sprite drawn over the upper one isn't drawn again"
        );
        // The man mirrored: his see-through half is the left.
        let mut flipped = w.clone();
        flipped.bodies[1].ext[1] = 0x0113;
        let left = Some([100 * u, 100 * u, 16 * u, 32 * u]);
        assert_eq!(
            drawn(&flipped, rule, &[u32::MAX; 2]),
            [
                (s("can.png"), None),
                (s("man.png"), None),
                (s("can.png"), left)
            ],
        );
    }

    /// `#+ mask_sprite sprite-player-01`: sprite 1's left half is mask
    /// pixels. Where the board draws it over a themed body of an earlier
    /// entry, the theme's room is drawn again after that body, cut to the
    /// mask's pixels (the left half, or the right with the sprite
    /// mirrored), and before a themed body of a later entry, which the
    /// board shows over the mask. With the mask under every themed body,
    /// on a frame without it, or without the rule, nothing is drawn again
    /// (a theme's front boxes at a doorway had cut the guests standing in
    /// it on every frame).
    #[test]
    fn a_mask_sprite_hides_the_bodies_of_earlier_entries_behind_the_room() {
        use gp_present::art::Src;
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        // All three at (53, 191), drawn at (100, 100): the can (2), the
        // mask (1) and the lamp (3).
        w.bodies[1].x = w.bodies[0].x;
        w.bodies[1].ext[1] = 0x0103;
        let mut lamp = w.bodies[0];
        lamp.ext[1] = 0x0303;
        w.bodies.push(lamp);
        let room = "scale 2\nstage 2 0 0 0 0 0 0\n\
                    stage_piece brick brick.png 64 64\n\
                    #+ room stage\n#+ room_cells back bank=1\n#+ room_fill back brick\n\
                    pic sprite-player-02 can.png 32 32 0 0\npic sprite-player-03 lamp.png 32 32 0 0\n";
        let rule = "#+ mask_sprite sprite-player-01\n";
        let shown = |w: &World, rules: &str, rank: &[u32], shown: &[bool]| {
            let mut theme = art.theme(&format!("gp-art 1\n{room}{rules}")).unwrap();
            assert!(
                theme.art.rules.skipped.is_empty(),
                "{:?}",
                theme.art.rules.skipped
            );
            let t = art.themed(&mut theme, w, shown, rank).unwrap();
            t.frame
                .draws
                .iter()
                .map(|d| match d.src {
                    Src::Art(k) => (theme.art.files[k as usize].clone(), d.clip),
                    Src::Stage(_) => ("room".to_owned(), d.clip),
                    s => (format!("{s:?}"), d.clip),
                })
                .collect::<Vec<_>>()
        };
        let drawn = |w: &World, rules: &str, rank: &[u32]| shown(w, rules, rank, &[true; 3]);
        let u = gp_present::art::ART_SUB;
        let s = |f: &str| f.to_owned();
        let left = Some([100 * u, 100 * u, 16 * u, 32 * u]);
        // Entries: the can 0, the mask 1, the lamp 2.
        let order = [0, 1, 2];
        assert_eq!(
            drawn(&w, rule, &order),
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("room"), left),
                (s("lamp.png"), None)
            ],
            "the room over the can where the mask is, the lamp over both"
        );
        assert_eq!(
            drawn(&w, "", &order),
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None)
            ],
            "without the rule, as before"
        );
        // The mask first, under the can and the lamp: nothing hidden.
        assert_eq!(
            drawn(&w, rule, &[1, 0, 2]),
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None)
            ],
        );
        // The mask last, over both; mirrored, its mask is the right half.
        let mut flipped = w.clone();
        flipped.bodies[1].ext[1] = 0x0113;
        let right = Some([116 * u, 100 * u, 16 * u, 32 * u]);
        assert_eq!(
            drawn(&flipped, rule, &[0, 2, 1]),
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None),
                (s("room"), right)
            ],
        );
        // No mask drawn on this frame: the can and the lamp whole.
        assert_eq!(
            shown(&w, rule, &order, &[true, false, true]),
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None)
            ],
        );
        // With `edge=art`: the whole room only more than a game pixel in
        // from the mask's edge, and within a game pixel of it either side
        // the room's top piece (the brick) alone, cut to that ring.
        let edged = drawn(&w, "#+ mask_sprite sprite-player-01 edge=art\n", &order);
        assert_eq!(edged[..2], [(s("room"), None), (s("can.png"), None)]);
        assert_eq!(
            edged[2],
            (s("room"), Some([101 * u, 101 * u, 14 * u, 30 * u]))
        );
        assert_eq!(edged.last(), Some(&(s("lamp.png"), None)));
        let ring = &edged[3..edged.len() - 1];
        assert!(!ring.is_empty());
        for (f, clip) in ring {
            let [x, y, cw, ch] = clip.expect("cut to the ring");
            assert_eq!(f, "brick.png");
            assert!(x >= 99 * u && y >= 99 * u, "{clip:?}");
            assert!(x + cw <= 117 * u && y + ch <= 133 * u, "{clip:?}");
        }
    }

    /// GitHub issue 306: a mask holds on a screen drawn by place. With a
    /// view, a room laid by cells is drawn again over the can where the
    /// mask is, as with no view. On a screen of placed pieces, the pieces
    /// are the room drawn again.
    #[test]
    fn a_mask_sprite_holds_on_a_screen_drawn_by_place() {
        use gp_present::art::Src;
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies[1].x = w.bodies[0].x;
        w.bodies[1].ext[1] = 0x0103;
        let mut lamp = w.bodies[0];
        lamp.ext[1] = 0x0303;
        w.bodies.push(lamp);
        let pics =
            "pic sprite-player-02 can.png 32 32 0 0\npic sprite-player-03 lamp.png 32 32 0 0\n";
        let rule = "#+ mask_sprite sprite-player-01\n";
        let drawn = |rules: &str| {
            let mut theme = art
                .theme(&format!("gp-art 1\n{rules}{pics}{rule}"))
                .unwrap();
            assert!(
                theme.art.rules.skipped.is_empty(),
                "{:?}",
                theme.art.rules.skipped
            );
            let t = art.themed(&mut theme, &w, &[true; 3], &[0, 1, 2]).unwrap();
            t.frame
                .draws
                .iter()
                .map(|d| match d.src {
                    Src::Art(k) => (theme.art.files[k as usize].clone(), d.clip),
                    Src::Stage(_) => ("room".to_owned(), d.clip),
                    s => (format!("{s:?}"), d.clip),
                })
                .collect::<Vec<_>>()
        };
        let u = gp_present::art::ART_SUB;
        let s = |f: &str| f.to_owned();
        let left = Some([100 * u, 100 * u, 16 * u, 32 * u]);
        let cells = "scale 2\nstage 2 0 0 0 0 0 0\nstage_piece brick brick.png 64 64\n\
                     #+ room stage\n#+ room_cells back bank=1\n#+ room_fill back brick\n";
        let want = [
            (s("room"), None),
            (s("can.png"), None),
            (s("room"), left),
            (s("lamp.png"), None),
        ];
        assert_eq!(drawn(cells), want, "no view");
        assert_eq!(drawn(&format!("{cells}#+ view flat\n")), want, "a view");
        let placed = "scale 2\n#+ view flat\n#+ piece stage wall wall.png 256 240 0 0 - 0 under\n";
        assert_eq!(
            drawn(placed),
            [
                (s("wall.png"), None),
                (s("can.png"), None),
                (s("wall.png"), left),
                (s("lamp.png"), None),
            ],
            "the placed piece over the can where the mask is"
        );
    }

    /// GitHub issue 307: a version 1 `#+ room_front` box and the same box
    /// said as cells that stand at a place paint the same. The box's cells
    /// stand on the view's front lane, nearer than any body, over the
    /// bodies at their place, with the bodies with no place behind them
    /// (`unplaced`). The can has a place; the lamp has none.
    #[test]
    fn a_front_box_said_as_cells_at_a_place_paints_the_same() {
        use gp_present::art::Src;
        let dir = tempfile::tempdir().unwrap();
        let (_, art, w) = two_bodies(dir.path());
        let room = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\nstage_piece brick brick.png 64 64\n\
                    #+ room stage\n#+ room_cells back bank=1\n";
        let pics =
            "pic sprite-player-02 can.png 32 32 0 0\npic sprite-player-03 lamp.png 32 32 0 0\n";
        let view = "#+ view flat\n#+ lane 0 0 0 1 0 0 1 more\n#+ place sprite-player-02 0 x 0\n";
        let themed = |text: &str| {
            let mut theme = art.theme(text).unwrap();
            assert!(
                theme.art.rules.skipped.is_empty(),
                "{:?}",
                theme.art.rules.skipped
            );
            let t = art.themed(&mut theme, &w, &[true; 2], &[0, 1]).unwrap();
            let named = t
                .frame
                .draws
                .iter()
                .map(|d| match d.src {
                    Src::Art(k) => (theme.art.files[k as usize].clone(), d.clip),
                    Src::Stage(_) => ("room".to_owned(), d.clip),
                    s => (format!("{s:?}"), d.clip),
                })
                .collect::<Vec<_>>();
            (t.frame.draws, t.picture.pens, named)
        };
        let front = themed(&format!(
            "{room}#+ room_fill back brick\n#+ room_front 0 20 31 29\n{pics}"
        ));
        let stand = |place: &str, with_view: bool| {
            themed(&format!(
                "{room}#+ room_cells front col=0-31 row=20-29\n#+ room_fill back brick\n\
                 #+ room_place front {place}\n{pics}{}",
                if with_view { view } else { "" }
            ))
        };
        let u = gp_present::art::ART_SUB;
        let s = |f: &str| f.to_owned();
        let boxed = Some([0, 320 * u, 512 * u, 160 * u]);
        assert_eq!(
            front.2,
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None),
                (s("room"), boxed),
            ]
        );
        // The same draws, and the same board's picture under them.
        let same = stand("0 9999 over unplaced", true);
        assert_eq!(same.0, front.0);
        assert_eq!(same.1, front.1);
        // With no `unplaced`, the lamp with no place is drawn after it.
        assert_eq!(
            stand("0 9999 over", true).2,
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("room"), boxed),
                (s("lamp.png"), None),
            ]
        );
        // Behind the can's place, the can is drawn over it.
        assert_eq!(
            stand("0 10 over unplaced", true).2,
            [
                (s("room"), None),
                (s("lamp.png"), None),
                (s("room"), boxed),
                (s("can.png"), None),
            ]
        );
        // On a screen not drawn by place, the line draws nothing.
        assert_eq!(
            stand("0 9999 over unplaced", false).2,
            [
                (s("room"), None),
                (s("can.png"), None),
                (s("lamp.png"), None),
            ]
        );
    }

    /// Two bodies each drawing their own sprite (2 or 3) beside a sprite
    /// they share (1): with `pic sprite-player-02` and `#+ with
    /// sprite-player-02 pic sprite-player-01`, the body showing 2 is all
    /// the theme's, both its pictures, and the body showing 3 all the
    /// board's, its 1 and 3, so neither is drawn in part (what `gp theme
    /// look coverage` reads from `kept`). A plain `pic sprite-player-01`
    /// gives both bodies the theme's 1 (row
    /// pic-for-a-shared-part-by-its-figure).
    /// A mug's half the board draws as a body of its own (a part entity's
    /// 24) beside a drinker is part of that drinker's figure, the nearest
    /// body touching it, so its `#+ with` rule holds by the drinker: one
    /// beside the rider (1f), another beside the server (41, his legs 0f a
    /// sprite of the same body); one far from everyone, and a body whose
    /// picture no with rule names, stay figures of their own (row
    /// drinkers-share-the-mug-half-picture).
    #[test]
    fn a_part_body_beside_a_figure_takes_its_with_rule() {
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let names_of = vec![
            names(&["sprite-guest-1f@3"]),
            names(&["sprite-part-24"]),
            names(&["sprite-server-41", "sprite-part-0f"]),
            names(&["sprite-part-24"]),
            names(&["sprite-part-24"]),
            names(&["sprite-lamp-05"]),
        ];
        let boxes = vec![
            vec![[40, 100]],
            vec![[72, 100]],
            vec![[150, 60], [150, 92]],
            vec![[182, 58]],
            vec![[300, 200]],
            vec![[104, 104]],
        ];
        let held = |n: &str| n == "sprite-part-24";
        assert_eq!(
            part_figures(&names_of, &boxes, &held),
            [0, 0, 2, 2, 4, 5],
            "each half is its nearest drinker's, not the lamp's a little further; the lamp is its own"
        );
        assert_eq!(
            part_figures(&names_of, &boxes, &|_| false),
            [0, 1, 2, 3, 4, 5],
            "with no with rule every body is its own figure"
        );
    }

    /// A part goes with the touching figure its own `#+ with` rule names,
    /// though another body passes nearer to it (GitHub issue 262): a
    /// made-up hero's legs (picture 1, drawn by `#+ with` his torso,
    /// picture 2) under his torso, and a falling pot (picture 3) passing
    /// nearer the legs than the torso is. The legs keep the with rule's
    /// picture on every frame the torso touches them, the same drawn alone
    /// or in a row; once the torso no longer touches them, the pot's figure
    /// has them and their plain picture is drawn. By nearness alone (no
    /// rule asked) the pot took them, which is what the theme showed.
    #[test]
    fn a_part_goes_with_the_figure_its_with_rule_names_though_another_is_nearer() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = "gp-art 1\nscale 2\n\
            pic sprite-player-02 torso.png 32 32 0 0\n\
            pic sprite-player-03 pot.png 32 32 0 0\n\
            pic sprite-player-01 legs-plain.png 32 32 0 0\n\
            #+ with sprite-player-02 pic sprite-player-01 legs.png 32 32 0 0\n";
        // Board pixels: x = 2 * X - 6, y = 100 - 2 * (Y - 191).
        let body = |x: i64, y: i64, code: i64| gp_sim::world::Body {
            x: gp_sim::Fx::from_int(x),
            y: gp_sim::Fx::from_int(y),
            alive: true,
            ext: [0, code << 8 | 0x03, 0, 0],
            ..Default::default()
        };
        // The torso at (100, 100), the legs 16 below; the pot far off,
        // then 14 and 16 below the legs (nearer them than the torso), then
        // with the torso gone far off.
        let frames = [
            vec![body(53, 191, 2), body(53, 183, 1), body(120, 191, 3)],
            vec![body(53, 191, 2), body(53, 183, 1), body(53, 176, 3)],
            vec![body(53, 191, 2), body(53, 183, 1), body(53, 175, 3)],
            vec![body(140, 191, 2), body(53, 183, 1), body(53, 174, 3)],
        ];
        let legs = |theme: &mut BoardTheme, bodies: &[gp_sim::world::Body], frame: u64| {
            let w = World {
                bodies: bodies.to_vec(),
                frame,
                ..World::default()
            };
            let t = art.themed(theme, &w, &[true; 3], &[u32::MAX; 3]).unwrap();
            t.frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(k) => Some(theme.art.files[k as usize].clone()),
                    _ => None,
                })
                .filter(|f| f.starts_with("legs"))
                .collect::<Vec<_>>()
        };
        let mut theme = art.theme(rules).unwrap();
        let seen: Vec<Vec<String>> = frames
            .iter()
            .enumerate()
            .map(|(i, b)| legs(&mut theme, b, 10 + i as u64))
            .collect();
        assert_eq!(
            seen,
            [["legs.png"], ["legs.png"], ["legs.png"], ["legs-plain.png"]],
            "the legs are the torso's while it touches them"
        );
        let mut fresh = art.theme(rules).unwrap();
        assert_eq!(
            legs(&mut fresh, &frames[2], 40),
            ["legs.png"],
            "drawn alone, the same"
        );
        // By nearness alone the pot (body 2) has them.
        let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let names_of = vec![
            names(&["sprite-player-02"]),
            names(&["sprite-player-01"]),
            names(&["sprite-player-03"]),
        ];
        let boxes = vec![vec![[100, 100]], vec![[100, 116]], vec![[100, 130]]];
        let held = |n: &str| n == "sprite-player-01";
        assert_eq!(part_figures(&names_of, &boxes, &held), [0, 2, 2]);
        let theme = art.theme(rules).unwrap();
        let named = with_names(&theme.art.rules);
        let fits =
            |b: usize, o: usize| named[names_of[b][0].as_str()].contains(names_of[o][0].as_str());
        assert_eq!(part_figures_by(&names_of, &boxes, &held, &fits), [0, 0, 2]);
    }

    /// GitHub issue 261: a figure whose every sprite is held by `#+ with`
    /// (a made-up hero's torso held to his legs and the legs to the torso,
    /// as a fit writes them for a cell whose pictures other cells own) is
    /// one figure: both with rules hold, with a pot falling nearer the legs
    /// and with none, and the plain pictures draw each part apart.
    #[test]
    fn parts_held_to_each_other_are_one_figure() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = "gp-art 1\nscale 2\n\
            pic sprite-player-02 torso-plain.png 32 32 0 0\n\
            pic sprite-player-03 pot.png 32 32 0 0\n\
            pic sprite-player-01 legs-plain.png 32 32 0 0\n\
            #+ with sprite-player-01 pic sprite-player-02 torso.png 32 32 0 0\n\
            #+ with sprite-player-02 pic sprite-player-01 legs.png 32 32 0 0\n";
        let body = |x: i64, y: i64, code: i64| gp_sim::world::Body {
            x: gp_sim::Fx::from_int(x),
            y: gp_sim::Fx::from_int(y),
            alive: true,
            ext: [0, code << 8 | 0x03, 0, 0],
            ..Default::default()
        };
        let files = |bodies: Vec<gp_sim::world::Body>| {
            let n = bodies.len();
            let w = World {
                bodies,
                ..World::default()
            };
            let mut theme = art.theme(rules).unwrap();
            let t = art
                .themed(&mut theme, &w, &vec![true; n], &vec![u32::MAX; n])
                .unwrap();
            let mut v: Vec<String> = t
                .frame
                .draws
                .iter()
                .filter_map(|d| match d.src {
                    gp_present::art::Src::Art(k) => Some(theme.art.files[k as usize].clone()),
                    _ => None,
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            files(vec![body(53, 191, 2), body(53, 183, 1)]),
            ["legs.png", "torso.png"]
        );
        assert_eq!(
            files(vec![body(53, 191, 2), body(53, 183, 1), body(53, 176, 3)]),
            ["legs.png", "pot.png", "torso.png"],
            "a pot nearer the legs takes neither"
        );
        assert_eq!(
            files(vec![body(53, 191, 2), body(140, 183, 1)]),
            ["legs-plain.png", "torso-plain.png"],
            "apart, each is its own"
        );
    }

    #[test]
    fn a_shared_part_is_the_themes_only_in_the_figures_its_with_line_names() {
        let dir = tempfile::tempdir().unwrap();
        lift(dir.path());
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            "flags = { word = 1 }\n\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\nflags = { number = 3 }\n",
        );
        let model = Model::parse(&text).unwrap();
        let lifted = gp_interp::Lifted::read_dir(dir.path(), &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir.path()).unwrap().unwrap();
        let mut w = World::default();
        for (x, own) in [(53, 0x0203), (150, 0x0303)] {
            w.bodies.push(gp_sim::world::Body {
                x: gp_sim::Fx::from_int(x),
                y: gp_sim::Fx::from_int(191),
                alive: true,
                // Its own sprite picture 2 or 3, its other sprite 1.
                ext: [0, own, 1, 0],
                ..Default::default()
            });
        }
        let kept = |rules: &str| {
            let mut theme = art.theme(&format!("gp-art 1\nscale 2\n{rules}")).unwrap();
            let t = art
                .themed(&mut theme, &w, &[true, true], &[u32::MAX; 2])
                .unwrap();
            let arts = t
                .frame
                .draws
                .iter()
                .filter(|d| matches!(d.src, gp_present::art::Src::Art(_)))
                .count();
            let mut v: Vec<(usize, u16, bool)> = t
                .picture
                .drawn
                .iter()
                .zip(&t.kept)
                .map(|(d, k)| (d.body, d.code, *k))
                .collect();
            v.sort_unstable();
            (v, arts)
        };
        let own = "pic sprite-player-02 a.png 32 32 0 0\n";
        assert_eq!(
            kept(&format!(
                "{own}#+ with sprite-player-02 pic sprite-player-01 h.png 32 32 0 0\n"
            )),
            (
                vec![(0, 1, false), (0, 2, false), (1, 1, true), (1, 3, true)],
                2
            ),
            "the shared part is the theme's only beside 2"
        );
        assert_eq!(
            kept(&format!("{own}pic sprite-player-01 h.png 32 32 0 0\n")),
            (
                vec![(0, 1, false), (0, 2, false), (1, 1, false), (1, 3, true)],
                3
            ),
            "a plain line gives every body the theme's 1"
        );
    }

    /// A made-up drinker: his bands (picture 3, one sprite a band, each 2
    /// pixels above the one before from his own height), then the guest
    /// (picture 2), then his glass (picture 1), in that order of entries,
    /// as the board lists a drink. The guest stands at (53, 191), drawn at
    /// (100, 100); facing right his bands stand 12 right of him and his
    /// glass 32, facing left 22 and 32 left. `heights` are the bands' steps
    /// up from his own height (one band each). No game's pictures.
    fn drinker(left: bool, heights: &[i64], glass: bool) -> Vec<gp_sim::world::Body> {
        let body = |x: i64, y: i64, code: i64| gp_sim::world::Body {
            x: gp_sim::Fx::from_int(x),
            y: gp_sim::Fx::from_int(y),
            alive: true,
            ext: [0, code << 8 | if left { 0x13 } else { 0x03 }, 0, 0],
            ..Default::default()
        };
        // Board pixels are 2 to a world unit across and up.
        let (band_x, glass_x) = if left {
            (53 - 11, 53 - 16)
        } else {
            (53 + 6, 53 + 16)
        };
        let mut v: Vec<_> = heights.iter().map(|h| body(band_x, 191 + h, 3)).collect();
        v.push(body(53, 191, 2));
        if glass {
            v.push(body(glass_x, 191, 1));
        }
        v
    }

    /// The drinker's rules: his own picture, the bands' and the glass's
    /// pictures, then (with `sprites`) the guest as a sprite that holds a
    /// mug while it finds his glass, the mug holding a beer whose frame is
    /// the count of his bands.
    const DRINKER: &str = "gp-art 1\nscale 2\n\
        pic sprite-player-02 guest.png 32 32 0 0\n\
        pic sprite-player-03 band.png 32 32 0 0\n\
        pic sprite-player-01 glass.png 32 32 0 0\n";
    const SPRITES: &str = "#+ sprite beer\n\
        #+ sprite_frame beer 1 beer-1.png 48 32 0 0\n\
        #+ sprite_frame beer 2 beer-2.png 48 32 0 0\n\
        #+ sprite_frame beer 3 beer-3.png 48 32 0 0\n\
        #+ sprite mug\n\
        #+ sprite_frame mug 1 mug.png 48 32 -32 0\n\
        #+ sprite guest\n\
        #+ sprite_anchor guest sprite-player-02\n\
        #+ sprite_input guest glass claim sprite-player-01 at 32 0..0 left -32\n\
        #+ sprite_input guest bands count sprite-player-03 at 12 -16..0 left -22\n\
        #+ sprite_slot guest mug mug at 32 0 on glass\n\
        #+ sprite_slot guest/mug beer beer under at -32 0 frame bands\n";

    /// An art file drawn at (x, y) in board pixels, turned or not.
    type ArtAt = (String, i64, i64, bool);

    /// A frame of `bodies` in `rules`: the theme's art draws as (file, x,
    /// y, turned) in board pixels, and by sprite of the board's picture
    /// whether the board still draws it.
    fn drawn_art(
        art: &BoardArt,
        rules: &str,
        bodies: &[gp_sim::world::Body],
    ) -> (Vec<ArtAt>, Vec<bool>, Picture) {
        let w = World {
            bodies: bodies.to_vec(),
            ..World::default()
        };
        let n = bodies.len();
        let mut theme = art.theme(rules).unwrap();
        assert!(
            theme.art.rules.skipped.is_empty(),
            "{:?}",
            theme.art.rules.skipped
        );
        let t = art
            .themed(&mut theme, &w, &vec![true; n], &vec![u32::MAX; n])
            .unwrap();
        let u = gp_present::art::ART_SUB;
        let draws = t
            .frame
            .draws
            .iter()
            .filter_map(|d| match d.src {
                gp_present::art::Src::Art(k) => Some((
                    theme.art.files[k as usize].clone(),
                    d.x / u,
                    d.y / u,
                    d.flip_x,
                )),
                _ => None,
            })
            .collect();
        (draws, t.kept, t.picture)
    }

    /// A guest drawn as a sprite (issue 169): a mug in his hand while the
    /// board draws his glass beside him, and in the mug, under it, a beer
    /// whose frame is the count of his drink's bands, 1 to 3 (two bands at
    /// one height count once). The board's bands and glass are claimed:
    /// neither the theme's own `pic` lines nor the board draws them, so
    /// the board's picture has none of the drink's sprites, and a band
    /// that isn't his stays. Without the sprite lines the same frame draws
    /// each band and the glass by its own picture, as before.
    #[test]
    fn a_guests_band_count_picks_the_frame_of_the_beer_in_his_mug() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = format!("{DRINKER}{SPRITES}");
        let s = |f: &str| f.to_owned();
        for (heights, beer) in [
            (&[0][..], "beer-1.png"),
            (&[0, 1][..], "beer-2.png"),
            (&[0, 1, 2][..], "beer-3.png"),
            (&[0, 0, 1][..], "beer-2.png"),
        ] {
            let (draws, kept, picture) = drawn_art(&art, &rules, &drinker(false, heights, true));
            assert_eq!(
                draws,
                [
                    (s("guest.png"), 100, 100, false),
                    (s(beer), 100, 100, false),
                    (s("mug.png"), 100, 100, false),
                ],
                "{heights:?}"
            );
            assert!(kept.iter().all(|k| !k), "{heights:?}: {kept:?}");
            assert!(
                picture.pens.iter().all(|p| p & video::SPRITE_BIT == 0),
                "the board draws none of the drink's sprites"
            );
        }
        // The bands and glass as the board draws them, without the lines.
        let (draws, _, _) = drawn_art(&art, DRINKER, &drinker(false, &[0, 1], true));
        assert_eq!(
            draws,
            [
                (s("band.png"), 112, 100, false),
                (s("band.png"), 112, 98, false),
                (s("guest.png"), 100, 100, false),
                (s("glass.png"), 132, 100, false),
            ]
        );
        // Another guest's band, 40 to his right, is not his: it stays.
        let mut far = drinker(false, &[0], true);
        let mut other = far[0];
        other.x = gp_sim::Fx::from_int(53 + 26);
        far.insert(0, other);
        let (draws, kept, _) = drawn_art(&art, &rules, &far);
        assert_eq!(draws[0], (s("band.png"), 152, 100, false));
        assert_eq!(draws[2], (s("beer-1.png"), 100, 100, false));
        assert_eq!(draws.len(), 4, "{draws:?}");
        assert_eq!(kept, [false; 4], "the far band is the theme's band.png");
    }

    /// The same guest facing left (his sprites mirrored, flags 0x10): his
    /// bands 22 left of him and his glass 32, found by the inputs' `left`
    /// offsets, and the mug and its beer mirrored with him about his own
    /// picture, 16 left of it, where the turned `also` pictures stand.
    #[test]
    fn a_guest_facing_left_finds_his_drink_by_its_left_offsets_and_turns_his_parts() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = format!("{DRINKER}{SPRITES}");
        let bodies = drinker(true, &[0, 1, 2], true);
        let w = World {
            bodies: bodies.clone(),
            ..World::default()
        };
        let rects: Vec<[i64; 4]> = art
            .draw(&w, &[true; 5], &[u32::MAX; 5])
            .unwrap()
            .drawn
            .iter()
            .map(|d| d.rect)
            .collect();
        assert_eq!(rects[0][0], 78, "his bands 22 left of him");
        assert_eq!(rects[4][0], 68, "his glass 32 left of him");
        let (draws, kept, _) = drawn_art(&art, &rules, &bodies);
        let s = |f: &str| f.to_owned();
        assert_eq!(
            draws,
            [
                (s("guest.png"), 100, 100, true),
                (s("beer-3.png"), 84, 100, true),
                (s("mug.png"), 84, 100, true),
            ]
        );
        assert!(kept.iter().all(|k| !k), "{kept:?}");
        // Facing right, the offsets to his left find nothing.
        let mut wrong = drinker(true, &[0], true);
        for b in &mut wrong {
            b.ext[1] &= !0x10;
        }
        let (draws, _, _) = drawn_art(&art, &rules, &wrong);
        assert_eq!(
            draws,
            [
                (s("band.png"), 78, 100, false),
                (s("guest.png"), 100, 100, false),
                (s("glass.png"), 68, 100, false),
            ]
        );
    }

    /// A frame's left picture: facing left the beer's frame 3 is drawn
    /// from `beer-3-left.png`, unmirrored, where the mirrored `beer-3.png`
    /// was (its own offset moving it, here a pixel left); frames without one
    /// are mirrored as before, and facing right the left picture is unused.
    #[test]
    fn a_sprites_left_frame_is_drawn_as_it_is_where_the_mirrored_frame_would_be() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = format!(
            "{DRINKER}{SPRITES}#+ sprite_frame beer 3 left beer-3-left.png 48 32 1 0\n\
             #+ sprite_frame mug 1 left mug-left.png 48 32 -32 0\n"
        );
        let s = |f: &str| f.to_owned();
        let (draws, _, _) = drawn_art(&art, &rules, &drinker(true, &[0, 1, 2], true));
        assert_eq!(
            draws,
            [
                (s("guest.png"), 100, 100, true),
                (s("beer-3-left.png"), 83, 100, false),
                (s("mug-left.png"), 84, 100, false),
            ]
        );
        let (draws, _, _) = drawn_art(&art, &rules, &drinker(true, &[0, 1], true));
        assert_eq!(
            draws,
            [
                (s("guest.png"), 100, 100, true),
                (s("beer-2.png"), 84, 100, true),
                (s("mug-left.png"), 84, 100, false),
            ],
            "frame 2 has no left picture"
        );
        let (draws, _, _) = drawn_art(&art, &rules, &drinker(false, &[0, 1, 2], true));
        assert_eq!(
            draws,
            [
                (s("guest.png"), 100, 100, false),
                (s("beer-3.png"), 100, 100, false),
                (s("mug.png"), 100, 100, false),
            ],
            "facing right"
        );
    }

    /// A part is off while its input is: with no glass beside him the mug
    /// (and the beer in it) is not drawn, and his bands are still claimed;
    /// with his glass and no band the mug is drawn and the beer's frame 0
    /// draws nothing.
    #[test]
    fn a_sprites_part_is_off_while_its_input_is() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let rules = format!("{DRINKER}{SPRITES}");
        let s = |f: &str| f.to_owned();
        let (draws, kept, _) = drawn_art(&art, &rules, &drinker(false, &[0, 1], false));
        assert_eq!(draws, [(s("guest.png"), 100, 100, false)]);
        assert_eq!(kept, [false, false, false]);
        let (draws, _, _) = drawn_art(&art, &rules, &drinker(false, &[], true));
        assert_eq!(
            draws,
            [
                (s("guest.png"), 100, 100, false),
                (s("mug.png"), 100, 100, false)
            ]
        );
    }

    /// Two sprites over one another: at one depth the board's order holds
    /// (the later entry over the earlier), and `depth` puts the sprite of
    /// the higher depth over the other whatever the board's order, its
    /// parts with it.
    #[test]
    fn a_sprites_depth_orders_it_before_the_boards_order() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        // Both at (53, 191): the guest (2) first, the other (3) over him.
        w.bodies[1].x = w.bodies[0].x;
        let s = |f: &str| f.to_owned();
        let rules = |depth: &str| {
            format!(
                "gp-art 1\nscale 2\npic sprite-player-02 a.png 32 32 0 0\n\
                 pic sprite-player-03 b.png 32 32 0 0\n\
                 #+ sprite hat\n#+ sprite_frame hat 1 hat.png 32 8 0 -8\n\
                 #+ sprite a{depth}\n#+ sprite_anchor a sprite-player-02\n\
                 #+ sprite_slot a hat hat\n\
                 #+ sprite b\n#+ sprite_anchor b sprite-player-03\n"
            )
        };
        let (draws, _, _) = drawn_art(&art, &rules(""), &w.bodies);
        assert_eq!(
            draws,
            [
                (s("a.png"), 100, 100, false),
                (s("hat.png"), 100, 92, false),
                (s("b.png"), 100, 100, false),
            ],
            "the board's order"
        );
        for depth in [" depth 1", ""] {
            let (draws, _, _) = drawn_art(
                &art,
                &rules(depth).replace("#+ sprite b\n", "#+ sprite b depth -1\n"),
                &w.bodies,
            );
            assert_eq!(
                draws,
                [
                    (s("b.png"), 100, 100, false),
                    (s("a.png"), 100, 100, false),
                    (s("hat.png"), 100, 92, false),
                ],
                "a over b by depth{depth}"
            );
        }
    }

    /// A depth while an input holds: the guest under the other body in
    /// the board's order comes to the front while his `drinking` pose input
    /// holds, and keeps the board's order while it doesn't.
    #[test]
    fn a_sprites_depth_on_an_input_brings_it_to_the_front_while_the_input_holds() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, mut w) = two_bodies(dir.path());
        w.bodies[1].x = w.bodies[0].x;
        let s = |f: &str| f.to_owned();
        let rules = |pose: &str| {
            format!(
                "gp-art 1\nscale 2\npic sprite-player-02 a.png 32 32 0 0\n\
                 pic sprite-player-03 b.png 32 32 0 0\n\
                 #+ sprite a\n#+ sprite_anchor a sprite-player-02\n\
                 #+ sprite_input a drinking pose {pose}\n\
                 #+ sprite_depth a 1 on drinking\n"
            )
        };
        let (draws, _, _) = drawn_art(&art, &rules("sprite-player-02"), &w.bodies);
        assert_eq!(
            draws,
            [(s("b.png"), 100, 100, false), (s("a.png"), 100, 100, false)],
            "in front while drinking"
        );
        let (draws, _, _) = drawn_art(&art, &rules("sprite-player-00"), &w.bodies);
        assert_eq!(
            draws,
            [(s("a.png"), 100, 100, false), (s("b.png"), 100, 100, false)],
            "the board's order while not"
        );
        let theme = art.theme(&rules("sprite-player-02").replace("on drinking", "on thirsty"));
        assert_eq!(
            theme.unwrap().art.rules.skipped.len(),
            1,
            "an input not given before"
        );
    }

    /// A theme's sprite lines whose anchors no body shows draw the frame
    /// byte for byte as the same theme without them: the same draws of the
    /// same files by the same numbers, the same board's picture. The lines
    /// are read, not passed over.
    #[test]
    fn sprite_lines_that_anchor_nothing_shown_draw_the_frame_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let (_, art, _) = two_bodies(dir.path());
        let bodies = drinker(false, &[0, 1], true);
        let unused = SPRITES.replace(
            "sprite_anchor guest sprite-player-02",
            "sprite_anchor guest sprite-player-00",
        );
        let with = format!("{DRINKER}{unused}");
        let n = bodies.len();
        let w = World {
            bodies,
            ..World::default()
        };
        let frame = |rules: &str| {
            let mut theme = art.theme(rules).unwrap();
            let t = art
                .themed(&mut theme, &w, &vec![true; n], &vec![u32::MAX; n])
                .unwrap();
            (theme, t)
        };
        let (old_theme, old) = frame(DRINKER);
        let (new_theme, new) = frame(&with);
        assert!(new_theme.art.rules.skipped.is_empty());
        assert_eq!(new_theme.art.rules.sprites.len(), 3);
        assert_eq!(old.frame, new.frame);
        assert_eq!(old.picture.pens, new.picture.pens);
        assert_eq!(old.kept, new.kept);
        assert_eq!(
            new_theme.art.files[..old_theme.art.files.len()],
            old_theme.art.files[..]
        );
    }

    /// The made-up cab with `sprite` more of the player's board sprite,
    /// `more` more of the model, `map_more` more of the asset map, and
    /// each of `tables` a byte table at an address (a `rows` slot of its
    /// name).
    fn played(
        dir: &Path,
        sprite: &str,
        more: &str,
        map_more: &str,
        tables: &[(&str, u32, &[&[u8]])],
    ) -> (Spec, BoardArt) {
        let text = MODEL.replace(
            "flags = { word = 1 }\n",
            &format!("flags = {{ word = 1 }}\n{sprite}"),
        ) + more;
        played_text(dir, text, map_more, tables)
    }

    /// [`played`] of a whole model's text.
    fn played_text(
        dir: &Path,
        mut text: String,
        map_more: &str,
        tables: &[(&str, u32, &[&[u8]])],
    ) -> (Spec, BoardArt) {
        lift(dir);
        let mut map = std::fs::read_to_string(dir.join("assets.toml")).unwrap() + map_more;
        for (name, at, rows) in tables {
            map += &format!(
                "\n[[asset]]\nname = \"{name}\"\nformat = \"byte-rows\"\nregion = \"maincpu\"\noffset = {at}\ncount = {}\nwidth = {}\n",
                rows.len(),
                rows[0].len()
            );
            let lines: Vec<String> = rows.iter().map(|r| format!("{r:?}")).collect();
            std::fs::write(
                dir.join(format!("{name}.toml")),
                format!("rows = [{}]\n", lines.join(", ")),
            )
            .unwrap();
            text += &format!(
                "\n[assets.{name}]\nkind = \"rows\"\nrole = \"graphics\"\n[assets.{name}.from]\nsource = \"cab\"\nasset = \"{name}\"\n"
            );
        }
        std::fs::write(dir.join("assets.toml"), map).unwrap();
        let model = Model::parse(&text).unwrap();
        let errs: Vec<_> = gp_model::validate::validate(&model)
            .into_iter()
            .filter(|p| p.message != "no evidence covers this fact")
            .collect();
        assert!(errs.is_empty(), "{errs:?}");
        let lifted = gp_interp::Lifted::read_dir(dir, &model).unwrap();
        let spec = gp_interp::compile::compile(&model, &lifted).unwrap();
        let art = BoardArt::load(&model, &spec, dir).unwrap().unwrap();
        (spec, art)
    }

    /// (entry, code, flags) of each sprite drawn, in sprite RAM's order.
    fn entries(art: &BoardArt, w: &World) -> Vec<(usize, u16, u8)> {
        let n = w.bodies.len();
        art.draw(w, &vec![true; n], &vec![u32::MAX; n])
            .unwrap()
            .drawn
            .iter()
            .map(|d| (d.entry, d.code, d.flags))
            .collect()
    }

    fn set_counter(spec: &Spec, w: &mut World, name: &str, v: i64) {
        let i = spec.counters.index_of(name).unwrap();
        w.counters[i] = v;
    }

    /// Feature `sprite.board.clips`: a clip's pictures come from a column
    /// of a table at a row a byte of the body's words picks, and change
    /// every so many frames of the body's clock.
    #[test]
    fn board_clip_toggles_row_column_every_n() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.clips]]\nevery = 3\nframes = [{ picture = { slot = \"pics\", column = 1, row_from = { word = 2 } } }, { picture = { slot = \"pics\", column = 2, row_from = { word = 2 } }, flags = { number = 1 }, flip = true }]\n",
            "",
            "",
            &[("pics", 0x100, &[&[0, 1, 3], &[0, 2, 0]])],
        );
        let mut w = World::power_on(&spec);
        let run = |w: &mut World, frames: usize| {
            (0..frames)
                .map(|_| {
                    gp_sim::board::tick(&spec, w);
                    let d = entries(&art, w);
                    (d[0].1, d[0].2)
                })
                .collect::<Vec<_>>()
        };
        // Row 0: pictures 1 and 3, three frames each; the second with its
        // own flags, flipped.
        assert_eq!(
            run(&mut w, 7),
            [
                (1, 0),
                (1, 0),
                (1, 0),
                (3, 0x11),
                (3, 0x11),
                (3, 0x11),
                (1, 0)
            ]
        );
        // Row 1 by the word's byte: pictures 2 and 0.
        w.bodies[0].ext[2] = 1;
        assert_eq!(run(&mut w, 3), [(2, 0), (2, 0), (0, 0x11)]);
        // The clocks are part of the state a picture is drawn from.
        let back = World::from_canonical(&spec, &w.canonical()).unwrap();
        assert_eq!(back.board, w.board);
        assert_eq!(entries(&art, &back), entries(&art, &w));
    }

    /// A clip on the `slot` clock goes on where the body before it in
    /// that place left it; one on the `body` clock starts again.
    #[test]
    fn board_clip_slot_clock_survives_new_body() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.clips]]\nwhen = { bytes = [{ word = 2, mask = 1 }] }\nevery = 2\nclock = \"slot\"\nframes = [{ picture = { number = 1 } }, { picture = { number = 3 } }]\n\n[[entities.player.board_sprite.clips]]\nevery = 2\nframes = [{ picture = { number = 1 } }, { picture = { number = 3 } }]\n",
            "",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        for _ in 0..3 {
            gp_sim::board::tick(&spec, &mut w);
        }
        // Three frames in: both clocks on their second picture.
        assert_eq!(entries(&art, &w)[0].1, 3);
        // The body goes and another takes its place.
        w.bodies[0].alive = false;
        gp_sim::board::tick(&spec, &mut w);
        w.bodies[0].alive = true;
        gp_sim::board::tick(&spec, &mut w);
        // By the body's clock it is on its first frame, picture 1.
        assert_eq!(entries(&art, &w)[0].1, 1);
        // By the place's clock it is on the fourth, still picture 3.
        w.bodies[0].ext[2] = 1;
        assert_eq!(entries(&art, &w)[0].1, 3);
    }

    /// The keys of an extra sprite: drawn while its test holds, as many
    /// times as a byte says up to its most, each a step on; one with a y
    /// of its own is drawn there, and not at all at y 0.
    #[test]
    fn extra_when_and_repeat_draws_count() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\noffset_facing_left = [-16, 0]\npicture = { number = 3 }\nwhen = { counters = [{ counter = \"bar\", cmp = \"==\", value = 1 }] }\nrepeat = { count = { word = 2, byte = 1 }, max = 3, step = [8, 0] }\n\n[[entities.player.board_sprite.extra]]\npicture = { number = 2 }\ny = { word = 2, byte = 2 }\n",
            "\n[counters.bar]\n",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        w.bodies[0].ext[1] = 0x0203;
        let xs = |w: &World| {
            let n = w.bodies.len();
            art.draw(w, &vec![true; n], &vec![u32::MAX; n])
                .unwrap()
                .drawn
                .iter()
                .map(|d| (d.extra, d.code, d.rect[0], d.rect[1]))
                .collect::<Vec<_>>()
        };
        let own = xs(&w);
        assert_eq!(own.len(), 1);
        let (x, y) = (own[0].2, own[0].3);
        let u = i64::from(video::UNIT);
        // Its test fails: none, whatever the count.
        w.bodies[0].ext[2] = 0x0200;
        assert_eq!(xs(&w).len(), 1);
        // Two, each a step on from the offset.
        set_counter(&spec, &mut w, "bar", 1);
        assert_eq!(
            xs(&w)[1..],
            [(Some(0), 3, x + 16 * u, y), (Some(0), 3, x + 24 * u, y)]
        );
        // Five asked: its most, three. Facing left they start from the
        // other offset.
        w.bodies[0].ext[2] = 0x0500;
        assert_eq!(xs(&w).len(), 4);
        w.bodies[0].facing_left = true;
        assert_eq!(xs(&w)[1].2, x - 16 * u);
        w.bodies[0].facing_left = false;
        // The second extra has a y of its own: drawn at that byte.
        w.bodies[0].ext[2] = 0x40_0000;
        let d = xs(&w);
        assert_eq!(d.len(), 2);
        assert_eq!((d[1].0, d[1].1), (Some(1), 2));
        let (_, py) = video::sprite_place(0, 0x40);
        assert_eq!(d[1].3, i64::from(py) * u);
    }

    /// Feature `present.board.entry_pools`: a body's extra sprite is
    /// drawn in the block its body holds, the first free when it began to
    /// show, kept while it shows.
    #[test]
    fn extra_pool_keeps_first_free_block() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { word = 2 }\nentry = { pool = \"mugs\" }\n",
            "\n[present.board.entry_pools.mugs]\nfirst = 40\nsize = 2\nblocks = 2\n",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        for x in [100, 150] {
            let mut b = w.bodies[0];
            b.x = gp_sim::Fx::from_int(x);
            w.bodies.push(b);
        }
        // The extras' entries, by body.
        let held = |w: &World| {
            let n = w.bodies.len();
            art.draw(w, &vec![true; n], &vec![u32::MAX; n])
                .unwrap()
                .drawn
                .iter()
                .filter(|d| d.extra.is_some())
                .map(|d| (d.body, d.entry))
                .collect::<Vec<_>>()
        };
        w.bodies[0].ext[2] = 3;
        w.bodies[1].ext[2] = 3;
        gp_sim::board::tick(&spec, &mut w);
        assert_eq!(held(&w), [(0, 40), (1, 42)]);
        // The first stops showing: the second keeps its block.
        w.bodies[0].ext[2] = 0;
        gp_sim::board::tick(&spec, &mut w);
        assert_eq!(held(&w), [(1, 42)]);
        // A third takes the first block, now free; a fourth showing finds
        // none and is drawn after its body as any extra is.
        w.bodies[2].ext[2] = 3;
        gp_sim::board::tick(&spec, &mut w);
        assert_eq!(held(&w), [(2, 40), (1, 42)]);
        w.bodies[0].ext[2] = 3;
        gp_sim::board::tick(&spec, &mut w);
        assert_eq!(held(&w), [(0, 3), (2, 40), (1, 42)]);
        let back = World::from_canonical(&spec, &w.canonical()).unwrap();
        assert_eq!(held(&back), held(&w));
    }

    /// Each sprite drawn: (body, which extra, code, flags, left, top).
    fn sprites(art: &BoardArt, w: &World) -> Vec<(usize, Option<usize>, u16, u8, i64, i64)> {
        let n = w.bodies.len();
        art.draw(w, &vec![true; n], &vec![u32::MAX; n])
            .unwrap()
            .drawn
            .iter()
            .map(|d| (d.body, d.extra, d.code, d.flags, d.rect[0], d.rect[1]))
            .collect()
    }

    /// Features `sprite.board.from_counter`, `sprite.board.from_entity`,
    /// `sprite.board.when_clear` and `sprite.board.values`: the body's own
    /// picture from a table at a row a counter gives, its flags from the
    /// first live player's word, and an extra drawn while a counter's bit
    /// is set and a bit of the body's word is clear, its picture another
    /// body's word.
    #[test]
    fn board_sprite_reads_counters_and_another_body() {
        let dir = tempfile::tempdir().unwrap();
        let text = MODEL.replace(
            "picture = { word = 1, byte = 1 }\nflags = { word = 1 }\n",
            "picture = { slot = \"pics\", row_from = { counter = \"bar\" } }\n\
                 flags = { word = 1, entity = \"player\" }\n\n\
                 [[entities.player.board_sprite.extra]]\n\
                 offset = [16, 0]\n\
                 picture = { word = 2, entity = \"player\" }\n\
                 when = { bytes = [{ counter = \"bar\", mask = 2 }, { word = 3, clear = 1 }] }\n",
        ) + "\n[counters.bar]\n";
        let (spec, art) = played_text(
            dir.path(),
            text,
            "",
            &[("pics", 0x100, &[&[1], &[2], &[3]])],
        );
        let mut w = World::power_on(&spec);
        let b = w.bodies[0];
        w.bodies.push(b);
        w.bodies[0].ext[1] = 3;
        w.bodies[0].ext[2] = 3;
        w.bodies[1].ext[2] = 2;
        w.bodies[1].ext[3] = 1;
        let own = |w: &World| {
            sprites(&art, w)
                .iter()
                .filter(|d| d.1.is_none())
                .map(|d| (d.2, d.3))
                .collect::<Vec<_>>()
        };
        // Row 0 of the table for both; both take the first body's flags.
        // The counter's bit 1 is clear, so no extra.
        assert_eq!(own(&w), [(1, 3), (1, 3)]);
        assert_eq!(sprites(&art, &w).len(), 2);
        // The counter at 2: row 2, and the extra shows on the first body
        // only (the second's bit 0 is set), with the first body's picture.
        set_counter(&spec, &mut w, "bar", 2);
        assert_eq!(own(&w), [(3, 3), (3, 3)]);
        let extras: Vec<_> = sprites(&art, &w)
            .into_iter()
            .filter(|d| d.1.is_some())
            .map(|d| (d.0, d.2))
            .collect();
        assert_eq!(extras, [(0, 3)]);
        // The second body's bit cleared: its extra reads the first's word
        // too.
        w.bodies[1].ext[3] = 0;
        let extras: Vec<_> = sprites(&art, &w)
            .into_iter()
            .filter(|d| d.1.is_some())
            .map(|d| (d.0, d.2))
            .collect();
        assert_eq!(extras, [(0, 3), (1, 3)]);
        // The first body gone: the second is the first live player.
        w.bodies[0].alive = false;
        let d = sprites(&art, &w);
        let second: Vec<_> = d.iter().filter(|d| d.0 == 1).map(|d| (d.2, d.3)).collect();
        assert_eq!(second, [(3, 0), (2, 0)]);
    }

    /// Feature `sprite.board.clips.from_byte`: a clip's frame is its first
    /// frame from one byte plus a count from another over `every`, round
    /// its frames, whatever the clock says.
    #[test]
    fn board_clip_runs_from_a_body_byte() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.clips]]\nevery = 2\nfirst_from = { word = 2 }\ncount_from = { word = 2, byte = 1 }\nframes = [{ picture = { number = 1 } }, { picture = { number = 2 } }, { picture = { number = 3 } }]\n",
            "",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        let at = |w: &mut World, v: i64| {
            w.bodies[0].ext[2] = v;
            entries(&art, w)[0].1
        };
        assert_eq!(at(&mut w, 0x0000), 1);
        assert_eq!(at(&mut w, 0x0100), 1);
        assert_eq!(at(&mut w, 0x0300), 2);
        assert_eq!(at(&mut w, 0x0301), 3);
        assert_eq!(at(&mut w, 0x0502), 2);
        // The clock goes on; the frame stays with the byte.
        for _ in 0..5 {
            gp_sim::board::tick(&spec, &mut w);
        }
        assert_eq!(entries(&art, &w)[0].1, 2);
    }

    /// Feature `sprite.board.arithmetic`: the picture a table's byte with
    /// bit 0 flipped, at a row 16 times one byte plus another; the flags a
    /// byte plus 1 with only its low bits kept; and an extra's picture a
    /// base number plus a byte, less one, wrapped to a byte.
    #[test]
    fn board_sprite_reads_arithmetic() {
        let dir = tempfile::tempdir().unwrap();
        let mut rows: Vec<Vec<u8>> = (0..40u8).map(|r| vec![r * 2]).collect();
        rows[17][0] = 0x40;
        let rows: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
        let text = MODEL.replace(
            "picture = { word = 1, byte = 1 }\nflags = { word = 1 }\n",
            "picture = { slot = \"pics\", row_from = { word = 2, times = 16, plus = { word = 2, byte = 1 } }, xor = 1 }\n\
                 flags = { word = 1, plus = 1, and = 0x03 }\n\n\
                 [[entities.player.board_sprite.extra]]\n\
                 offset = [16, 0]\n\
                 picture = { number = 0x10, plus = { word = 3 }, minus = 1 }\n",
        );
        let (spec, art) = played_text(dir.path(), text, "", &[("pics", 0x100, &rows)]);
        let mut w = World::power_on(&spec);
        // The bytes as the board's play reads them (the made-up cab has
        // four pictures, so a drawn code is the byte's low two bits).
        let k = &spec.board.kinds[w.bodies[0].kind];
        let bytes = |w: &World| {
            let b = &w.bodies[0];
            [
                k.picture.as_ref().unwrap().read(w, b),
                k.flags.as_ref().unwrap().read(w, b),
                k.extras[0].picture.read(w, b),
            ]
        };
        // Row 16 * 1 + 1 = 17: 0x40, bit 0 flipped. Flags 2 + 1 = 3.
        w.bodies[0].ext[1] = 2;
        w.bodies[0].ext[2] = 0x0101;
        w.bodies[0].ext[3] = 5;
        assert_eq!(bytes(&w), [0x41, 3, 0x14]);
        let drawn: Vec<_> = sprites(&art, &w).iter().map(|d| (d.2, d.3)).collect();
        assert_eq!(drawn, [(1, 3), (0, 0)]);
        // Row 2 * 16 + 3 = 35: 70. Flags 7 + 1 = 8, its low two bits 0.
        // The extra's 0x10 + 0xff - 1 wraps to 0x0e.
        w.bodies[0].ext[1] = 7;
        w.bodies[0].ext[2] = 0x0302;
        w.bodies[0].ext[3] = 0xff;
        assert_eq!(bytes(&w), [71, 0, 0x0e]);
        // A row past the table reads 0, and 0 xor 1 is 1.
        w.bodies[0].ext[2] = 0x0003;
        assert_eq!(bytes(&w)[0], 1);
    }

    /// Feature `sprite.board.when_slot`: an extra drawn while a bit of a
    /// table's byte is set, at a row a counter gives.
    #[test]
    fn board_when_reads_a_table_byte() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.extra]]\noffset = [16, 0]\npicture = { number = 9 }\nwhen = { bytes = [{ slot = \"marks\", row_from = { counter = \"bar\" }, column = 1, mask = 0x02 }] }\n",
            "\n[counters.bar]\n",
            "",
            &[("marks", 0x100, &[&[0, 0], &[0, 2], &[0, 1]])],
        );
        let mut w = World::power_on(&spec);
        let extras = |w: &World| sprites(&art, w).iter().filter(|d| d.1.is_some()).count();
        assert_eq!(extras(&w), 0);
        set_counter(&spec, &mut w, "bar", 1);
        assert_eq!(extras(&w), 1);
        set_counter(&spec, &mut w, "bar", 2);
        assert_eq!(extras(&w), 0);
        // A row past the table reads 0.
        set_counter(&spec, &mut w, "bar", 9);
        assert_eq!(extras(&w), 0);
    }

    /// Feature `sprite.board.clips.turns`: two pictures that swap each
    /// time the body's down-counter runs out, whether the 0 shows for a
    /// frame or it wraps from 1 to its top; the count it starts with read
    /// from a byte, before its first frame and after it comes back into
    /// play; and kept in the saved state.
    #[test]
    fn board_clip_turns_on_a_down_counter() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "turn_on = { word = 3 }\nturn_from = { word = 3, byte = 1 }\n\n[[entities.player.board_sprite.clips]]\nevery = 1\nclock = \"turns\"\nframes = [{ picture = { number = 1 } }, { picture = { number = 2 } }]\n",
            "",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        // The countdown at 2 and the count loaded as 1.
        w.bodies[0].ext[3] = 0x0102;
        let pic = |w: &World| entries(&art, w)[0].1;
        assert_eq!(pic(&w), 2);
        // Each frame: the step sets the byte, then the frame ends.
        let frame = |w: &mut World, v: i64| {
            gp_sim::board::begin(&spec, w);
            w.bodies[0].ext[3] = (w.bodies[0].ext[3] & !0xff) | v;
            gp_sim::board::tick(&spec, w);
            pic(w)
        };
        // Down to 1, then 0: a turn. Loaded again at 3: none.
        assert_eq!(frame(&mut w, 1), 2);
        assert_eq!(frame(&mut w, 0), 1);
        assert_eq!(frame(&mut w, 3), 1);
        assert_eq!(frame(&mut w, 2), 1);
        assert_eq!(frame(&mut w, 1), 1);
        // From 1 straight to 3, never 0: a turn.
        assert_eq!(frame(&mut w, 3), 2);
        // A start whose first step runs the countdown out turns on it.
        let mut fresh = World::power_on(&spec);
        fresh.bodies[0].ext[3] = 0x0001;
        assert_eq!(pic(&fresh), 1);
        assert_eq!(frame(&mut fresh, 0), 2);
        // The count and the byte seen are saved and loaded.
        let back = World::from_canonical(&spec, &w.canonical()).unwrap();
        assert_eq!(back.board.turns, w.board.turns);
        assert_eq!(pic(&back), 2);
        // Out of play it keeps nothing; back in play it starts from its
        // byte again.
        w.bodies[0].alive = false;
        gp_sim::board::tick(&spec, &mut w);
        assert_eq!(w.board.turns[0], [0, 0]);
        w.bodies[0].alive = true;
        w.bodies[0].ext[3] = 0x0005;
        assert_eq!(pic(&w), 1);
        assert_eq!(frame(&mut w, 4), 1);
        assert_eq!(frame(&mut w, 0), 2);
    }

    /// Feature `sprite.board.clips.turns` on a board whose sprites are a
    /// frame behind (issue #308): a frame played in turn is drawn with the
    /// frame before's bodies and the count of turns as it stood with them,
    /// so the picture swaps a frame after the countdown runs out.
    #[test]
    fn a_turns_clip_drawn_a_frame_late_swaps_a_frame_late() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "turn_on = { word = 3 }\n\n[[entities.player.board_sprite.clips]]\nevery = 1\nclock = \"turns\"\nframes = [{ picture = { number = 1 } }, { picture = { number = 2 } }]\n",
            "",
            "",
            &[],
        );
        assert!(art.sprites_lag());
        let mut w = World::power_on(&spec);
        w.bodies[0].ext[3] = 2;
        let mut lag = SpriteLag::default();
        let mut frame = |w: &mut World, v: i64| {
            gp_sim::board::begin(&spec, w);
            w.bodies[0].ext[3] = v;
            gp_sim::board::tick(&spec, w);
            w.frame += 1;
            let l = lag.lagged(&art, w, &[true]).map(|(l, _)| l);
            entries(&art, l.as_ref().unwrap_or(w))[0].1
        };
        assert_eq!(frame(&mut w, 1), 1);
        // The countdown runs out: the frame's own count has turned, the
        // picture drawn has not.
        assert_eq!(frame(&mut w, 0), 1);
        assert_eq!(w.board.turns[0][0], 1);
        assert_eq!(frame(&mut w, 3), 2);
        assert_eq!(frame(&mut w, 2), 2);
    }

    /// Feature `sprite.board.values`: an extra's offsets, picture, flags
    /// and repeat count read from a byte, a counter, a table's row and
    /// another body's word.
    #[test]
    fn extra_keys_take_values() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "\n[[entities.player.board_sprite.extra]]\noffset = [{ word = 2 }, { counter = \"lift\" }]\noffset_facing_left = [-8, 0]\npicture = { slot = \"pics\", row = 1 }\nflags = { counter = \"bar\", byte = 1 }\nrepeat = { count = { word = 3, entity = \"player\" }, max = 3, step = [4, 0] }\n",
            "\n[counters.bar]\n\n[counters.lift]\n",
            "",
            &[("pics", 0x100, &[&[1], &[3]])],
        );
        let mut w = World::power_on(&spec);
        w.bodies[0].x = gp_sim::Fx::from_int(100);
        w.bodies[0].y = gp_sim::Fx::from_int(100);
        w.bodies[0].ext[2] = 12;
        w.bodies[0].ext[3] = 2;
        set_counter(&spec, &mut w, "lift", 6);
        set_counter(&spec, &mut w, "bar", 0x0100);
        let d = sprites(&art, &w);
        let (x, y) = (d[0].4, d[0].5);
        let u = i64::from(video::UNIT);
        let extras: Vec<_> = d.iter().filter(|d| d.1.is_some()).collect();
        assert_eq!(extras.len(), 2);
        assert_eq!((extras[0].2, extras[0].3), (3, 1));
        assert_eq!((extras[0].4, extras[0].5), (x + 12 * u, y - 6 * u));
        assert_eq!(extras[1].4, x + 16 * u);
        // Facing left, the fixed offset.
        w.bodies[0].facing_left = true;
        let d = sprites(&art, &w);
        assert_eq!((d[1].4, d[1].5), (x - 8 * u, y));
        // No count: none drawn.
        w.bodies[0].ext[3] = 0;
        assert_eq!(sprites(&art, &w).len(), 1);
    }

    /// Feature `present.board.groups`: nine objects from the row of a
    /// table whose address a counter's row of another table holds, drawn
    /// from the group's first entry while its counter tests hold.
    #[test]
    fn group_draws_nine_from_pointed_row() {
        let dir = tempfile::tempdir().unwrap();
        // Row k: nine objects, picture 1 + k, x 8 apart.
        let row = |k: u8| -> Vec<u8> { (0..9u8).flat_map(|o| [0x80, 0, 1 + k, 8 * o]).collect() };
        let (r0, r1) = (row(0), row(1));
        let (spec, art) = played(
            dir.path(),
            "",
            "\n[counters.bar]\n[counters.room]\n\n[[present.board.groups]]\nentity = \"player\"\ncount = 9\nrows = \"objs\"\nentry = 20\nrow_via = { counter = \"room\", words = [{ slot = \"ptrs\" }] }\nwhile = [{ counter = \"bar\", cmp = \"==\", value = 0 }]\n",
            "",
            &[
                // The addresses of the rows of `objs`, and one that is no
                // row of it.
                (
                    "ptrs",
                    0x100,
                    &[&[0x00, 0x02], &[0x24, 0x02], &[0x01, 0x02]],
                ),
                ("objs", 0x200, &[&r0, &r1]),
            ],
        );
        let mut w = World::power_on(&spec);
        let group = |w: &World| entries(&art, w)[1..].to_vec();
        let want = |code: u16| (20..29).map(|e| (e, code, 0)).collect::<Vec<_>>();
        assert_eq!(group(&w), want(1));
        set_counter(&spec, &mut w, "room", 1);
        assert_eq!(group(&w), want(2));
        // They are named and numbered as bodies after the world's.
        let n = w.bodies.len();
        let p = art.draw(&w, &vec![true; n], &vec![u32::MAX; n]).unwrap();
        assert_eq!(
            p.drawn[1..].iter().map(|d| d.body).collect::<Vec<_>>(),
            (n..n + 9).collect::<Vec<_>>()
        );
        assert!(p.drawn[1..].iter().all(|d| d.kind == p.drawn[0].kind));
        // An address that is no row, or a test that fails: none.
        set_counter(&spec, &mut w, "room", 2);
        assert!(group(&w).is_empty());
        set_counter(&spec, &mut w, "room", 1);
        set_counter(&spec, &mut w, "bar", 1);
        assert!(group(&w).is_empty());
    }

    /// Feature `present.board.screen_by`: the screen whose address the
    /// counter's row of a table holds.
    #[test]
    fn screen_by_word_rank() {
        let dir = tempfile::tempdir().unwrap();
        let row = vec!["0x0001"; 32].join(", ");
        let rows = vec![format!("[{row}]"); 30].join(",\n");
        std::fs::write(dir.path().join("stage2.toml"), format!("rows = [{rows}]\n")).unwrap();
        let (spec, art) = played(
            dir.path(),
            "",
            "\n[counters.rank]\n\n[present.board.screen_by]\ncounter = \"rank\"\nwords = { slot = \"scr\" }\n\n[assets.stage2]\nkind = \"board-screen\"\nrole = \"layout\"\n[assets.stage2.from]\nsource = \"cab\"\nasset = \"stage2\"\n",
            "\n[[asset]]\nname = \"stage2\"\nformat = \"mcr-screen\"\nregion = \"maincpu\"\noffset = 1024\n",
            // Rank 0 the level's own screen (at 0), rank 1 the other (at
            // $400), rank 2 no screen's address.
            &[("scr", 0x300, &[&[0x00, 0x00], &[0x00, 0x04], &[0x34, 0x12]])],
        );
        let mut w = World::power_on(&spec);
        let screen = |w: &World| {
            let p = art.draw(w, &[true], &[u32::MAX]).unwrap();
            (p.screen.clone().unwrap(), p.pens[0] & 0x3f)
        };
        let own = screen(&w);
        assert_eq!(own.0, "stage");
        set_counter(&spec, &mut w, "rank", 1);
        let other = screen(&w);
        assert_eq!(other.0, "stage2");
        assert_ne!(other.1, own.1);
        set_counter(&spec, &mut w, "rank", 2);
        assert_eq!(screen(&w), own);
        set_counter(&spec, &mut w, "rank", 7);
        assert_eq!(screen(&w), own);
    }

    /// Feature `level.board.cycles.played`: a step whose frames byte is N
    /// shows for N + 1 frames, the list goes round, and it waits while
    /// its counter test fails.
    #[test]
    fn cycle_step_lasts_n_plus_one() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "",
            "\n[counters.bar]\n\n[[levels.main.present.board.cycles]]\nsteps = { slot = \"cyc\" }\nwhen = [{ counter = \"bar\", cmp = \"==\", value = 0 }]\n",
            "",
            &[("cyc", 0x100, &[&[2, 0x2A, 0x07, 1, 0x2A, 0x38, 0]])],
        );
        let mut w = World::power_on(&spec);
        let colour = |w: &World| art.draw(w, &[true], &[u32::MAX]).unwrap().palette[0x2A / 2];
        let base = colour(&w);
        let (a, b) = (video::color_9bit(0x07), video::color_9bit(0x38));
        assert!(base != a && base != b && a != b);
        let run = |w: &mut World, frames: usize| {
            (0..frames)
                .map(|_| {
                    gp_sim::board::tick(&spec, w);
                    colour(w)
                })
                .collect::<Vec<_>>()
        };
        // 2 frames asked: three shown. 1 asked: two. Then round again.
        assert_eq!(run(&mut w, 7), [a, a, a, b, b, a, a]);
        // It waits while its test fails, and goes on after.
        set_counter(&spec, &mut w, "bar", 1);
        assert_eq!(run(&mut w, 4), [a; 4]);
        set_counter(&spec, &mut w, "bar", 0);
        assert_eq!(run(&mut w, 2), [a, b]);
        // The step and its wait are the state's, and the state view's.
        let back = World::from_canonical(&spec, &w.canonical()).unwrap();
        assert_eq!(back.board.cycles, vec![[1, 1, 1]]);
        assert_eq!(colour(&back), b);
    }

    /// The action `gone-next:ENTITY` leaves the entity's bodies out of
    /// the next frame's picture only: drawn on the action's frame, missing
    /// on the next, back on the one after.
    #[test]
    fn gone_next_hides_only_the_next_picture() {
        let dir = tempfile::tempdir().unwrap();
        let (spec, art) = played(
            dir.path(),
            "gone_next = { word = 3, byte = 7, bit = 6 }\n",
            "\n[rules.game]\ninitial = \"play\"\n\n[rules.game.states.play]\n\n[[rules.game.states.play.transition]]\nafter = 10\nto = \"rest\"\ndo = [\"gone-next:player\"]\n\n[rules.game.states.rest]\n",
            "",
            &[],
        );
        let mut w = World::power_on(&spec);
        let mut lag = SpriteLag::default();
        let mut seen = Vec::new();
        let mut acted = None;
        for _ in 0..14 {
            gp_sim::step(&spec, &mut w, 0);
            if acted.is_none() && w.machines[0].state == 1 {
                acted = Some(seen.len());
            }
            let shown = vec![true; w.bodies.len()];
            let (dw, shown) = lag
                .lagged(&art, &w, &shown)
                .unwrap_or_else(|| (w.clone(), shown.clone()));
            let n = dw.bodies.len();
            seen.push(
                art.draw(&dw, &shown, &vec![u32::MAX; n])
                    .unwrap()
                    .drawn
                    .len(),
            );
        }
        let at = acted.expect("the transition was taken");
        assert_eq!(at, 9, "taken on frame 10");
        let mut want = vec![1; 14];
        want[at + 1] = 0;
        assert_eq!(seen, want);
    }
}
