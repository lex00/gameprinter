//! A theme element's record: what made one picture of a theme that is not
//! a pose's, or one group of pictures made together (docs/theme-kit.md,
//! "Elements"; docs/formats/element.md; GitHub issue 101).
//!
//! One file an element, `GAME/themes/NAME-src/elements/ID.toml`, format
//! `gp-element 2` (the picture record, [`crate::picture`]): where its pixels came from (`[source]`, one of four
//! kinds), the steps that turn them into the theme's files (`[[step]]`, a
//! closed set, one of which runs a kept script), the files it writes with
//! their sha256 (`[[output]]`), the approval, and for an adopted record
//! the decision that it is kept as shipped (`[kept]`). This module is the
//! format: it reads, writes and checks a record. It runs no step: gp-cli's
//! `theme_ops` and `theme_script` do, for `gp theme element build` and
//! `check`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::pose::LayerVersion;

/// The record format this writes, the file's first line: version 2 is the
/// one picture record ([`crate::picture`]; GitHub issue 206), and version 1,
/// this record as it was before, still reads.
pub const FORMAT: &str = "gp-element 2";
/// What a field says when nothing recorded it. A field is never left out.
pub const UNKNOWN: &str = "unknown";
/// The picture an output or a step takes when it is the source's own.
pub const SOURCE: &str = "source";
/// What an adopted record's output is from: the file as the theme ships
/// it, the only pixels there are.
pub const SHIPPED: &str = "shipped";

/// An element's record, `SRC/elements/ID.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// Its name, the file's too: lower-case letters, digits, `-`, `_`, `.`.
    pub id: String,
    /// The scene of the theme's prompt layers it belongs to, or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene: String,
    /// A person's words about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What the picture is to the theme, where the source does not say or
    /// says otherwise: `gp theme catalogue` reads it. Left out, a prompt's
    /// picture is an item, a drawn or derived one a building block and an
    /// adopted one of no known class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    pub source: Source,
    #[serde(default, rename = "step", skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Output>,
    /// What an output is shown with when a person judges it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown_with: Vec<ShownWith>,
    /// How near the picture it replaces a new candidate has to land.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<FitRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approved>,
    /// An adopted record only: the decision that its pictures are kept as
    /// the theme ships them and counted, not made again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Kept>,
    /// An approved prompt record only: each time the owner kept what is
    /// approved over candidates made after the approval
    /// (`[[turned_down]]`; `gp theme pending say --keep-approved` and the
    /// pending page's KEEP APPROVED). It approves nothing; the candidates
    /// it names no longer wait for a verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turned_down: Vec<crate::pose::TurnedDown>,
    /// What a person did to the picture by hand after the call that made
    /// it (crate::picture::Hand; GitHub issue 298).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hand: Vec<crate::picture::Hand>,
    /// Fields a gp that does not know them keeps and does not refuse
    /// (crate::picture::Picture::optional).
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub optional: serde_json::Map<String, serde_json::Value>,
}

/// A picture an output is shown with when a person judges it
/// (`[[shown_with]]`; GitHub issue 139): a handle on a barrel, a sprite
/// that sits on a room piece. It changes nothing a build or an approval
/// writes. The view that draws it is gp-cli's `theme_element_place`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownWith {
    /// The output it is shown with, by its file. Left out, the record's
    /// first output.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
    /// The picture, a file of the theme's `theme/` folder
    /// (`pieces/room/handle.png`). Another element's output is such a file.
    pub picture: String,
    /// Its top left against the output's top left, in the theme's pixels.
    /// Either may be negative.
    pub at: [i32; 2],
    /// Whether it is drawn over the output. Left out, it is. `false`
    /// draws it under.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub over: bool,
    /// Whether it is drawn mirrored left to right, as the board draws a
    /// sprite on a mirrored wall (a tap on a bar's left end). Left out, it
    /// is not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

fn yes() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_yes(b: &bool) -> bool {
    *b
}

/// The decision that an adopted record's pictures are kept as shipped:
/// who decided, when and why (the owner 2026-12-02: a picture may be kept
/// as it ships and counted, not remade). It holds for the files as the
/// record's hashes name them: a file that changed since is `adopted,
/// changed`, and not kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Who decided, a word such as `owner`.
    pub by: String,
    /// The day of the decision, `YYYY-MM-DD`.
    pub at: String,
    /// Why, in words.
    pub why: String,
}

/// Whether `s` is a day as a record writes one: `YYYY-MM-DD`, a month
/// from 01 to 12 and a day from 01 to 31.
pub fn date_ok(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    let number = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && (1..=12).contains(&number(5..7))
        && (1..=31).contains(&number(8..10))
}

impl Kept {
    /// What is wrong with the table's own fields, each fault a line; empty
    /// when it is sound.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.by.trim().is_empty() {
            out.push("kept.by is empty: who decided, a word such as \"owner\"".to_owned());
        }
        if !date_ok(&self.at) {
            out.push(format!("kept.at is {:?}, not a day as YYYY-MM-DD", self.at));
        }
        if self.why.trim().is_empty() {
            out.push("kept.why is empty: why it is kept as shipped, in words".to_owned());
        }
        out
    }

    /// The decision in a line: `by owner on 2026-12-02: WHY`.
    pub fn words(&self) -> String {
        format!("by {} on {}: {}", self.by, self.at, self.why)
    }
}

/// What an element's picture is to the theme, as a record may say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// A thing of the game with a look of its own: a lamp, a barrel.
    Item,
    /// A piece other pictures are made of or laid from: a tile, a swatch.
    Block,
}

impl Class {
    /// The class's name, as the record writes it.
    pub fn word(self) -> &'static str {
        match self {
            Class::Item => "item",
            Class::Block => "block",
        }
    }
}

/// What a prompt record asks of a candidate's fit ([`Fit`]): a candidate
/// under either is marked, never dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitRule {
    /// The least share of the two silhouettes they must have in common, in
    /// thousandths (800 is four fifths).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_iou: Option<u32>,
    /// The most pixels the solid box may move or change size by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_box_shift: Option<u32>,
}

/// Where an element's pixels came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A paid call to an image model.
    Prompt(Prompt),
    /// Drawn by gp from a closed list of shapes.
    Drawn(Drawn),
    /// Made from other pictures by the steps alone.
    Derived(Derived),
    /// A file the theme ships that gp cannot make again.
    Adopted(Adopted),
}

impl Source {
    /// The kind's name, as the record writes it.
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Prompt(_) => "prompt",
            Source::Drawn(_) => "drawn",
            Source::Derived(_) => "derived",
            Source::Adopted(_) => "adopted",
        }
    }
}

/// A prompt source: all that a call sent and what came back. A field
/// nothing recorded is the string `unknown`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub model: String,
    /// The model's own version where the service names one, else the
    /// service's API version and the model (`runway 2024-11-06
    /// seedream5.5`): what a regenerate holds the model to (GitHub issue
    /// 179). Left out when nothing recorded it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_version: String,
    /// The seed the call sent, where the model takes one; left out when
    /// none was sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub ratio: String,
    pub quality: String,
    /// The composed prompt, whole.
    pub prompt: String,
    /// The call's key in the run's ledger.
    pub call: String,
    /// The result's sha256; its bytes are `elements/kept/SHA.png`.
    pub result: String,
    /// The element's own layer parts, by part.
    #[serde(default)]
    pub own: BTreeMap<String, String>,
    /// Each shared layer the prompt held, by the sha256 of that version in
    /// the layers' history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerVersion>,
    #[serde(default, rename = "reference", skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    /// The approved candidate's nudge, when it had one: applied to each
    /// output after the steps, as the candidate's was. Left out when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nudge: Option<Nudge>,
}

/// A move and a scale the owner gave a candidate by hand on the page
/// (GitHub issue 142), applied to each output after the record's steps:
/// the output's solid pixels' box is scaled by `scale` percent about its
/// middle, then the whole picture moved `by` pixels of the output (x right,
/// y down) on a canvas of the same size, what goes past an edge cut off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nudge {
    #[serde(default)]
    pub by: [i32; 2],
    #[serde(default = "full_scale")]
    pub scale: u32,
}

fn full_scale() -> u32 {
    100
}

/// The smallest and largest a nudge's scale may be, in percent.
pub const NUDGE_SCALE: (u32, u32) = (25, 400);

/// The furthest a nudge may move a picture, either way, in pixels.
pub const NUDGE_BY_MAX: i32 = 4096;

impl Nudge {
    /// None for a nudge that changes nothing.
    pub fn some(self) -> Option<Self> {
        (self.by != [0, 0] || self.scale != 100).then_some(self)
    }

    /// What is wrong with it, if anything.
    pub fn problem(&self) -> Option<String> {
        if self.scale < NUDGE_SCALE.0 || self.scale > NUDGE_SCALE.1 {
            return Some(format!(
                "its scale is {}%, not from {}% to {}%",
                self.scale, NUDGE_SCALE.0, NUDGE_SCALE.1
            ));
        }
        if self.by.iter().any(|v| v.abs() > NUDGE_BY_MAX) {
            return Some(format!(
                "it moves {},{}: past {NUDGE_BY_MAX} pixels either way",
                self.by[0], self.by[1]
            ));
        }
        None
    }
}

/// One reference a call sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub tag: String,
    pub sha256: String,
    /// Where it came from: `element:ID#FILE`, `theme:FILE`,
    /// `pose:CELL@SHA`, `file:PATH` or `unknown`; or `outline:` before
    /// one of those, for the silhouette gp draws of that file, which is
    /// then what `sha256` is of.
    pub from: String,
    /// An `outline:` reference only: the sha256 of the file the
    /// silhouette was drawn from, as it was then. Left out when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_sha256: String,
}

/// A drawn source: a canvas and shapes in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawn {
    /// Width and height.
    pub canvas: [u32; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw: Vec<Shape>,
}

/// The widest a drawn line or a shape's outline is, in pixels.
pub const DRAW_WIDTH_MAX: u32 = 8;

/// The largest number a drawn shape's point or box may hold, either side
/// of zero: what keeps a drawing's whole-number arithmetic far inside an
/// i64 and a line's walk short.
pub const DRAW_COORD_MAX: i32 = 16384;

/// One shape of a drawn source. Coordinates are whole pixels, a box is
/// `[x, y, w, h]`, a colour `RRGGBB` or `RRGGBBAA`. gp-cli's
/// `theme_ops::draw` draws them, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    /// The whole canvas in one colour: a flat swatch is this alone.
    Fill { color: String },
    /// A box. With `outline`, its border `outline_width` pixels deep
    /// (left out: 1) is in that colour and the rest in `color`.
    Rect {
        at: [i32; 4],
        color: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        outline: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline_width: Option<u32>,
    },
    RoundedRect {
        at: [i32; 4],
        radius: u32,
        color: String,
    },
    /// The ellipse a box holds, with an outline as a rect's.
    Ellipse {
        at: [i32; 4],
        color: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        outline: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline_width: Option<u32>,
    },
    /// From one pixel to another, both drawn, `width` pixels wide (1 to
    /// [`DRAW_WIDTH_MAX`]).
    Line {
        from: [i32; 2],
        to: [i32; 2],
        width: u32,
        color: String,
    },
    /// Part of the ellipse in the box, from `start` to `end` in degrees.
    Arc {
        at: [i32; 4],
        start: i32,
        end: i32,
        width: u32,
        color: String,
    },
    /// The pixels inside a closed line through `points`, each a pixel,
    /// and on it. With `outline`, the line itself is in that colour.
    Polygon {
        points: Vec<[i32; 2]>,
        color: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        outline: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline_width: Option<u32>,
    },
    /// One pixel.
    Point { at: [i32; 2], color: String },
}

/// Every shape's name, the closed set.
pub const SHAPES: [&str; 8] = [
    "fill",
    "rect",
    "rounded_rect",
    "ellipse",
    "line",
    "arc",
    "polygon",
    "point",
];

