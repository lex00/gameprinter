//! Sprites that hold other sprites (issue 169): a figure the theme draws
//! as one thing, made of parts that turn on and off and pick their frame
//! from the board, nested to any depth, drawn at the figure's own place in
//! the paint order.
//!
//! The lines (docs/formats/theme.md, "Sprites"):
//!
//! - `#+ sprite NAME [depth N]`: a sprite, by a name of its own (lowercase
//!   letters, digits, `-` and `_`). With `depth`, an anchored sprite draws
//!   after every body of a lower depth in its group and before every body
//!   of a higher one; a body that is no sprite's anchor has depth 0, and
//!   within one depth the board's order holds.
//! - `#+ sprite_depth NAME N on IN|IN...`: while any input named is not
//!   0, the sprite's depth is N in place of its own (the first such line
//!   that holds), so a guest who starts to drink comes to the front
//!   whatever the board's order. Its inputs are given before it.
//! - `#+ sprite_anchor NAME BUILD...`: the game's pictures that are this
//!   sprite. A body showing one is drawn by its `pic` lines as before (its
//!   poses), and its slots with it.
//! - `#+ sprite_input NAME IN pose BUILD...`: 1 while the anchor shows one
//!   of those pictures, else 0.
//! - `#+ sprite_input NAME IN claim BUILD at DX Y0..Y1 [left DX]`: 1 while
//!   a body showing BUILD stands DX right of the anchor (the board's
//!   offset, not turned: `left DX` is the offset while the anchor faces
//!   left) and Y0 to Y1 below it; every such body is claimed, drawn by
//!   neither the theme's own rules nor the board.
//! - `#+ sprite_input NAME IN count BUILD at DX Y0..Y1 [left DX]`: how many
//!   heights such bodies stand at (two at one height count once); they are
//!   claimed too.
//! - `#+ sprite_input NAME IN counter COUNTER`: the model's counter, 0 for
//!   one the model hasn't got.
//! - `#+ sprite_frame NAME K ART W H DX DY`: the sprite's own picture in
//!   its frame K (1 or more), placed from its point as a `pic` line places
//!   its art. Frame 0, or one with no line, draws nothing of its own.
//! - `#+ sprite_frame NAME K left ART W H DX DY`: frame K's picture while
//!   the anchor faces left, drawn as it is (not mirrored) where frame K
//!   mirrored would be, so a figure whose left side isn't its right side
//!   mirrored draws true. Without one, frame K is mirrored.
//! - `#+ sprite_slot PATH SLOT CHILD [under] [at DX DY] [on IN|IN...]
//!   [frame IN|K|board|every N|age [N]]`: a slot named SLOT on PATH holding the sprite
//!   CHILD.
//!   PATH is a sprite, or a slot of one (`guest/mug`, `guest/mug/beer`):
//!   a slot added on a slot is that slot's alone, so one guest's mug can
//!   hold a beer the shared mug hasn't got. The child's point is its
//!   parent's plus `at`; it is drawn while any input `on` names is not 0
//!   (always without `on`), in frame IN's value or frame K (frame 1
//!   without `frame`). Inputs are those of the anchored sprite at the top.
//!   With `frame board` the slot is drawn as the body the first of its
//!   `on` inputs that finds bodies found: where the board draws that body,
//!   turned as it is, by CHILD's frame 1 (or with no frames, the theme's
//!   own picture for that body), in its parent's order. With `frame
//!   every N` its frames run 1 to its last on the look's clock, each held
//!   N frames, over and over; with `frame age [N]` once from the frame
//!   the anchor took its picture, then the last held ([`Time`]).
//!
//! Inside a sprite the order is its `under` slots, then its own picture,
//! then its other slots, each in the order of its lines and each drawn
//! whole with its own slots before the next. A slot never enters the paint
//! order: it draws with its parent. Facing left (the anchor's picture
//! mirrored), every part is mirrored with it about the anchor's own
//! picture, as an `also` picture is.

use super::{ART_SUB, Holds, Placed, Sized, inside, region_name};
use crate::{Draw, Present, Scene};

/// Nesting deeper than this draws nothing more: a sprite that holds
/// itself, through any number of slots, ends here.
pub const MAX_DEPTH: usize = 16;

/// A `#+ sprite` and the lines that name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteRule {
    pub name: String,
    pub depth: i64,
    /// `#+ sprite_anchor`: the game's pictures that are this sprite.
    pub anchors: Vec<String>,
    pub inputs: Vec<Input>,
    /// `#+ sprite_depth NAME N on IN|IN...`: each depth and the inputs
    /// one of which holds it, in the order of their lines.
    pub depths_on: Vec<(i64, Vec<String>)>,
    /// `#+ sprite_frame`: each frame's number and its picture.
    pub frames: Vec<(u32, Sized)>,
    /// `#+ sprite_frame NAME K left`: frame K's picture while the sprite
    /// faces left, drawn as it is where frame K mirrored would be.
    pub lefts: Vec<(u32, Sized)>,
    /// `#+ sprite_slot NAME ...`: its slots, in the order of their lines.
    pub slots: Vec<Slot>,
    /// Its `#+ sprite` line.
    pub line: usize,
}

/// `#+ sprite_input NAME IN KIND ...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub name: String,
    pub kind: InputKind,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    /// 1 while the anchor shows one of these pictures.
    Pose(Vec<String>),
    /// 1 while a body is found; the bodies found are claimed.
    Claim(Found),
    /// How many heights the bodies found stand at; they are claimed.
    Count(Found),
    /// A model counter's value.
    Counter(String),
}

/// Where a `claim` or `count` input looks: bodies showing `build` that
/// stand `dx` right of the anchor (`left` instead while the anchor faces
/// left, when given) and `y[0]` to `y[1]` below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub build: String,
    pub dx: i64,
    pub y: [i64; 2],
    pub left: Option<i64>,
}

/// A slot: the sprite it holds, where, when and in which frame, and the
/// slots added on it alone (`#+ sprite_slot PARENT/SLOT ...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub name: String,
    pub child: String,
    pub under: bool,
    pub at: [i64; 2],
    /// Drawn while any of these inputs is not 0; always when empty.
    pub on: Vec<String>,
    pub frame: FrameBy,
    pub slots: Vec<Slot>,
    pub line: usize,
}

/// Which frame a slot's sprite shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameBy {
    Fixed(u32),
    Input(String),
    /// `frame board`: the body the slot's first `on` input that finds
    /// bodies (`claim` or `count`) found, drawn where the board draws it
    /// and turned as it is: its sprite's frame 1, or with no frames the
    /// picture the theme's own rules draw for that body (a pose the
    /// original shows).
    Board,
    /// `frame every N`: its frames 1 to its last in turn, each held N
    /// frames of the look's clock, over and over.
    Every(u64),
    /// `frame age [N]`: its frames 1 to its last in turn from the frame
    /// its anchor took its picture, each held N frames (1 without N), then
    /// the last held.
    Age(u64),
}

impl InputKind {
    /// The game's pictures the input names.
    #[must_use]
    pub fn builds(&self) -> Vec<&str> {
        match self {
            InputKind::Pose(v) => v.iter().map(String::as_str).collect(),
            InputKind::Claim(f) | InputKind::Count(f) => vec![f.build.as_str()],
            InputKind::Counter(_) => Vec::new(),
        }
    }
}

impl SpriteRule {
    /// Every game picture its lines name: its anchors and its inputs'.
    #[must_use]
    pub fn builds(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.anchors.iter().map(String::as_str).collect();
        for i in &self.inputs {
            v.extend(i.kind.builds());
        }
        v
    }
}

fn int(s: &str) -> Result<i64, ()> {
    s.parse().map_err(|_| ())
}

/// `Y0..Y1`, Y0 no more than Y1.
fn span(s: &str) -> Result<[i64; 2], ()> {
    let (a, b) = s.split_once("..").ok_or(())?;
    let (a, b) = (int(a)?, int(b)?);
    if a > b {
        return Err(());
    }
    Ok([a, b])
}

pub(super) fn sized(a: &str, w: &str, h: &str, dx: &str, dy: &str) -> Result<Sized, ()> {
    let size = [int(w)?, int(h)?];
    if size[0] <= 0 || size[1] <= 0 || !inside(a) {
        return Err(());
    }
    Ok(Sized {
        art: a.to_owned(),
        size,
        offset: [int(dx)?, int(dy)?],
        transform: None,
    })
}

/// `BUILD at DX Y0..Y1 [left DX]`.
fn found(w: &[&str]) -> Result<Found, ()> {
    let (build, dx, y, left) = match w {
        [b, "at", dx, y] => (b, dx, y, None),
        [b, "at", dx, y, "left", l] => (b, dx, y, Some(int(l)?)),
        _ => return Err(()),
    };
    Ok(Found {
        build: (*build).to_owned(),
        dx: int(dx)?,
        y: span(y)?,
        left,
    })
}