impl Shape {
    /// The shape's name, as the record writes it.
    pub fn word(&self) -> &'static str {
        match self {
            Shape::Fill { .. } => "fill",
            Shape::Rect { .. } => "rect",
            Shape::RoundedRect { .. } => "rounded_rect",
            Shape::Ellipse { .. } => "ellipse",
            Shape::Line { .. } => "line",
            Shape::Arc { .. } => "arc",
            Shape::Polygon { .. } => "polygon",
            Shape::Point { .. } => "point",
        }
    }

    /// What is wrong with the shape's own numbers and colours, each fault
    /// a line: a colour that isn't one, a box with no width or height, a
    /// width out of its range, an outline's width with no outline, a
    /// polygon of under three points, a number past [`DRAW_COORD_MAX`].
    /// Empty when the shape is sound.
    pub fn problems(&self) -> Vec<String> {
        type Outline<'a> = Option<(&'a String, Option<u32>)>;
        let mut out = Vec::new();
        let (color, at, outline): (&String, Option<&[i32; 4]>, Outline) = match self {
            Shape::Fill { color } | Shape::Line { color, .. } | Shape::Point { color, .. } => {
                (color, None, None)
            }
            Shape::Rect {
                at,
                color,
                outline,
                outline_width,
            }
            | Shape::Ellipse {
                at,
                color,
                outline,
                outline_width,
            } => (color, Some(at), Some((outline, *outline_width))),
            Shape::RoundedRect { at, color, .. } | Shape::Arc { at, color, .. } => {
                (color, Some(at), None)
            }
            Shape::Polygon {
                color,
                outline,
                outline_width,
                ..
            } => (color, None, Some((outline, *outline_width))),
        };
        if !color_ok(color) {
            out.push(format!("{color:?} is not a colour (RRGGBB or RRGGBBAA)"));
        }
        if at.is_some_and(|[_, _, w, h]| *w <= 0 || *h <= 0) {
            out.push("its box has no width or height".to_owned());
        }
        if let Some((colour, width)) = outline {
            if !colour.is_empty() && !color_ok(colour) {
                out.push(format!(
                    "its outline {colour:?} is not a colour (RRGGBB or RRGGBBAA)"
                ));
            }
            match width {
                Some(_) if colour.is_empty() => {
                    out.push("`outline_width` is given without `outline`, its colour".to_owned());
                }
                Some(n) if n == 0 || n > DRAW_WIDTH_MAX => out.push(format!(
                    "its outline_width is {n}, not from 1 to {DRAW_WIDTH_MAX}"
                )),
                _ => {}
            }
        }
        if let Shape::Line { width, .. } | Shape::Arc { width, .. } = self
            && (*width == 0 || *width > DRAW_WIDTH_MAX)
        {
            out.push(format!(
                "its width is {width}, not from 1 to {DRAW_WIDTH_MAX}"
            ));
        }
        if matches!(self, Shape::Polygon { points, .. } if points.len() < 3) {
            out.push("a polygon has three points or more".to_owned());
        }
        let numbers: Vec<i32> = match self {
            Shape::Fill { .. } => Vec::new(),
            Shape::Line { from, to, .. } => [*from, *to].concat(),
            Shape::Point { at, .. } => at.to_vec(),
            Shape::Polygon { points, .. } => points.concat(),
            _ => at.map(|a| a.to_vec()).unwrap_or_default(),
        };
        if numbers
            .iter()
            .any(|n| !(-DRAW_COORD_MAX..=DRAW_COORD_MAX).contains(n))
        {
            out.push(format!(
                "a number of its place or size is past {DRAW_COORD_MAX} either side of 0"
            ));
        }
        out
    }
}

/// A derived source: the pictures the steps start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    #[serde(default, rename = "input", skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
}

/// One input of a derived source. Its hash is what lets a check say an
/// input changed since the element was built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// The name the steps and outputs take it by.
    pub name: String,
    pub sha256: String,
    /// `element:ID#FILE`, `pose:CELL@SHA` or `theme:FILE`.
    pub from: String,
}

/// Why a picture was adopted and not given a recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Made or edited by hand.
    Hand,
    /// Made by a script gp does not run.
    Script,
    /// Nothing kept says how it was made.
    Lost,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Hand => "hand",
            Why::Script => "script",
            Why::Lost => "lost",
        }
    }
}

/// An adopted source: gp cannot make the picture again. Its outputs keep
/// the shipped files' hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adopted {
    pub why: Why,
    /// What made it: a script's path under the source folder, or words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made_by: String,
    /// That script's sha256, when `made_by` is a file kept there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script_sha256: String,
    /// What an import found near it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<Near>,
}

/// The nearest recipe an import found for an adopted picture: steps on a
/// kept sample that give all but `pixels` of its `of` pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Near {
    /// The sample the steps start from, as an input's `from` names one.
    pub sample: String,
    pub sha256: String,
    /// How many pixels differ, and of how many.
    pub pixels: u64,
    pub of: u64,
    #[serde(default, rename = "step", skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// A scale step's filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    /// The source pixel under each output pixel's centre.
    Nearest,
    /// The mean of the source pixels each output pixel covers.
    Box,
    Bilinear,
    /// What `gp theme look cut` shrinks with: one scale both ways to fit
    /// the size, standing on the bottom, centred; a pixel is solid when
    /// half its area is the object and takes the mean of the object's
    /// pixels only; lone pixels dropped.
    AreaHard,
    Lanczos3,
}

/// One picture a script step is given, as a file `name` in its input
/// folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptInput {
    /// The file's name in the input folder (`plank.png`).
    pub name: String,
    /// `element:ID#FILE`, `pose:CELL@SHA` or `theme:FILE` as a derived
    /// source's input, `file:PATH` under the source folder, or
    /// `picture:NAME` for a picture of this record made before the step.
    pub from: String,
    /// The file's sha256 when the element was built, or `unknown`.
    pub sha256: String,
}

/// One picture a script step must write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptOutput {
    /// The name later steps and outputs take it by.
    pub name: String,
    /// The PNG it writes, from its working folder.
    pub file: String,
}

/// The seconds a script step may run when it names none.
pub const SCRIPT_TIMEOUT_S: u32 = 120;

/// A flip step's direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Across {
    /// Left to right.
    X,
    /// Top to bottom.
    Y,
}

/// What a cut step with none or more than one of its three fields is
/// told, by `problems` and by the step when it runs.
pub const CUT_ONE_OF: &str = "it takes one of `box`, `object` and `objects`";

/// Which objects a cut step's `objects` takes together. One word today;
/// another is refused by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Objects {
    /// Every object of the picture.
    All,
}

/// What a fit_box step scales the object by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitBy {
    /// To the box's height, whatever its width comes to: a wider object
    /// is trimmed at the box's sides.
    Height,
    /// To fit inside the box both ways.
    Box,
    /// To the box's width and to its height, each by its own number: the
    /// object fills the box exactly and its proportions are not kept.
    Stretch,
}

/// Where a fit_box step stands the object in the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    /// On the box's bottom row, centred across it.
    Bottom,
    /// Centred both ways.
    Centre,
}

/// One picture of a compose step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// A picture by name: the source, an input, or an earlier step's.
    pub picture: String,
    pub at: [i32; 2],
    /// It clears what is under its solid pixels and draws nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hole: bool,
}

/// How near the backdrop's colour a pixel a `key` step's `inside` clears
/// is when the step names no `inside_within`: a distance in RGB, the one
/// a `key` step with a colour clears by everywhere when it names no `near`.
pub const KEY_INSIDE: u32 = 48;

/// The largest `inside_within`: the distance at which `rim` takes a pixel
/// beside the backdrop.
pub const KEY_INSIDE_MAX: u32 = 64;

/// One step, of a closed set. `on` is the picture it takes (left out: the
/// step before's result, the source's for the first), `as` the name its
/// result goes by for a later step or an output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Clear the backdrop: `color` is `auto` (found by a flood from the
    /// rim) or `RRGGBB`; `rim` also takes the mixed pixels of the edge;
    /// `inside` also takes the backdrop the object encloses, which the
    /// flood does not reach.
    Key {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        color: String,
        /// How near `color` a pixel is cleared, as a distance in RGB
        /// (left out: 48). Not used with `auto`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        near: Option<u32>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rim: bool,
        /// With `auto`: after the flood, every pixel within
        /// `inside_within` of the backdrop's colour is cleared wherever
        /// it is, so a hole the object encloses is clear too, and `rim`
        /// then takes the hole's mixed edge as it takes the outer one.
        /// Left out: off, and the step gives what it gave before the
        /// field was.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        inside: bool,
        /// How near the backdrop's colour a pixel `inside` clears is, as
        /// a distance in RGB (left out: [`KEY_INSIDE`], 48), from 1 to
        /// [`KEY_INSIDE_MAX`]. A smaller one keeps more of an object whose
        /// own colour is near the backdrop's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inside_within: Option<u32>,
    },
    /// Crop: a box `[x, y, w, h]`, the N-th object in reading order from
    /// 1, or every object together (`objects = "all"`). One of the three.
    Cut {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
        rect: Option<[u32; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object: Option<u32>,
        /// `"all"`: the picture cropped to the box that holds all its
        /// objects, each at its own place and the specks cleared, so the
        /// step holds for a picture with any count of objects (GitHub
        /// issue 101). Left out, the step is written without it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        objects: Option<Objects>,
    },
    /// Resize to `size` with a named filter.
    Scale {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        size: [u32; 2],
        filter: Filter,
    },
    /// Mirror.
    Flip {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        across: Across,
    },
    /// Each row `thousandths` of a pixel right of the row below it, the
    /// bottom row kept; negative leans left.
    Lean {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        thousandths: i32,
    },
    /// Put the picture on a clear canvas of `size`, its top left at `at`.
    Pad {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        size: [u32; 2],
        at: [i32; 2],
    },
    /// The picture's solid pixels' box scaled, at one scale both ways, onto
    /// a clear canvas of `size` (the box): `by` its height or to fit
    /// inside, standing on the bottom row or centred, each pixel solid or
    /// clear. Whatever size and margin the object came with, it lands in
    /// the same box: what `gp theme generate` does for a pose's figure box.
    FitBox {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        size: [u32; 2],
        by: FitBy,
        stand: Stand,
    },
    /// Each pixel of a colour drawn in another: pairs `[FROM, TO]`. Then,
    /// for a pixel no pair names, a theme's palette rule: `saturation`
    /// and `lightness` multiply (in thousandths, 1000 as it is), and
    /// `tint` (RRGGBB) is mixed in `tint_amount` thousandths of the way
    /// (left out: 500).
    Recolor {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        colors: Vec<[String; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saturation: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lightness: Option<u32>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tint_amount: Option<u32>,
    },
    /// Pictures laid on a clear canvas of `size` in order, one as a hole.
    Compose {
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        size: [u32; 2],
        #[serde(rename = "layer")]
        layers: Vec<Layer>,
    },
    /// The picture laid side by side and row by row to `size`; `mirror`
    /// turns every other copy over.
    Tile {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        size: [u32; 2],
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mirror: bool,
    },
    /// The picture's pixels kept only where picture `by` (its top left at
    /// `at` on the picture) is solid, alpha 128 or more; with `clear`, the
    /// pixels cleared there instead: a hole where another picture, a
    /// pose's figure say, draws (GitHub issue 178).
    Mask {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        by: String,
        #[serde(default, skip_serializing_if = "is_origin")]
        at: [i32; 2],
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        clear: bool,
    },
    /// A colour that runs from `from` to `to` across the box `at` (left
    /// out: the whole picture), left to right (`across = "x"`) or top to
    /// bottom (`y`), laid over the picture's pixels in that box by gp's
    /// alpha rule. The k-th of n columns or rows takes
    /// `from + (to - from) * k / (n - 1)` in each channel, rounded with
    /// halves up (GitHub issue 178).
    Gradient {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        from: String,
        to: String,
        across: Across,
        #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
        rect: Option<[i32; 4]>,
    },
    /// Each solid pixel's red, green and blue moved by a number from
    /// `-amount` to `amount` drawn from `seed` and the pixel's place (one
    /// number for the three with `mono`), kept from 0 to 255: the same
    /// grain on every machine (GitHub issue 178).
    Noise {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        seed: u64,
        amount: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        mono: bool,
    },
    /// Each pixel that is not wholly clear drawn in the nearest colour of
    /// `colors` (by the distance in RGB, the first of two as near), its
    /// alpha kept: a picture brought to a theme's palette (GitHub issue
    /// 178).
    Palette {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        colors: Vec<String>,
    },
    /// A kept script gp runs in a folder of its own: `run` is its argv
    /// (the first word found on PATH, the script by its path from the
    /// theme's source folder), `inputs` the pictures it is given and
    /// `outputs` the PNGs it must write, each a named picture for the
    /// steps and outputs after it. A step after it with no `on` takes its
    /// first output.
    Script {
        run: Vec<String>,
        /// The script's sha256 when the element was built, or `unknown`.
        script_sha256: String,
        /// The seconds it may run (left out: 120).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timeout_s: Option<u32>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        inputs: Vec<ScriptInput>,
        outputs: Vec<ScriptOutput>,
    },
}

/// Every step's name, the closed set.
pub const OPS: [&str; 15] = [
    "key", "cut", "scale", "flip", "lean", "pad", "fit_box", "recolor", "compose", "tile", "mask",
    "gradient", "noise", "palette", "script",
];

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_origin(at: &[i32; 2]) -> bool {
    *at == [0, 0]
}

impl Step {
    pub fn op(&self) -> &'static str {
        match self {
            Step::Key { .. } => "key",
            Step::Cut { .. } => "cut",
            Step::Scale { .. } => "scale",
            Step::Flip { .. } => "flip",
            Step::Lean { .. } => "lean",
            Step::Pad { .. } => "pad",
            Step::FitBox { .. } => "fit_box",
            Step::Recolor { .. } => "recolor",
            Step::Compose { .. } => "compose",
            Step::Tile { .. } => "tile",
            Step::Mask { .. } => "mask",
            Step::Gradient { .. } => "gradient",
            Step::Noise { .. } => "noise",
            Step::Palette { .. } => "palette",
            Step::Script { .. } => "script",
        }
    }

    /// The picture it takes by name, empty for the one before it. A
    /// compose step takes its layers' and a script step its inputs'.
    pub fn on(&self) -> &str {
        match self {
            Step::Key { on, .. }
            | Step::Cut { on, .. }
            | Step::Scale { on, .. }
            | Step::Flip { on, .. }
            | Step::Lean { on, .. }
            | Step::Pad { on, .. }
            | Step::FitBox { on, .. }
            | Step::Recolor { on, .. }
            | Step::Tile { on, .. }
            | Step::Mask { on, .. }
            | Step::Gradient { on, .. }
            | Step::Noise { on, .. }
            | Step::Palette { on, .. } => on,
            Step::Compose { .. } | Step::Script { .. } => "",
        }
    }

    /// The name its result goes by, or empty. A script step's results go
    /// by its outputs' names.
    pub fn name(&self) -> &str {
        match self {
            Step::Key { name, .. }
            | Step::Cut { name, .. }
            | Step::Scale { name, .. }
            | Step::Flip { name, .. }
            | Step::Lean { name, .. }
            | Step::Pad { name, .. }
            | Step::FitBox { name, .. }
            | Step::Recolor { name, .. }
            | Step::Compose { name, .. }
            | Step::Tile { name, .. }
            | Step::Mask { name, .. }
            | Step::Gradient { name, .. }
            | Step::Noise { name, .. }
            | Step::Palette { name, .. } => name,
            Step::Script { .. } => "",
        }
    }
}