/// The slot list `path` names in `sprites`: a sprite's own, or (with `/`)
/// that of one of its slots, and of a slot of that, and so on.
fn slots_at<'a>(sprites: &'a mut [SpriteRule], path: &str) -> Option<&'a mut Vec<Slot>> {
    let mut parts = path.split('/');
    let first = parts.next()?;
    let mut list = &mut sprites.iter_mut().find(|s| s.name == first)?.slots;
    for p in parts {
        list = &mut list.iter_mut().find(|s| s.name == p)?.slots;
    }
    Some(list)
}

/// Reads one `#+` line's words if they are a sprite line: false for any
/// other line, an error for a sprite line it can't read. Each line comes
/// after its sprite's `#+ sprite` line, and a slot after the sprite it
/// holds and the slots its path goes through.
pub(crate) fn line(sprites: &mut Vec<SpriteRule>, w: &[&str], line: usize) -> Result<bool, ()> {
    let sprite = |sprites: &mut Vec<SpriteRule>, name: &str| -> Result<usize, ()> {
        sprites.iter().position(|s| s.name == name).ok_or(())
    };
    match w {
        ["sprite", name, rest @ ..] => {
            let depth = match rest {
                [] => 0,
                ["depth", n] => int(n)?,
                _ => return Err(()),
            };
            if !region_name(name) || sprites.iter().any(|s| s.name == *name) {
                return Err(());
            }
            sprites.push(SpriteRule {
                name: (*name).to_owned(),
                depth,
                anchors: Vec::new(),
                inputs: Vec::new(),
                depths_on: Vec::new(),
                frames: Vec::new(),
                lefts: Vec::new(),
                slots: Vec::new(),
                line,
            });
        }
        ["sprite_anchor", name, builds @ ..] if !builds.is_empty() => {
            let k = sprite(sprites, name)?;
            sprites[k]
                .anchors
                .extend(builds.iter().map(|b| (*b).to_owned()));
        }
        ["sprite_input", name, input, kind, rest @ ..] => {
            let k = sprite(sprites, name)?;
            // A name, not a number: `frame 2` is a frame, `frame two` an
            // input.
            if !region_name(input)
                || input.bytes().all(|b| b.is_ascii_digit())
                || sprites[k].inputs.iter().any(|i| i.name == *input)
            {
                return Err(());
            }
            let kind = match (*kind, rest) {
                ("pose", builds) if !builds.is_empty() => {
                    InputKind::Pose(builds.iter().map(|b| (*b).to_owned()).collect())
                }
                ("claim", w) => InputKind::Claim(found(w)?),
                ("count", w) => InputKind::Count(found(w)?),
                ("counter", [c]) if super::counter_word(c) => InputKind::Counter((*c).to_owned()),
                _ => return Err(()),
            };
            sprites[k].inputs.push(Input {
                name: (*input).to_owned(),
                kind,
                line,
            });
        }
        ["sprite_depth", name, n, "on", ins] => {
            let s = sprite(sprites, name)?;
            let ins: Vec<String> = ins.split('|').map(str::to_owned).collect();
            if !ins
                .iter()
                .all(|i| sprites[s].inputs.iter().any(|x| &x.name == i))
            {
                return Err(());
            }
            sprites[s].depths_on.push((int(n)?, ins));
        }
        ["sprite_frame", name, k, a, ww, h, dx, dy] => {
            let s = sprite(sprites, name)?;
            let k: u32 = k.parse().map_err(|_| ())?;
            if k == 0 || sprites[s].frames.iter().any(|(n, _)| *n == k) {
                return Err(());
            }
            let art = sized(a, ww, h, dx, dy)?;
            sprites[s].frames.push((k, art));
        }
        ["sprite_frame", name, k, "left", a, ww, h, dx, dy] => {
            let s = sprite(sprites, name)?;
            let k: u32 = k.parse().map_err(|_| ())?;
            if k == 0 || sprites[s].lefts.iter().any(|(n, _)| *n == k) {
                return Err(());
            }
            let art = sized(a, ww, h, dx, dy)?;
            sprites[s].lefts.push((k, art));
        }
        ["sprite_slot", path, name, child, rest @ ..] => {
            if !region_name(name) || !sprites.iter().any(|s| s.name == *child) {
                return Err(());
            }
            let mut slot = Slot {
                name: (*name).to_owned(),
                child: (*child).to_owned(),
                under: false,
                at: [0, 0],
                on: Vec::new(),
                frame: FrameBy::Fixed(1),
                slots: Vec::new(),
                line,
            };
            let mut seen: Vec<&str> = Vec::new();
            let mut rest = rest;
            while let [word, more @ ..] = rest {
                if seen.contains(word) {
                    return Err(());
                }
                seen.push(word);
                rest = match (*word, more) {
                    ("under", more) => {
                        slot.under = true;
                        more
                    }
                    ("at", [dx, dy, more @ ..]) => {
                        slot.at = [int(dx)?, int(dy)?];
                        more
                    }
                    ("on", [ins, more @ ..]) => {
                        for i in ins.split('|') {
                            if !region_name(i) {
                                return Err(());
                            }
                            slot.on.push(i.to_owned());
                        }
                        more
                    }
                    ("frame", ["every", n, more @ ..]) => {
                        let n: u64 = n.parse().map_err(|_| ())?;
                        if n == 0 {
                            return Err(());
                        }
                        slot.frame = FrameBy::Every(n);
                        more
                    }
                    ("frame", ["age", n, more @ ..]) if n.parse::<u64>().is_ok() => {
                        let n: u64 = n.parse().map_err(|_| ())?;
                        if n == 0 {
                            return Err(());
                        }
                        slot.frame = FrameBy::Age(n);
                        more
                    }
                    ("frame", ["age", more @ ..]) => {
                        slot.frame = FrameBy::Age(1);
                        more
                    }
                    ("frame", [f, more @ ..]) => {
                        slot.frame = match f.parse::<u32>() {
                            Ok(k) => FrameBy::Fixed(k),
                            Err(_) if *f == "board" => FrameBy::Board,
                            Err(_) if region_name(f) => FrameBy::Input((*f).to_owned()),
                            Err(_) => return Err(()),
                        };
                        more
                    }
                    _ => return Err(()),
                };
            }
            let list = slots_at(sprites, path).ok_or(())?;
            if list.iter().any(|s| s.name == *name) {
                return Err(());
            }
            list.push(slot);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// What is wrong with a theme's sprites that its lines alone show, each
/// with the line it is about (`gp theme look check`): a sprite that holds
/// itself through its slots, a slot's `on` or `frame` input the anchored
/// sprite at its top hasn't got, a frame a slot shows that its sprite has
/// no picture for (a fixed frame, or for an input, frame 1 and any frame
/// between two it has), and a part no anchored sprite holds, which is
/// never drawn.
#[must_use]
pub fn problems(rules: &[SpriteRule]) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let find = |name: &str| rules.iter().position(|s| s.name == name);
    // Frames missing from a sprite's own: one between two it has.
    for s in rules {
        let mut ks: Vec<u32> = s.frames.iter().map(|(k, _)| *k).collect();
        ks.sort_unstable();
        if let Some(&top) = ks.last() {
            let gaps: Vec<String> = (1..top)
                .filter(|k| !ks.contains(k))
                .map(|k| k.to_string())
                .collect();
            if !gaps.is_empty() {
                out.push((
                    s.line,
                    format!(
                        "sprite {} has frames up to {top} and none for {}: on those it draws nothing of its own",
                        s.name,
                        gaps.join(", ")
                    ),
                ));
            }
        }
    }
    let mut held = vec![false; rules.len()];
    // Each anchored sprite's slots, walked whole: the inputs are the top's.
    fn walk(
        rules: &[SpriteRule],
        top: &SpriteRule,
        slots: &[Slot],
        path: &mut Vec<usize>,
        held: &mut [bool],
        out: &mut Vec<(usize, String)>,
    ) {
        for slot in slots {
            let has = |i: &str| top.inputs.iter().any(|x| x.name == i);
            for i in &slot.on {
                if !has(i) {
                    out.push((
                        slot.line,
                        format!(
                            "slot {} is drawn on input {i}, which sprite {} (its anchored sprite) hasn't got, so it is never drawn there",
                            slot.name, top.name
                        ),
                    ));
                }
            }
            let Some(c) = rules.iter().position(|s| s.name == slot.child) else {
                continue;
            };
            let child = &rules[c];
            let has_frame = |k: u32| child.frames.iter().any(|(n, _)| *n == k);
            match &slot.frame {
                FrameBy::Fixed(k) if !has_frame(*k) => out.push((
                    slot.line,
                    format!(
                        "slot {} shows frame {k} of sprite {}, which has no picture for it",
                        slot.name, child.name
                    ),
                )),
                FrameBy::Input(i) if !has(i) => out.push((
                    slot.line,
                    format!(
                        "slot {} takes its frame from input {i}, which sprite {} (its anchored sprite) hasn't got",
                        slot.name, top.name
                    ),
                )),
                FrameBy::Board
                    if !slot.on.iter().any(|i| {
                        top.inputs.iter().any(|x| {
                            &x.name == i
                                && matches!(x.kind, InputKind::Claim(_) | InputKind::Count(_))
                        })
                    }) =>
                {
                    out.push((
                        slot.line,
                        format!(
                            "slot {} takes its frame from the board, and none of its `on` inputs finds a body (`claim` or `count`), so it is never drawn",
                            slot.name
                        ),
                    ));
                }
                FrameBy::Board if !child.frames.is_empty() && !has_frame(1) => out.push((
                    slot.line,
                    format!(
                        "slot {} takes its frame from the board, and sprite {} has no frame 1",
                        slot.name, child.name
                    ),
                )),
                FrameBy::Every(_) | FrameBy::Age(_) if child.frames.is_empty() => out.push((
                    slot.line,
                    format!(
                        "slot {}'s frames run by themselves, and sprite {} has none, so it draws nothing",
                        slot.name, child.name
                    ),
                )),
                FrameBy::Input(i) if !has_frame(1) && !child.frames.is_empty() => out.push((
                    slot.line,
                    format!(
                        "slot {} takes its frame from input {i}, and sprite {} has no frame 1",
                        slot.name, child.name
                    ),
                )),
                _ => {}
            }
            if path.contains(&c) {
                out.push((
                    slot.line,
                    format!(
                        "slot {} holds sprite {}, which holds it: the sprites go round, and the page stops after {MAX_DEPTH}",
                        slot.name, child.name
                    ),
                ));
                continue;
            }
            held[c] = true;
            path.push(c);
            let inner: Vec<Slot> = child.slots.iter().chain(&slot.slots).cloned().collect();
            walk(rules, top, &inner, path, held, out);
            path.pop();
        }
    }
    for (k, s) in rules.iter().enumerate() {
        if s.anchors.is_empty() {
            continue;
        }
        let mut path = vec![k];
        walk(rules, s, &s.slots, &mut path, &mut held, &mut out);
    }
    for (k, s) in rules.iter().enumerate() {
        if s.anchors.is_empty() && !held[k] && find(&s.name).is_some() {
            out.push((
                s.line,
                format!(
                    "sprite {} has no anchor and no anchored sprite holds it in a slot, so it is never drawn",
                    s.name
                ),
            ));
        }
    }
    // One message a line and problem.
    out.sort();
    out.dedup();
    out
}

/// Whether the game's picture `file` is the one `name` names: that name,
/// or, for a name with no colour bank (`sprite-ENTITY-CODE`), that name in
/// any bank (`NAME@0` to `NAME@3`, as a board names a sprite of a bank).
#[must_use]
pub fn names_picture(name: &str, file: &str) -> bool {
    file == name
        || (!name.contains('@')
            && file
                .strip_prefix(name)
                .and_then(|r| r.strip_prefix('@'))
                .is_some_and(|b| b.len() == 1 && b.as_bytes()[0].is_ascii_digit()))
}

/// An input resolved against the build's pictures.
#[derive(Debug, Clone, PartialEq, Eq)]
enum InputAt {
    Pose(Vec<bool>),
    Find {
        pics: Vec<bool>,
        dx: i64,
        y: [i64; 2],
        left: Option<i64>,
        count: bool,
    },
    Counter(String),
}

/// The sprites resolved against a presentation: each picture's anchored
/// sprite, each sprite's inputs and frames by the build's and the look's
/// numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SpritesAt {
    /// By the build's picture: the first sprite anchored on it.
    anchor: Vec<Option<usize>>,
    /// By sprite.
    inputs: Vec<Vec<InputAt>>,
    /// By sprite: each frame's number and its art.
    frames: Vec<Vec<(u32, Placed)>>,
    /// By sprite: each frame's number and its art facing left.
    lefts: Vec<Vec<(u32, Placed)>>,
}

/// A frame's sprites: by body, the sprite anchored on it and its inputs'
/// values; by body, whether a sprite claims it; by body, for each of its
/// sprite's inputs, the first body a `claim` or `count` found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Live {
    pub(super) at: Vec<Option<(usize, Vec<i64>)>>,
    pub(super) claimed: Vec<bool>,
    pub(super) found: Vec<Vec<Option<usize>>>,
}

/// The two clocks a part's own frames run by (`frame every`, `frame
/// age`): the look's clock, the frames the painter has stepped, and the
/// anchor's age, the frames its body has shown its picture. Both come
/// from the one painter the page and every native render draw with
/// ([`super::Painter`]), so a clip replays the same frames everywhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Time {
    pub clock: u64,
    pub age: u64,
}

/// What a slot's `on` and `frame` read, for one anchored sprite.
struct By<'a> {
    value: &'a dyn Fn(&str) -> i64,
    body: &'a dyn Fn(&[String]) -> Option<usize>,
    time: Time,
}

/// The frame a part that runs by itself shows at `t` on its clock, its
/// frames 1 to `last` each held `n`: over and over (`cycle`), or once and
/// then the last held. 0 (nothing) for a sprite with no frames.
#[must_use]
pub fn run_frame(t: u64, n: u64, last: u64, cycle: bool) -> i64 {
    if last == 0 {
        return 0;
    }
    let step = t / n.max(1);
    let k = if cycle {
        step % last + 1
    } else {
        (step + 1).min(last)
    };
    i64::try_from(k).unwrap_or(0)
}

/// One picture of a sprite's parts: its point from the anchor's, its
/// picture (None: the theme's own for the body it stands for), whether it
/// is a frame's own picture facing left, drawn as it is, and for a `frame
/// board` part the body it is drawn as, at that body's place.
pub(super) type Part = ([i64; 2], Option<Placed>, bool, Option<usize>);