/// One file an element writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// The file, from the theme's `theme/` folder (`art/NAME.png`).
    pub file: String,
    /// The picture it is: `source`, an input's name, a step's `as`, or
    /// `shipped` for an adopted record.
    pub from: String,
    pub size: [u32; 2],
    pub sha256: String,
    /// The art.txt lines it feeds, each by the line's words before the
    /// file's name (`pic frame-0-0.png`).
    #[serde(default)]
    pub feeds: Vec<String>,
}

/// The approval: when, and each output's hash as approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approved {
    pub at_ms: u64,
    /// gp's version that wrote the approval (GitHub issues 133 and 178);
    /// left out of an approval written before it was kept.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gp: String,
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<ApprovedOutput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedOutput {
    pub file: String,
    pub sha256: String,
}

/// The sha256 of what a record's steps build a candidate's outputs
/// with: its steps and each output's file, picture and size, as JSON; not
/// the prompt (a candidate's result is made already), the outputs' hashes
/// nor the approval, which a build or an approval writes.
pub fn steps_sha(r: &Record) -> String {
    let outputs: Vec<_> = r
        .outputs
        .iter()
        .map(|o| (&o.file, &o.from, o.size))
        .collect();
    sha_of(
        serde_json::to_string(&(&r.steps, outputs))
            .unwrap_or_default()
            .as_bytes(),
    )
}

/// Whether candidate `c`'s saved `not_built` holds for record `r` as it
/// stands: the line has one and was built with the record's steps as they
/// are now ([`steps_sha`]), or, a line from before the stamp, the record's
/// file has not changed since the line was made. A reason from steps since
/// changed is the older record's: a ported game theme's break-burst round 2 kept
/// `step 20 (cut): object 19 is asked for and the picture has 18` from its
/// 22 steps of 2026-12-03 after the record became 3 steps, and the page
/// refused its APPROVE (GitHub issue 244).
pub fn not_built_holds(src: &Path, r: &Record, c: &Candidate) -> bool {
    if c.not_built.is_empty() {
        return false;
    }
    if !c.steps_sha.is_empty() {
        return c.steps_sha == steps_sha(r);
    }
    let changed_ms = fs::metadata(record_path(src, &r.id))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    changed_ms.is_none_or(|t| t <= c.made_ms)
}

/// The sha256 of bytes, in hex.
pub fn sha_of(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The elements folder of a theme's source folder (`GAME/themes/NAME-src`).
pub fn dir(src: &Path) -> PathBuf {
    src.join("elements")
}

/// Where the pictures a record names by hash are kept: `elements/kept`.
pub fn kept(src: &Path) -> PathBuf {
    dir(src).join("kept")
}

/// An element's record file.
pub fn record_path(src: &Path, id: &str) -> PathBuf {
    dir(src).join(format!("{id}.toml"))
}

/// Whether `id` can name a record: lower-case letters, digits, `-`, `_`
/// and `.`, starting with a letter or digit.
pub fn id_ok(id: &str) -> bool {
    id.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
}

/// A record as its file's text: the format line, then canonical TOML in
/// the fields' fixed order. Reading that text and writing it again gives
/// the same bytes.
pub fn to_text(r: &Record) -> Result<String, String> {
    let p = crate::picture::Picture::from_element(r);
    let body = toml::to_string(&p).map_err(|e| format!("{}: {e}", r.id))?;
    Ok(format!("format = \"{FORMAT}\"\n{body}"))
}

/// A record from its file's text. An unknown field, a missing one, an
/// unknown source kind or step is an error naming it, and so is a format
/// line this gp does not read; a record with none is version 1
/// (gp_theme::record_format).
pub fn from_text(text: &str) -> Result<Record, String> {
    let (n, t) = record_format::toml_table(Kind::Element, text)?;
    if n == 1 {
        return t
            .try_into::<Record>()
            .map_err(|e| e.to_string().trim_end().to_owned());
    }
    t.try_into::<crate::picture::Picture>()
        .map_err(|e| e.to_string().trim_end().to_owned())?
        .element()
}

/// A record's text with a `[kept]` table added at its end, where the
/// table goes, and no other byte changed: what `gp theme element keep`
/// writes. `text` must read as an adopted record with no such table and
/// no fault, and the result must read as that record with the table, or
/// this says why not.
pub fn keep_text(text: &str, k: &Kept) -> Result<String, String> {
    let mut r = from_text(text)?;
    if !matches!(r.source, Source::Adopted(_)) {
        return Err(format!(
            "its source is {}, which gp makes again: only an adopted record is kept as shipped",
            r.source.kind()
        ));
    }
    if let Some(was) = &r.kept {
        return Err(format!("it is kept as shipped already, {}", was.words()));
    }
    let table = toml::to_string(k).map_err(|e| e.to_string())?;
    let mut out = text.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\n[kept]\n");
    out.push_str(&table);
    r.kept = Some(k.clone());
    if let Some(w) = problems(&r).first() {
        return Err(w.clone());
    }
    match from_text(&out) {
        Ok(back) if back == r => Ok(out),
        Ok(_) => Err("its file does not end where a [kept] table can be added".to_owned()),
        Err(e) => Err(e),
    }
}

/// A record's text with one `[[turned_down]]` table added at its end and
/// no other byte changed: what `gp theme pending say --keep-approved`
/// writes. `text` must read as an approved prompt record, and the result
/// must read as that record with the table added, or this says why not.
pub fn turn_down_text(text: &str, t: &crate::pose::TurnedDown) -> Result<String, String> {
    let mut r = from_text(text)?;
    if !matches!(r.source, Source::Prompt(_)) {
        return Err(format!(
            "its source is {}: only a prompt record has candidates to turn down",
            r.source.kind()
        ));
    }
    if r.approved.is_none() {
        return Err("it is not approved, so there is no approval to keep".to_owned());
    }
    let table = toml::to_string(t).map_err(|e| e.to_string())?;
    let mut out = text.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\n[[turned_down]]\n");
    out.push_str(&table);
    r.turned_down.push(t.clone());
    match from_text(&out) {
        Ok(back) if back == r => Ok(out),
        Ok(_) => Err("its file does not end where a [[turned_down]] table can be added".to_owned()),
        Err(e) => Err(e),
    }
}

/// The record of element `id`, or why it can't be read.
pub fn read(src: &Path, id: &str) -> Result<Record, String> {
    let f = record_path(src, id);
    let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    let r = from_text(&text).map_err(|e| format!("{}: {e}", f.display()))?;
    if r.id != id {
        return Err(format!(
            "{}: its id is {}, and the file's name says {id}",
            f.display(),
            r.id
        ));
    }
    Ok(r)
}

/// Every record of the source folder by id, and a line for each file there
/// that can't be read as one.
pub fn read_all(src: &Path) -> (Vec<Record>, Vec<String>) {
    let mut ids: Vec<String> = fs::read_dir(dir(src))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (e.path().is_file() && !n.starts_with('.'))
                .then(|| n.strip_suffix(".toml").map(str::to_owned))
                .flatten()
        })
        .collect();
    ids.sort();
    let (mut records, mut unread) = (Vec::new(), Vec::new());
    for id in ids {
        match read(src, &id) {
            Ok(r) => records.push(r),
            Err(e) => unread.push(e),
        }
    }
    (records, unread)
}

/// Write a record to its file, making the elements folder.
pub fn write(src: &Path, r: &Record) -> Result<PathBuf, String> {
    if !id_ok(&r.id) {
        return Err(format!(
            "{:?} can't name an element: lower-case letters, digits, `-`, `_` and `.`",
            r.id
        ));
    }
    let text = to_text(r)?;
    let d = dir(src);
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let f = record_path(src, &r.id);
    fs::write(&f, text).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(f)
}

fn hash_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn color_ok(s: &str) -> bool {
    (s.len() == 6 || s.len() == 8) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What is wrong with a step list, each fault with `at` before it.
/// `named` holds the pictures there are before the first step; `current`
/// says whether a step with no `on` has a picture to take.
fn step_problems(
    steps: &[Step],
    at: &str,
    named: &mut BTreeSet<String>,
    mut current: bool,
    out: &mut Vec<String>,
) {
    for (i, s) in steps.iter().enumerate() {
        let here = format!("{at}step {} ({})", i + 1, s.op());
        let takes = |p: &str, what: &str| {
            (!named.contains(p))
                .then(|| format!("{here}: {what} {p:?} names no picture made before it"))
        };
        match s {
            Step::Compose { layers, .. } => {
                if layers.is_empty() {
                    out.push(format!("{here}: it has no layer"));
                }
                out.extend(layers.iter().filter_map(|l| takes(&l.picture, "its layer")));
            }
            Step::Script { inputs, .. } => {
                out.extend(inputs.iter().filter_map(|i| {
                    i.from
                        .strip_prefix("picture:")
                        .and_then(|p| takes(p, "its input"))
                }));
            }
            _ if s.on().is_empty() => {
                if !current {
                    out.push(format!(
                        "{here}: it names no picture (`on`) and nothing comes before it"
                    ));
                }
            }
            _ => out.extend(takes(s.on(), "`on`")),
        }
        match s {
            Step::Key {
                color,
                inside,
                inside_within,
                ..
            } => {
                if color != "auto" && !color_ok(color) {
                    out.push(format!(
                        "{here}: its color is {color:?}, not `auto` or RRGGBB"
                    ));
                }
                if *inside && color != "auto" {
                    out.push(format!(
                        "{here}: `inside` is for `color = \"auto\"`: with a colour, `near` clears inside the object already"
                    ));
                }
                match inside_within {
                    Some(_) if !*inside => out.push(format!(
                        "{here}: `inside_within` is given without `inside = true`"
                    )),
                    Some(n) if *n == 0 || *n > KEY_INSIDE_MAX => out.push(format!(
                        "{here}: its inside_within is {n}, not from 1 to {KEY_INSIDE_MAX}"
                    )),
                    _ => {}
                }
            }
            Step::Cut {
                rect,
                object,
                objects,
                ..
            } => match (rect, object, objects) {
                (Some([_, _, w, h]), None, None) if *w == 0 || *h == 0 => {
                    out.push(format!("{here}: its box has no width or height"));
                }
                (None, Some(0), None) => out.push(format!("{here}: objects count from 1")),
                (Some(_), None, None) | (None, Some(_), None) | (None, None, Some(_)) => {}
                _ => out.push(format!("{here}: {CUT_ONE_OF}")),
            },
            Step::Scale { size, .. }
            | Step::Pad { size, .. }
            | Step::FitBox { size, .. }
            | Step::Compose { size, .. }
            | Step::Tile { size, .. }
                if size[0] == 0 || size[1] == 0 =>
            {
                out.push(format!("{here}: its size has no width or height"));
            }
            Step::Recolor {
                colors,
                saturation,
                lightness,
                tint,
                tint_amount,
                ..
            } => {
                if colors.is_empty()
                    && saturation.is_none()
                    && lightness.is_none()
                    && tint.is_empty()
                {
                    out.push(format!("{here}: it names no colour"));
                }
                for [a, b] in colors {
                    for c in [a, b] {
                        if !color_ok(c) {
                            out.push(format!("{here}: {c:?} is not a colour (RRGGBB)"));
                        }
                    }
                }
                if !tint.is_empty() && (tint.len() != 6 || !color_ok(tint)) {
                    out.push(format!(
                        "{here}: its tint {tint:?} is not a colour (RRGGBB)"
                    ));
                }
                if saturation.is_some_and(|v| v > 4000) || lightness.is_some_and(|v| v > 4000) {
                    out.push(format!(
                        "{here}: saturation and lightness are 0 to 4000 thousandths"
                    ));
                }
                if tint_amount.is_some_and(|v| v > 1000) {
                    out.push(format!("{here}: tint_amount is 0 to 1000 thousandths"));
                }
            }
            Step::Mask { by, .. } => out.extend(takes(by, "its `by`")),
            Step::Gradient { from, to, rect, .. } => {
                for c in [from, to] {
                    if !color_ok(c) {
                        out.push(format!(
                            "{here}: {c:?} is not a colour (RRGGBB or RRGGBBAA)"
                        ));
                    }
                }
                if rect.is_some_and(|[_, _, w, h]| w <= 0 || h <= 0) {
                    out.push(format!("{here}: its box has no width or height"));
                }
            }
            Step::Noise { amount, .. } if *amount == 0 || *amount > 255 => {
                out.push(format!("{here}: its amount is {amount}, not from 1 to 255"));
            }
            Step::Palette { colors, .. } => {
                if colors.is_empty() {
                    out.push(format!("{here}: it names no colour"));
                }
                for c in colors {
                    if c.len() != 6 || !color_ok(c) {
                        out.push(format!("{here}: {c:?} is not a colour (RRGGBB)"));
                    }
                }
            }
            Step::Script {
                run,
                script_sha256,
                timeout_s,
                env,
                inputs,
                outputs,
            } => {
                if run.is_empty() || run.iter().any(String::is_empty) {
                    out.push(format!(
                        "{here}: `run` is the words that start it, such as [\"python3\", \"scripts/NAME.py\"]"
                    ));
                }
                if script_sha256 != UNKNOWN && !hash_ok(script_sha256) {
                    out.push(format!(
                        "{here}: script_sha256 is not a sha256 (64 hex digits) or \"{UNKNOWN}\""
                    ));
                }
                if *timeout_s == Some(0) {
                    out.push(format!("{here}: timeout_s is a second or more"));
                }
                for k in env.keys() {
                    let ok = !k.is_empty()
                        && k.bytes()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                    if !ok || k.starts_with("GP_ELEMENT_") {
                        out.push(format!(
                            "{here}: {k:?} can't be set in env: capitals, digits and `_`, and not gp's own GP_ELEMENT_ names"
                        ));
                    }
                }
                let plain = |f: &str| {
                    !f.is_empty()
                        && !f.starts_with('.')
                        && f.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                };
                let mut files = BTreeSet::new();
                for i in inputs {
                    if !plain(&i.name) || !files.insert(&i.name) {
                        out.push(format!(
                            "{here}: its input {:?} is not a plain file name given once",
                            i.name
                        ));
                    }
                    let known = ["element:", "pose:", "theme:", "file:", "picture:"]
                        .iter()
                        .any(|p| i.from.strip_prefix(p).is_some_and(|r| !r.is_empty()));
                    if !known {
                        out.push(format!(
                            "{here}: its input {}'s from {:?} is not element:ID#FILE, pose:CELL@SHA, theme:FILE, file:PATH or picture:NAME",
                            i.name, i.from
                        ));
                    }
                    if i.sha256 != UNKNOWN && !hash_ok(&i.sha256) {
                        out.push(format!(
                            "{here}: its input {}'s sha256 is not a sha256 (64 hex digits) or \"{UNKNOWN}\"",
                            i.name
                        ));
                    }
                }
                if outputs.is_empty() {
                    out.push(format!(
                        "{here}: it names no output, so it makes no picture"
                    ));
                }
                for o in outputs {
                    let f = &o.file;
                    if f.is_empty()
                        || f.starts_with('/')
                        || f.contains('\\')
                        || f.split('/').any(|p| p == ".." || p.is_empty())
                    {
                        out.push(format!(
                            "{here}: its output {:?} writes {f:?}, which is not a file in its working folder",
                            o.name
                        ));
                    }
                    if o.name.is_empty() || o.name == SOURCE || o.name == SHIPPED {
                        out.push(format!("{here}: an output can't be named {:?}", o.name));
                    } else if !named.insert(o.name.clone()) {
                        out.push(format!("{here}: the name {:?} is given twice", o.name));
                    }
                }
            }
            _ => {}
        }
        let name = s.name();
        if name == SOURCE || name == SHIPPED {
            out.push(format!("{here}: `as` can't be {name:?}"));
        } else if !name.is_empty() && !named.insert(name.to_owned()) {
            out.push(format!("{here}: the name {name:?} is given twice"));
        }
        current = true;
    }
}

/// What is wrong with one record, each fault a line: a field that is
/// empty where the format wants a value or `unknown`, a hash or colour
/// that isn't one, a step that takes a picture nothing makes, an output
/// with no source of pixels, the same output file twice. Empty when the
/// record is sound. An unknown or absent field never gets this far:
/// [`from_text`] refuses the file, and [`read_all`] lists it.
pub fn problems(r: &Record) -> Vec<String> {
    let mut out = Vec::new();
    if !id_ok(&r.id) {
        out.push(format!(
            "its id {:?} can't name an element: lower-case letters, digits, `-`, `_` and `.`",
            r.id
        ));
    }
    let mut field = Vec::new();
    let mut said = |name: &str, v: &str, hash: bool| {
        if v.is_empty() {
            field.push(format!(
                "{name} is empty: a field nothing recorded says \"{UNKNOWN}\""
            ));
        } else if hash && v != UNKNOWN && !hash_ok(v) {
            field.push(format!(
                "{name} is not a sha256 (64 hex digits) or \"{UNKNOWN}\""
            ));
        }
    };
    // The pictures there are by name, and whether the source gives one.
    let mut named: BTreeSet<String> = BTreeSet::new();
    let mut source_gives = false;
    let adopted = matches!(r.source, Source::Adopted(_));
    match &r.source {
        Source::Prompt(p) => {
            said("source.model", &p.model, false);
            said("source.ratio", &p.ratio, false);
            said("source.quality", &p.quality, false);
            said("source.prompt", &p.prompt, false);
            said("source.call", &p.call, false);
            said("source.result", &p.result, true);
            if let Some(why) = p.nudge.as_ref().and_then(Nudge::problem) {
                out.push(format!("source.nudge: {why}"));
            }
            for l in &p.layers {
                said(
                    &format!("source.layers {:?}'s sha256", l.layer),
                    &l.sha256,
                    true,
                );
            }
            for (i, f) in p.references.iter().enumerate() {
                let n = format!("source.reference {}", i + 1);
                said(&format!("{n}'s tag"), &f.tag, false);
                said(&format!("{n}'s sha256"), &f.sha256, true);
                said(&format!("{n}'s from"), &f.from, false);
                if !f.source_sha256.is_empty() {
                    said(&format!("{n}'s source_sha256"), &f.source_sha256, true);
                }
            }
            // A prompt's picture is its approved candidate's, or the one
            // a call has yet to make: the steps and outputs take it by
            // name either way.
            source_gives = true;
        }
        Source::Drawn(d) => {
            if d.canvas[0] == 0 || d.canvas[1] == 0 {
                out.push("source.canvas has no width or height".to_owned());
            }
            for (i, s) in d.draw.iter().enumerate() {
                out.extend(
                    s.problems()
                        .into_iter()
                        .map(|p| format!("source.draw {}: {p}", i + 1)),
                );
            }
            source_gives = !d.draw.is_empty() && d.canvas[0] > 0 && d.canvas[1] > 0;
        }
        Source::Derived(d) => {
            for (i, f) in d.inputs.iter().enumerate() {
                let n = format!("source.input {}", i + 1);
                said(&format!("{n}'s name"), &f.name, false);
                said(&format!("{n}'s sha256"), &f.sha256, true);
                said(&format!("{n}'s from"), &f.from, false);
                if f.name == SOURCE || f.name == SHIPPED {
                    out.push(format!("{n}: its name can't be {:?}", f.name));
                } else if !f.name.is_empty() && !named.insert(f.name.clone()) {
                    out.push(format!("{n}: the name {:?} is given twice", f.name));
                }
            }
            // A step with no `on` takes the first input.
            source_gives = !d.inputs.is_empty();
        }
        Source::Adopted(a) => {
            if !a.script_sha256.is_empty() {
                if a.made_by.is_empty() {
                    out.push(
                        "source.script_sha256 is given and source.made_by, the script, is not"
                            .to_owned(),
                    );
                }
                if !hash_ok(&a.script_sha256) {
                    out.push("source.script_sha256 is not a sha256 (64 hex digits)".to_owned());
                }
            }
            if !r.steps.is_empty() {
                out.push("an adopted record has no steps of its own: gp can't make it again, and what an import found goes under source.near".to_owned());
            }
            if let Some(n) = &a.near {
                if n.sample.is_empty() {
                    out.push("source.near.sample is empty".to_owned());
                }
                if !hash_ok(&n.sha256) {
                    out.push("source.near.sha256 is not a sha256 (64 hex digits)".to_owned());
                }
                let mut near_named = BTreeSet::new();
                step_problems(&n.steps, "source.near ", &mut near_named, true, &mut out);
            }
        }
    }
    out.append(&mut field);
    if source_gives {
        named.insert(SOURCE.to_owned());
    }
    if !adopted {
        step_problems(&r.steps, "", &mut named, source_gives, &mut out);
    }
    if r.outputs.is_empty() {
        out.push("it has no output: an element writes one file or more".to_owned());
    }
    let mut files: BTreeSet<&str> = BTreeSet::new();
    for o in &r.outputs {
        let f = &o.file;
        if f.is_empty() {
            out.push("an output has no file".to_owned());
            continue;
        }
        if f.starts_with('/') || f.contains('\\') || f.split('/').any(|p| p == ".." || p.is_empty())
        {
            out.push(format!(
                "output {f}: a file is named from the theme's theme/ folder, with no `..`"
            ));
        }
        if !files.insert(f) {
            out.push(format!("output {f} is written twice in this record"));
        }
        if o.sha256.is_empty() || !hash_ok(&o.sha256) {
            out.push(format!("output {f}: its sha256 is not 64 hex digits"));
        }
        if o.size[0] == 0 || o.size[1] == 0 {
            out.push(format!("output {f}: its size has no width or height"));
        }
        let from = o.from.as_str();
        let why = if from.is_empty() {
            Some("its `from` is empty".to_owned())
        } else if adopted {
            (from != SHIPPED)
                .then(|| format!("an adopted record's output is from \"{SHIPPED}\", not {from:?}"))
        } else if from == SHIPPED {
            Some(format!(
                "only an adopted record's output is from \"{SHIPPED}\""
            ))
        } else if from == SOURCE && !source_gives {
            Some(match &r.source {
                Source::Drawn(_) => "the source draws nothing".to_owned(),
                _ => "the source has no input".to_owned(),
            })
        } else if !named.contains(from) {
            Some(format!("{from:?} names no input and no step's result"))
        } else {
            None
        };
        if let Some(w) = why {
            out.push(format!("output {f} has no source of pixels: {w}"));
        }
    }
    if let Some(f) = &r.fit {
        if !matches!(r.source, Source::Prompt(_)) {
            out.push("[fit] is for a prompt record: only its candidates are measured".to_owned());
        }
        if f.min_iou.is_some_and(|v| v > 1000) {
            out.push("fit.min_iou is 0 to 1000 thousandths".to_owned());
        }
    }
    for (i, w) in r.shown_with.iter().enumerate() {
        let n = i + 1;
        let p = &w.picture;
        if p.is_empty()
            || p.starts_with('/')
            || p.contains('\\')
            || p.split('/').any(|x| x == ".." || x.is_empty())
            || !p.ends_with(".png")
        {
            out.push(format!(
                "shown_with {n}: its picture {p:?} is not a PNG of the theme's folder, such as pieces/NAME.png"
            ));
        }
        if !w.output.is_empty() && !files.contains(w.output.as_str()) {
            out.push(format!(
                "shown_with {n} names the output {}, which is no output of this record",
                w.output
            ));
        }
        if w.output.is_empty() && r.outputs.is_empty() {
            out.push(format!(
                "shown_with {n}: the record has no output to show it with"
            ));
        }
        if w.at.iter().any(|v| v.abs() > DRAW_COORD_MAX) {
            out.push(format!(
                "shown_with {n}: its place is past {DRAW_COORD_MAX} pixels from the output"
            ));
        }
    }
    if let Some(k) = &r.kept {
        if !adopted {
            out.push(format!(
                "[kept] is for an adopted record, a picture kept as it ships by decision: this record's source is {}, which gp makes again",
                r.source.kind()
            ));
        }
        out.extend(k.problems());
    }
    if let Some(a) = &r.approved {
        for o in &a.outputs {
            if !files.contains(o.file.as_str()) {
                out.push(format!(
                    "approved names {}, which is no output of this record",
                    o.file
                ));
            }
            if !hash_ok(&o.sha256) {
                out.push(format!(
                    "approved {}: its sha256 is not 64 hex digits",
                    o.file
                ));
            }
        }
    }
    out
}

/// What is wrong between records: a theme file two of them write.
pub fn problems_across(all: &[Record]) -> Vec<String> {
    let mut first: BTreeMap<&str, &str> = BTreeMap::new();
    let mut out = Vec::new();
    for r in all {
        let mut mine: BTreeSet<&str> = BTreeSet::new();
        for o in &r.outputs {
            if !mine.insert(&o.file) {
                continue;
            }
            match first.get(o.file.as_str()) {
                Some(other) => out.push(format!(
                    "output {} is written by two records, {other} and {}",
                    o.file, r.id
                )),
                None => {
                    first.insert(&o.file, &r.id);
                }
            }
        }
    }
    out
}

/// How a candidate's built output sits against the picture the theme has
/// for it: the item's equivalent of a pose's outline score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    /// The output measured (the one with the least in common, when the
    /// record writes several).
    pub file: String,
    /// The candidate's solid box less the theme's picture's: its left and
    /// top edge, then its width and height, in pixels.
    pub box_dx: i32,
    pub box_dy: i32,
    pub box_dw: i32,
    pub box_dh: i32,
    /// The share of the two silhouettes (alpha 128 or more) they have in
    /// common: intersection over union, 0 to 1.
    pub iou: f64,
    /// What of the record's `[fit]` it is under, in words; empty when it
    /// passes or the record asks nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub under: Vec<String>,
}