/// The value of counter `c`, by `holds`' answers: the largest V for which
/// `c >= V` holds, 0 for a counter it holds nothing of.
fn counter_value(c: &str, holds: Holds) -> i64 {
    if !holds(c, ">=", i64::MIN) {
        return 0;
    }
    let (mut lo, mut hi) = (i128::from(i64::MIN), i128::from(i64::MAX));
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if holds(c, ">=", mid as i64) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo as i64
}

impl SpritesAt {
    pub(super) fn new(rules: &[SpriteRule], p: &Present, file: &dyn Fn(&str) -> u32) -> Self {
        if rules.is_empty() {
            return SpritesAt::default();
        }
        let n = p.pictures.len();
        let set = |names: &[&str]| -> Vec<bool> {
            p.pictures
                .iter()
                .map(|x| names.iter().any(|b| names_picture(b, &x.file)))
                .collect()
        };
        let mut anchor = vec![None; n];
        for (k, s) in rules.iter().enumerate() {
            let names: Vec<&str> = s.anchors.iter().map(String::as_str).collect();
            for (i, on) in set(&names).into_iter().enumerate() {
                if on && anchor[i].is_none() {
                    anchor[i] = Some(k);
                }
            }
        }
        let inputs = rules
            .iter()
            .map(|s| {
                s.inputs
                    .iter()
                    .map(|i| match &i.kind {
                        InputKind::Pose(v) => {
                            let v: Vec<&str> = v.iter().map(String::as_str).collect();
                            InputAt::Pose(set(&v))
                        }
                        InputKind::Claim(f) | InputKind::Count(f) => InputAt::Find {
                            pics: set(&[f.build.as_str()]),
                            dx: f.dx,
                            y: f.y,
                            left: f.left,
                            count: matches!(i.kind, InputKind::Count(_)),
                        },
                        InputKind::Counter(c) => InputAt::Counter(c.clone()),
                    })
                    .collect()
            })
            .collect();
        let placed = |v: &[(u32, Sized)]| -> Vec<(u32, Placed)> {
            v.iter()
                .map(|(k, a)| {
                    let p = Placed {
                        file: file(&a.art),
                        size: a.size,
                        offset: a.offset,
                        transform: None,
                    };
                    (*k, p)
                })
                .collect()
        };
        let frames = rules.iter().map(|s| placed(&s.frames)).collect();
        let lefts = rules.iter().map(|s| placed(&s.lefts)).collect();
        SpritesAt {
            anchor,
            inputs,
            frames,
            lefts,
        }
    }