/// One output of a candidate as its record's steps built it, kept beside
/// the candidate ([`built_dir`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltOutput {
    pub file: String,
    pub size: [u32; 2],
    pub sha256: String,
}

/// One result a paid call made for a prompt record, a line of
/// `elements/ID.candidates.jsonl`: all that the call sent, as a pose's
/// candidate keeps it ([`crate::pose::Candidate`]), and what the record's
/// steps made of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// The result's sha256; its bytes are `elements/kept/SHA.png`.
    pub sha256: String,
    /// 1 for the element's first result, and one more for each after.
    pub round: u32,
    pub model: String,
    pub credits: u32,
    /// The prompt as sent, whole.
    pub prompt: String,
    /// When it was made, in ms since the epoch.
    pub made_ms: u64,
    /// The ratio and quality as the request had them, and the result's
    /// size.
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    /// The shared layers the prompt was composed from, by version.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerVersion>,
    /// The element's own words then, by part.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own: BTreeMap<String, String>,
    /// The paid call in the run's ledger, by its key, and its task.
    pub call: String,
    pub task: String,
    /// gp's version when the call was made.
    pub gp: String,
    /// The record's outputs as its steps built them from this result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<BuiltOutput>,
    /// Why the steps made no outputs of it, when they did not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub not_built: String,
    /// The record's steps it was built with ([`steps_sha`]), so a
    /// `not_built` saved from steps since changed is told from one that
    /// still holds (GitHub issue 244). Empty on a line written before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub steps_sha: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    /// The owner's move and scale of its outputs by hand (GitHub issue
    /// 142): its outputs are built with it, and an approval carries it to
    /// the record's source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nudge: Option<Nudge>,
    /// How it was made, when no call made it (GitHub issue 142):
    /// `uploaded` (a picture a person gave) or `edited` (a candidate
    /// brought back from a pixel editor). Empty for a call's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    /// An edited candidate's source, by its sha256.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    /// An uploaded picture's file name as given, or the editor an edited
    /// one came back from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
}

/// An element's candidates file.
pub fn candidates_path(src: &Path, id: &str) -> PathBuf {
    dir(src).join(format!("{id}.candidates.jsonl"))
}

/// A kept picture, by its sha256.
pub fn kept_path(src: &Path, sha: &str) -> PathBuf {
    kept(src).join(format!("{sha}.png"))
}

/// Where a candidate's built outputs are kept, each at its output's own
/// path: `elements/built/ID/SHA/`. Never the theme.
pub fn built_dir(src: &Path, id: &str, sha: &str) -> PathBuf {
    dir(src).join("built").join(id).join(sha)
}

/// Every result made for the element, oldest first.
pub fn candidates(src: &Path, id: &str) -> Vec<Candidate> {
    fs::read_to_string(candidates_path(src, id))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| record_format::read_json(Kind::ElementCandidate, l).ok())
        .collect()
}