    /// The sprites of scene `s` this frame: each body showing an anchor's
    /// picture, its inputs' values (`counters` answering a counter's
    /// tests), and the bodies their claims and counts find.
    pub(super) fn live(&self, s: &Scene, counters: Holds) -> Live {
        let n = s.bodies.len();
        let mut live = Live {
            at: vec![None; n],
            claimed: vec![false; n],
            found: vec![Vec::new(); n],
        };
        if self.inputs.is_empty() {
            return live;
        }
        let is = |v: &[bool], pic: u32| v.get(pic as usize).copied().unwrap_or(false);
        for (i, b) in s.bodies.iter().enumerate() {
            let Some(d) = b else { continue };
            let Some(k) = self.anchor.get(d.pic as usize).copied().flatten() else {
                continue;
            };
            let mut values = Vec::new();
            let mut found = Vec::new();
            for input in &self.inputs[k] {
                let mut first = None;
                let v = match input {
                    InputAt::Pose(v) => i64::from(is(v, d.pic)),
                    InputAt::Counter(c) => counter_value(c, counters),
                    InputAt::Find {
                        pics,
                        dx,
                        y,
                        left,
                        count,
                    } => {
                        // The board's offset, not turned with the anchor.
                        let dx = if d.flip_x { left.unwrap_or(*dx) } else { *dx };
                        let mut ys = Vec::new();
                        for (j, o) in s.bodies.iter().enumerate() {
                            let Some(o) = o else { continue };
                            if j == i
                                || !is(pics, o.pic)
                                || o.x != d.x + dx
                                || !(y[0]..=y[1]).contains(&(o.y - d.y))
                            {
                                continue;
                            }
                            live.claimed[j] = true;
                            first.get_or_insert(j);
                            ys.push(o.y);
                        }
                        ys.sort_unstable();
                        ys.dedup();
                        if *count {
                            ys.len() as i64
                        } else {
                            i64::from(!ys.is_empty())
                        }
                    }
                };
                values.push(v);
                found.push(first);
            }
            live.at[i] = Some((k, values));
            live.found[i] = found;
        }
        live
    }

    /// The depth body `i` is drawn at: its sprite's (the first
    /// `sprite_depth` whose input holds, else its own), 0 for a body that
    /// anchors none.
    pub(super) fn depth(rules: &[SpriteRule], live: &Live, i: usize) -> i64 {
        let Some((k, values)) = live.at.get(i).and_then(Option::as_ref) else {
            return 0;
        };
        let r = &rules[*k];
        let holds = |name: &String| {
            r.inputs
                .iter()
                .position(|x| &x.name == name)
                .and_then(|j| values.get(j))
                .is_some_and(|v| *v != 0)
        };
        r.depths_on
            .iter()
            .find(|(_, ins)| ins.iter().any(holds))
            .map_or(r.depth, |(n, _)| *n)
    }

    /// The pictures of the parts of sprite `k` (anchored, its inputs'
    /// values `values`), each with its point from the anchor's: its
    /// `under` slots' (with `under`), or its other slots' (without), each
    /// slot drawn whole, in order.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn parts(
        &self,
        rules: &[SpriteRule],
        k: usize,
        values: &[i64],
        found: &[Option<usize>],
        time: Time,
        under: bool,
        left: bool,
    ) -> Vec<Part> {
        let at = |name: &str| rules[k].inputs.iter().position(|i| i.name == name);
        let value = |name: &str| at(name).and_then(|j| values.get(j).copied()).unwrap_or(0);
        // The body a `frame board` slot is drawn as: the first its `on`
        // inputs found.
        let body = |on: &[String]| {
            on.iter()
                .find_map(|i| at(i).and_then(|j| found.get(j).copied().flatten()))
        };
        let mut shown = Vec::new();
        for slot in rules[k].slots.iter().filter(|s| s.under == under) {
            let by = By {
                value: &value,
                body: &body,
                time,
            };
            self.slot_parts(rules, slot, [0, 0], &by, 1, &mut shown);
        }
        // Each sprite in its frame: facing left, the frame's own left
        // picture if it has one, else the frame's.
        let pick = |v: &[(u32, Placed)], frame: i64| {
            v.iter()
                .find(|(n, _)| i64::from(*n) == frame)
                .map(|(_, p)| *p)
        };
        shown
            .into_iter()
            .filter_map(|(at, child, frame, board)| {
                if let Some(b) = board {
                    // Where the board draws it, turned as it is: its
                    // frame 1 is placed as a `pic` line places its art.
                    let p = pick(&self.frames[child], 1);
                    if p.is_none() && !self.frames[child].is_empty() {
                        return None;
                    }
                    return Some((at, p, false, Some(b)));
                }
                let own = left.then(|| pick(&self.lefts[child], frame)).flatten();
                own.map(|p| (at, Some(p), true, None)).or_else(|| {
                    pick(&self.frames[child], frame).map(|p| (at, Some(p), false, None))
                })
            })
            .collect()
    }

    /// One slot drawn whole from its parent's point `at`: its sprite's
    /// `under` slots and the slot's own, its sprite in its frame, its other
    /// slots.
    fn slot_parts(
        &self,
        rules: &[SpriteRule],
        slot: &Slot,
        at: [i64; 2],
        by: &By,
        depth: usize,
        out: &mut Vec<([i64; 2], usize, i64, Option<usize>)>,
    ) {
        let value = by.value;
        if depth > MAX_DEPTH || (!slot.on.is_empty() && slot.on.iter().all(|i| value(i) == 0)) {
            return;
        }
        let Some(child) = rules.iter().position(|s| s.name == slot.child) else {
            return;
        };
        let last = rules[child]
            .frames
            .iter()
            .map(|(k, _)| u64::from(*k))
            .max()
            .unwrap_or(0);
        let (frame, board) = match &slot.frame {
            FrameBy::Fixed(k) => (i64::from(*k), None),
            FrameBy::Input(i) => (value(i), None),
            FrameBy::Board => match (by.body)(&slot.on) {
                Some(b) => (1, Some(b)),
                // Found nothing to be drawn as: nothing of it.
                None => return,
            },
            FrameBy::Every(n) => (run_frame(by.time.clock, *n, last, true), None),
            FrameBy::Age(n) => (run_frame(by.time.age, *n, last, false), None),
        };
        let here = [at[0] + slot.at[0], at[1] + slot.at[1]];
        let inner = || rules[child].slots.iter().chain(&slot.slots);
        for s in inner().filter(|s| s.under) {
            self.slot_parts(rules, s, here, by, depth + 1, out);
        }
        out.push((here, child, frame, board));
        for s in inner().filter(|s| !s.under) {
            self.slot_parts(rules, s, here, by, depth + 1, out);
        }
    }
}