/// Puts what the record's steps make of kept candidates now in place of
/// what their lines say: for each line whose sha256 is one of `new`'s, its
/// `outputs`, `not_built` and `fit` become that one's, and nothing else of
/// the line is taken from it. Every other line, one this gp can't read
/// too, keeps its bytes. Gives how many lines changed; with none the file
/// is not written.
pub fn set_built(src: &Path, id: &str, new: &[Candidate]) -> Result<usize, String> {
    let f = candidates_path(src, id);
    let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut changed = 0;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let now = record_format::read_json::<Candidate>(Kind::ElementCandidate, line)
            .ok()
            .and_then(|was| {
                let n = new.iter().find(|n| n.sha256 == was.sha256)?;
                let mut c = was.clone();
                c.outputs.clone_from(&n.outputs);
                c.not_built.clone_from(&n.not_built);
                c.steps_sha.clone_from(&n.steps_sha);
                c.fit.clone_from(&n.fit);
                (c != was).then_some(c)
            });
        match now {
            Some(c) => {
                changed += 1;
                out.push_str(&record_format::json_line(Kind::ElementCandidate, &c)?);
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    if changed > 0 {
        let tmp = f.with_extension("jsonl.tmp");
        fs::write(&tmp, out).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
        fs::rename(&tmp, &f).map_err(|e| format!("writing {}: {e}", f.display()))?;
    }
    Ok(changed)
}

/// Gives the candidate `sha` the nudge `nudge` (None: takes it away), and
/// its `outputs`, `not_built` and `fit` those of `built`. Every other line
/// keeps its bytes. An error when no line is that candidate's.
pub fn set_nudge(
    src: &Path,
    id: &str,
    sha: &str,
    nudge: Option<Nudge>,
    built: &Candidate,
) -> Result<Candidate, String> {
    let f = candidates_path(src, id);
    let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut out = String::with_capacity(text.len());
    let mut found = None;
    for line in text.lines() {
        match record_format::read_json::<Candidate>(Kind::ElementCandidate, line) {
            Ok(was) if was.sha256 == sha && found.is_none() => {
                let mut c = was;
                c.nudge = nudge;
                c.outputs.clone_from(&built.outputs);
                c.not_built.clone_from(&built.not_built);
                c.fit.clone_from(&built.fit);
                out.push_str(&record_format::json_line(Kind::ElementCandidate, &c)?);
                found = Some(c);
            }
            _ => out.push_str(line),
        }
        out.push('\n');
    }
    let c = found.ok_or_else(|| format!("element {id} has no candidate {sha}"))?;
    let tmp = f.with_extension("jsonl.tmp");
    fs::write(&tmp, out).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &f).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(c)
}

/// Keeps a result as a candidate: its bytes as `elements/kept/SHA.png`
/// and `c` as a line of the element's candidates, its sha256 the bytes'
/// and its round the next. The same picture made again is the candidate
/// it already is.
pub fn add_candidate(
    src: &Path,
    id: &str,
    bytes: &[u8],
    mut c: Candidate,
) -> Result<Candidate, String> {
    c.sha256 = sha_of(bytes);
    let have = candidates(src, id);
    let pic = kept_path(src, &c.sha256);
    fs::create_dir_all(kept(src)).map_err(|e| format!("{}: {e}", kept(src).display()))?;
    if !pic.is_file() {
        fs::write(&pic, bytes).map_err(|e| format!("writing {}: {e}", pic.display()))?;
    }
    if let Some(was) = have.iter().find(|x| x.sha256 == c.sha256) {
        return Ok(was.clone());
    }
    c.round = have.iter().map(|x| x.round).max().unwrap_or(0) + 1;
    let f = candidates_path(src, id);
    // The line and its newline in one write, so a line another process
    // appends at the same time is never inside it (local file systems).
    let line = record_format::json_line(Kind::ElementCandidate, &c)?;
    gp_evidence::jsonl::append(&f, &line).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(c)
}

/// A made-up record of each source kind, with every step among them, for
/// the tests.
#[cfg(test)]
fn samples() -> Vec<Record> {
    let sha = |c: char| c.to_string().repeat(64);
    let out = |file: &str, from: &str, c: char| Output {
        file: file.to_owned(),
        from: from.to_owned(),
        size: [64, 32],
        sha256: sha(c),
        feeds: vec![format!("stage_piece {}", file.replace(['/', '.'], "-"))],
    };
    vec![
        Record {
            id: "lamp".into(),
            scene: "shop".into(),
            note: "The lamp over the counter.\nMade twice.".into(),
            class: None,
            source: Source::Prompt(Prompt {
                model: "seedream5.5".into(),
                model_version: "runway 2024-11-06 seedream5.5".into(),
                seed: Some(4_294_967_295),
                ratio: "1:1".into(),
                quality: UNKNOWN.into(),
                prompt: "A brass lamp on a flat magenta backdrop.\nNo text.".into(),
                call: "element:lamp@aa11".into(),
                result: sha('1'),
                own: [("element".to_owned(), "A brass lamp.".to_owned())]
                    .into_iter()
                    .collect(),
                layers: vec![LayerVersion {
                    layer: "look".into(),
                    sha256: sha('2'),
                }],
                references: vec![
                    Reference {
                        tag: "style".into(),
                        sha256: sha('3'),
                        from: "element:wall#pieces/wall.png".into(),
                        source_sha256: String::new(),
                    },
                    Reference {
                        tag: "face".into(),
                        sha256: UNKNOWN.into(),
                        from: "pose:R01@abcd".into(),
                        source_sha256: String::new(),
                    },
                ],
                nudge: None,
            }),
            steps: vec![
                Step::Key {
                    on: String::new(),
                    name: "keyed".into(),
                    color: "auto".into(),
                    near: None,
                    rim: true,
                    inside: false,
                    inside_within: None,
                },
                Step::Cut {
                    on: "keyed".into(),
                    name: "lamp".into(),
                    rect: None,
                    object: Some(2),
                    objects: None,
                },
                Step::Scale {
                    on: String::new(),
                    name: String::new(),
                    size: [48, 24],
                    filter: Filter::Lanczos3,
                },
                Step::Lean {
                    on: String::new(),
                    name: String::new(),
                    thousandths: -250,
                },
                Step::Pad {
                    on: String::new(),
                    name: "right".into(),
                    size: [64, 32],
                    at: [8, 8],
                },
                Step::Flip {
                    on: "right".into(),
                    name: "left".into(),
                    across: Across::X,
                },
            ],
            outputs: vec![
                out("pieces/lamp.png", "right", '4'),
                out("pieces/lamp-left.png", "left", '5'),
            ],
            fit: Some(FitRule {
                min_iou: Some(800),
                max_box_shift: Some(2),
            }),
            approved: Some(Approved {
                at_ms: 1_800_000_000_000,
                gp: String::new(),
                outputs: vec![ApprovedOutput {
                    file: "pieces/lamp.png".into(),
                    sha256: sha('4'),
                }],
            }),
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        },
        Record {
            id: "sign".into(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Drawn(Drawn {
                canvas: [64, 32],
                draw: vec![
                    Shape::Fill {
                        color: "102030".into(),
                    },
                    Shape::Rect {
                        at: [2, 2, 60, 28],
                        color: "405060".into(),
                        outline: "00000080".into(),
                        outline_width: Some(2),
                    },
                    Shape::RoundedRect {
                        at: [4, 4, 56, 24],
                        radius: 3,
                        color: "40506080".into(),
                    },
                    Shape::Ellipse {
                        at: [8, 8, 16, 16],
                        color: "ffffff".into(),
                        outline: String::new(),
                        outline_width: None,
                    },
                    Shape::Line {
                        from: [0, 31],
                        to: [63, 31],
                        width: 1,
                        color: "000000".into(),
                    },
                    Shape::Arc {
                        at: [30, 6, 20, 20],
                        start: -90,
                        end: 90,
                        width: 2,
                        color: "c0c0c0".into(),
                    },
                    Shape::Polygon {
                        points: vec![[0, 0], [8, 0], [0, 8]],
                        color: "ff0000".into(),
                        outline: "200000".into(),
                        outline_width: None,
                    },
                    Shape::Point {
                        at: [63, 0],
                        color: "ffffff".into(),
                    },
                ],
            }),
            steps: vec![
                Step::Recolor {
                    on: String::new(),
                    name: "night".into(),
                    colors: vec![["102030".into(), "000010".into()]],
                    saturation: Some(800),
                    lightness: None,
                    tint: "3a2a5a".into(),
                    tint_amount: Some(250),
                },
                Step::Gradient {
                    on: String::new(),
                    name: String::new(),
                    from: "00000000".into(),
                    to: "00000080".into(),
                    across: Across::Y,
                    rect: Some([0, 16, 64, 16]),
                },
                Step::Noise {
                    on: String::new(),
                    name: String::new(),
                    seed: 41,
                    amount: 6,
                    mono: true,
                },
                Step::Palette {
                    on: String::new(),
                    name: String::new(),
                    colors: vec!["000010".into(), "3a2a5a".into(), "c0c0c0".into()],
                },
                Step::Mask {
                    on: String::new(),
                    name: "night-cut".into(),
                    by: SOURCE.into(),
                    at: [0, 0],
                    clear: false,
                },
            ],
            outputs: vec![
                out("pieces/sign.png", SOURCE, '6'),
                out("pieces/sign-night.png", "night", '7'),
            ],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        },
        Record {
            id: "floor".into(),
            scene: "shop".into(),
            note: String::new(),
            class: None,
            source: Source::Derived(Derived {
                inputs: vec![
                    Input {
                        name: "plank".into(),
                        sha256: sha('8'),
                        from: "theme:pieces/plank.png".into(),
                    },
                    Input {
                        name: "drain".into(),
                        sha256: sha('9'),
                        from: "element:sign#pieces/sign.png".into(),
                    },
                ],
            }),
            steps: vec![
                Step::Tile {
                    on: "plank".into(),
                    name: "run".into(),
                    size: [64, 32],
                    mirror: true,
                },
                Step::Compose {
                    name: "floor".into(),
                    size: [64, 32],
                    layers: vec![
                        Layer {
                            picture: "run".into(),
                            at: [0, 0],
                            hole: false,
                        },
                        Layer {
                            picture: "drain".into(),
                            at: [24, -4],
                            hole: true,
                        },
                    ],
                },
                Step::Script {
                    run: vec!["python3".into(), "scripts/wear.py".into()],
                    script_sha256: sha('e'),
                    timeout_s: Some(30),
                    env: [("WEAR".to_owned(), "3".to_owned())].into_iter().collect(),
                    inputs: vec![
                        ScriptInput {
                            name: "floor.png".into(),
                            from: "picture:floor".into(),
                            sha256: UNKNOWN.into(),
                        },
                        ScriptInput {
                            name: "grain.png".into(),
                            from: "file:samples/grain.png".into(),
                            sha256: sha('f'),
                        },
                    ],
                    outputs: vec![ScriptOutput {
                        name: "worn".into(),
                        file: "worn.png".into(),
                    }],
                },
                Step::Cut {
                    on: "worn".into(),
                    name: "edge".into(),
                    rect: Some([0, 0, 64, 32]),
                    object: None,
                    objects: None,
                },
            ],
            outputs: vec![out("pieces/floor.png", "edge", 'a')],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        },
        Record {
            id: "door".into(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Adopted(Adopted {
                why: Why::Script,
                made_by: "scripts/door.py".into(),
                script_sha256: sha('b'),
                near: Some(Near {
                    sample: "file:samples/door.png".into(),
                    sha256: sha('c'),
                    pixels: 12,
                    of: 2048,
                    steps: vec![
                        Step::Key {
                            on: String::new(),
                            name: String::new(),
                            color: "ff00ff".into(),
                            near: Some(32),
                            rim: false,
                            inside: false,
                            inside_within: None,
                        },
                        Step::Scale {
                            on: String::new(),
                            name: String::new(),
                            size: [64, 32],
                            filter: Filter::Box,
                        },
                        Step::FitBox {
                            on: String::new(),
                            name: String::new(),
                            size: [64, 32],
                            by: FitBy::Height,
                            stand: Stand::Bottom,
                        },
                    ],
                }),
            }),
            steps: Vec::new(),
            outputs: vec![out("pieces/door.png", SHIPPED, 'd')],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 101: a record of each source kind, with every step of
    /// the closed set and every shape among them, is written, read and
    /// written again to the same bytes, in a fixed field order.
    #[test]
    fn a_record_of_each_source_kind_and_every_step_round_trips_byte_for_byte() {
        let all = samples();
        let kinds: Vec<&str> = all.iter().map(|r| r.source.kind()).collect();
        assert_eq!(kinds, ["prompt", "drawn", "derived", "adopted"]);
        let mut ops: BTreeSet<&str> = BTreeSet::new();
        let d = tempfile::tempdir().unwrap();
        for r in &all {
            ops.extend(r.steps.iter().map(Step::op));
            if let Source::Adopted(Adopted { near: Some(n), .. }) = &r.source {
                ops.extend(n.steps.iter().map(Step::op));
            }
            assert_eq!(problems(r), Vec::<String>::new(), "{}", r.id);
            let text = to_text(r).unwrap();
            assert!(
                text.starts_with("format = \"gp-element 2\"\nid = "),
                "{text}"
            );
            let back = from_text(&text).unwrap();
            assert_eq!(&back, r, "{text}");
            assert_eq!(to_text(&back).unwrap(), text);
            // Through the file too.
            let f = write(d.path(), r).unwrap();
            assert_eq!(f, d.path().join(format!("elements/{}.toml", r.id)));
            assert_eq!(fs::read_to_string(&f).unwrap(), text);
            let read_back = read(d.path(), &r.id).unwrap();
            write(d.path(), &read_back).unwrap();
            assert_eq!(fs::read_to_string(&f).unwrap(), text);
        }
        assert_eq!(ops.into_iter().collect::<Vec<_>>(), {
            let mut o = OPS.to_vec();
            o.sort_unstable();
            o
        });
        // The order of a record's parts is the format's.
        let text = to_text(&all[0]).unwrap();
        let at = |w: &str| text.find(w).unwrap_or_else(|| panic!("{w} in {text}"));
        assert!(at("\n[source]") < at("\n[[step]]"), "{text}");
        assert!(at("\n[[step]]") < at("\n[[output]]"), "{text}");
        assert!(at("\n[[output]]") < at("\n[approved]"), "{text}");
        assert!(text.contains("kind = \"prompt\""), "{text}");
        assert!(text.contains("op = \"key\""), "{text}");
        assert!(text.contains("as = \"keyed\""), "{text}");
        let (records, unread) = read_all(d.path());
        assert_eq!(unread, Vec::<String>::new());
        let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["door", "floor", "lamp", "sign"]);
        assert_eq!(problems_across(&records), Vec::<String>::new());
    }

    /// GitHub issue 139: a record says what an output is shown with when
    /// a person judges it. The table is written after the outputs, `over`
    /// is left out when it is so, the text reads back to the same record
    /// and the same bytes, a record without the table writes none, and
    /// `problems` names a picture outside the theme and an output the
    /// record does not have.
    #[test]
    fn a_shown_with_table_round_trips_and_a_record_without_one_writes_none() {
        let mut r = samples().remove(0);
        let plain = to_text(&r).unwrap();
        assert!(!plain.contains("shown_with"), "{plain}");
        assert_eq!(to_text(&from_text(&plain).unwrap()).unwrap(), plain);
        let file = r.outputs[0].file.clone();
        r.shown_with = vec![
            ShownWith {
                output: String::new(),
                picture: "pieces/handle.png".into(),
                at: [-42, 15],
                over: true,
                flip: false,
            },
            ShownWith {
                output: file.clone(),
                picture: "pieces/plate.png".into(),
                at: [4, 0],
                over: false,
                flip: false,
            },
        ];
        assert_eq!(problems(&r), Vec::<String>::new());
        let text = to_text(&r).unwrap();
        assert!(
            text.contains(&format!(
                "\n[[shown_with]]\npicture = \"pieces/handle.png\"\nat = [-42, 15]\n\n[[shown_with]]\noutput = \"{file}\"\npicture = \"pieces/plate.png\"\nat = [4, 0]\nover = false\n"
            )),
            "{text}"
        );
        let at = |w: &str| text.find(w).unwrap_or_else(|| panic!("{w} in {text}"));
        assert!(at("\n[[output]]") < at("\n[[shown_with]]"), "{text}");
        assert!(at("\n[[shown_with]]") < at("\n[approved]"), "{text}");
        let back = from_text(&text).unwrap();
        assert_eq!(back, r);
        assert_eq!(to_text(&back).unwrap(), text);
        // A field the table does not have is refused by name.
        let e = from_text(&text.replace("over = false", "above = false")).unwrap_err();
        assert!(e.contains("above"), "{e}");
        r.shown_with[0].picture = "../handle.png".into();
        r.shown_with[1].output = "pieces/none.png".into();
        let wrong = problems(&r);
        assert!(
            wrong.iter().any(|w| w.starts_with(
                "shown_with 1: its picture \"../handle.png\" is not a PNG of the theme's folder"
            )),
            "{wrong:?}"
        );
        assert!(
            wrong.iter().any(|w| w == "shown_with 2 names the output pieces/none.png, which is no output of this record"),
            "{wrong:?}"
        );
    }

    /// GitHub issue 101, the drawn shapes: a drawing with every shape of
    /// the closed set is written as a literal and read back to the same
    /// bytes, an outline is left out when a shape has none, a field no
    /// shape has and a shape that is no word are refused by name when the
    /// file is read, and `problems` names a box of no size, a width out of
    /// its range, an outline's width alone, a polygon of two points, a
    /// colour that is none and a number too large.
    #[test]
    fn a_drawings_shapes_round_trip_and_each_bad_one_is_named() {
        let sign = samples().remove(1);
        let Source::Drawn(d) = &sign.source else {
            panic!("the drawn sample")
        };
        assert_eq!(d.draw.iter().map(Shape::word).collect::<Vec<_>>(), SHAPES);
        let text = to_text(&sign).unwrap();
        let shapes = "\
[source]
kind = \"drawn\"
canvas = [64, 32]

[[source.draw]]
shape = \"fill\"
color = \"102030\"

[[source.draw]]
shape = \"rect\"
at = [2, 2, 60, 28]
color = \"405060\"
outline = \"00000080\"
outline_width = 2

[[source.draw]]
shape = \"rounded_rect\"
at = [4, 4, 56, 24]
radius = 3
color = \"40506080\"

[[source.draw]]
shape = \"ellipse\"
at = [8, 8, 16, 16]
color = \"ffffff\"

[[source.draw]]
shape = \"line\"
from = [0, 31]
to = [63, 31]
width = 1
color = \"000000\"

[[source.draw]]
shape = \"arc\"
at = [30, 6, 20, 20]
start = -90
end = 90
width = 2
color = \"c0c0c0\"

[[source.draw]]
shape = \"polygon\"
points = [[0, 0], [8, 0], [0, 8]]
color = \"ff0000\"
outline = \"200000\"

[[source.draw]]
shape = \"point\"
at = [63, 0]
color = \"ffffff\"
";
        assert!(text.contains(shapes), "{text}");
        assert_eq!(to_text(&from_text(&text).unwrap()).unwrap(), text);
        // Refused when the file is read, by name.
        for (from, to, word) in [
            ("width = 1\n", "width = 1\ndash = 2\n", "dash"),
            (
                "shape = \"point\"\n",
                "shape = \"point\"\nsize = 2\n",
                "size",
            ),
            (
                "outline_width = 2\n",
                "outline_width = 2\nfill = true\n",
                "fill",
            ),
            ("shape = \"point\"", "shape = \"star\"", "star"),
            ("at = [63, 0]\n", "", "at"),
            ("width = 1\n", "width = \"thin\"\n", "thin"),
        ] {
            assert!(text.contains(from), "{from}");
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains(word), "{to}: {e}");
        }
        // Named by problems, each with its shape's place in the drawing.
        let said = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            problems(&from_text(&text.replace(from, to)).unwrap())
        };
        for (from, to, want) in [
            (
                "at = [2, 2, 60, 28]",
                "at = [2, 2, 0, 28]",
                "source.draw 2: its box has no width or height",
            ),
            (
                "at = [8, 8, 16, 16]",
                "at = [8, 8, 16, -1]",
                "source.draw 4: its box has no width or height",
            ),
            (
                "width = 1\n",
                "width = 0\n",
                "source.draw 5: its width is 0, not from 1 to 8",
            ),
            (
                "width = 1\n",
                "width = 9\n",
                "source.draw 5: its width is 9, not from 1 to 8",
            ),
            (
                "outline_width = 2",
                "outline_width = 9",
                "source.draw 2: its outline_width is 9, not from 1 to 8",
            ),
            (
                "outline_width = 2",
                "outline_width = 0",
                "source.draw 2: its outline_width is 0, not from 1 to 8",
            ),
            (
                "outline = \"00000080\"\n",
                "",
                "source.draw 2: `outline_width` is given without `outline`, its colour",
            ),
            (
                "outline = \"200000\"",
                "outline = \"dark\"",
                "source.draw 7: its outline \"dark\" is not a colour (RRGGBB or RRGGBBAA)",
            ),
            (
                "points = [[0, 0], [8, 0], [0, 8]]",
                "points = [[0, 0], [8, 0]]",
                "source.draw 7: a polygon has three points or more",
            ),
            (
                "at = [63, 0]\ncolor = \"ffffff\"",
                "at = [63, 0]\ncolor = \"white\"",
                "source.draw 8: \"white\" is not a colour (RRGGBB or RRGGBBAA)",
            ),
            (
                "to = [63, 31]",
                "to = [16385, 31]",
                "source.draw 5: a number of its place or size is past 16384 either side of 0",
            ),
            (
                "at = [63, 0]",
                "at = [63, -16385]",
                "source.draw 8: a number of its place or size is past 16384 either side of 0",
            ),
        ] {
            assert_eq!(said(from, to), [want], "{to}");
        }
        // The largest numbers are sound.
        assert_eq!(
            said("to = [63, 31]", "to = [16384, -16384]"),
            Vec::<String>::new()
        );
        assert_eq!(said("width = 1\n", "width = 8\n"), Vec::<String>::new());
    }

    /// The owner's keep of what is approved over later candidates: a
    /// `[[turned_down]]` table added at the end of an approved prompt
    /// record's text, no other byte changed, read back as the record with
    /// it, twice as two tables; refused on a record not approved or not a
    /// prompt's.
    #[test]
    fn a_turned_down_table_is_added_to_an_approved_prompt_record() {
        let all = samples();
        let lamp = all
            .iter()
            .find(|r| matches!(r.source, Source::Prompt(_)))
            .unwrap();
        let mut approved = lamp.clone();
        approved.approved = Some(Approved {
            at_ms: 5,
            gp: String::new(),
            outputs: Vec::new(),
        });
        let plain = to_text(&approved).unwrap();
        let t = crate::pose::TurnedDown {
            by: "owner".into(),
            given: "page".into(),
            at: "2026-12-08".into(),
            at_ms: 9,
            words: String::new(),
            kept: "a".repeat(64),
            pictures: vec!["b".repeat(64)],
        };
        let once = turn_down_text(&plain, &t).unwrap();
        assert!(once.starts_with(&plain));
        assert!(
            once[plain.len()..]
                .starts_with("\n[[turned_down]]\nby = \"owner\"\ngiven = \"page\"\n"),
            "{once}"
        );
        let twice = turn_down_text(&once, &t).unwrap();
        let back = from_text(&twice).unwrap();
        assert_eq!(back.turned_down, [t.clone(), t.clone()]);
        assert_eq!(to_text(&back).unwrap(), twice, "written as gp writes it");
        let mut open = lamp.clone();
        open.approved = None;
        let e = turn_down_text(&to_text(&open).unwrap(), &t).unwrap_err();
        assert!(e.contains("not approved"), "{e}");
        let adopted = all
            .iter()
            .find(|r| matches!(r.source, Source::Adopted(_)))
            .unwrap();
        let e = turn_down_text(&to_text(adopted).unwrap(), &t).unwrap_err();
        assert!(e.contains("only a prompt record"), "{e}");
    }

    /// GitHub issue 101, kept as shipped (the owner 2026-12-02): an
    /// adopted record's `[kept]` table is written last, as a literal
    /// here, and read back to the same bytes; a record without it is
    /// written without it; keep_text adds the table to a record's text
    /// and changes no other byte; a field the table does not have and a
    /// missing one are refused when the file is read; and `problems`
    /// names the table on a record of another kind, an empty `by` or
    /// `why`, and an `at` that is no day.
    #[test]
    fn a_kept_table_round_trips_on_an_adopted_record_and_is_a_problem_on_another_kind() {
        let [lamp, sign, floor, door] = <[Record; 4]>::try_from(samples()).unwrap();
        let plain = to_text(&door).unwrap();
        assert!(!plain.contains("kept"), "{plain}");
        let k = Kept {
            by: "owner".into(),
            at: "2026-12-02".into(),
            why: "The door stays as it ships: it reads well, and \"good enough\" was said.".into(),
        };
        let mut kept = door.clone();
        kept.kept = Some(k.clone());
        assert_eq!(problems(&kept), Vec::<String>::new());
        let text = to_text(&kept).unwrap();
        let table = "\n[kept]\nby = \"owner\"\nat = \"2026-12-02\"\nwhy = 'The door stays as it ships: it reads well, and \"good enough\" was said.'\n";
        assert_eq!(text, format!("{plain}{table}"));
        let back = from_text(&text).unwrap();
        assert_eq!(back, kept);
        assert_eq!(to_text(&back).unwrap(), text);
        assert_eq!(k.words(), format!("by owner on 2026-12-02: {}", k.why));
        // Added to the text it is the same file, and nothing before the
        // table is touched, whatever is there.
        assert_eq!(keep_text(&plain, &k).unwrap(), text);
        let with_comment = plain.replace("[source]", "# kept by hand\n[source]");
        assert_eq!(
            keep_text(&with_comment, &k).unwrap(),
            format!("{with_comment}{table}")
        );
        assert_eq!(
            keep_text(plain.trim_end(), &k).unwrap(),
            format!("{}\n{table}", plain.trim_end())
        );
        // Not twice, not on a record gp makes again, and not with a
        // field that is wrong.
        let e = keep_text(&text, &k).unwrap_err();
        assert!(
            e.starts_with("it is kept as shipped already, by owner on 2026-12-02: "),
            "{e}"
        );
        for other in [&lamp, &sign, &floor] {
            let e = keep_text(&to_text(other).unwrap(), &k).unwrap_err();
            assert_eq!(
                e,
                format!(
                    "its source is {}, which gp makes again: only an adopted record is kept as shipped",
                    other.source.kind()
                )
            );
        }
        let no_day = Kept {
            at: "yesterday".into(),
            ..k.clone()
        };
        assert_eq!(
            keep_text(&plain, &no_day).unwrap_err(),
            "kept.at is \"yesterday\", not a day as YYYY-MM-DD"
        );
        // Refused when the file is read.
        let e = from_text(&text.replace("by = \"owner\"\n", "")).unwrap_err();
        assert!(e.contains("missing field `by`"), "{e}");
        let e = from_text(&text.replace("\nat = ", "\nuntil = \"2027\"\nat = ")).unwrap_err();
        assert!(e.contains("until"), "{e}");
        // Problems: on another kind, and the table's own fields.
        for other in [&lamp, &sign, &floor] {
            let mut r = other.clone();
            r.kept = Some(k.clone());
            assert_eq!(
                problems(&r),
                [format!(
                    "[kept] is for an adopted record, a picture kept as it ships by decision: this record's source is {}, which gp makes again",
                    other.source.kind()
                )],
                "{}",
                other.id
            );
        }
        let mut r = door.clone();
        r.kept = Some(Kept {
            by: " ".into(),
            at: "2026-13-02".into(),
            why: String::new(),
        });
        assert_eq!(
            problems(&r),
            [
                "kept.by is empty: who decided, a word such as \"owner\"",
                "kept.at is \"2026-13-02\", not a day as YYYY-MM-DD",
                "kept.why is empty: why it is kept as shipped, in words",
            ]
        );
        for (day, ok) in [
            ("2026-12-02", true),
            ("2026-01-31", true),
            ("2026-00-10", false),
            ("2026-12-32", false),
            ("2026-12-00", false),
            ("26-12-02", false),
            ("2026/12/02", false),
            ("2026-12-2", false),
            ("2026-12-02 ", false),
            ("", false),
        ] {
            assert_eq!(date_ok(day), ok, "{day:?}");
        }
    }

    /// A fit_box step's `by` is `height`, `box` or `stretch`, each written
    /// as read, and another word is refused by name: what a gp from
    /// before `stretch` says of a record that has it.
    #[test]
    fn a_fit_box_step_by_stretch_round_trips_and_another_word_is_refused_by_name() {
        let text = to_text(&samples()[3]).unwrap();
        let height = "op = \"fit_box\"\nsize = [64, 32]\nby = \"height\"\nstand = \"bottom\"\n";
        assert!(text.contains(height), "{text}");
        for (word, by) in [("box", FitBy::Box), ("stretch", FitBy::Stretch)] {
            let other = text.replace(height, &height.replace("height", word));
            let r = from_text(&other).unwrap();
            let Source::Adopted(Adopted { near: Some(n), .. }) = &r.source else {
                panic!("an adopted record with steps")
            };
            assert!(
                n.steps
                    .iter()
                    .any(|s| matches!(s, Step::FitBox { by: b, .. } if *b == by)),
                "{word}"
            );
            assert_eq!(problems(&r), Vec::<String>::new(), "{word}");
            assert_eq!(to_text(&r).unwrap(), other, "{word}");
        }
        let e = from_text(&text.replace(height, &height.replace("height", "fill"))).unwrap_err();
        assert!(e.contains("fill"), "{e}");
    }

    /// GitHub issue 101: a cut step's `objects = "all"` is written as
    /// read and is no problem alone; with `object`, with `box`, with both
    /// or with none of the three the step is a problem by name; another
    /// word than `all` is refused by the word.
    #[test]
    fn a_cut_step_of_all_objects_round_trips_and_is_refused_beside_object_or_box() {
        let one = "op = \"cut\"\non = \"keyed\"\nas = \"lamp\"\nobject = 2\n";
        let text = samples()
            .iter()
            .map(|r| to_text(r).unwrap())
            .find(|t| t.contains(one))
            .expect("a sample that cuts object 2");
        let all = text.replace(one, &one.replace("object = 2", "objects = \"all\""));
        let r = from_text(&all).unwrap();
        let cuts_all = |s: &Step| {
            matches!(
                s,
                Step::Cut {
                    rect: None,
                    object: None,
                    objects: Some(Objects::All),
                    ..
                }
            )
        };
        assert_eq!(to_text(&r).unwrap(), all);
        assert!(r.steps.iter().any(cuts_all), "{:?}", r.steps);
        assert_eq!(problems(&r), Vec::<String>::new());
        let refused = format!("step 2 (cut): {CUT_ONE_OF}");
        assert_eq!(
            refused,
            "step 2 (cut): it takes one of `box`, `object` and `objects`"
        );
        for with in [
            "object = 2\nobjects = \"all\"\n",
            "box = [0, 0, 8, 8]\nobjects = \"all\"\n",
            "box = [0, 0, 8, 8]\nobject = 2\nobjects = \"all\"\n",
            "",
        ] {
            let other = text.replace(one, &one.replace("object = 2\n", with));
            let r = from_text(&other).unwrap();
            assert!(problems(&r).contains(&refused), "{with:?}");
        }
        let e = from_text(&all.replace("\"all\"", "\"some\"")).unwrap_err();
        assert!(e.contains("some"), "{e}");
    }

    /// GitHub issue 119: a key step's `inside` and `inside_within` are
    /// written as read, a record without them is written without them,
    /// and a bad value is refused: `inside` that is no true or false and an
    /// `inside_within` that is no number by the value and the step (the
    /// reader names no field for a value of the wrong kind), and by name a
    /// field beside it this gp does not know (what a
    /// gp from before `inside` says of a record that has it),
    /// `inside_within` of 0 or over the largest, `inside_within` alone,
    /// and `inside` with a colour.
    #[test]
    fn a_key_steps_inside_round_trips_and_a_bad_value_is_refused_by_name() {
        let plain = "op = \"key\"\nas = \"keyed\"\ncolor = \"auto\"\nrim = true\n\n";
        let text = samples()
            .iter()
            .map(|r| to_text(r).unwrap())
            .find(|t| t.contains(plain))
            .expect("a sample with a key step by auto");
        assert!(!text.contains("inside"), "{text}");
        let with = |more: &str| text.replace(plain, &format!("{}\n{more}\n\n", plain.trim_end()));
        let key_of = |r: &Record| {
            r.steps.iter().find_map(|s| match s {
                Step::Key {
                    inside,
                    inside_within,
                    ..
                } => Some((*inside, *inside_within)),
                _ => None,
            })
        };
        assert_eq!(key_of(&from_text(&text).unwrap()), Some((false, None)));
        for (more, want) in [
            ("inside = true", (true, None)),
            ("inside = true\ninside_within = 20", (true, Some(20))),
            ("inside = true\ninside_within = 64", (true, Some(64))),
        ] {
            let other = with(more);
            let r = from_text(&other).unwrap();
            assert_eq!(key_of(&r), Some(want), "{more}");
            assert_eq!(problems(&r), Vec::<String>::new(), "{more}");
            assert_eq!(to_text(&r).unwrap(), other, "{more}");
        }
        // `inside = false` reads, and is written as the record without it.
        let off = from_text(&with("inside = false")).unwrap();
        assert_eq!(to_text(&off).unwrap(), text);
        for (more, word) in [
            ("inside = \"yes\"", "string \"yes\", expected a boolean"),
            ("inside = 1", "integer `1`, expected a boolean"),
            (
                "inside = true\ninside_within = \"tight\"",
                "string \"tight\"",
            ),
            ("inside = true\ninside_near = 20", "inside_near"),
        ] {
            let e = from_text(&with(more)).unwrap_err();
            assert!(e.contains(word), "{more}: {e}");
        }
        let said = |more: &str| problems(&from_text(&with(more)).unwrap()).join("\n");
        for (more, want) in [
            (
                "inside = true\ninside_within = 0",
                "its inside_within is 0, not from 1 to 64",
            ),
            (
                "inside = true\ninside_within = 65",
                "its inside_within is 65, not from 1 to 64",
            ),
            (
                "inside_within = 20",
                "`inside_within` is given without `inside = true`",
            ),
        ] {
            assert!(said(more).contains(want), "{more}: {}", said(more));
        }
        let colour = with("inside = true").replace("color = \"auto\"", "color = \"ff00ff\"");
        let e = problems(&from_text(&colour).unwrap()).join("\n");
        assert!(e.contains("`inside` is for `color = \"auto\"`"), "{e}");
    }

    /// A file that is not a record is refused with the field named, and
    /// read_all lists it without stopping.
    #[test]
    fn a_file_with_an_unknown_or_missing_field_is_refused_by_name() {
        let good = to_text(&samples()[3]).unwrap();
        let err = |text: &str| from_text(text).unwrap_err();
        // A file with no format line is a version 1 record (issue 205), so
        // one with an id alone is refused by the field it lacks.
        assert_eq!(err("id = \"x\"\n"), "missing field `source`");
        let other = good.replace("gp-element 2", "gp-element 9");
        assert!(err(&other).contains("gp-element 9"), "{}", err(&other));
        let extra = good.replace("id = \"door\"", "id = \"door\"\ncolour = \"red\"");
        assert!(err(&extra).contains("colour"), "{}", err(&extra));
        let in_source = good.replace("why = \"script\"", "why = \"script\"\nwhen = 3");
        assert!(err(&in_source).contains("when"), "{}", err(&in_source));
        let no_why = good.replace("why = \"script\"\n", "");
        assert!(err(&no_why).contains("why"), "{}", err(&no_why));
        let kind = good.replace("kind = \"adopted\"", "kind = \"found\"");
        assert!(err(&kind).contains("found"), "{}", err(&kind));
        let op = good.replace("op = \"key\"", "op = \"blur\"");
        assert!(err(&op).contains("blur"), "{}", err(&op));
        // A script step's own tables refuse an unknown field too.
        let script = to_text(&samples()[2]).unwrap();
        assert!(
            script.contains("op = \"script\"\nrun = [\"python3\", \"scripts/wear.py\"]\n"),
            "{script}"
        );
        assert!(script.contains("\n[step.env]\nWEAR = \"3\"\n"), "{script}");
        assert!(
            script.contains("\n[[step.inputs]]\nname = \"floor.png\"\nfrom = \"picture:floor\"\n"),
            "{script}"
        );
        let net = script.replace("timeout_s = 30", "timeout_s = 30\nnetwork = true");
        assert!(err(&net).contains("network"), "{}", err(&net));
        let input = script.replace(
            "name = \"grain.png\"",
            "name = \"grain.png\"\nmode = \"ro\"",
        );
        assert!(err(&input).contains("mode"), "{}", err(&input));
        let in_step = good.replace("op = \"scale\"", "op = \"scale\"\nangle = 3");
        assert!(err(&in_step).contains("angle"), "{}", err(&in_step));
        let no_sha = good.replace(&format!("sha256 = \"{}\"\n", "d".repeat(64)), "");
        assert!(err(&no_sha).contains("sha256"), "{}", err(&no_sha));
        // A prompt source with a field left out: unknown is said, never
        // left out.
        let prompt = to_text(&samples()[0]).unwrap();
        let no_quality = prompt.replace("quality = \"unknown\"\n", "");
        assert!(err(&no_quality).contains("quality"), "{}", err(&no_quality));

        let d = tempfile::tempdir().unwrap();
        write(d.path(), &samples()[3]).unwrap();
        fs::write(dir(d.path()).join("bad.toml"), extra).unwrap();
        fs::write(dir(d.path()).join("other.toml"), &good).unwrap();
        fs::create_dir_all(kept(d.path())).unwrap();
        let (records, unread) = read_all(d.path());
        assert_eq!(records.len(), 1);
        assert_eq!(unread.len(), 2, "{unread:?}");
        assert!(unread[0].contains("bad.toml") && unread[0].contains("colour"));
        assert!(
            unread[1].contains("the file's name says other"),
            "{unread:?}"
        );
    }

    /// problems() names each fault of a record that reads.
    #[test]
    fn problems_names_each_fault_of_a_record() {
        let has = |r: &Record, want: &str| {
            let p = problems(r);
            assert!(p.iter().any(|l| l.contains(want)), "{want}: {p:?}");
        };
        let [lamp, sign, floor, door] = <[Record; 4]>::try_from(samples()).unwrap();

        let mut r = lamp.clone();
        r.id = "Lamp One".into();
        has(&r, "can't name an element");
        // A field left empty where unknown is the word.
        let mut r = lamp.clone();
        if let Source::Prompt(p) = &mut r.source {
            p.model = String::new();
            p.call = String::new();
            p.references[0].sha256 = "abc".into();
            p.references[1].from = String::new();
            p.layers[0].sha256 = String::new();
        }
        has(&r, "source.model is empty");
        has(&r, "source.call is empty");
        has(&r, "source.reference 1's sha256 is not a sha256");
        has(&r, "source.reference 2's from is empty");
        has(&r, "source.layers \"look\"'s sha256 is empty");
        // The same output file twice.
        let mut r = lamp.clone();
        r.outputs[1].file = r.outputs[0].file.clone();
        has(&r, "output pieces/lamp.png is written twice in this record");
        // An output with no source of pixels, each way.
        let mut r = lamp.clone();
        r.outputs[0].from = "middle".into();
        has(
            &r,
            "output pieces/lamp.png has no source of pixels: \"middle\" names no input and no step's result",
        );
        r.outputs[0].from = String::new();
        has(&r, "has no source of pixels: its `from` is empty");
        r.outputs[0].from = SHIPPED.into();
        has(&r, "only an adopted record's output is from \"shipped\"");
        let mut r = lamp.clone();
        if let Source::Prompt(p) = &mut r.source {
            p.result = UNKNOWN.into();
        }
        r.steps.clear();
        r.outputs.truncate(1);
        r.outputs[0].from = SOURCE.into();
        // A prompt record not made yet has no fault for that: its picture
        // is the one a call makes.
        assert!(
            !problems(&r).iter().any(|l| l.contains("source of pixels")),
            "{:?}",
            problems(&r)
        );
        r.fit = Some(FitRule {
            min_iou: Some(1001),
            max_box_shift: None,
        });
        has(&r, "fit.min_iou is 0 to 1000 thousandths");
        let mut r = sign.clone();
        r.fit = Some(FitRule {
            min_iou: None,
            max_box_shift: Some(1),
        });
        has(&r, "[fit] is for a prompt record");
        let mut r = sign.clone();
        if let Source::Drawn(d) = &mut r.source {
            d.draw.clear();
        }
        has(
            &r,
            "output pieces/sign.png has no source of pixels: the source draws nothing",
        );
        has(
            &r,
            "step 1 (recolor): it names no picture (`on`) and nothing comes before it",
        );
        let mut r = floor.clone();
        if let Source::Derived(d) = &mut r.source {
            d.inputs.clear();
        }
        has(
            &r,
            "step 1 (tile): `on` \"plank\" names no picture made before it",
        );
        has(
            &r,
            "step 2 (compose): its layer \"drain\" names no picture made before it",
        );
        let mut r = door.clone();
        r.outputs[0].from = SOURCE.into();
        has(&r, "an adopted record's output is from \"shipped\"");
        r.outputs.clear();
        has(&r, "it has no output");
        // An output's own fields.
        let mut r = door.clone();
        r.outputs[0].sha256 = "none".into();
        r.outputs[0].size = [0, 8];
        has(
            &r,
            "output pieces/door.png: its sha256 is not 64 hex digits",
        );
        has(
            &r,
            "output pieces/door.png: its size has no width or height",
        );
        r.outputs[0].file = "../door.png".into();
        has(&r, "with no `..`");
        // Steps.
        let mut r = lamp.clone();
        r.steps[1] = Step::Cut {
            on: "keyed".into(),
            name: "keyed".into(),
            rect: Some([0, 0, 8, 8]),
            object: Some(1),
            objects: None,
        };
        has(
            &r,
            "step 2 (cut): it takes one of `box`, `object` and `objects`",
        );
        has(&r, "step 2 (cut): the name \"keyed\" is given twice");
        let mut r = sign.clone();
        r.steps[0] = Step::Recolor {
            on: String::new(),
            name: SOURCE.into(),
            colors: vec![["red".into(), "000000".into()]],
            saturation: None,
            lightness: None,
            tint: String::new(),
            tint_amount: None,
        };
        has(&r, "\"red\" is not a colour");
        has(&r, "`as` can't be \"source\"");
        if let Source::Drawn(d) = &mut r.source {
            d.canvas = [0, 0];
            d.draw[0] = Shape::Fill {
                color: "blue".into(),
            };
        }
        has(&r, "source.canvas has no width or height");
        has(&r, "source.draw 1: \"blue\" is not a colour");
        // A recolor step's other form, out of its ranges.
        let mut r = sign.clone();
        r.steps[0] = Step::Recolor {
            on: String::new(),
            name: "night".into(),
            colors: Vec::new(),
            saturation: Some(5000),
            lightness: None,
            tint: "blue".into(),
            tint_amount: Some(2000),
        };
        has(&r, "its tint \"blue\" is not a colour (RRGGBB)");
        has(&r, "saturation and lightness are 0 to 4000 thousandths");
        has(&r, "tint_amount is 0 to 1000 thousandths");
        // A script step (GitHub issue 101, the owner 2026-12-02).
        let mut r = floor.clone();
        assert_eq!(r.steps[2].op(), "script");
        r.steps[2] = Step::Script {
            run: Vec::new(),
            script_sha256: "abc".into(),
            timeout_s: Some(0),
            env: [
                ("shine".to_owned(), "2".to_owned()),
                ("GP_ELEMENT_IN".to_owned(), "/".to_owned()),
            ]
            .into_iter()
            .collect(),
            inputs: vec![
                ScriptInput {
                    name: "sub/plank.png".into(),
                    from: "picture:nothing".into(),
                    sha256: "zz".into(),
                },
                ScriptInput {
                    name: "web.png".into(),
                    from: "https://example.invalid/web.png".into(),
                    sha256: UNKNOWN.into(),
                },
            ],
            outputs: vec![ScriptOutput {
                name: "run".into(),
                file: "../made.png".into(),
            }],
        };
        for want in [
            "step 3 (script): `run` is the words that start it",
            "step 3 (script): script_sha256 is not a sha256 (64 hex digits) or \"unknown\"",
            "step 3 (script): timeout_s is a second or more",
            "step 3 (script): \"shine\" can't be set in env",
            "step 3 (script): \"GP_ELEMENT_IN\" can't be set in env",
            "step 3 (script): its input \"sub/plank.png\" is not a plain file name given once",
            "step 3 (script): its input \"nothing\" names no picture made before it",
            "step 3 (script): its input web.png's from \"https://example.invalid/web.png\" is not element:ID#FILE",
            "step 3 (script): its input sub/plank.png's sha256 is not a sha256",
            "step 3 (script): its output \"run\" writes \"../made.png\", which is not a file in its working folder",
            // A script's output is a name like a step's `as`.
            "step 3 (script): the name \"run\" is given twice",
            // And the step after it no longer has the picture it took.
            "step 4 (cut): `on` \"worn\" names no picture made before it",
        ] {
            has(&r, want);
        }
        if let Step::Script { outputs, .. } = &mut r.steps[2] {
            outputs.clear();
        }
        has(
            &r,
            "step 3 (script): it names no output, so it makes no picture",
        );
        // A script step needs no picture before it: a record whose
        // script makes its picture from nothing is sound.
        let mut r = floor.clone();
        if let Source::Derived(d) = &mut r.source {
            d.inputs.clear();
        }
        r.steps.drain(..2);
        if let Step::Script { inputs, .. } = &mut r.steps[0] {
            inputs.remove(0);
        }
        assert_eq!(problems(&r), Vec::<String>::new());
        // An adopted record.
        let mut r = door.clone();
        r.steps = lamp.steps.clone();
        if let Source::Adopted(a) = &mut r.source {
            a.made_by = String::new();
        }
        has(&r, "an adopted record has no steps of its own");
        has(&r, "source.script_sha256 is given and source.made_by");
        // The approval.
        let mut r = lamp.clone();
        r.approved.as_mut().unwrap().outputs[0].file = "pieces/gone.png".into();
        has(
            &r,
            "approved names pieces/gone.png, which is no output of this record",
        );
        // Across records.
        let mut other = door.clone();
        other.id = "gate".into();
        assert_eq!(
            problems_across(&[door.clone(), other, lamp]),
            ["output pieces/door.png is written by two records, door and gate"]
        );
    }
}