/// A part's draw for a body drawn at `[ax, ay]` (window pixels) whose own
/// picture is `bw` wide, mirrored with it when `flip_x`, in [`ART_SUB`]
/// parts. A frame's left picture takes the mirrored place unmirrored. None
/// for a `frame board` part, which the caller draws as its body.
pub(super) fn part_draw(
    part: &Part,
    d: &Draw,
    ax: i64,
    ay: i64,
    bw: i64,
    flip_x: bool,
) -> Option<super::ArtDraw> {
    let u = ART_SUB;
    let ([lx, ly], p, as_is, None) = *part else {
        return None;
    };
    let p = p?;
    let x = if flip_x {
        ax + bw - lx - p.offset[0] - p.size[0]
    } else {
        ax + lx + p.offset[0]
    };
    let mut e = super::ArtDraw::new(
        super::Src::Art(p.file),
        x * u,
        (ay + ly + p.offset[1]) * u,
        p.size[0] * u,
        p.size[1] * u,
    );
    e.flip_x = flip_x && !as_is;
    e.flip_y = d.flip_y;
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<SpriteRule> {
        let mut v = Vec::new();
        for (n, l) in text.lines().enumerate() {
            let w: Vec<&str> = l.split_whitespace().collect();
            assert!(line(&mut v, &w, n + 1).unwrap(), "{l}");
        }
        v
    }

    #[test]
    fn a_frame_missing_an_input_not_there_a_loop_and_a_part_never_held_are_told() {
        let rules = read(
            "sprite cup\n\
             sprite_frame cup 1 art/cup-1.png 16 16 0 0\n\
             sprite_frame cup 3 art/cup-3.png 16 16 0 0\n\
             sprite lid\n\
             sprite_frame lid 1 art/lid.png 16 16 0 0\n\
             sprite_slot lid inner lid\n\
             sprite spare\n\
             sprite frog\n\
             sprite_anchor frog sprite-frog-1f@0\n\
             sprite_input frog sipping pose sprite-frog-1f@0\n\
             sprite_slot frog mug cup on sipping|hopping frame level\n\
             sprite_slot frog hat cup frame 2\n\
             sprite_slot frog top lid",
        );
        let p: Vec<String> = problems(&rules).into_iter().map(|(_, m)| m).collect();
        let has = |s: &str| p.iter().any(|m| m.contains(s));
        assert!(has("sprite cup has frames up to 3 and none for 2"), "{p:?}");
        assert!(has("on input hopping"), "{p:?}");
        assert!(has("from input level"), "{p:?}");
        assert!(has("shows frame 2 of sprite cup"), "{p:?}");
        assert!(has("the sprites go round"), "{p:?}");
        assert!(has("sprite spare has no anchor"), "{p:?}");
        assert!(!has("sprite cup has no anchor"), "{p:?}");
    }

    #[test]
    fn sprites_whose_lines_hold_together_have_no_problem() {
        let rules = read(
            "sprite cup\n\
             sprite_frame cup 1 art/cup-1.png 16 16 0 0\n\
             sprite_frame cup 2 art/cup-2.png 16 16 0 0\n\
             sprite frog\n\
             sprite_anchor frog sprite-frog-1f@0\n\
             sprite_input frog level count sprite-drop-15 at 6 -8..0\n\
             sprite_slot frog mug cup on level frame level",
        );
        assert_eq!(problems(&rules), Vec::new());
    }
}
