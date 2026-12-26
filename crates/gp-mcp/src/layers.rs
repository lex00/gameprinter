//! A theme's pose prompts in layers (docs/theme-kit.md, "Prompts in
//! layers"; GitHub issue 95). A pose's prompt is composed from parts kept
//! once each in the run folder (`$GP_HOME/work/theme-runs/GAME/THEME`):
//!
//! - `prompts/theme.toml`: the order of the parts, the `global` words every
//!   pose sends, the `lighting` words every pose and every clip sends, and
//!   one text per reference (`[refs]`: `face`, `outline`,
//!   `look`, `own`), sent only when the call sends that reference, and
//!   `game_draws`, the words for a thing the game draws itself, sent by
//!   each pose that names such a thing;
//! - `prompts/scenes/NAME.toml`: a scene's framing (`proportions`, `only`);
//! - `prompts/characters/NAME.toml`: a character's `description` and the
//!   `look_features` that go where the look text says `{look_features}`;
//! - `prompts/history.jsonl`: every save of a layer, one line each;
//! - `prompts/drafts.json`: a layer's words being tried, not saved yet.
//!
//! A pose's record (`poses/CELL.toml`) names its scene and character and
//! keeps its own words under `[layers]`: its pose sentence, its additions,
//! the parts it switches off and the parts it replaces for itself.
//! [`compose`] is the one place the text is put together, and it says which
//! layer each part of the text came from.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::pose;

pub use gp_theme_records::pose::{LayerVersion, PoseLayers};

/// The parts of a composed prompt, in the order a theme sends them unless
/// its file says another.
pub const SLOTS: [&str; 12] = [
    "global",
    "lighting",
    "character",
    "ref.face",
    "ref.outline",
    "scene.proportions",
    "ref.look",
    "ref.own",
    "pose",
    "game_draws",
    "scene.only",
    "extra",
];

/// The parts a theme's own order may leave unnamed because it was written
/// before they were parts, each with the part it follows: it goes right
/// after that one, where the usual order has it, and not after the pose's
/// additions.
const LATER_SLOTS: [(&str, &str); 3] = [
    ("lighting", "global"),
    ("ref.own", "ref.look"),
    ("game_draws", "pose"),
];

/// The parts a pose owns: a worker's call may change these and no other.
pub const POSE_SLOTS: [&str; 2] = ["pose", "extra"];

/// Where a character's look features go in the look text.
pub const LOOK_FEATURES: &str = "{look_features}";
/// What goes where a look sentence says `{look_features}` for a character
/// that keeps none.
pub const NO_LOOK_FEATURES: &str = "face, colours and markings";

/// Where a pose's thing goes in the words for what the game draws itself.
pub const THING: &str = "{thing}";

/// Where the name of a character's ground goes in any shared words
/// ("Keep @orig's flat {ground} background"). With no ground kept for the
/// character it is `magenta`.
pub const GROUND: &str = "{ground}";

/// The grounds a character may be sent and drawn on, by name: the flat
/// colour around the figure in `@orig` and in the picture made, which the
/// fit clears. Magenta is every character's unless his layer names
/// another (GitHub issue 223): the model returns a ground as a range of
/// its colour, so a purple or pink character on magenta has skin the cut
/// can take for ground, and on green has none.
pub const GROUNDS: [(&str, [u8; 3]); 5] = [
    ("magenta", [255, 0, 255]),
    ("green", [0, 255, 0]),
    ("blue", [0, 0, 255]),
    ("cyan", [0, 255, 255]),
    ("yellow", [255, 255, 0]),
];

/// A ground's colour by its name.
pub fn ground_rgb(name: &str) -> Option<[u8; 3]> {
    GROUNDS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// A colour's hue in degrees, 0 to 359. None for a near-grey colour, which
/// has none: its strongest channel is less than [`GREY`] over its weakest.
pub fn hue_of(c: [u8; 3]) -> Option<u32> {
    let (r, g, b) = (f64::from(c[0]), f64::from(c[1]), f64::from(c[2]));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d < f64::from(GREY) {
        return None;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Some((h * 60.0).round() as u32 % 360)
}

/// The least a colour's strongest channel is over its weakest for it to
/// have a hue ([`hue_of`]).
pub const GREY: u8 = 24;

/// How many degrees of hue a figure's colours keep from a ground for the
/// ground to be safe for it ([`ground_fits`]): the grounds are 60 apart.
pub const HUE_CLEAR: u32 = 45;

/// How a ground suits a figure, by hue ([`ground_fits`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroundFit {
    pub name: &'static str,
    pub rgb: [u8; 3],
    /// How many degrees of hue the figure's nearest colour is from the
    /// ground. None for a figure with no hue at all.
    pub away: Option<u32>,
    /// That nearest colour: the mean of the pixels no farther in hue.
    pub nearest: Option<[u8; 3]>,
    /// The figure's pixels within [`HUE_CLEAR`] degrees of the ground.
    pub near: usize,
    /// The figure's pixels in all, the near-grey ones too.
    pub of: usize,
    /// Whether the figure keeps clear of the ground: `away` is
    /// [`HUE_CLEAR`] or more, or the figure has no hue.
    pub safe: bool,
}

impl GroundFit {
    /// The fit in a line's words.
    pub fn words(&self) -> String {
        match (self.away, self.nearest) {
            (Some(a), Some(c)) if !self.safe => format!(
                "{}: {a}° (#{:02X}{:02X}{:02X}; {} of {} pixels within {HUE_CLEAR}°)",
                self.name, c[0], c[1], c[2], self.near, self.of
            ),
            (Some(a), _) => format!("{}: the figure's nearest hue is {a}° away", self.name),
            _ => format!("{}: the figure has no hue", self.name),
        }
    }
}

/// How each of [`GROUNDS`] suits a figure, by hue, the outline and the
/// shading counted like any other pixel: `colours` is every colour the
/// figure has with how many pixels have it. A ground's distance is to the
/// nearest hue that one pixel in 200 of the figure has, so a stray pixel
/// rules nothing out; a near-grey pixel has no hue ([`hue_of`]) and rules
/// nothing out either. The stills and the clips both choose by this.
pub fn ground_fits(colours: &[([u8; 3], usize)]) -> Vec<GroundFit> {
    let mut bins = vec![(0usize, [0u64; 3]); 360];
    let mut of = 0usize;
    for (c, n) in colours {
        of += n;
        if let Some(h) = hue_of(*c) {
            let b = &mut bins[h as usize];
            b.0 += n;
            for (to, v) in b.1.iter_mut().zip(c) {
                *to += u64::from(*v) * *n as u64;
            }
        }
    }
    let floor = (of / 200).max(1);
    GROUNDS
        .iter()
        .map(|(name, rgb)| {
            let gh = hue_of(*rgb).unwrap_or(0);
            let (mut n, mut sum, mut near) = (0usize, [0u64; 3], 0usize);
            let (mut away, mut nearest) = (None, None);
            for d in 0..=180u32 {
                let mut at = vec![(gh + d) % 360];
                if d != 0 && d != 180 {
                    at.push((gh + 360 - d) % 360);
                }
                for h in at {
                    let b = &bins[h as usize];
                    n += b.0;
                    for (to, v) in sum.iter_mut().zip(b.1) {
                        *to += v;
                    }
                }
                if d < HUE_CLEAR {
                    near = n;
                }
                if away.is_none() && n >= floor {
                    away = Some(d);
                    nearest = Some(sum.map(|v| (v / n as u64) as u8));
                }
            }
            GroundFit {
                name,
                rgb: *rgb,
                away,
                nearest,
                near,
                of,
                safe: away.is_none_or(|a| a >= HUE_CLEAR),
            }
        })
        .collect()
}

/// [`ground_fits`] of a picture's solid pixels.
pub fn ground_fits_of(pixels: &[[u8; 4]]) -> Vec<GroundFit> {
    let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    for p in pixels.iter().filter(|p| p[3] >= 128) {
        *count.entry([p[0], p[1], p[2]]).or_default() += 1;
    }
    ground_fits(&count.into_iter().collect::<Vec<_>>())
}

/// The ground gp proposes of `fits`: `prefer` (a theme's own, by name)
/// when it is safe for the figure, else the one farthest from the
/// figure's hues, the first of [`GROUNDS`] among equals.
pub fn proposed_ground<'a>(fits: &'a [GroundFit], prefer: Option<&str>) -> &'a GroundFit {
    if let Some(f) = fits.iter().find(|f| Some(f.name) == prefer && f.safe) {
        return f;
    }
    let far = |f: &GroundFit| f.away.unwrap_or(u32::MAX);
    let mut best = &fits[0];
    for f in fits {
        if far(f) > far(best) {
            best = f;
        }
    }
    best
}

/// What the fits say of the figure and `ground`, the ground it is on or
/// would be: how many of its pixels are near that ground's hue, and which
/// grounds are safe. When none is, it says so.
pub fn ground_check(fits: &[GroundFit], ground: &str) -> String {
    let safe: Vec<&str> = fits.iter().filter(|f| f.safe).map(|f| f.name).collect();
    let on = fits.iter().find(|f| f.name == ground);
    let mut out = match on {
        Some(f) if f.safe => format!(
            "{ground} is safe: {} of the figure's {} pixels are within {HUE_CLEAR}° of its hue",
            f.near, f.of
        ),
        Some(f) => format!(
            "{ground} clashes: {} of the figure's {} pixels are within {HUE_CLEAR}° of its hue, the nearest {}° away",
            f.near,
            f.of,
            f.away.unwrap_or(0)
        ),
        None => format!("{ground} is no ground"),
    };
    if safe.is_empty() {
        out.push_str("; no ground is safe for this figure: change its design to keep one hue clear, or accept a harder cut");
    } else {
        out.push_str(&format!("; safe: {}", safe.join(", ")));
    }
    out
}

/// The ground farthest from every colour of `pens` (a character's own
/// colours), by hue: [`ground_fits`] with each pen counted once. Magenta
/// when there are no pens.
pub fn farthest_ground(pens: &[[u8; 3]]) -> &'static str {
    let colours: Vec<([u8; 3], usize)> = pens.iter().map(|p| (*p, 1)).collect();
    proposed_ground(&ground_fits(&colours), None).name
}

/// How far two colours are apart in RGB: the sum of the channels'
/// differences.
pub fn pen_distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum()
}

/// How far the nearest of `pens` is from `c` ([`pen_distance`]); the
/// largest u32 when there are no pens.
pub fn nearest_pen(pens: &[[u8; 3]], c: [u8; 3]) -> u32 {
    pens.iter()
        .map(|p| pen_distance(*p, c))
        .min()
        .unwrap_or(u32::MAX)
}

/// The text for a pose's own earlier picture sent as `@own`, for a theme
/// that keeps none (`[refs] own`). A look anchor can't name itself as
/// `@look`, so this is what holds its style when it is made again (GitHub
/// issue 110).
pub const OWN_TEXT: &str = "@own is an earlier finished picture of him: match its rendering, shading and lighting exactly, and take only his look from it (his {look_features}, and the way he is drawn and lit); the pose and expression come from @orig.";

/// `prompts/theme.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    /// The parts in the order they are sent ([`SLOTS`] when empty).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The words every pose sends.
    #[serde(default)]
    pub global: String,
    /// The lighting, in words every pose and every clip of the theme
    /// sends, right after `global` (GitHub issue 379): one layer, so the
    /// light is read and changed as one thing. `{ground}` names the
    /// character's ground. Empty for a theme whose `global` words light
    /// its poses, and then a clip sends gp's own ([`LIGHTING`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lighting: String,
    /// What is behind a character in a clip a move drives, in words, for
    /// a clip that says no other (GitHub issue 379): one setting for all
    /// of the theme's clips. Empty for the character's flat ground.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub backdrop: String,
    /// A picture of that setting, a file of the theme's source by its
    /// path from there, sent with the call in place of the words. Empty
    /// for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub backdrop_picture: String,
    /// The ground the theme prefers for its characters, one of [`GROUNDS`]
    /// by name: a character that keeps none takes it unless its own
    /// colours are near its hue ([`proposed_ground`]). Empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ground: String,
    /// The words of the theme's look that a picture which is no character
    /// sends too (an element of a scene: [`compose_element`]). `global`
    /// stays the poses' own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// Each scene's place itself, by the scene's name, for a picture of a
    /// thing in it that is no character ([`compose_element`]): its light,
    /// materials and mood. A scene's own file is a pose's framing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, String>,
    /// The words for something the game draws itself and the picture must
    /// leave out, with `{thing}` where a pose's thing goes (its glass). A
    /// pose that names a thing sends them; a pose that names none doesn't.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub game_draws: String,
    /// One text per reference, by its tag, sent when the call sends it.
    #[serde(default)]
    pub refs: BTreeMap<String, String>,
    /// Whether a pose's `@outline` is a guide: the figure's shape in grey
    /// with the original's own dark lines inside it, in place of the flat
    /// black shape (GitHub issue 221). The theme's `refs.outline` sentence
    /// is the theme's own and should say which it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outline_lines: bool,
    /// Whether a pose's `@look` is a hint sheet: the look pose's figure on
    /// the call's ground over swatches of its colours, in place of its
    /// picked picture as it is (GitHub issue 222). The theme's `refs.look`
    /// sentence is the theme's own and should say which it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub look_sheet: bool,
    /// What the hint sheet shows above its swatches: `figure` (the whole
    /// figure, and what an empty value means), `head` (the top of it, so
    /// less of its pose travels) or `colours` (nothing: swatches alone).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look_sheet_form: String,
    /// The kind of picture the theme's stills are, one of [`PICTURES`]:
    /// `sprite` (and what an empty value means) or `photo`. A character's
    /// first still takes its fixed sentences by it (`gp theme actor new`;
    /// GitHub issue 409).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// The image model a still made from words goes to when the call
    /// names none. Empty for gp's default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub still_model: String,
    /// The file format the theme's pictures are written in, one of
    /// [`PICTURE_FORMATS`]: `png`, or `webp` (lossy, alpha kept), which is
    /// what an empty value means for a theme of photos. Whole-frame photos
    /// as PNG are too large for a browser (GitHub issue 379).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture_format: String,
    /// The quality a WebP picture is written at, 0 to 100: 80 where it
    /// says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_quality: Option<u8>,
}

/// The kinds of picture a theme's stills are ([`Theme::picture`]), the
/// default first.
pub const PICTURES: [&str; 2] = ["sprite", "photo"];

/// The file formats a theme's pictures are written in
/// ([`Theme::picture_format`]).
pub const PICTURE_FORMATS: [&str; 2] = ["png", "webp"];

/// The quality a theme's WebP pictures are written at where it says none.
pub const PICTURE_QUALITY: u8 = 80;

impl Theme {
    /// The kind of picture its stills are: `sprite` where it says none.
    pub fn picture(&self) -> &str {
        match self.picture.trim() {
            "" => PICTURES[0],
            p => p,
        }
    }

    /// The format its pictures are written in: where it says none, `webp`
    /// for a theme of photos and `png` for any other.
    pub fn picture_format(&self) -> &str {
        match self.picture_format.trim() {
            "" if self.picture() == "photo" => PICTURE_FORMATS[1],
            "" => PICTURE_FORMATS[0],
            f => f,
        }
    }

    /// The quality its WebP pictures are written at.
    pub fn picture_quality(&self) -> u8 {
        self.picture_quality.unwrap_or(PICTURE_QUALITY).min(100)
    }

    /// A picture as the theme keeps its files: the bytes to write.
    pub fn encoded(&self, img: &gp_theme::pix::Rgba) -> Result<Vec<u8>, String> {
        encoded(img, self.picture_format(), self.picture_quality())
    }
}

/// A picture's bytes in one of [`PICTURE_FORMATS`].
pub fn encoded(img: &gp_theme::pix::Rgba, format: &str, quality: u8) -> Result<Vec<u8>, String> {
    match format {
        "png" => Ok(img.png()),
        "webp" => img.webp(quality),
        f => Err(format!(
            "{f} is no picture format: one is {}",
            PICTURE_FORMATS.join(", ")
        )),
    }
}

/// The theme's settings of the run at `run`, or the defaults where it has
/// no prompt layers.
pub fn theme_of(run: &Path) -> Theme {
    read(run).map(|l| l.theme).unwrap_or_default()
}

/// `prompts/scenes/NAME.toml`: a scene's framing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub name: String,
    /// Which parts of the body the picture holds, and how they keep the
    /// original's sizes.
    #[serde(default)]
    pub proportions: String,
    /// What to leave out of the picture.
    #[serde(default)]
    pub only: String,
}

/// `prompts/characters/NAME.toml`: what every pose of a character says of
/// him.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Words {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// What the look text names of him, where it says `{look_features}`.
    #[serde(default)]
    pub look_features: String,
    /// The colour bank the game draws him in, 0 to 3, when his sprite
    /// codes are drawn in other banks for other things: his poses are
    /// fitted under it (`pic NAME@BANK`). It is no part of any prompt.
    /// GitHub issue 137.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<u8>,
    /// The ground his poses are sent and drawn on, one of [`GROUNDS`] by
    /// name; empty is magenta. It is the word that goes where shared
    /// words say `{ground}`. GitHub issue 223.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ground: String,
    /// The pose whose picked picture every other pose of the character
    /// sends as `@look` (a hint sheet of it when the theme's `look_sheet`
    /// is on), where the pose names no look of its own and has not taken
    /// its look off. Empty for none. GitHub issue 222.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// The form of the hint sheet cut for this character's poses, where
    /// it is not the theme's (`look_sheet_form`): `figure`, `head` or
    /// `colours`. A character drawn as a bust wants `figure`: the top 45%
    /// of a bust cuts through its face.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look_form: String,
}

/// A run's layers, read whole.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layers {
    pub theme: Theme,
    pub scenes: BTreeMap<String, Scene>,
    pub characters: BTreeMap<String, Words>,
}

/// One part of a composed prompt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub slot: String,
    /// Where its words are kept: `global`, `character:NAME`, `scene:NAME`,
    /// `ref:TAG`, `game_draws` or `pose` (the pose's own, a replaced part
    /// among them).
    pub layer: String,
    /// Whether the words are this pose's own.
    pub own: bool,
    /// Its bytes in the composed text.
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// A composed prompt: the text a call sends and where each part came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Composed {
    pub text: String,
    pub parts: Vec<Part>,
}

/// A text with each run of space as one.
pub fn plain(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The layer a slot's shared words are kept in for a pose.
pub fn layer_of(slot: &str, p: &PoseLayers) -> String {
    match slot {
        "global" => "global".into(),
        "lighting" => "lighting".into(),
        "character" => format!("character:{}", p.character),
        "scene.proportions" | "scene.only" => format!("scene:{}", p.scene),
        "game_draws" => "game_draws".into(),
        s if s.starts_with("ref.") => format!("ref:{}", &s[4..]),
        _ => "pose".into(),
    }
}

/// The shared words of a slot for a pose, as its layer keeps them now
/// (nothing of the pose's own off or replace).
pub fn shared_text(l: &Layers, p: &PoseLayers, slot: &str) -> String {
    let ground = l
        .characters
        .get(&p.character)
        .map(|c| c.ground.trim())
        .filter(|g| !g.is_empty())
        .unwrap_or(GROUNDS[0].0);
    shared_words(l, p, slot).replace(GROUND, ground)
}

/// [`shared_text`] before the ground's name is put in.
fn shared_words(l: &Layers, p: &PoseLayers, slot: &str) -> String {
    let scene = l.scenes.get(&p.scene);
    let ch = l.characters.get(&p.character);
    match slot {
        "global" => l.theme.global.clone(),
        "lighting" => l.theme.lighting.clone(),
        "character" => ch.map(|c| c.description.clone()).unwrap_or_default(),
        "scene.proportions" => scene.map(|s| s.proportions.clone()).unwrap_or_default(),
        "scene.only" => scene.map(|s| s.only.clone()).unwrap_or_default(),
        // Nothing for a pose that names no thing.
        "game_draws" if p.game_draws.trim().is_empty() => String::new(),
        "game_draws" => l.theme.game_draws.replace(THING, p.game_draws.trim()),
        s if s.starts_with("ref.") => {
            let t = ref_text(l, &s[4..]);
            // A character that names no features of its own takes these,
            // so the sentence reads whole.
            let features = ch
                .map(|c| c.look_features.trim())
                .filter(|f| !f.is_empty())
                .unwrap_or(NO_LOOK_FEATURES);
            t.replace(LOOK_FEATURES, features)
        }
        _ => String::new(),
    }
}

/// The text kept for a reference's tag: the theme's, and for `own` in a
/// theme that keeps none, [`OWN_TEXT`].
fn ref_text(l: &Layers, tag: &str) -> String {
    match l.theme.refs.get(tag) {
        Some(t) => t.clone(),
        None if tag == "own" => OWN_TEXT.to_owned(),
        None => String::new(),
    }
}

/// The parts in the order a theme sends them: its own order, each part
/// once, with any part it leaves unnamed after them in the usual order, so
/// no part's words are dropped by a short list. A part that came after
/// such a list was written ([`LATER_SLOTS`]) goes right after the part it
/// follows in the usual order. A name that is no part is passed over.
pub fn order_of(l: &Layers) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for name in &l.theme.order {
        if let Some(s) = SLOTS.iter().find(|s| **s == name.as_str())
            && !out.contains(s)
        {
            out.push(s);
        }
    }
    if !out.is_empty() {
        for (s, after) in LATER_SLOTS {
            if !out.contains(&s)
                && let Some(i) = out.iter().position(|x| *x == after)
            {
                out.insert(i + 1, s);
            }
        }
    }
    for s in SLOTS {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// The prompt a pose sends: each part of the theme's order, one a line,
/// empty ones left out. A reference's part goes only when the call sends
/// that reference (`sent`: its tags), so no sentence is left naming a
/// picture the model never gets. The words for what the game draws itself
/// go only for a pose that names such a thing. A part the pose switched off
/// is left out, and one it replaced is its own words.
pub fn compose(l: &Layers, p: &PoseLayers, sent: &[String]) -> Composed {
    let order = order_of(l);
    let mut out = Composed::default();
    for slot in order {
        if p.off.iter().any(|o| o == slot) {
            continue;
        }
        if let Some(tag) = slot.strip_prefix("ref.")
            && !sent.iter().any(|t| t == tag)
        {
            continue;
        }
        if slot == "game_draws" && p.game_draws.trim().is_empty() {
            continue;
        }
        let (text, own) = match slot {
            "pose" => (p.pose.clone(), true),
            "extra" => (p.extra.clone(), true),
            s => match p.replace.get(s) {
                Some(t) => (t.clone(), true),
                None => (shared_text(l, p, s), false),
            },
        };
        let text = text.trim().to_owned();
        if text.is_empty() {
            continue;
        }
        if !out.text.is_empty() {
            out.text.push('\n');
        }
        let start = out.text.len();
        out.text.push_str(&text);
        out.parts.push(Part {
            slot: slot.to_owned(),
            layer: if own {
                "pose".into()
            } else {
                layer_of(slot, p)
            },
            own,
            start,
            end: out.text.len(),
            text,
        });
    }
    out
}

/// The shared layers of a composed prompt whose words `approved` (the
/// prompt that made a pose's approved picture) doesn't hold: the layers
/// that changed since, so the picture was made with older words.
pub fn older_layers(c: &Composed, approved: &str) -> Vec<String> {
    let had = plain(approved);
    let mut out: Vec<String> = Vec::new();
    for part in c.parts.iter().filter(|p| !p.own) {
        if !had.contains(&plain(&part.text)) && !out.contains(&part.layer) {
            out.push(part.layer.clone());
        }
    }
    out
}

fn dir(run: &Path) -> PathBuf {
    run.join("prompts")
}

fn theme_path(run: &Path) -> PathBuf {
    pose::real(&dir(run).join("theme.toml"))
}

fn scene_path(run: &Path, name: &str) -> PathBuf {
    pose::real(
        &dir(run)
            .join("scenes")
            .join(format!("{}.toml", pose::safe(name))),
    )
}

fn character_path(run: &Path, name: &str) -> PathBuf {
    pose::real(
        &dir(run)
            .join("characters")
            .join(format!("{}.toml", pose::safe(name))),
    )
}

fn read_all<T: for<'a> Deserialize<'a>>(d: &Path) -> Vec<T> {
    let mut files: Vec<PathBuf> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|f| toml::from_str(&fs::read_to_string(f).ok()?).ok())
        .collect()
}

/// The run's layers, when it has any (`prompts/theme.toml` is there).
pub fn read(run: &Path) -> Option<Layers> {
    let theme: Theme = toml::from_str(&fs::read_to_string(theme_path(run)).ok()?).ok()?;
    let scenes: Vec<Scene> = read_all(&pose::real_dir(&dir(run).join("scenes")));
    let characters: Vec<Words> = read_all(&pose::real_dir(&dir(run).join("characters")));
    Some(Layers {
        theme,
        scenes: scenes.into_iter().map(|s| (s.name.clone(), s)).collect(),
        characters: characters
            .into_iter()
            .map(|c| (c.name.clone(), c))
            .collect(),
    })
}

fn put(f: &Path, text: &str) -> Result<(), String> {
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(f, text).map_err(|e| format!("writing {}: {e}", f.display()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// One save of a layer, a line of `prompts/history.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    /// The layer and the field of it saved: `global`, `game_draws`, `ref:TAG`,
    /// `character:NAME`, `character:NAME:look_features`,
    /// `scene:NAME:proportions`, `scene:NAME:only`.
    pub layer: String,
    pub sha256: String,
    pub text: String,
    pub at_ms: u64,
    /// `person` (the editor) or `worker`, or `migration`.
    pub who: String,
}

fn history_path(run: &Path) -> PathBuf {
    pose::real(&dir(run).join("history.jsonl"))
}

/// Every save of the run's layers, oldest first; `layer` narrows it to one.
pub fn history(run: &Path, layer: Option<&str>) -> Vec<Version> {
    fs::read_to_string(history_path(run))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Version>(l).ok())
        .filter(|v| layer.is_none_or(|l| v.layer == l))
        .collect()
}

fn remember(run: &Path, layer: &str, text: &str, who: &str) -> Result<(), String> {
    // The same words saved again are no new version.
    if history(run, Some(layer))
        .last()
        .is_some_and(|v| v.text == text)
    {
        return Ok(());
    }
    let v = Version {
        layer: layer.to_owned(),
        sha256: pose::sha_of(text),
        text: text.to_owned(),
        at_ms: now_ms(),
        who: who.to_owned(),
    };
    let f = history_path(run);
    // The line and its newline in one write, so a line another process
    // appends at the same time is never inside it (local file systems).
    gp_evidence::jsonl::append_value(&f, &v).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// The text a layer key ([`Version::layer`]) holds now.
pub fn text_of(l: &Layers, key: &str) -> Option<String> {
    let parts: Vec<&str> = key.splitn(3, ':').collect();
    match parts.as_slice() {
        ["global"] => Some(l.theme.global.clone()),
        ["lighting"] => Some(l.theme.lighting.clone()),
        ["backdrop"] => Some(l.theme.backdrop.clone()),
        ["backdrop_picture"] => Some(l.theme.backdrop_picture.clone()),
        ["look"] => Some(l.theme.look.clone()),
        ["game_draws"] => Some(l.theme.game_draws.clone()),
        ["ref", "own"] => Some(ref_text(l, "own")),
        ["ref", tag] => l.theme.refs.get(*tag).cloned(),
        ["character", name] => l.characters.get(*name).map(|c| c.description.clone()),
        ["character", name, "look_features"] => {
            l.characters.get(*name).map(|c| c.look_features.clone())
        }
        ["scene", name, "proportions"] => l.scenes.get(*name).map(|s| s.proportions.clone()),
        ["scene", name, "only"] => l.scenes.get(*name).map(|s| s.only.clone()),
        ["scene", name, "setting"] => l.theme.settings.get(*name).cloned(),
        _ => None,
    }
}

/// `l` with the layer key's text set to `text`. A character or scene the
/// key names is made when the run has none of that name. An unknown key is
/// refused.
pub fn with_text(l: &Layers, key: &str, text: &str) -> Result<Layers, String> {
    let mut l = l.clone();
    let text = text.trim().to_owned();
    let parts: Vec<&str> = key.splitn(3, ':').collect();
    match parts.as_slice() {
        ["global"] => l.theme.global = text,
        ["lighting"] => l.theme.lighting = text,
        ["backdrop"] => l.theme.backdrop = text,
        ["backdrop_picture"] => l.theme.backdrop_picture = text,
        ["look"] => l.theme.look = text,
        ["game_draws"] => l.theme.game_draws = text,
        ["ref", tag] if !tag.is_empty() => {
            l.theme.refs.insert((*tag).to_owned(), text);
        }
        ["character", name] | ["character", name, "look_features"] if !name.is_empty() => {
            let c = l
                .characters
                .entry((*name).to_owned())
                .or_insert_with(|| Words {
                    name: (*name).to_owned(),
                    ..Words::default()
                });
            if parts.len() == 3 {
                c.look_features = text;
            } else {
                c.description = text;
            }
        }
        ["scene", name, "setting"] if !name.is_empty() => {
            if text.is_empty() {
                l.theme.settings.remove(*name);
            } else {
                l.theme.settings.insert((*name).to_owned(), text);
            }
        }
        ["scene", name, field @ ("proportions" | "only")] if !name.is_empty() => {
            let s = l.scenes.entry((*name).to_owned()).or_insert_with(|| Scene {
                name: (*name).to_owned(),
                ..Scene::default()
            });
            if *field == "only" {
                s.only = text;
            } else {
                s.proportions = text;
            }
        }
        _ => return Err(format!("{key} names no layer of a theme's prompts")),
    }
    Ok(l)
}

/// Writes the whole of `l` to the run folder, each file in canonical form.
/// Nothing of any pose's record is touched.
pub fn write(run: &Path, l: &Layers) -> Result<(), String> {
    put(
        &theme_path(run),
        &toml::to_string(&l.theme).map_err(|e| e.to_string())?,
    )?;
    for (n, s) in l.scenes.iter().filter(|(n, _)| !n.is_empty()) {
        put(
            &scene_path(run, n),
            &toml::to_string(s).map_err(|e| e.to_string())?,
        )?;
    }
    for (n, c) in l.characters.iter().filter(|(n, _)| !n.is_empty()) {
        put(
            &character_path(run, n),
            &toml::to_string(c).map_err(|e| e.to_string())?,
        )?;
    }
    Ok(())
}

/// Saves one layer's words (`key` as [`Version::layer`]) and keeps the save
/// in the history. It makes no call and writes no pose's record: every pose
/// that uses the layer composes from the new words at its next call.
pub fn save(run: &Path, key: &str, text: &str, who: &str) -> Result<Layers, String> {
    let had = read(run).unwrap_or_default();
    if key == "global" && text.trim().is_empty() {
        return Err("empty global words would leave every pose without its style".into());
    }
    let l = with_text(&had, key, text)?;
    // The words as they were, kept first when the history has none of them.
    if let Some(was) = text_of(&had, key)
        && !was.trim().is_empty()
        && history(run, Some(key)).is_empty()
    {
        remember(run, key, was.trim(), "before")?;
    }
    write(run, &l)?;
    remember(run, key, text.trim(), who)?;
    Ok(l)
}

/// Keeps the colour bank a character is drawn in ([`Words::bank`]). It
/// is no layer of a prompt, so it has no history and no pose's words
/// change. Refused for a bank over 3 and for a character the run doesn't
/// keep.
pub fn set_bank(run: &Path, character: &str, bank: u8) -> Result<(), String> {
    if bank > 3 {
        return Err(format!("{bank} is no colour bank: one is 0 to 3"));
    }
    let mut l = read(run).ok_or("this theme has no prompt layers yet")?;
    let c = l
        .characters
        .get_mut(character)
        .ok_or_else(|| format!("the theme keeps no character {character}"))?;
    c.bank = Some(bank);
    write(run, &l)
}

/// Keeps the theme's settings for a still made from words: the kind of
/// picture ([`Theme::picture`]) and the image model
/// ([`Theme::still_model`]), each where one is given. Like a ground they
/// are no layer of a prompt and have no history.
pub fn set_still(run: &Path, picture: Option<&str>, model: Option<&str>) -> Result<(), String> {
    let mut l = read(run).ok_or("this theme has no prompt layers yet")?;
    if let Some(p) = picture {
        if !PICTURES.contains(&p) {
            return Err(format!(
                "{p} is no kind of picture: one is {}",
                PICTURES.join(", ")
            ));
        }
        p.clone_into(&mut l.theme.picture);
    }
    if let Some(m) = model {
        m.clone_into(&mut l.theme.still_model);
    }
    write(run, &l)
}

/// Keeps the ground a character's poses are sent and drawn on
/// ([`Words::ground`]). Like his bank it has no history. Refused for a
/// name that is no ground and for a character the run doesn't keep.
pub fn set_ground(run: &Path, character: &str, ground: &str) -> Result<(), String> {
    if ground_rgb(ground).is_none() {
        return Err(format!(
            "{ground} is no ground: one is {}",
            GROUNDS.map(|g| g.0).join(", ")
        ));
    }
    let mut l = read(run).ok_or("this theme has no prompt layers yet")?;
    let c = l
        .characters
        .get_mut(character)
        .ok_or_else(|| format!("the theme keeps no character {character}"))?;
    // Magenta is kept by its name too: a ground kept is the character's,
    // and no other is proposed for him.
    ground.clone_into(&mut c.ground);
    write(run, &l)
}

/// Keeps `cell` as the look of its character's other poses, or none with
/// an empty `cell`. The character's name comes back.
pub fn set_look(run: &Path, cell: &str, on: bool) -> Result<String, String> {
    let (mut l, _, p) = of(run, cell).ok_or_else(|| format!("{cell} has no prompt layers"))?;
    let c = l
        .characters
        .get_mut(&p.character)
        .ok_or_else(|| format!("{cell} names no character the theme keeps"))?;
    c.look = if on { cell.to_owned() } else { String::new() };
    write(run, &l)?;
    // `gp theme pose make` writes "look": false on each pose it makes with
    // no --look, so a kept look would reach none of them. Keeping one says
    // every other pose sends it: those marks come off now. One taken off
    // in the editor afterwards stays off.
    if on {
        for other in crate::pose::cells_of(run) {
            if other == cell || of(run, &other).is_none_or(|x| x.2.character != p.character) {
                continue;
            }
            let f = crate::pose::refs_path(run, &other);
            let Some(mut v) = std::fs::read_to_string(&f)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            else {
                continue;
            };
            if v["look"] == false
                && let Some(o) = v.as_object_mut()
            {
                o.remove("look");
                std::fs::write(&f, v.to_string()).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(p.character)
}

/// What the pose editor shows of a pose's character (its CHARACTER
/// section): its name, the look and ground it keeps, and its poses.
pub fn cast_of(run: &Path, cell: &str) -> Option<(String, Words, Vec<String>)> {
    let (l, _, p) = of(run, cell)?;
    let c = l.characters.get(&p.character)?.clone();
    let poses = crate::pose::cells_of(run)
        .into_iter()
        .filter(|x| of(run, x).is_some_and(|y| y.2.character == p.character))
        .collect();
    Some((p.character, c, poses))
}

/// Keeps a character's look and the form of his hint sheet by his name,
/// each where given: `look` a pose's cell or empty for none, `form` one of
/// `pose::HINT_FORMS` or empty for the theme's. Unlike [`set_look`] it
/// needs no pose of his and changes no pose's references. Like his bank
/// these have no history. Refused for a character the run doesn't keep.
pub fn set_cast(
    run: &Path,
    character: &str,
    look: Option<&str>,
    form: Option<&str>,
) -> Result<(), String> {
    let mut l = read(run).ok_or("this theme has no prompt layers yet")?;
    let c = l
        .characters
        .get_mut(character)
        .ok_or_else(|| format!("the theme keeps no character {character}"))?;
    if let Some(k) = look {
        c.look = k.trim().to_owned();
    }
    if let Some(f) = form {
        c.look_form = f.trim().to_owned();
    }
    write(run, &l)
}

/// The form of the hint sheet for a pose's calls: the pose's own
/// (`pose::hint_of`), else its character's, else the theme's, else empty
/// (the whole figure).
pub fn look_form_of(run: &Path, cell: &str) -> String {
    if let Some(h) = pose::hint_of(run, cell) {
        return h;
    }
    let Some(l) = read(run) else {
        return String::new();
    };
    of(run, cell)
        .and_then(|(_, _, p)| {
            l.characters
                .get(&p.character)
                .map(|c| c.look_form.trim().to_owned())
        })
        .filter(|f| !f.is_empty())
        .unwrap_or(l.theme.look_sheet_form)
}

/// The look a pose's character keeps for its poses, when it is another
/// pose than `cell`.
pub fn look_of(run: &Path, cell: &str) -> Option<String> {
    let (l, _, p) = of(run, cell)?;
    let look = l.characters.get(&p.character)?.look.trim().to_owned();
    (!look.is_empty() && look != cell).then_some(look)
}

/// The colour of the ground a pose is sent on, when its character keeps
/// one that is not magenta.
pub fn ground_of(run: &Path, cell: &str) -> Option<[u8; 3]> {
    let (l, _, p) = of(run, cell)?;
    let g = l.characters.get(&p.character)?.ground.trim().to_owned();
    ground_rgb(&g).filter(|c| *c != GROUNDS[0].1)
}

/// Saves a layer's older words again as its newest version (`sha` of the
/// version to bring back).
pub fn restore(run: &Path, key: &str, sha: &str, who: &str) -> Result<Layers, String> {
    let v = history(run, Some(key))
        .into_iter()
        .rev()
        .find(|v| v.sha256 == sha)
        .ok_or_else(|| format!("{key} has no version {sha}"))?;
    save(run, key, &v.text, who)
}

fn drafts_path(run: &Path) -> PathBuf {
    dir(run).join("drafts.json")
}

/// A layer's words being tried and not saved, with the pose they were
/// tried on (empty when drafted from the PROMPTS list).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    #[serde(default)]
    pub cell: String,
}

/// The layers' words being tried and not saved, by layer key.
pub fn drafts(run: &Path) -> BTreeMap<String, Draft> {
    fs::read_to_string(drafts_path(run))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Keeps (or with `None` drops) a layer's draft, with the pose it is tried
/// on when there is one. A draft changes no pose's prompt until it is
/// saved.
pub fn set_draft(
    run: &Path,
    key: &str,
    text: Option<&str>,
    cell: Option<&str>,
) -> Result<(), String> {
    let mut d = drafts(run);
    match text {
        Some(t) => {
            with_text(&Layers::default(), key, t)?;
            d.insert(
                key.to_owned(),
                Draft {
                    text: t.to_owned(),
                    cell: cell.unwrap_or("").to_owned(),
                },
            );
        }
        None => {
            d.remove(key);
        }
    }
    put(
        &drafts_path(run),
        &serde_json::to_string_pretty(&d).map_err(|e| e.to_string())?,
    )
}

/// `l` with one layer's draft in place of its saved words: what a pose
/// composes from when the draft is tried on it.
pub fn with_draft(l: &Layers, run: &Path, key: &str) -> Result<Layers, String> {
    let d = drafts(run);
    let t = d
        .get(key)
        .ok_or_else(|| format!("{key} has no draft to try"))?;
    with_text(l, key, &t.text)
}

/// The layer keys a pose composes from: its global, the words for what the
/// game draws itself, its references' texts, its character's and its
/// scene's.
pub fn keys_of(l: &Layers, p: &PoseLayers) -> Vec<String> {
    let mut out = vec![
        "global".to_owned(),
        "lighting".to_owned(),
        "game_draws".to_owned(),
    ];
    out.extend(l.theme.refs.keys().map(|t| format!("ref:{t}")));
    if !l.theme.refs.contains_key("own") {
        out.push("ref:own".to_owned());
    }
    if !p.character.is_empty() {
        out.push(format!("character:{}", p.character));
        out.push(format!("character:{}:look_features", p.character));
    }
    if !p.scene.is_empty() {
        out.push(format!("scene:{}:proportions", p.scene));
        out.push(format!("scene:{}:only", p.scene));
    }
    out
}

/// Whether a pose's composed prompt takes words from the layer key: it
/// uses the layer, and neither switched its slot off nor replaced it.
pub fn uses(p: &PoseLayers, key: &str) -> bool {
    let parts: Vec<&str> = key.splitn(3, ':').collect();
    let slot_free = |s: &str| !p.off.iter().any(|o| o == s) && !p.replace.contains_key(s);
    match parts.as_slice() {
        ["global"] => slot_free("global"),
        ["lighting"] => slot_free("lighting"),
        // Only a pose that names a thing takes the words about it.
        ["game_draws"] => slot_free("game_draws") && !p.game_draws.trim().is_empty(),
        ["ref", tag] => slot_free(&format!("ref.{tag}")),
        ["character", name] => p.character == *name && slot_free("character"),
        // The look features go in the look text and in the text for the
        // pose's own picture.
        ["character", name, "look_features"] => {
            p.character == *name && (slot_free("ref.look") || slot_free("ref.own"))
        }
        ["scene", name, "proportions"] => p.scene == *name && slot_free("scene.proportions"),
        ["scene", name, "only"] => p.scene == *name && slot_free("scene.only"),
        _ => false,
    }
}

/// Whether the prompt a pose composes holds the layer key's words when its
/// call sends the references `sent`: it [`uses`] the layer, and for a
/// reference's text (`ref:TAG`, and a character's look features, which go
/// in the look text) its call sends that reference. A pose that uses a
/// reference's text and doesn't send the reference would hold it, and
/// doesn't (GitHub issue 111: the PROMPTS list counted 36 poses for a face
/// text 4 composed prompts held).
pub fn holds(p: &PoseLayers, key: &str, sent: &[String]) -> bool {
    let parts: Vec<&str> = key.splitn(3, ':').collect();
    let goes = |tag: &str| sent.iter().any(|t| t == tag);
    let slot_free = |s: &str| !p.off.iter().any(|o| o == s) && !p.replace.contains_key(s);
    uses(p, key)
        && match parts.as_slice() {
            ["ref", tag] => goes(tag),
            ["character", _, "look_features"] => {
                (goes("look") && slot_free("ref.look")) || (goes("own") && slot_free("ref.own"))
            }
            _ => true,
        }
}

/// The shared layers the prompt a pose composes takes words from, each
/// with the sha256 of its words as `l` holds them: what a candidate keeps
/// of the layers that made it (GitHub issue 114). A reference's text that
/// names the character's look features counts those too. A part the pose
/// words for itself or leaves out is no shared layer's.
pub fn versions(l: &Layers, p: &PoseLayers, sent: &[String]) -> Vec<LayerVersion> {
    let mut out: Vec<LayerVersion> = Vec::new();
    for part in compose(l, p, sent).parts.iter().filter(|x| !x.own) {
        let mut keys: Vec<String> = key_of(&part.slot, p).into_iter().collect();
        if let Some(tag) = part.slot.strip_prefix("ref.")
            && ref_text(l, tag).contains(LOOK_FEATURES)
            && !p.character.is_empty()
        {
            keys.push(format!("character:{}:look_features", p.character));
        }
        for k in keys {
            if let Some(t) = text_of(l, &k)
                && !out.iter().any(|v| v.layer == k)
            {
                out.push(LayerVersion {
                    layer: k,
                    sha256: pose::sha_of(t.trim()),
                });
            }
        }
    }
    out
}

/// What a call's prompt was composed from, when it is the prompt the pose
/// composes from the run's layers (with `try_key`'s draft in place of its
/// saved words, for a draft tried on the pose): the shared layers'
/// versions and the pose's own parts. None for a pose that keeps a whole
/// prompt, or when the call sent other words.
pub fn made_from(
    run: &Path,
    cell: &str,
    sent: &[String],
    try_key: Option<&str>,
    prompt: &str,
) -> Option<(Vec<LayerVersion>, PoseLayers)> {
    let (l, _, p) = of(run, cell)?;
    let l = match try_key {
        Some(k) => with_draft(&l, run, k).ok()?,
        None => l,
    };
    (plain(&compose(&l, &p, sent).text) == plain(prompt)).then(|| (versions(&l, &p, sent), p))
}

// ---------------------------------------------------------------------
// Lighting, and a clip's prompt.

/// gp's own lighting words, for a theme that keeps none (`lighting` in
/// `prompts/theme.toml`): what a clip sends, and what the first character
/// of a theme is given. They ask for no light of any colour.
pub const LIGHTING: &str = "Flat, even light, the same in every picture and on every frame of a video. No light, reflection, tint, glow or rim of the {ground} background falls on the figure.";

/// The words about light that [`ground_light`] reads after a ground's
/// name.
const LIGHT_WORDS: [&str; 17] = [
    "light",
    "lights",
    "lighting",
    "glow",
    "tint",
    "tinted",
    "tinge",
    "rim",
    "reflection",
    "reflections",
    "backlight",
    "highlight",
    "highlights",
    "sheen",
    "shine",
    "halo",
    "cast",
];

/// The words of `prompt` that ask for light of the ground's own colour:
/// the ground's name right before a word about light ("green glow",
/// "magenta rim light", "green-tinted"), each as the prompt has it. Such a
/// light on the figure is what the cut takes for ground. It is exact and
/// no more: the colour by another name, a light word that comes first
/// ("lit in green") and a hue beside the ground's are not found.
pub fn ground_light(prompt: &str, ground: &str) -> Vec<String> {
    let low = prompt.to_lowercase();
    let words: Vec<&str> = low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for w in words.windows(2) {
        if w[0] == ground && LIGHT_WORDS.contains(&w[1]) {
            let said = format!("{} {}", w[0], w[1]);
            if !out.contains(&said) {
                out.push(said);
            }
        }
    }
    out
}

/// The refusal of a prompt that asks for light of its character's ground
/// ([`ground_light`]), in words; None for a prompt that asks for none.
pub fn ground_light_problem(prompt: &str, ground: &str) -> Option<String> {
    let said = ground_light(prompt, ground);
    (!said.is_empty()).then(|| {
        format!(
            "its prompt asks for light of the ground's own colour ({}) and the ground is {ground}: a {ground} light on the figure is cut away with the ground. Take the words out, or give the light another colour",
            said.iter()
                .map(|s| format!("\"{s}\""))
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// `text` without its sentences that name a reference picture (`@orig`,
/// `@outline`, `@look`): what a call that sends none of them says.
fn without_ref_sentences(text: &str) -> String {
    without_sentences(text, "@")
}

/// `text` for a clip whose background is a setting of its own, not the
/// character's flat ground: "the {ground} background" is "the setting",
/// and a sentence that still names the ground is left out, so the
/// ground's colour is nowhere in the prompt.
fn on_setting(text: &str) -> String {
    let mut t = text.to_owned();
    for was in ["background", "backdrop", "ground"] {
        t = t.replace(&format!("{GROUND} {was}"), "setting");
    }
    without_sentences(&t, GROUND)
}

/// `text` without its sentences that hold `word`.
fn without_sentences(text: &str, word: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0;
    let b = text.as_bytes();
    for (i, c) in text.char_indices() {
        let ends = c == '\n'
            || (matches!(c, '.' | '!' | '?')
                && b.get(i + 1).is_none_or(|n| n.is_ascii_whitespace()));
        if ends {
            out.push(&text[start..=i]);
            start = i + 1;
        }
    }
    out.push(&text[start..]);
    out.into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A clip's prompt, composed as a still's is ([`compose`]) from the same
/// layers (GitHub issue 379): the theme's `global`, its lighting (gp's
/// [`LIGHTING`] for a theme that keeps none), the character's
/// description, then `words` (what the character does) as the pose's own,
/// then `fixed`, the clip's own sentences, last. A clip sends its first
/// frame and no reference, so no reference's text goes and the shared
/// words' sentences that name one are left out. `{ground}` is `ground`,
/// in `fixed` too, and `{look_features}` in `fixed` is the character's.
/// With it come the versions of the shared layers it took words from and
/// the clip's own parts, as a candidate keeps them.
pub fn compose_clip(
    l: &Layers,
    character: &str,
    ground: &str,
    words: &str,
    fixed: &str,
) -> (Composed, Vec<LayerVersion>, PoseLayers) {
    compose_clip_on(l, character, ground, words, fixed, false)
}

/// [`compose_clip`], and with `setting` for a clip whose background is a
/// setting of its own (a move-driven clip's backdrop): the lighting
/// speaks of "the setting" where it names the ground's background, and
/// no shared sentence names the ground.
pub fn compose_clip_on(
    l: &Layers,
    character: &str,
    ground: &str,
    words: &str,
    fixed: &str,
    setting: bool,
) -> (Composed, Vec<LayerVersion>, PoseLayers) {
    let mut l = l.clone();
    if l.theme.lighting.trim().is_empty() {
        l.theme.lighting = LIGHTING.to_owned();
    }
    let c = l.characters.entry(character.to_owned()).or_default();
    c.ground = ground.to_owned();
    let features = Some(c.look_features.trim())
        .filter(|f| !f.is_empty())
        .unwrap_or(NO_LOOK_FEATURES)
        .to_owned();
    let own = PoseLayers {
        character: character.to_owned(),
        pose: words.trim().to_owned(),
        extra: fixed
            .replace(LOOK_FEATURES, &features)
            .replace(GROUND, ground),
        ..PoseLayers::default()
    };
    let mut vs = versions(&l, &own, &[]);
    if fixed.contains(LOOK_FEATURES)
        && let Some(t) = text_of(&l, &format!("character:{character}:look_features"))
        && !t.trim().is_empty()
    {
        vs.push(LayerVersion {
            layer: format!("character:{character}:look_features"),
            sha256: pose::sha_of(t.trim()),
        });
    }
    let said = |t: &str| {
        let t = without_ref_sentences(t);
        if setting { on_setting(&t) } else { t }
    };
    l.theme.global = said(&l.theme.global);
    l.theme.lighting = said(&l.theme.lighting);
    if let Some(c) = l.characters.get_mut(character) {
        c.description = said(&c.description);
    }
    (compose(&l, &own, &[]), vs, own)
}

// ---------------------------------------------------------------------
// A picture that is no character: an element of a theme.

/// The part of an element's own words that says what the thing is.
pub const ELEMENT: &str = "element";
/// The part of an element's own words sent last.
pub const EXTRA: &str = "extra";

/// The prompt of a picture that is no character's pose, an element of a
/// theme (gp_mcp::element; GitHub issue 101). [`compose`] is a pose's: its
/// `global`, a character, a scene's body parts. Of the shared layers an
/// element takes only what is not about a figure, and only when it names a
/// scene: the theme's `look`, the scene's setting (`[settings]`), and the text of each
/// reference its call sends (`[refs]`, with nothing where a character's
/// look features would go). Then its own words (`own`): `element`, what
/// the thing is, and `extra`; `ref.TAG` is its own words for a reference
/// in place of the theme's. The parts go in that order, one a line, empty
/// ones left out. An element with no scene sends its own words alone.
pub fn compose_element(
    l: &Layers,
    scene: &str,
    own: &BTreeMap<String, String>,
    sent: &[String],
) -> Composed {
    compose_element_outlined(l, scene, own, sent, &[])
}

/// The layer an item's outline reference is given when neither the record
/// nor the theme has words for its tag: no shared layer, gp's own words
/// ([`item_outline_text`]).
pub const ITEM_OUTLINE_LAYER: &str = "gp:outline";

/// gp's own words for an item's outline reference `tag`, a silhouette gp
/// drew of the picture the item has to land like: what the picture is and
/// that the object fills it. A pose's `@outline` has the theme's own text
/// (`[refs] outline`) and never this.
pub fn item_outline_text(tag: &str) -> String {
    format!(
        "@{tag} is the exact silhouette of the object, in black on white. Draw the object to fill that shape exactly: the same outline, the same proportions and the same place in the picture, on a flat pure magenta background."
    )
}

/// [`compose_element`] for an element whose call sends silhouettes gp
/// drew: `outlines` are the tags, of those in `sent`, that are outline
/// references. Such a reference's words are the record's own `ref.TAG`,
/// else with a scene the theme's `[refs]` text for the tag, else
/// [`item_outline_text`], with a scene or without: a silhouette sent with
/// no word about it says nothing to a model. With no outline tag this is
/// [`compose_element`] to the byte.
pub fn compose_element_outlined(
    l: &Layers,
    scene: &str,
    own: &BTreeMap<String, String>,
    sent: &[String],
    outlines: &[String],
) -> Composed {
    let shared = !scene.is_empty();
    let mut parts: Vec<(String, String, bool, String)> = Vec::new();
    // A call that sends the game's own picture as @orig is what the
    // theme's global words are about (what to make of @orig), with a
    // scene or without.
    if sent.iter().any(|t| t == "orig") {
        parts.push((
            "global".into(),
            "global".into(),
            false,
            l.theme.global.clone(),
        ));
    }
    if shared {
        parts.push(("look".into(), "look".into(), false, l.theme.look.clone()));
        parts.push((
            "scene.setting".into(),
            format!("scene:{scene}:setting"),
            false,
            l.theme.settings.get(scene).cloned().unwrap_or_default(),
        ));
    }
    for tag in sent {
        let slot = format!("ref.{tag}");
        let theirs = l
            .theme
            .refs
            .get(tag)
            .filter(|_| shared)
            .map(|t| plain(&t.replace(LOOK_FEATURES, "")))
            .filter(|t| !t.trim().is_empty());
        match (own.get(&slot), theirs) {
            (Some(t), _) => parts.push((slot, ELEMENT.into(), true, t.clone())),
            (None, Some(t)) => parts.push((slot, format!("ref:{tag}"), false, t)),
            (None, None) if outlines.contains(tag) => parts.push((
                slot,
                ITEM_OUTLINE_LAYER.into(),
                false,
                item_outline_text(tag),
            )),
            (None, None) => {}
        }
    }
    for slot in [ELEMENT, EXTRA] {
        parts.push((
            slot.into(),
            ELEMENT.into(),
            true,
            own.get(slot).cloned().unwrap_or_default(),
        ));
    }
    let mut out = Composed::default();
    for (slot, layer, own, text) in parts {
        let text = text.trim().to_owned();
        if text.is_empty() {
            continue;
        }
        if !out.text.is_empty() {
            out.text.push('\n');
        }
        let start = out.text.len();
        out.text.push_str(&text);
        out.parts.push(Part {
            slot,
            layer,
            own,
            start,
            end: out.text.len(),
            text,
        });
    }
    out
}

/// The shared layers an element's composed prompt takes words from, each
/// with the sha256 of its words as `l` holds them ([`versions`], for a
/// pose).
pub fn element_versions(c: &Composed, l: &Layers) -> Vec<LayerVersion> {
    c.parts
        .iter()
        .filter(|p| !p.own)
        .filter_map(|p| {
            text_of(l, &p.layer).map(|t| LayerVersion {
                layer: p.layer.clone(),
                sha256: pose::sha_of(t.trim()),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------
// Migration: whole prompts into layers.

/// A pose as the migration reads it.
#[derive(Debug, Clone, Default)]
pub struct PoseIn {
    pub cell: String,
    /// Its whole prompt today.
    pub prompt: String,
    /// The references its call sends, by tag.
    pub sent: Vec<String>,
    pub character: String,
    pub scene: String,
    pub approved: bool,
}

/// What the migration makes of one pose.
#[derive(Debug, Clone, PartialEq)]
pub enum PoseOut {
    /// It composes from the layers to exactly its prompt today.
    Layered(PoseLayers),
    /// It keeps its whole prompt, with why.
    Whole(String),
}

/// A migration's plan: the layers, what each pose becomes, and for the
/// report what was added to the global words after the equality check.
#[derive(Debug, Clone, Default)]
pub struct Migration {
    pub layers: Layers,
    pub poses: Vec<(PoseIn, PoseOut)>,
    pub global_added: Option<String>,
}

fn first_words(s: &str, n: usize) -> String {
    s.split_whitespace()
        .take(n)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether two sentences begin with the same three words: wordings of one
/// thing.
fn alike(a: &str, b: &str) -> bool {
    let (x, y) = (first_words(a, 3), first_words(b, 3));
    x.split(' ').count() == 3 && x == y
}

fn ref_slot(s: &str) -> Option<&'static str> {
    [
        ("face", "ref.face"),
        ("outline", "ref.outline"),
        ("look", "ref.look"),
    ]
    .into_iter()
    .find(|(t, _)| pose::names_tag(s, t))
    .map(|(_, slot)| slot)
}

/// The most common of `texts` (the first seen wins a tie), with how many
/// have it.
fn commonest(texts: &[String]) -> Option<(String, usize)> {
    let mut best: Option<(String, usize)> = None;
    for t in texts {
        let n = texts.iter().filter(|x| *x == t).count();
        if best.as_ref().is_none_or(|(_, b)| n > *b) {
            best = Some((t.clone(), n));
        }
    }
    best
}

/// The longest prefix and suffix two texts share, cut at a word's edge and
/// never overlapping.
fn shared_ends(a: &str, b: &str) -> (String, String) {
    let mut p = a
        .char_indices()
        .zip(b.chars())
        .take_while(|((_, x), y)| x == y)
        .last()
        .map_or(0, |((i, c), _)| i + c.len_utf8());
    while p > 0 && !a[..p].ends_with([' ', '(']) {
        p -= a[..p].chars().next_back().map_or(1, char::len_utf8);
    }
    let (ra, rb) = (&a[p..], &b[p..]);
    let mut s = ra
        .chars()
        .rev()
        .zip(rb.chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    while s > 0 && !ra[ra.len() - s..].starts_with([' ', ')', ',', ';', '.']) {
        s -= ra[ra.len() - s..].chars().next().map_or(1, char::len_utf8);
    }
    (a[..p].to_owned(), ra[ra.len() - s..].to_owned())
}

/// One pose's sentences, each with the slot it was read into.
struct Parsed {
    slots: Vec<(&'static str, String)>,
}

impl Parsed {
    fn text(&self, slot: &str) -> String {
        self.slots
            .iter()
            .filter(|(s, _)| *s == slot)
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Lifts whole prompts into layers. A sentence most poses begin with goes
/// to the global words; one that names a reference to that reference's
/// text; before the pose sentence, a character's own sentences to its
/// description and those poses of two characters share to the scene's
/// proportions; after it, the sentences a scene's poses share first to the
/// scene's `only`, and the rest are the pose's additions. Where a part has
/// several wordings the most common becomes the layer's text and a pose
/// with another keeps its own as a replaced part. A pose whose parts don't
/// compose to exactly its prompt today (runs of space as one) keeps its
/// whole prompt. `global_add` is a sentence put last in the global words
/// after that check; a pose that had it among its additions loses it there.
pub fn migrate(poses: &[PoseIn], global_add: Option<&str>) -> Migration {
    let sents: Vec<Vec<String>> = poses
        .iter()
        .map(|p| {
            pose::sentences(&p.prompt)
                .into_iter()
                .map(plain)
                .collect::<Vec<_>>()
        })
        .collect();
    let n = poses.len();
    // A pose with no prompt yet says nothing, and counts for nothing.
    let worded = sents.iter().filter(|s| !s.is_empty()).count();
    let has = |i: usize, s: &str| sents[i].iter().any(|x| x == s);
    let count = |s: &str| (0..n).filter(|&i| has(i, s)).count();
    let characters_of = |s: &str| {
        let mut c: Vec<&str> = (0..n)
            .filter(|&i| has(i, s))
            .map(|i| poses[i].character.as_str())
            .collect();
        c.sort_unstable();
        c.dedup();
        c.len()
    };
    let is_pose = |s: &str| s.trim_start().starts_with(pose::POSE_SLOT);
    // The global run: the sentences a pose begins with that most poses
    // have and every character's poses say (a description most poses share
    // because one character has most of the poses is that character's).
    let everyone = |s: &str| {
        let mut all: Vec<&str> = (0..n)
            .filter(|&i| !sents[i].is_empty())
            .map(|i| poses[i].character.as_str())
            .collect();
        all.sort_unstable();
        all.dedup();
        characters_of(s) == all.len()
    };
    let global_len = |i: usize| {
        sents[i]
            .iter()
            .take_while(|s| {
                count(s) * 2 > worded && everyone(s) && ref_slot(s).is_none() && !is_pose(s)
            })
            .count()
    };
    // Where each pose's before-the-pose part ends: at its pose sentence, or
    // with none after its last sentence that names a reference or that two
    // characters share.
    let split = |i: usize| -> (usize, Option<usize>) {
        if let Some(k) = sents[i].iter().position(|s| is_pose(s)) {
            return (k, Some(k));
        }
        let g = global_len(i);
        let last = sents[i]
            .iter()
            .enumerate()
            .skip(g)
            .filter(|(_, s)| ref_slot(s).is_some() || characters_of(s) > 1)
            .map(|(k, _)| k + 1)
            .next_back();
        (last.unwrap_or(sents[i].len()), None)
    };
    // The sentences two characters share before the pose sentence: framing.
    let mut framing: Vec<String> = Vec::new();
    for i in 0..n {
        let (end, _) = split(i);
        for s in &sents[i][global_len(i).min(end)..end] {
            if ref_slot(s).is_none() && characters_of(s) > 1 && !framing.contains(s) {
                framing.push(s.clone());
            }
        }
    }
    // After the pose sentence: what each scene's poses say first.
    let after = |i: usize| -> &[String] {
        let (end, pose_at) = split(i);
        &sents[i][pose_at.map_or(end, |k| k + 1)..]
    };
    let mut scene_only: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let scenes: Vec<String> = {
        let mut s: Vec<String> = poses.iter().map(|p| p.scene.clone()).collect();
        s.sort();
        s.dedup();
        s
    };
    for sc in &scenes {
        let mine: Vec<usize> = (0..n).filter(|&i| poses[i].scene == *sc).collect();
        let mut run: Vec<String> = Vec::new();
        loop {
            let with_run: Vec<usize> = mine
                .iter()
                .copied()
                .filter(|&i| after(i).starts_with(&run))
                .collect();
            let next: Vec<String> = with_run
                .iter()
                .filter_map(|&i| after(i).get(run.len()).cloned())
                .collect();
            let Some((t, k)) = commonest(&next) else {
                break;
            };
            // The first must be said by two poses or more; each one after
            // it by more than half of those that say the run so far.
            let enough = if run.is_empty() {
                k >= 2
            } else {
                k * 2 > with_run.len()
            };
            if !enough {
                break;
            }
            run.push(t);
        }
        scene_only.insert(sc.clone(), run);
    }

    let parsed: Vec<Parsed> = (0..n)
        .map(|i| {
            let mut slots: Vec<(&'static str, String)> = Vec::new();
            let g = global_len(i);
            let (end, pose_at) = split(i);
            for s in &sents[i][..g.min(end)] {
                slots.push(("global", s.clone()));
            }
            let mut state: &'static str = "character";
            for s in &sents[i][g.min(end)..end] {
                let slot = if let Some(r) = ref_slot(s) {
                    r
                } else if characters_of(s) > 1 || framing.iter().any(|f| alike(f, s)) {
                    "scene.proportions"
                } else {
                    match state {
                        "ref.outline" => "scene.proportions",
                        other => other,
                    }
                };
                state = slot;
                slots.push((slot, s.clone()));
            }
            if let Some(k) = pose_at {
                slots.push(("pose", sents[i][k].clone()));
            }
            let rest = after(i);
            let canon = &scene_only[&poses[i].scene];
            let took = if !canon.is_empty() && rest.starts_with(canon) {
                canon.len()
            } else if let (Some(c), Some(f)) = (canon.first(), rest.first())
                && alike(c, f)
            {
                1
            } else {
                0
            };
            for (k, s) in rest.iter().enumerate() {
                slots.push((if k < took { "scene.only" } else { "extra" }, s.clone()));
            }
            Parsed { slots }
        })
        .collect();

    // Each layer's text: the most common wording among the poses it serves.
    let texts = |slot: &str, of: &dyn Fn(usize) -> bool| -> Vec<String> {
        (0..n)
            .filter(|&i| of(i))
            .map(|i| parsed[i].text(slot))
            .filter(|t| !t.is_empty())
            .collect()
    };
    let common = |slot: &str, of: &dyn Fn(usize) -> bool| -> String {
        commonest(&texts(slot, of))
            .map(|(t, _)| t)
            .unwrap_or_default()
    };
    let mut layers = Layers::default();
    layers.theme.global = common("global", &|_| true);
    for tag in ["face", "outline"] {
        let t = common(&format!("ref.{tag}"), &|_| true);
        if !t.is_empty() {
            layers.theme.refs.insert(tag.to_owned(), t);
        }
    }
    let names: Vec<String> = {
        let mut c: Vec<String> = poses.iter().map(|p| p.character.clone()).collect();
        c.sort();
        c.dedup();
        c
    };
    // The look text: what the two characters with the most poses that have
    // one share, with `{look_features}` where they differ.
    let mut looks: Vec<(String, String, usize)> = names
        .iter()
        .filter_map(|c| {
            let of = |i: usize| poses[i].character == *c;
            commonest(&texts("ref.look", &of)).map(|(t, k)| (c.clone(), t, k))
        })
        .collect();
    looks.sort_by_key(|a| std::cmp::Reverse(a.2));
    let mut features: BTreeMap<String, String> = BTreeMap::new();
    match looks.as_slice() {
        [] => {}
        [(c, t, _)] => {
            layers.theme.refs.insert("look".into(), t.clone());
            features.insert(c.clone(), String::new());
        }
        [(_, a, _), (_, b, _), ..] => {
            let (pre, suf) = shared_ends(a, b);
            if a == b {
                // Two characters with one look text: it names no features.
                layers.theme.refs.insert("look".into(), a.clone());
                for (c, t, _) in &looks {
                    if t == a {
                        features.insert(c.clone(), String::new());
                    }
                }
            } else if pre.is_empty() && suf.is_empty() {
                layers.theme.refs.insert("look".into(), a.clone());
            } else {
                layers
                    .theme
                    .refs
                    .insert("look".into(), format!("{pre}{LOOK_FEATURES}{suf}"));
                for (c, t, _) in &looks {
                    if t.len() >= pre.len() + suf.len() && t.starts_with(&pre) && t.ends_with(&suf)
                    {
                        features.insert(c.clone(), t[pre.len()..t.len() - suf.len()].to_owned());
                    }
                }
            }
        }
    }
    for c in names.iter().filter(|c| !c.is_empty()) {
        let of = |i: usize| poses[i].character == *c;
        layers.characters.insert(
            c.clone(),
            Words {
                name: c.clone(),
                description: common("character", &of),
                look_features: features.get(c).cloned().unwrap_or_default(),
                bank: None,
                ground: String::new(),
                look: String::new(),
                look_form: String::new(),
            },
        );
    }
    for sc in scenes.iter().filter(|s| !s.is_empty()) {
        let of = |i: usize| poses[i].scene == *sc;
        layers.scenes.insert(
            sc.clone(),
            Scene {
                name: sc.clone(),
                proportions: common("scene.proportions", &of),
                only: scene_only[sc].join(" "),
            },
        );
    }

    let add = global_add.map(plain).filter(|a| !a.is_empty());
    let mut out = Vec::new();
    for (i, p) in poses.iter().enumerate() {
        let mut pl = PoseLayers {
            scene: p.scene.clone(),
            character: p.character.clone(),
            pose: parsed[i].text("pose"),
            extra: parsed[i].text("extra"),
            ..PoseLayers::default()
        };
        let mut why: Option<String> = None;
        for slot in SLOTS {
            if POSE_SLOTS.contains(&slot) {
                continue;
            }
            let mine = parsed[i].text(slot);
            let tag = slot.strip_prefix("ref.");
            let goes = tag.is_none_or(|t| p.sent.iter().any(|s| s == t));
            if !mine.is_empty() && !goes {
                why = Some(format!(
                    "its prompt names @{}, which its call does not send",
                    tag.unwrap_or("")
                ));
            }
            let shared = plain(&shared_text(&layers, &pl, slot));
            if mine.is_empty() {
                if goes && !shared.is_empty() {
                    pl.off.push(slot.to_owned());
                }
            } else if mine != shared {
                pl.replace.insert(slot.to_owned(), mine);
            }
        }
        let composed = compose(&layers, &pl, &p.sent);
        if why.is_none() && plain(&composed.text) != plain(&p.prompt) {
            why = Some(
                "its sentences are in another order than the theme's parts, so its parts don't compose to its prompt"
                    .into(),
            );
        }
        if p.prompt.trim().is_empty() {
            why = Some("it has no prompt yet".into());
        }
        match why {
            Some(w) => out.push((p.clone(), PoseOut::Whole(w))),
            None => {
                if let Some(a) = &add {
                    let kept: Vec<String> = pose::sentences(&pl.extra)
                        .into_iter()
                        .map(plain)
                        .filter(|s| s != a)
                        .collect();
                    pl.extra = kept.join(" ");
                }
                out.push((p.clone(), PoseOut::Layered(pl)));
            }
        }
    }
    if let Some(a) = &add
        && !pose::sentences(&layers.theme.global)
            .into_iter()
            .any(|s| plain(s) == *a)
    {
        layers.theme.global = format!("{} {a}", layers.theme.global.trim_end());
    }
    Migration {
        layers,
        poses: out,
        global_added: add,
    }
}

impl Migration {
    /// The plan in words: each layer's text and how many poses use it, each
    /// pose's own parts, and each pose that keeps its whole prompt with why.
    pub fn report(&self) -> String {
        let mut o = String::new();
        let layered: Vec<(&PoseIn, &PoseLayers)> = self
            .poses
            .iter()
            .filter_map(|(p, out)| match out {
                PoseOut::Layered(l) => Some((p, l)),
                PoseOut::Whole(_) => None,
            })
            .collect();
        // A pose uses a layer when its composed prompt takes words from it.
        let takes = |p: &PoseIn, l: &PoseLayers, key: &str| {
            let k: Vec<&str> = key.splitn(3, ':').collect();
            let slot = match k.as_slice() {
                ["global"] => "global".to_owned(),
                ["game_draws"] => "game_draws".to_owned(),
                ["ref", t] => format!("ref.{t}"),
                ["character", _] => "character".to_owned(),
                ["character", _, _] => "ref.look".to_owned(),
                ["scene", _, f] => format!("scene.{f}"),
                _ => String::new(),
            };
            uses(l, key)
                && compose(&self.layers, l, &p.sent)
                    .parts
                    .iter()
                    .any(|x| x.slot == slot && !x.own)
        };
        let used = |key: &str| layered.iter().filter(|(p, l)| takes(p, l, key)).count();
        let approved = |key: &str| {
            layered
                .iter()
                .filter(|(p, l)| p.approved && takes(p, l, key))
                .count()
        };
        let mut layer = |name: &str, key: &str, text: &str| {
            if text.trim().is_empty() {
                return;
            }
            o.push_str(&format!(
                "{name} ({} poses, {} approved; {} characters):\n  {}\n\n",
                used(key),
                approved(key),
                text.chars().count(),
                text
            ));
        };
        layer("GLOBAL", "global", &self.layers.theme.global);
        layer(
            "WHAT THE GAME DRAWS ITSELF",
            "game_draws",
            &self.layers.theme.game_draws,
        );
        for (tag, t) in &self.layers.theme.refs {
            layer(&format!("REFERENCE @{tag}"), &format!("ref:{tag}"), t);
        }
        for (n, c) in &self.layers.characters {
            layer(
                &format!("CHARACTER {n}"),
                &format!("character:{n}"),
                &c.description,
            );
            layer(
                &format!("CHARACTER {n}, look features"),
                &format!("character:{n}:look_features"),
                &c.look_features,
            );
        }
        for (n, s) in &self.layers.scenes {
            layer(
                &format!("SCENE {n}, proportions"),
                &format!("scene:{n}:proportions"),
                &s.proportions,
            );
            layer(
                &format!("SCENE {n}, only"),
                &format!("scene:{n}:only"),
                &s.only,
            );
        }
        o.push_str(&format!(
            "{} of {} poses compose from these layers to exactly their prompt today (runs of space as one).\n",
            layered.len(),
            self.poses.len()
        ));
        if self.layers.characters.len() <= 1 {
            o.push_str("These poses are of one character, so nothing shows which of the words most poses begin with are the theme's and which describe the character: all of them are in the global words. Move the description to the character's own words by hand if the theme will have a second character.\n");
        }
        if let Some(a) = &self.global_added {
            o.push_str(&format!(
                "After that check the global words gain, as their last sentence: \"{a}\". Every layered pose's next call sends it; an approved pose keeps its picture and is marked as made with older words; a pose that had the sentence among its own additions no longer repeats it.\n"
            ));
        }
        o.push_str("\nPOSES WITH PARTS OF THEIR OWN (listed to clean one at a time; nothing is unified):\n");
        for (p, l) in &layered {
            if l.off.is_empty() && l.replace.is_empty() {
                continue;
            }
            o.push_str(&format!("  {} ({}, {}):\n", p.cell, l.character, l.scene));
            for s in &l.off {
                o.push_str(&format!("    leaves out {s}\n"));
            }
            for (s, t) in &l.replace {
                o.push_str(&format!("    its own {s}: {t}\n"));
            }
        }
        o.push_str("\nPOSES THAT KEEP THEIR WHOLE PROMPT:\n");
        let mut none = true;
        for (p, out) in &self.poses {
            if let PoseOut::Whole(w) = out {
                none = false;
                o.push_str(&format!("  {}: {w}\n", p.cell));
            }
        }
        if none {
            o.push_str("  none\n");
        }
        o.push_str("\nEACH LAYERED POSE (character, scene; its pose sentence; its additions):\n");
        for (p, l) in &layered {
            o.push_str(&format!(
                "  {} ({}, {}){}\n    pose: {}\n",
                p.cell,
                l.character,
                l.scene,
                if p.approved { ", approved" } else { "" },
                if l.pose.is_empty() { "(none)" } else { &l.pose }
            ));
            if !l.extra.is_empty() {
                o.push_str(&format!("    additions: {}\n", l.extra));
            }
        }
        o
    }
}

// ---------------------------------------------------------------------
// A pose's record and its layers.

/// The pose's record and own parts, when the run has layers and the pose
/// composes from them.
pub fn of(run: &Path, cell: &str) -> Option<(Layers, pose::Record, PoseLayers)> {
    let r = pose::read(run, cell)?;
    let p = r.layers.clone()?;
    Some((read(run)?, r, p))
}

/// The prompt a layered pose's call sends (`sent`: the references it
/// sends, by tag). None for a pose that keeps a whole prompt.
pub fn prompt(run: &Path, cell: &str, sent: &[String]) -> Option<Composed> {
    let (l, _, p) = of(run, cell)?;
    Some(compose(&l, &p, sent))
}

/// The prompt a layered pose sends with one layer's draft in place of its
/// saved words: a draft tried on this pose alone. No other pose's prompt
/// changes until the draft is saved.
pub fn prompt_trying(
    run: &Path,
    cell: &str,
    sent: &[String],
    key: &str,
) -> Result<Composed, String> {
    let (l, _, p) = of(run, cell).ok_or_else(|| format!("{cell} composes from no layers"))?;
    if !keys_of(&l, &p).iter().any(|k| k == key) {
        return Err(format!("{cell} doesn't use {key}"));
    }
    Ok(compose(&with_draft(&l, run, key)?, &p, sent))
}

/// The layer key a pose's slot takes its shared words from.
pub fn key_of(slot: &str, p: &PoseLayers) -> Option<String> {
    match slot {
        "global" => Some("global".into()),
        "lighting" => Some("lighting".into()),
        "game_draws" => Some("game_draws".into()),
        "character" if !p.character.is_empty() => Some(format!("character:{}", p.character)),
        "scene.proportions" | "scene.only" if !p.scene.is_empty() => {
            Some(format!("scene:{}:{}", p.scene, &slot[6..]))
        }
        s if s.starts_with("ref.") => Some(format!("ref:{}", &s[4..])),
        _ => None,
    }
}

/// The words that made a pose's approved picture: its record's, or for one
/// approved before they were kept its picked candidate's.
pub fn approved_words(run: &Path, r: &pose::Record) -> Option<String> {
    if !r.approved {
        return None;
    }
    if !r.approved_prompt.trim().is_empty() {
        return Some(r.approved_prompt.clone());
    }
    pose::candidates(run, &r.cell)
        .into_iter()
        .find(|c| c.sha256 == r.picked)
        .map(|c| c.prompt)
}

/// Every pose of the run that has a record, with its own parts when it is
/// layered.
fn records(run: &Path) -> Vec<pose::Record> {
    let v = pose::list(run);
    v["poses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["cell"].as_str())
        .filter_map(|c| pose::read(run, c))
        .collect()
}

/// A layered pose as the editor shows it: its own parts, each part of its
/// composed prompt in send order with the layer it came from and how many
/// poses use that layer, the shared parts it doesn't send (switched off, or
/// a reference its call doesn't send), the drafts of the layers it uses,
/// and for an approved pose the layers whose words changed since its
/// picture was made. None for a pose that keeps a whole prompt. `sent_of`
/// gives the references a pose's call sends: a part's count is of the poses
/// whose composed prompt holds its layer's words ([`holds`]).
pub fn view(
    run: &Path,
    cell: &str,
    sent_of: &dyn Fn(&str) -> Vec<String>,
) -> Option<serde_json::Value> {
    use serde_json::json;
    let (l, r, p) = of(run, cell)?;
    let sent = &sent_of(cell);
    let c = compose(&l, &p, sent);
    let all: Vec<(pose::Record, Vec<String>)> = records(run)
        .into_iter()
        .map(|x| {
            let s = sent_of(&x.cell);
            (x, s)
        })
        .collect();
    let users = |key: &str| -> (usize, usize) {
        let u: Vec<&pose::Record> = all
            .iter()
            .filter(|(x, s)| x.layers.as_ref().is_some_and(|pl| holds(pl, key, s)))
            .map(|(x, _)| x)
            .collect();
        (u.len(), u.iter().filter(|x| x.approved).count())
    };
    let parts: Vec<serde_json::Value> = c
        .parts
        .iter()
        .map(|part| {
            let key = key_of(&part.slot, &p);
            let (n, a) = key.as_deref().map_or((0, 0), users);
            json!({
                "slot": part.slot, "layer": part.layer, "own": part.own,
                "start": part.start, "end": part.end, "text": part.text,
                "key": key, "used_by": n, "approved": a,
                "replaced": p.replace.contains_key(&part.slot),
                "shared": if part.own && key.is_some() { json!(shared_text(&l, &p, &part.slot)) } else { serde_json::Value::Null },
            })
        })
        .collect();
    let order = order_of(&l);
    let left_out: Vec<serde_json::Value> = order
        .iter()
        .filter(|s| !POSE_SLOTS.contains(s) && !c.parts.iter().any(|x| x.slot == **s))
        .filter_map(|s| {
            let text = shared_text(&l, &p, s);
            let off = p.off.iter().any(|o| o == s);
            let not_sent = s
                .strip_prefix("ref.")
                .is_some_and(|t| !sent.iter().any(|x| x == t));
            // The theme has words for what the game draws itself and this
            // pose names no such thing: listed, so the thing can be named.
            let unnamed = *s == "game_draws"
                && p.game_draws.trim().is_empty()
                && !l.theme.game_draws.trim().is_empty();
            let text = if unnamed {
                l.theme.game_draws.clone()
            } else {
                text
            };
            // gp's own words for a pose's own picture are no part of a
            // theme that keeps none, until a pose sends its own.
            let silent = *s == "ref.own" && not_sent && !l.theme.refs.contains_key("own");
            (off || (!text.trim().is_empty() && !silent)).then(|| {
                json!({
                    "slot": s, "key": key_of(s, &p), "text": text,
                    "why": if off { "off" } else if unnamed { "no thing" } else if not_sent { "not sent" } else { "empty" },
                })
            })
        })
        .collect();
    let mine = keys_of(&l, &p);
    let drafts: BTreeMap<String, Draft> = drafts(run)
        .into_iter()
        .filter(|(k, _)| mine.contains(k))
        .collect();
    let older = approved_words(run, &r)
        .map(|w| older_layers(&c, &w))
        .unwrap_or_default();
    Some(json!({
        "scene": p.scene, "character": p.character, "pose": p.pose, "extra": p.extra,
        "game_draws": p.game_draws,
        "off": p.off, "replace": p.replace,
        "text": c.text, "parts": parts, "left_out": left_out,
        "drafts": drafts, "older": older, "order": order,
        "scenes": l.scenes.keys().collect::<Vec<_>>(),
        "characters": l.characters.keys().collect::<Vec<_>>(),
    }))
}

/// A change to a pose's own parts: only the fields given change.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Own {
    #[serde(default)]
    pub pose: Option<String>,
    #[serde(default)]
    pub extra: Option<String>,
    /// The thing in the pose the game draws itself, by its name; empty
    /// for none.
    #[serde(default)]
    pub game_draws: Option<String>,
    #[serde(default)]
    pub off: Option<Vec<String>>,
    #[serde(default)]
    pub replace: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub scene: Option<String>,
    #[serde(default)]
    pub character: Option<String>,
}

/// Changes a pose's own parts, the fields of `own` that are given. A pose
/// that kept a whole prompt becomes a layered one (the run must have
/// layers). Refused for an approved pose, for a slot that is no shared
/// part, and for a scene or character the run doesn't keep. A replaced
/// part given as empty words is no longer replaced.
pub fn set_own(run: &Path, cell: &str, own: &Own) -> Result<pose::Record, String> {
    let l = read(run).ok_or("this theme has no prompt layers yet: migrate its prompts first")?;
    let r = with_own(&l, pose::read(run, cell), cell, own)?;
    pose::write(run, &r)?;
    Ok(r)
}

/// The record [`set_own`] writes for `cell`, from the record it has
/// (`had`; none for a pose with no record yet) and the theme's layers `l`.
/// It writes nothing, so a dry run composes a pose's prompt from it
/// (`gp theme pose make --dry-run`).
pub fn with_own(
    l: &Layers,
    had: Option<pose::Record>,
    cell: &str,
    own: &Own,
) -> Result<pose::Record, String> {
    let mut r = had.unwrap_or_else(|| pose::Record {
        cell: cell.to_owned(),
        ..pose::Record::default()
    });
    if r.approved {
        return Err(format!("{cell} is approved, so locked: UNLOCK it first"));
    }
    let mut p = r.layers.clone().unwrap_or_default();
    let shared = |s: &str| SLOTS.contains(&s) && !POSE_SLOTS.contains(&s);
    if let Some(t) = &own.pose {
        p.pose = t.trim().to_owned();
    }
    if let Some(t) = &own.extra {
        p.extra = t.trim().to_owned();
    }
    if let Some(t) = &own.game_draws {
        p.game_draws = t.trim().to_owned();
    }
    if let Some(off) = &own.off {
        if let Some(bad) = off.iter().find(|s| !shared(s)) {
            return Err(format!("{bad} is no shared part a pose can leave out"));
        }
        p.off.clone_from(off);
    }
    if let Some(rep) = &own.replace {
        if let Some(bad) = rep.keys().find(|s| !shared(s)) {
            return Err(format!(
                "{bad} is no shared part a pose can word for itself"
            ));
        }
        p.replace = rep
            .iter()
            .filter(|(_, t)| !t.trim().is_empty())
            .map(|(s, t)| (s.clone(), t.trim().to_owned()))
            .collect();
    }
    if let Some(s) = &own.scene {
        if !s.is_empty() && !l.scenes.contains_key(s) {
            return Err(format!("the theme keeps no scene {s}"));
        }
        p.scene.clone_from(s);
    }
    if let Some(c) = &own.character {
        if !c.is_empty() && !l.characters.contains_key(c) {
            return Err(format!("the theme keeps no character {c}"));
        }
        p.character.clone_from(c);
    }
    r.layers = Some(p);
    Ok(r)
}

/// Keeps a layer's draft for one pose only: the pose words that part for
/// itself with the draft, and the draft is dropped. The layer's saved words
/// and every other pose stay as they are.
pub fn keep_draft_for(run: &Path, cell: &str, key: &str) -> Result<pose::Record, String> {
    let (l, _, p) = of(run, cell).ok_or_else(|| format!("{cell} composes from no layers"))?;
    let drafted = with_draft(&l, run, key)?;
    let slot = SLOTS
        .iter()
        .find(|s| {
            key_of(s, &p).as_deref() == Some(key)
                || (**s == "ref.look" && key == format!("character:{}:look_features", p.character))
        })
        .ok_or_else(|| format!("{cell} doesn't use {key}"))?;
    let mut replace = p.replace.clone();
    replace.insert((*slot).to_owned(), shared_text(&drafted, &p, slot));
    let r = set_own(
        run,
        cell,
        &Own {
            replace: Some(replace),
            ..Own::default()
        },
    )?;
    set_draft(run, key, None, None)?;
    Ok(r)
}

/// Makes a layered pose a whole-prompt pose again with `prompt` its words
/// (the person typed a whole prompt of their own for it).
pub fn flatten(run: &Path, cell: &str, prompt: &str) -> Result<pose::Record, String> {
    let mut r = pose::read(run, cell).ok_or_else(|| format!("{cell} has no record"))?;
    if r.approved {
        return Err(format!("{cell} is approved, so locked: UNLOCK it first"));
    }
    r.layers = None;
    prompt.clone_into(&mut r.prompt);
    pose::write(run, &r)?;
    Ok(r)
}

/// The theme's layers as the PROMPTS list shows them: each layer key with
/// its words, its draft, the poses whose composed prompt holds it
/// (`used_by`, [`holds`]; and which are approved), the poses that would
/// hold a reference's text if their call sent the reference (`would_use`),
/// the approved poses made with older words than it holds now, and its
/// versions, each with how many approved pictures were made with it.
/// `sent_of` gives the references a pose's call sends.
pub fn overview(run: &Path, sent_of: &dyn Fn(&str) -> Vec<String>) -> Option<serde_json::Value> {
    use serde_json::json;
    let l = read(run)?;
    let all = records(run);
    let sent: BTreeMap<&str, Vec<String>> = all
        .iter()
        .map(|r| (r.cell.as_str(), sent_of(&r.cell)))
        .collect();
    let d = drafts(run);
    let mut keys = vec!["global".to_owned(), "game_draws".to_owned()];
    // The lighting, for a theme that keeps it as a layer of its own.
    if !l.theme.lighting.trim().is_empty() {
        keys.insert(1, "lighting".to_owned());
    }
    keys.extend(l.theme.refs.keys().map(|t| format!("ref:{t}")));
    // The text for a pose's own picture, kept by the theme or not, once a
    // pose sends its own.
    if !l.theme.refs.contains_key("own") && sent.values().any(|s| s.iter().any(|t| t == "own")) {
        keys.push("ref:own".to_owned());
    }
    for n in l.characters.keys() {
        keys.push(format!("character:{n}"));
        keys.push(format!("character:{n}:look_features"));
    }
    for n in l.scenes.keys() {
        keys.push(format!("scene:{n}:proportions"));
        keys.push(format!("scene:{n}:only"));
    }
    let approved: Vec<(&pose::Record, String)> = all
        .iter()
        .filter_map(|r| approved_words(run, r).map(|w| (r, plain(&w))))
        .collect();
    let rows: Vec<serde_json::Value> = keys
        .iter()
        .map(|key| {
            // The poses that take the layer's words, and of them those
            // whose composed prompt holds the words: a reference's text
            // goes only with its reference.
            let (users, would): (Vec<&pose::Record>, Vec<&pose::Record>) = all
                .iter()
                .filter(|r| r.layers.as_ref().is_some_and(|p| uses(p, key)))
                .partition(|r| {
                    r.layers
                        .as_ref()
                        .is_some_and(|p| holds(p, key, &sent[r.cell.as_str()]))
                });
            // Approved poses whose picture was made with other words than
            // the layer holds now.
            let layer_name = |p: &PoseLayers| -> Vec<String> {
                let k: Vec<&str> = key.splitn(3, ':').collect();
                match k.as_slice() {
                    ["character", _, _] => vec!["ref:look".into(), "ref:own".into()],
                    ["scene", n, _] => vec![format!("scene:{n}")],
                    _ => vec![key.clone()],
                }
                .into_iter()
                .filter(|_| uses(p, key))
                .collect()
            };
            let older: Vec<&str> = users
                .iter()
                .filter(|r| r.approved)
                .filter(|r| {
                    let p = r.layers.as_ref().expect("a user is layered");
                    let c = compose(&l, p, &sent[r.cell.as_str()]);
                    approved_words(run, r).is_some_and(|w| {
                        let old = older_layers(&c, &w);
                        layer_name(p).iter().any(|n| old.contains(n))
                    })
                })
                .map(|r| r.cell.as_str())
                .collect();
            let text = text_of(&l, key).unwrap_or_default();
            let versions: Vec<serde_json::Value> = history(run, Some(key))
                .into_iter()
                .map(|v| {
                    let t = plain(&v.text);
                    let made = if t.is_empty() {
                        0
                    } else {
                        approved.iter().filter(|(_, w)| w.contains(&t)).count()
                    };
                    json!({"sha256": v.sha256, "text": v.text, "at_ms": v.at_ms, "who": v.who,
                           "approved_made_with": made, "current": v.text.trim() == text.trim()})
                })
                .collect();
            json!({
                "key": key, "text": text, "draft": d.get(key).map(|x| x.text.as_str()),
                "draft_cell": d.get(key).map(|x| x.cell.as_str()),
                "used_by": users.iter().map(|r| r.cell.as_str()).collect::<Vec<_>>(),
                "would_use": would.iter().map(|r| r.cell.as_str()).collect::<Vec<_>>(),
                "approved": users.iter().filter(|r| r.approved).map(|r| r.cell.as_str()).collect::<Vec<_>>(),
                "older": older, "versions": versions,
            })
        })
        .collect();
    // The poses that keep a whole prompt: a record's, or with no record
    // yet the words of its last call.
    let listed = pose::list(run);
    let whole: Vec<&str> = listed["poses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["cell"].as_str())
        .filter(|c| match all.iter().find(|r| r.cell == *c) {
            Some(r) => r.layers.is_none() && !r.prompt.trim().is_empty(),
            None => pose::candidates(run, c)
                .last()
                .is_some_and(|x| !x.prompt.trim().is_empty()),
        })
        .collect();
    Some(
        json!({"order": if l.theme.order.is_empty() { SLOTS.iter().map(|s| (*s).to_owned()).collect() } else { l.theme.order.clone() },
                "layers": rows, "whole_prompt_poses": whole}),
    )
}

/// What a worker's call for a layered pose sends: its composed prompt. A
/// worker may change a pose's own slots and no other (GitHub issue 95): a
/// whole prompt of its own (`whole`, `--enhance-words`) is refused, a pose
/// with no pose sentence yet takes the call's (`made`'s), a line it
/// adds (`add`, `--enhance-add`) goes to the pose's additions, and a thing
/// it names as drawn by the game itself (`thing`, `--enhance-game-draws`)
/// is the pose's, the words about it staying the theme's. With `keep`
/// the record takes them. `Ok(None)` for a pose that composes from no
/// layers, whose call is as it was. An approved pose's own slots are not
/// written.
#[allow(clippy::too_many_arguments)]
pub fn worker_call(
    run: &Path,
    cell: &str,
    sent: &[String],
    made: &str,
    whole: bool,
    add: Option<&str>,
    thing: Option<&str>,
    keep: bool,
) -> Result<Option<String>, String> {
    let Some((l, r, mut p)) = of(run, cell) else {
        return Ok(None);
    };
    if whole {
        return Err(format!(
            "{cell} composes its prompt from the theme's layers, and a worker's call may change only the pose's own slots (its pose sentence, its additions and the thing the game draws itself): --enhance-words would replace the global, scene, character and reference words too. Change the pose sentence, add a line with --enhance-add or name the thing with --enhance-game-draws; a change to a shared layer is the person's, in the pose editor's PROMPTS list"
        ));
    }
    let mut changed = false;
    if !r.approved
        && p.pose.trim().is_empty()
        && let Some(s) = pose::pose_sentence(made)
    {
        p.pose = s.to_owned();
        changed = true;
    }
    if !r.approved
        && let Some(a) = add.map(str::trim).filter(|a| !a.is_empty())
        && !plain(&p.extra).contains(&plain(a))
    {
        p.extra = format!("{} {a}", p.extra).trim().to_owned();
        changed = true;
    }
    if !r.approved
        && let Some(t) = thing.map(str::trim).filter(|t| !t.is_empty())
        && p.game_draws != t
    {
        t.clone_into(&mut p.game_draws);
        changed = true;
    }
    if changed && keep {
        set_own(
            run,
            cell,
            &Own {
                pose: Some(p.pose.clone()),
                extra: Some(p.extra.clone()),
                game_draws: Some(p.game_draws.clone()),
                ..Own::default()
            },
        )?;
    }
    Ok(Some(compose(&l, &p, sent).text))
}

/// Writes a migration: the layers (each kept in the history as the
/// migration's) and, in each layered pose's record, its own parts under
/// `[layers]`. A record's prompt, picture, candidates and approval are left
/// as they are. Refused when the run already has layers, unless `replace`.
pub fn apply(run: &Path, m: &Migration, replace: bool) -> Result<usize, String> {
    if theme_path(run).is_file() && !replace {
        return Err(format!(
            "{} is there already: this theme's prompts are in layers",
            theme_path(run).display()
        ));
    }
    write(run, &m.layers)?;
    let mut keys = vec!["global".to_owned(), "game_draws".to_owned()];
    keys.extend(m.layers.theme.refs.keys().map(|t| format!("ref:{t}")));
    for n in m.layers.characters.keys() {
        keys.push(format!("character:{n}"));
        keys.push(format!("character:{n}:look_features"));
    }
    for n in m.layers.scenes.keys() {
        keys.push(format!("scene:{n}:proportions"));
        keys.push(format!("scene:{n}:only"));
    }
    for k in keys {
        if let Some(t) = text_of(&m.layers, &k).filter(|t| !t.trim().is_empty()) {
            remember(run, &k, t.trim(), "migration")?;
        }
    }
    let mut n = 0;
    for (p, out) in &m.poses {
        let PoseOut::Layered(pl) = out else {
            continue;
        };
        let mut r = pose::read(run, &p.cell).unwrap_or_else(|| pose::Record {
            cell: p.cell.clone(),
            prompt: p.prompt.clone(),
            ..pose::Record::default()
        });
        r.layers = Some(pl.clone());
        pose::write(run, &r)?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 223: a character's ground is the word that goes where
    /// shared words say `{ground}`, magenta when he keeps none; and the
    /// ground farthest from a purple character's colours is green.
    #[test]
    fn a_characters_ground_is_named_where_the_shared_words_say_ground() {
        let mut l = Layers::default();
        l.theme.global = "Keep @orig's flat {ground} background.".into();
        l.characters.insert("alien".into(), Words::default());
        let p = PoseLayers {
            character: "alien".into(),
            ..PoseLayers::default()
        };
        assert_eq!(
            shared_text(&l, &p, "global"),
            "Keep @orig's flat magenta background."
        );
        l.characters.get_mut("alien").unwrap().ground = "green".into();
        assert_eq!(
            shared_text(&l, &p, "global"),
            "Keep @orig's flat green background."
        );
        assert_eq!(ground_rgb("green"), Some([0, 255, 0]));
        assert_eq!(ground_rgb("mauve"), None);
        assert_eq!(
            farthest_ground(&[[160, 0, 160], [0, 0, 0], [255, 255, 255], [220, 30, 30]]),
            "green"
        );
        assert_eq!(farthest_ground(&[]), "magenta");
        // GitHub issue 379: the choice is by hue over the whole figure,
        // its outline counted. A brown figure with a dark purple outline:
        // magenta and yellow clash, a grey and one stray green pixel rule
        // nothing out, and cyan is proposed; a theme's preferred ground
        // is taken when it is safe and passed over when it is not.
        let figure = [
            ([150, 90, 40], 700),
            ([60, 20, 70], 200),
            ([128, 128, 128], 300),
            ([0, 250, 0], 1),
        ];
        let fits = ground_fits(&figure);
        let fit = |n: &str| fits.iter().find(|f| f.name == n).unwrap();
        assert_eq!((fit("magenta").safe, fit("magenta").near), (false, 200));
        assert_eq!(fit("magenta").away, Some(12));
        assert!(!fit("yellow").safe && fit("green").safe && fit("cyan").safe);
        assert_eq!(fit("green").of, 1201);
        assert_eq!(proposed_ground(&fits, None).name, "cyan");
        assert_eq!(proposed_ground(&fits, Some("green")).name, "green");
        assert_eq!(proposed_ground(&fits, Some("magenta")).name, "cyan");
        let said = ground_check(&fits, "magenta");
        assert!(
            said.contains("magenta clashes: 200 of the figure's 1201 pixels")
                && said.ends_with("safe: green, blue, cyan"),
            "{said}"
        );
        // A figure of every hue has no safe ground, and the check says so.
        let rainbow: Vec<([u8; 3], usize)> = GROUNDS.iter().map(|g| (g.1, 10)).collect();
        assert!(ground_check(&ground_fits(&rainbow), "green").contains("no ground is safe"));
    }

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    const GLOBAL: &str = "Redraw @orig in chalk. Keep the green ground.";
    const BAKER: &str = "He is a baker: a white hat and an apron.";
    const CAT: &str = "It is a cat: grey with white paws.";
    const OUTLINE: &str = "@outline is his exact shape: fill it.";
    const FACE: &str = "Give him the face in @face.";
    const LOOK: &str = "Match @look's shading exactly: take only his look from it (his {look_features}); the pose comes from @orig.";
    const YARD: &str = "Keep @orig's proportions exactly: head, body and legs.";
    const YARD_ONLY: &str = "Only him in the picture: no oven or table.";
    const KITCHEN: &str = "Keep @orig's proportions exactly: head and paws only.";

    fn pose_of(words: &str) -> String {
        format!("{} as in @orig: {words}.", pose::POSE_SLOT)
    }

    /// A made-up theme's layers: two characters, two scenes, a text for
    /// each of three references.
    fn chalk() -> Layers {
        let mut l = Layers::default();
        l.theme.global = GLOBAL.into();
        for (t, w) in [("outline", OUTLINE), ("face", FACE), ("look", LOOK)] {
            l.theme.refs.insert(t.into(), w.into());
        }
        for (n, d, f) in [
            ("baker", BAKER, "hat, apron and face"),
            ("cat", CAT, "fur and whiskers"),
        ] {
            l.characters.insert(
                n.into(),
                Words {
                    name: n.into(),
                    description: d.into(),
                    look_features: f.into(),
                    bank: None,
                    ground: String::new(),
                    look: String::new(),
                    look_form: String::new(),
                },
            );
        }
        for (n, p, o) in [("yard", YARD, YARD_ONLY), ("kitchen", KITCHEN, "")] {
            l.scenes.insert(
                n.into(),
                Scene {
                    name: n.into(),
                    proportions: p.into(),
                    only: o.into(),
                },
            );
        }
        l
    }

    /// GitHub issue 101: an element of a scene, a thing that is no
    /// character, composes from the theme's look, the scene's setting, the
    /// text of each reference it sends and its own words, in that order,
    /// and takes nothing of a pose's global, character or body words. With
    /// no scene it sends its own words alone. A pose composes as before
    /// with the two new layers kept.
    #[test]
    fn an_element_composes_from_the_look_the_setting_and_its_own_words() {
        let mut l = chalk();
        let a_pose = compose(&l, &own("baker", "yard", "kneading"), &sent()).text;
        l.theme.look = "Chalk on slate, flat colours.".into();
        l.theme
            .refs
            .insert("style".into(), "Match @style's line.".into());
        l.theme
            .settings
            .insert("yard".into(), "A yard at noon.".into());
        assert_eq!(
            compose(&l, &own("baker", "yard", "kneading"), &sent()).text,
            a_pose,
            "no pose's prompt holds the look or the setting"
        );
        let mine: BTreeMap<String, String> = [
            (ELEMENT.to_owned(), "A water barrel.".to_owned()),
            (EXTRA.to_owned(), "On flat magenta.".to_owned()),
        ]
        .into_iter()
        .collect();
        let c = compose_element(&l, "yard", &mine, &tags(&["style", "look", "plain"]));
        assert_eq!(
            c.text,
            "Chalk on slate, flat colours.\nA yard at noon.\nMatch @style's line.\nMatch @look's shading exactly: take only his look from it (his ); the pose comes from @orig.\nA water barrel.\nOn flat magenta."
        );
        let layers: Vec<(&str, bool)> = c.parts.iter().map(|p| (p.layer.as_str(), p.own)).collect();
        assert_eq!(
            layers,
            [
                ("look", false),
                ("scene:yard:setting", false),
                ("ref:style", false),
                ("ref:look", false),
                ("element", true),
                ("element", true),
            ]
        );
        assert!(!c.text.contains(GLOBAL) && !c.text.contains(YARD));
        let v = element_versions(&c, &l);
        let keys: Vec<&str> = v.iter().map(|x| x.layer.as_str()).collect();
        assert_eq!(
            keys,
            ["look", "scene:yard:setting", "ref:style", "ref:look"]
        );
        assert_eq!(v[0].sha256, pose::sha_of("Chalk on slate, flat colours."));
        // Its own words for a reference stand in place of the theme's, and
        // a reference not sent sends no words.
        let mut worded = mine.clone();
        worded.insert("ref.look".into(), "Take @look's wood grain.".into());
        let c = compose_element(&l, "yard", &worded, &tags(&["look"]));
        assert_eq!(
            c.text,
            "Chalk on slate, flat colours.\nA yard at noon.\nTake @look's wood grain.\nA water barrel.\nOn flat magenta."
        );
        assert_eq!(element_versions(&c, &l).len(), 2);
        // No scene: its own words alone.
        let c = compose_element(&l, "", &mine, &tags(&["style"]));
        assert_eq!(c.text, "A water barrel.\nOn flat magenta.");
        assert!(element_versions(&c, &l).is_empty());
        // The two layers are kept and saved like any other.
        assert_eq!(
            text_of(&l, "look").unwrap(),
            "Chalk on slate, flat colours."
        );
        let l2 = with_text(&l, "scene:shed:setting", "A dim shed.").unwrap();
        assert_eq!(text_of(&l2, "scene:shed:setting").unwrap(), "A dim shed.");
    }

    /// An item's outline reference, a silhouette gp drew, has words by
    /// three rules: the record's own `ref.TAG`, else with a scene the
    /// theme's `[refs]` text for the tag, else gp's own sentence, with a
    /// scene or without. A reference that is no outline is as it was, and
    /// so is every pose's prompt, which never holds gp's sentence.
    #[test]
    fn an_items_outline_reference_takes_the_records_words_the_themes_or_gps_own() {
        let mut l = chalk();
        let a_pose = compose(&l, &own("baker", "yard", "kneading"), &sent());
        assert!(a_pose.text.contains(OUTLINE), "{}", a_pose.text);
        let mine: BTreeMap<String, String> = [(ELEMENT.to_owned(), "A water barrel.".to_owned())]
            .into_iter()
            .collect();
        let shape = tags(&["shape"]);
        const OURS: &str = "@shape is the exact silhouette of the object, in black on white. Draw the object to fill that shape exactly: the same outline, the same proportions and the same place in the picture, on a flat pure magenta background.";
        assert_eq!(item_outline_text("shape"), OURS);
        // Neither the record nor the theme has words for the tag.
        for scene in ["yard", ""] {
            let c = compose_element_outlined(&l, scene, &mine, &shape, &shape);
            assert_eq!(c.text, format!("{OURS}\nA water barrel."), "{scene:?}");
            assert_eq!(
                (c.parts[0].slot.as_str(), c.parts[0].layer.as_str()),
                ("ref.shape", ITEM_OUTLINE_LAYER)
            );
            assert!(!c.parts[0].own);
            assert!(element_versions(&c, &l).is_empty(), "no shared layer");
        }
        // The same tag sent as a plain reference has no words, as before.
        for scene in ["yard", ""] {
            let c = compose_element_outlined(&l, scene, &mine, &shape, &[]);
            assert_eq!(c.text, "A water barrel.");
            assert_eq!(c, compose_element(&l, scene, &mine, &shape));
        }
        // The theme's text for the tag, with a scene.
        l.theme
            .refs
            .insert("shape".into(), "Fill @shape to its edge.".into());
        let c = compose_element_outlined(&l, "yard", &mine, &shape, &shape);
        assert_eq!(c.text, "Fill @shape to its edge.\nA water barrel.");
        assert_eq!(c, compose_element(&l, "yard", &mine, &shape));
        let v = element_versions(&c, &l);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].layer, "ref:shape");
        // With no scene no shared layer is read, and gp's words go.
        let c = compose_element_outlined(&l, "", &mine, &shape, &shape);
        assert_eq!(c.text, format!("{OURS}\nA water barrel."));
        // The record's own words stand in place of either.
        let mut worded = mine.clone();
        worded.insert("ref.shape".into(), "@shape is the barrel's shape.".into());
        for scene in ["yard", ""] {
            let c = compose_element_outlined(&l, scene, &worded, &shape, &shape);
            assert_eq!(c.text, "@shape is the barrel's shape.\nA water barrel.");
            assert!(c.parts[0].own);
        }
        // A pose's prompt is what it was, with the theme's own text for
        // @outline and none of gp's words for an item.
        let after = compose(&l, &own("baker", "yard", "kneading"), &sent());
        assert_eq!(after, a_pose);
        assert_eq!(
            after.text,
            format!(
                "{GLOBAL}\n{BAKER}\n{OUTLINE}\n{YARD}\nMatch @look's shading exactly: take only his look from it (his hat, apron and face); the pose comes from @orig.\n{}\n{YARD_ONLY}",
                pose_of("kneading")
            )
        );
        assert!(!after.text.contains("silhouette of the object"));
    }

    fn own(character: &str, scene: &str, words: &str) -> PoseLayers {
        PoseLayers {
            scene: scene.into(),
            character: character.into(),
            pose: pose_of(words),
            ..PoseLayers::default()
        }
    }

    /// What every pose of the made-up run sends.
    fn sent() -> Vec<String> {
        tags(&["orig", "outline", "look"])
    }

    /// A run of the hilltop game's chalk theme with [`chalk`]'s layers kept
    /// and three layered poses in the yard: R01 and R02 the baker, C01 the
    /// cat. S01 is in the sheet with a whole prompt of its own.
    fn yard_run(d: &Path) -> PathBuf {
        let run = pose::run_dir(d, "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"cells":[
                {"cell":"R01","slot":"entity.baker","label":"baker"},
                {"cell":"R02","slot":"entity.baker","label":"baker"},
                {"cell":"C01","slot":"entity.cat","label":"cat"},
                {"cell":"S01","slot":"entity.sign","label":"sign"}]}]}"#,
        )
        .unwrap();
        write(&run, &chalk()).unwrap();
        for (cell, ch, words) in [
            ("R01", "baker", "he stands"),
            ("R02", "baker", "he kneads"),
            ("C01", "cat", "it sleeps"),
        ] {
            let p = own(ch, "yard", words);
            set_own(
                &run,
                cell,
                &Own {
                    pose: Some(p.pose),
                    scene: Some(p.scene),
                    character: Some(p.character),
                    ..Own::default()
                },
            )
            .unwrap();
        }
        pose::write(
            &run,
            &pose::Record {
                cell: "S01".into(),
                prompt: "Draw a sign.".into(),
                ..pose::Record::default()
            },
        )
        .unwrap();
        run
    }

    /// #276: the poses whose parts the editor counts ([`records`]) leave
    /// out a record a newer gp wrote, refused by its format line (and said
    /// on stderr by pose::read), never read as a pose with no layers.
    #[test]
    fn records_leave_out_a_pose_record_of_a_newer_format() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let cells =
            |run: &Path| -> Vec<String> { records(run).into_iter().map(|r| r.cell).collect() };
        assert_eq!(cells(&run), ["R01", "R02", "C01", "S01"]);
        let f = pose::record_path(&run, "R02");
        let text = fs::read_to_string(&f).unwrap();
        let (_, body) = text.split_once('\n').unwrap();
        fs::write(&f, format!("format = \"gp-pose 9\"\n{body}")).unwrap();
        assert_eq!(cells(&run), ["R01", "C01", "S01"]);
    }

    /// Approves `cell` on a picture made with the prompt it composes now.
    fn approve_now(run: &Path, d: &Path, cell: &str) -> String {
        let words = prompt(run, cell, &sent()).unwrap().text;
        let pic = d.join(format!("{cell}.png"));
        fs::write(&pic, cell.as_bytes()).unwrap();
        pose::add_candidate(
            run,
            cell,
            &pic,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: &words,
                refs: sent(),
            },
        )
        .unwrap();
        pose::approve(run, cell, None).unwrap();
        words
    }

    fn text(run: &Path, cell: &str) -> String {
        prompt(run, cell, &sent()).unwrap().text
    }

    /// GitHub issue 95, landing 4: the parts go in the theme's order, one a
    /// line, each marked with the layer its words are kept in.
    #[test]
    fn a_pose_composes_from_its_layers_in_the_themes_order() {
        let mut l = chalk();
        let mut p = own("baker", "yard", "he waves");
        p.extra = "No glow.".into();
        let c = compose(&l, &p, &sent());
        let look = LOOK.replace(LOOK_FEATURES, "hat, apron and face");
        let pose = pose_of("he waves");
        let want = [
            GLOBAL,
            BAKER,
            OUTLINE,
            YARD,
            look.as_str(),
            pose.as_str(),
            YARD_ONLY,
            "No glow.",
        ];
        assert_eq!(c.text, want.join("\n"));
        let slots: Vec<&str> = c.parts.iter().map(|x| x.slot.as_str()).collect();
        assert_eq!(
            slots,
            [
                "global",
                "character",
                "ref.outline",
                "scene.proportions",
                "ref.look",
                "pose",
                "scene.only",
                "extra"
            ]
        );
        let layers: Vec<&str> = c.parts.iter().map(|x| x.layer.as_str()).collect();
        assert_eq!(
            layers,
            [
                "global",
                "character:baker",
                "ref:outline",
                "scene:yard",
                "ref:look",
                "pose",
                "scene:yard",
                "pose"
            ]
        );
        for (part, w) in c.parts.iter().zip(want) {
            assert_eq!(&c.text[part.start..part.end], w);
            assert_eq!(part.text, w);
            assert_eq!(part.own, matches!(part.slot.as_str(), "pose" | "extra"));
        }
        // An empty part is left out: the kitchen says nothing of what to
        // leave out of the picture.
        let k = compose(&l, &own("cat", "kitchen", "it sits"), &sent());
        assert!(!k.parts.iter().any(|x| x.slot == "scene.only"));
        assert!(k.text.contains(CAT) && k.text.contains(KITCHEN));
        // The theme's own order: the parts it names first, each once, the
        // rest after them as usual, and a name that is no part passed over.
        l.theme.order = tags(&["pose", "global", "pose", "nonsense"]);
        let c = compose(&l, &p, &sent());
        let slots: Vec<&str> = c.parts.iter().map(|x| x.slot.as_str()).collect();
        assert_eq!(
            slots,
            [
                "pose",
                "global",
                "character",
                "ref.outline",
                "scene.proportions",
                "ref.look",
                "scene.only",
                "extra"
            ]
        );
        assert!(c.text.starts_with(&pose));
        // GitHub issue 379: the lighting is a part of its own, right after
        // the global words, in an order written before it was a part too.
        // A theme that keeps none sends none, as above.
        l.theme.lighting = "Flat light, and none of the {ground} ground's on him.".into();
        let c = compose(&l, &p, &sent());
        assert_eq!(
            (c.parts[2].slot.as_str(), c.parts[2].layer.as_str()),
            ("lighting", "lighting")
        );
        assert_eq!(
            c.parts[2].text,
            "Flat light, and none of the magenta ground's on him."
        );
        assert!(
            versions(&l, &p, &sent())
                .iter()
                .any(|v| v.layer == "lighting")
        );
    }

    /// GitHub issue 379: a clip's prompt is composed from the layers its
    /// character's stills are: the global words, the lighting, the
    /// character's description, the move's words, then the clip's own
    /// sentences, with the character's look features. A clip sends no
    /// reference, so no reference's text goes and a shared sentence that
    /// names one is left out. A theme with no lighting sends gp's own. A
    /// prompt that asks for light of the ground's colour is refused.
    #[test]
    fn a_clip_composes_from_its_characters_layers_and_asks_no_light_of_its_ground() {
        let mut l = chalk();
        let fixed = "He stays as drawn: the same {look_features}. Flat {ground} behind him.";
        let (c, vs, own) = compose_clip(&l, "baker", "cyan", "He waves.", fixed);
        let lit = LIGHTING.replace(GROUND, "cyan");
        assert_eq!(
            c.text,
            [
                "Keep the green ground.",
                lit.as_str(),
                BAKER,
                "He waves.",
                "He stays as drawn: the same hat, apron and face. Flat cyan behind him.",
            ]
            .join("\n")
        );
        assert_eq!(own.character, "baker");
        let kept: Vec<&str> = vs.iter().map(|v| v.layer.as_str()).collect();
        assert_eq!(
            kept,
            [
                "global",
                "lighting",
                "character:baker",
                "character:baker:look_features"
            ]
        );
        assert_eq!(vs[1].sha256, pose::sha_of(LIGHTING));
        // The theme's own lighting, when it keeps one.
        l.theme.lighting = "One lamp above.".into();
        let (c, ..) = compose_clip(&l, "baker", "cyan", "He waves.", fixed);
        assert!(c.text.contains("One lamp above.") && !c.text.contains("Flat, even light"));
        // gp's own words ask for no light of the ground, and are not
        // refused; words that do are, by the words.
        assert_eq!(ground_light(&lit, "cyan"), Vec::<String>::new());
        assert_eq!(
            ground_light("A cyan glow, a Cyan-tinted hat, a green light.", "cyan"),
            ["cyan glow", "cyan tinted"]
        );
        let why = ground_light_problem("He stands in a cyan glow.", "cyan").unwrap();
        assert!(
            why.contains("\"cyan glow\"") && why.contains("the ground is cyan"),
            "{why}"
        );
        // It reads the ground's name before a light word and no more.
        assert!(ground_light_problem("He is lit in cyan, with a teal glow.", "cyan").is_none());
    }

    /// A reference's words go exactly when the call sends that reference,
    /// the pose's own wording of them too.
    #[test]
    fn a_reference_sentence_goes_only_when_its_reference_is_sent() {
        let l = chalk();
        let mut p = own("baker", "yard", "he waves");
        let all = compose(&l, &p, &tags(&["orig", "face", "outline", "look"]));
        for t in ["@face", "@outline", "@look"] {
            assert!(all.text.contains(t), "{t} in {}", all.text);
        }
        // The face's words come after the character's and before the outline's.
        let at = |c: &Composed, slot: &str| c.parts.iter().position(|x| x.slot == slot);
        assert!(at(&all, "character") < at(&all, "ref.face"));
        assert!(at(&all, "ref.face") < at(&all, "ref.outline"));
        let some = compose(&l, &p, &tags(&["orig", "outline"]));
        assert!(some.text.contains("@outline"));
        assert!(!some.text.contains("@face") && !some.text.contains("@look"));
        assert_eq!(
            pose::dangling(&some.text, &tags(&["orig", "outline"])),
            Vec::<String>::new()
        );
        let none = compose(&l, &p, &tags(&["orig"]));
        assert!(!none.text.contains("@outline") && !none.text.contains("@look"));
        // Its own wording of a reference's part goes with the reference too.
        p.replace
            .insert("ref.look".into(), "Shade him as @look is shaded.".into());
        assert!(!compose(&l, &p, &tags(&["orig"])).text.contains("@look"));
        let mine = compose(&l, &p, &sent());
        assert!(mine.text.contains("Shade him as @look is shaded."));
        assert!(!mine.text.contains("take only his look"));
        assert!(
            mine.parts
                .iter()
                .any(|x| x.slot == "ref.look" && x.own && x.layer == "pose")
        );
    }

    /// A record with `[layers]` reads back as written, beside its recipe
    /// table, and one written before layers reads as it did.
    #[test]
    fn a_records_layers_are_kept_with_its_recipe() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "hilltop", "chalk");
        let mut p = own("baker", "yard", "he waves");
        p.off = tags(&["scene.only"]);
        p.replace
            .insert("ref.look".into(), "Shade him as @look.".into());
        let r = pose::Record {
            cell: "R01".into(),
            prompt: "Draw him.".into(),
            picked: "abc".into(),
            layers: Some(p),
            ..pose::Record::default()
        };
        pose::write(&run, &r).unwrap();
        assert_eq!(pose::read(&run, "R01").unwrap(), r);
        let text = fs::read_to_string(pose::record_path(&run, "R01")).unwrap();
        assert!(
            text.contains("[next.layers]") && text.contains("[next.recipe]"),
            "{text}"
        );
        fs::write(
            pose::record_path(&run, "R02"),
            "cell = \"R02\"\nprompt = \"Draw him.\"\napproved = true\n\n[recipe]\nplacement = \"height\"\nedge = \"model\"\n",
        )
        .unwrap();
        let old = pose::read(&run, "R02").unwrap();
        assert!(old.layers.is_none() && old.approved);
        assert_eq!(pose::next_prompt(&run, "R02").unwrap(), "Draw him.");
        assert!(prompt(&run, "R02", &sent()).is_none());
    }

    /// The eight poses of a made-up theme as whole prompts: the baker and
    /// the cat, in the yard and in the kitchen.
    fn hilltop() -> Vec<PoseIn> {
        let look_b = LOOK.replace(LOOK_FEATURES, "hat, apron and face");
        let look_c = LOOK.replace(LOOK_FEATURES, "fur and whiskers");
        let p = |cell: &str, ch: &str, sc: &str, sent: &[&str], parts: &[&str]| PoseIn {
            cell: cell.into(),
            prompt: parts.join(" "),
            sent: tags(sent),
            character: ch.into(),
            scene: sc.into(),
            approved: cell == "R01",
        };
        let (b, c) = (look_b.as_str(), look_c.as_str());
        vec![
            p(
                "R01",
                "baker",
                "yard",
                &["orig", "outline"],
                &[
                    GLOBAL,
                    BAKER,
                    OUTLINE,
                    YARD,
                    &pose_of("he stands"),
                    YARD_ONLY,
                    "Keep the ground green, never white.",
                ],
            ),
            p(
                "R02",
                "baker",
                "yard",
                &["orig", "outline", "look"],
                &[
                    GLOBAL,
                    BAKER,
                    OUTLINE,
                    YARD,
                    b,
                    &pose_of("he kneads"),
                    YARD_ONLY,
                ],
            ),
            p(
                "R03",
                "baker",
                "yard",
                &["orig", "outline", "look"],
                &[
                    GLOBAL,
                    BAKER,
                    OUTLINE,
                    YARD,
                    b,
                    &pose_of("he waves"),
                    YARD_ONLY,
                ],
            ),
            // Drifted: the description in other words.
            p(
                "R04",
                "baker",
                "yard",
                &["orig", "outline", "look"],
                &[
                    GLOBAL,
                    "He is a baker: a tall white hat.",
                    OUTLINE,
                    YARD,
                    b,
                    &pose_of("he bows"),
                    YARD_ONLY,
                ],
            ),
            p(
                "C01",
                "cat",
                "yard",
                &["orig", "look"],
                &[GLOBAL, CAT, YARD, c, &pose_of("it sleeps"), YARD_ONLY],
            ),
            // Names @look and sends none.
            p(
                "C02",
                "cat",
                "yard",
                &["orig"],
                &[GLOBAL, CAT, YARD, c, &pose_of("it runs")],
            ),
            p(
                "K01",
                "baker",
                "kitchen",
                &["orig", "outline", "look"],
                &[GLOBAL, BAKER, OUTLINE, KITCHEN, b, &pose_of("he stirs")],
            ),
            p(
                "K02",
                "cat",
                "kitchen",
                &["orig", "look"],
                &[GLOBAL, CAT, KITCHEN, c, &pose_of("it sits"), "It purrs."],
            ),
        ]
    }

    /// GitHub issue 95, landing 4: whole prompts lift into layers that
    /// compose to exactly the prompts they were; another wording stays the
    /// pose's own, nothing is unified, and writing the plan leaves every
    /// record's prompt, picture and approval alone.
    #[test]
    fn migration_leaves_every_composed_prompt_as_it_was() {
        let poses = hilltop();
        let m = migrate(&poses, None);
        assert_eq!(m.layers.theme.global, GLOBAL);
        assert_eq!(m.layers.theme.refs["outline"], OUTLINE);
        assert_eq!(m.layers.theme.refs["look"], LOOK);
        assert_eq!(m.layers.characters["baker"].description, BAKER);
        assert_eq!(
            m.layers.characters["baker"].look_features,
            "hat, apron and face"
        );
        assert_eq!(m.layers.characters["cat"].description, CAT);
        assert_eq!(m.layers.characters["cat"].look_features, "fur and whiskers");
        assert_eq!(m.layers.scenes["yard"].proportions, YARD);
        assert_eq!(m.layers.scenes["yard"].only, YARD_ONLY);
        assert_eq!(m.layers.scenes["kitchen"].proportions, KITCHEN);
        assert_eq!(m.layers.scenes["kitchen"].only, "");
        let mut layered = 0;
        for (p, out) in &m.poses {
            match out {
                PoseOut::Layered(pl) => {
                    layered += 1;
                    assert_eq!(
                        plain(&compose(&m.layers, pl, &p.sent).text),
                        plain(&p.prompt),
                        "{}",
                        p.cell
                    );
                    match p.cell.as_str() {
                        // The drifted pose keeps its own wording, listed.
                        "R04" => {
                            assert_eq!(pl.replace.len(), 1);
                            assert_eq!(pl.replace["character"], "He is a baker: a tall white hat.");
                        }
                        "R01" => assert_eq!(pl.extra, "Keep the ground green, never white."),
                        "K02" => assert_eq!(pl.extra, "It purrs."),
                        _ => assert!(
                            pl.replace.is_empty() && pl.off.is_empty(),
                            "{}: {pl:?}",
                            p.cell
                        ),
                    }
                }
                PoseOut::Whole(why) => {
                    assert_eq!(p.cell, "C02");
                    assert!(
                        why.contains("@look") && why.contains("does not send"),
                        "{why}"
                    );
                }
            }
        }
        assert_eq!(layered, 7);
        let report = m.report();
        assert!(report.contains("7 of 8 poses compose"), "{report}");
        assert!(
            report.contains("R04") && report.contains("its own character"),
            "{report}"
        );
        assert!(report.contains("C02: its prompt names @look"), "{report}");

        // A sentence put last in the global words after the check: the
        // pose that said it for itself no longer repeats it.
        let add = "Keep the ground green, never white.";
        let m = migrate(&poses, Some(add));
        assert_eq!(m.layers.theme.global, format!("{GLOBAL} {add}"));
        for (p, out) in &m.poses {
            let PoseOut::Layered(pl) = out else { continue };
            let c = compose(&m.layers, pl, &p.sent).text;
            assert_eq!(c.matches(add).count(), 1, "{}: {c}", p.cell);
            if p.cell == "R01" {
                assert_eq!(pl.extra, "");
            }
        }
        assert!(m.report().contains("gain, as their last sentence"));

        // Written: the layers and each layered pose's own parts; nothing
        // else of a record.
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "hilltop", "chalk");
        for p in &poses {
            pose::write(
                &run,
                &pose::Record {
                    cell: p.cell.clone(),
                    prompt: p.prompt.clone(),
                    ..pose::Record::default()
                },
            )
            .unwrap();
        }
        let pic = d.path().join("a.png");
        fs::write(&pic, b"first").unwrap();
        pose::add_candidate(
            &run,
            "R01",
            &pic,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "The words that made the picture.",
                refs: tags(&["orig", "outline"]),
            },
        )
        .unwrap();
        let before = pose::approve(&run, "R01", None).unwrap();
        let cands = fs::read(run.join("poses/R01.candidates.jsonl")).unwrap();
        assert_eq!(apply(&run, &m, false).unwrap(), 7);
        assert_eq!(read(&run).unwrap(), m.layers);
        let after = pose::read(&run, "R01").unwrap();
        assert!(after.layers.is_some());
        assert_eq!(
            pose::Record {
                layers: None,
                ..after.clone()
            },
            before
        );
        assert_eq!(after.prompt, poses[0].prompt);
        assert_eq!(after.approved_prompt, "The words that made the picture.");
        assert!(after.approved && after.picked == before.picked);
        assert_eq!(
            fs::read(run.join("poses/R01.candidates.jsonl")).unwrap(),
            cands
        );
        assert!(pose::read(&run, "C02").unwrap().layers.is_none());
        assert_eq!(pose::read(&run, "C02").unwrap().prompt, poses[5].prompt);
        assert!(
            history(&run, Some("global"))
                .iter()
                .all(|v| v.who == "migration")
        );
        assert_eq!(history(&run, Some("global")).len(), 1);
        // The theme's prompts are in layers now: a second write is refused.
        assert!(apply(&run, &m, false).is_err());
        assert_eq!(apply(&run, &m, true).unwrap(), 7);
    }

    /// GitHub issue 95, landing 5: a layer's words saved once are every
    /// using pose's next words; no pose's record is written.
    #[test]
    fn saving_a_layers_words_changes_every_pose_that_uses_it() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let record = |c: &str| fs::read(pose::record_path(&run, c)).unwrap();
        let was = (record("R01"), record("R02"), record("C01"));
        assert!(text(&run, "R01").contains(BAKER) && text(&run, "R02").contains(BAKER));
        let new = "He is a baker: a red hat.";
        save(&run, "character:baker", new, "person").unwrap();
        for c in ["R01", "R02"] {
            assert!(text(&run, c).contains(new) && !text(&run, c).contains(BAKER));
        }
        assert!(!text(&run, "C01").contains(new) && text(&run, "C01").contains(CAT));
        assert_eq!((record("R01"), record("R02"), record("C01")), was);
        let v = overview(&run, &|_| sent()).unwrap();
        let row = |key: &str| {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == key)
                .unwrap_or_else(|| panic!("no row {key} in {v}"))
                .clone()
        };
        assert_eq!(
            row("character:baker")["used_by"],
            serde_json::json!(["R01", "R02"])
        );
        assert_eq!(row("character:baker")["text"], new);
        assert_eq!(row("character:cat")["used_by"], serde_json::json!(["C01"]));
        assert_eq!(
            row("global")["used_by"],
            serde_json::json!(["R01", "R02", "C01"])
        );
        assert_eq!(
            row("scene:kitchen:proportions")["used_by"],
            serde_json::json!([])
        );
        assert_eq!(v["whole_prompt_poses"], serde_json::json!(["S01"]));
        // The editor's view of a pose counts the same users.
        let r01 = view(&run, "R01", &|_| sent()).unwrap();
        let part = |slot: &str| {
            r01["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["slot"] == slot)
                .unwrap()
                .clone()
        };
        assert_eq!(part("character")["used_by"], 2);
        assert_eq!(part("character")["key"], "character:baker");
        assert_eq!(part("global")["used_by"], 3);
        assert_eq!(part("pose")["own"], true);
        // Empty global words and a key that names no layer are refused.
        assert!(save(&run, "global", "  ", "person").is_err());
        assert!(save(&run, "weather", "rain", "person").is_err());
    }

    /// GitHub issue 95, landing 6: an approved pose whose layer changed is
    /// marked as made with older words, and nothing of it is touched.
    #[test]
    fn an_approved_pose_made_with_older_words_is_marked_and_keeps_its_picture() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let made_with = approve_now(&run, d.path(), "R01");
        let rec = fs::read(pose::record_path(&run, "R01")).unwrap();
        let cands = fs::read(run.join("poses/R01.candidates.jsonl")).unwrap();
        let older = |cell: &str| view(&run, cell, &|_| sent()).unwrap()["older"].clone();
        assert_eq!(older("R01"), serde_json::json!([]));
        save(
            &run,
            "global",
            "Redraw @orig in ink. Keep the green ground.",
            "person",
        )
        .unwrap();
        assert_eq!(older("R01"), serde_json::json!(["global"]));
        // A pose not approved has no picture to be behind.
        assert_eq!(older("R02"), serde_json::json!([]));
        save(
            &run,
            "character:baker:look_features",
            "hat and face",
            "person",
        )
        .unwrap();
        assert_eq!(older("R01"), serde_json::json!(["global", "ref:look"]));
        let v = overview(&run, &|_| sent()).unwrap();
        let older_of = |key: &str| {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == key)
                .unwrap()["older"]
                .clone()
        };
        assert_eq!(older_of("global"), serde_json::json!(["R01"]));
        assert_eq!(
            older_of("character:baker:look_features"),
            serde_json::json!(["R01"])
        );
        assert_eq!(older_of("character:baker"), serde_json::json!([]));
        assert_eq!(older_of("ref:outline"), serde_json::json!([]));
        // Its record, its candidates and the words of its picture are as
        // they were.
        assert_eq!(fs::read(pose::record_path(&run, "R01")).unwrap(), rec);
        assert_eq!(
            fs::read(run.join("poses/R01.candidates.jsonl")).unwrap(),
            cands
        );
        let r = pose::read(&run, "R01").unwrap();
        assert!(r.approved && !r.picked.is_empty());
        assert_eq!(approved_words(&run, &r).unwrap(), made_with);
    }

    /// GitHub issue 95, landing 7: a draft tried on one pose is that
    /// pose's call alone until it is saved for all or kept for the pose.
    #[test]
    fn a_draft_tried_on_one_pose_changes_no_other_until_saved() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let key = "character:baker";
        let draft = "He is a baker: a red hat.";
        assert!(prompt_trying(&run, "R01", &sent(), key).is_err());
        set_draft(&run, key, Some(draft), Some("R01")).unwrap();
        let tried = prompt_trying(&run, "R01", &sent(), key).unwrap().text;
        assert!(tried.contains(draft) && !tried.contains(BAKER));
        for c in ["R01", "R02"] {
            assert!(text(&run, c).contains(BAKER) && !text(&run, c).contains(draft));
        }
        assert_eq!(read(&run).unwrap(), chalk());
        assert_eq!(
            view(&run, "R01", &|_| sent()).unwrap()["drafts"][key],
            serde_json::json!({"text": draft, "cell": "R01"})
        );
        assert!(
            view(&run, "C01", &|_| sent()).unwrap()["drafts"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        // The cat doesn't use the baker's words.
        assert!(prompt_trying(&run, "C01", &sent(), key).is_err());
        // Kept for this pose only: its own wording, the draft gone.
        let r = keep_draft_for(&run, "R01", key).unwrap();
        assert_eq!(r.layers.unwrap().replace["character"], draft);
        assert!(drafts(&run).is_empty());
        assert!(text(&run, "R01").contains(draft));
        assert!(text(&run, "R02").contains(BAKER));
        assert_eq!(read(&run).unwrap(), chalk());
        // A draft of the look features kept for one pose is its own look.
        set_draft(&run, "character:baker:look_features", Some("hat"), None).unwrap();
        let r = keep_draft_for(&run, "R02", "character:baker:look_features").unwrap();
        assert_eq!(
            r.layers.unwrap().replace["ref.look"],
            LOOK.replace(LOOK_FEATURES, "hat")
        );
        // Saved for all: every pose that takes the layer's words.
        let all = "He is a baker: a blue hat.";
        set_draft(&run, key, Some(all), None).unwrap();
        save(&run, key, all, "person").unwrap();
        set_draft(&run, key, None, None).unwrap();
        assert!(text(&run, "R02").contains(all));
        assert!(text(&run, "R01").contains(draft) && !text(&run, "R01").contains(all));
        // Discarded: nothing changed.
        set_draft(&run, "global", Some("Draw in ink."), None).unwrap();
        set_draft(&run, "global", None, None).unwrap();
        assert!(drafts(&run).is_empty() && text(&run, "C01").contains(GLOBAL));
        assert!(set_draft(&run, "weather", Some("rain"), None).is_err());
    }

    /// GitHub issue 95, landing 8: a pose leaves a shared part out, or
    /// words it for itself, and no other pose changes.
    #[test]
    fn a_pose_can_switch_off_a_shared_part_for_itself() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let change = |cell: &str, o: Own| set_own(&run, cell, &o);
        assert!(text(&run, "R01").contains(YARD_ONLY));
        change(
            "R01",
            Own {
                off: Some(tags(&["scene.only"])),
                ..Own::default()
            },
        )
        .unwrap();
        assert!(!text(&run, "R01").contains(YARD_ONLY));
        assert!(text(&run, "R02").contains(YARD_ONLY));
        let v = view(&run, "R01", &|_| sent()).unwrap();
        let left: Vec<(&str, &str)> = v["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| (x["slot"].as_str().unwrap(), x["why"].as_str().unwrap()))
            .collect();
        assert_eq!(left, [("ref.face", "not sent"), ("scene.only", "off")]);
        // Its own wording of a part; given empty, the shared words again.
        let mut rep = BTreeMap::new();
        rep.insert(
            "scene.proportions".to_owned(),
            "Keep his head large.".to_owned(),
        );
        change(
            "R01",
            Own {
                replace: Some(rep.clone()),
                ..Own::default()
            },
        )
        .unwrap();
        assert!(
            text(&run, "R01").contains("Keep his head large.") && !text(&run, "R01").contains(YARD)
        );
        assert!(text(&run, "R02").contains(YARD));
        let v = view(&run, "R01", &|_| sent()).unwrap();
        let part = v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["slot"] == "scene.proportions")
            .unwrap();
        assert_eq!(part["own"], true);
        assert_eq!(part["replaced"], true);
        assert_eq!(part["shared"], YARD);
        // The off part is still off: only the field given changed.
        assert_eq!(
            pose::read(&run, "R01").unwrap().layers.unwrap().off,
            ["scene.only"]
        );
        rep.insert("scene.proportions".to_owned(), "  ".to_owned());
        change(
            "R01",
            Own {
                replace: Some(rep),
                off: Some(Vec::new()),
                ..Own::default()
            },
        )
        .unwrap();
        assert!(text(&run, "R01").contains(YARD) && text(&run, "R01").contains(YARD_ONLY));
        // Another scene of the theme's.
        change(
            "R01",
            Own {
                scene: Some("kitchen".into()),
                ..Own::default()
            },
        )
        .unwrap();
        assert!(text(&run, "R01").contains(KITCHEN));
        // Refused: a part that is the pose's own or no part, a scene or
        // character the theme doesn't keep, and an approved pose.
        for off in ["pose", "extra", "nonsense"] {
            assert!(
                change(
                    "R02",
                    Own {
                        off: Some(tags(&[off])),
                        ..Own::default()
                    }
                )
                .is_err()
            );
        }
        let mut bad = BTreeMap::new();
        bad.insert("pose".to_owned(), "x".to_owned());
        assert!(
            change(
                "R02",
                Own {
                    replace: Some(bad),
                    ..Own::default()
                }
            )
            .is_err()
        );
        assert!(
            change(
                "R02",
                Own {
                    scene: Some("attic".into()),
                    ..Own::default()
                }
            )
            .is_err()
        );
        assert!(
            change(
                "R02",
                Own {
                    character: Some("dog".into()),
                    ..Own::default()
                }
            )
            .is_err()
        );
        approve_now(&run, d.path(), "R02");
        let e = change(
            "R02",
            Own {
                off: Some(tags(&["scene.only"])),
                ..Own::default()
            },
        )
        .unwrap_err();
        assert!(e.contains("approved"), "{e}");
        assert!(text(&run, "R02").contains(YARD_ONLY));
        // A whole prompt of the person's own takes a pose out of the layers.
        let r = flatten(&run, "C01", "Draw a cat my way.").unwrap();
        assert!(r.layers.is_none() && prompt(&run, "C01", &sent()).is_none());
        assert_eq!(
            pose::next_prompt(&run, "C01").unwrap(),
            "Draw a cat my way."
        );
    }

    /// GitHub issue 95, landing 9: every save is a version, and bringing an
    /// old one back makes a new version of the old words.
    #[test]
    fn restoring_a_layers_older_words_makes_a_new_version() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        approve_now(&run, d.path(), "R01");
        assert!(history(&run, None).is_empty());
        let second = "Redraw @orig in ink. Keep the green ground.";
        save(&run, "global", second, "person").unwrap();
        let h = history(&run, Some("global"));
        // The words as they were are kept first.
        let said: Vec<(&str, &str)> = h
            .iter()
            .map(|v| (v.who.as_str(), v.text.as_str()))
            .collect();
        assert_eq!(said, [("before", GLOBAL), ("person", second)]);
        assert_eq!(h[0].sha256, pose::sha_of(GLOBAL));
        // The same words saved again are no new version.
        save(&run, "global", second, "person").unwrap();
        assert_eq!(history(&run, Some("global")).len(), 2);
        let versions = |run: &Path| {
            overview(run, &|_| sent()).unwrap()["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == "global")
                .unwrap()["versions"]
                .clone()
        };
        let v = versions(&run);
        assert_eq!(v[0]["approved_made_with"], 1);
        assert_eq!(v[1]["approved_made_with"], 0);
        assert_eq!(
            (v[0]["current"].clone(), v[1]["current"].clone()),
            (false.into(), true.into())
        );
        assert!(restore(&run, "global", "nope", "person").is_err());
        restore(&run, "global", &h[0].sha256, "person").unwrap();
        let h = history(&run, Some("global"));
        assert_eq!(h.len(), 3);
        assert_eq!((h[2].text.as_str(), h[2].who.as_str()), (GLOBAL, "person"));
        assert_eq!(read(&run).unwrap().theme.global, GLOBAL);
        assert!(text(&run, "R02").contains(GLOBAL));
        assert_eq!(
            view(&run, "R01", &|_| sent()).unwrap()["older"],
            serde_json::json!([])
        );
        // Another layer's saves are its own history.
        assert!(history(&run, Some("character:baker")).is_empty());
        assert_eq!(history(&run, None).len(), 3);
    }

    /// GitHub issue 95, landing 10: a worker's call for a layered pose may
    /// set its pose sentence and add to its additions, and nothing else.
    #[test]
    fn a_workers_call_may_change_only_the_pose_slots() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let made = "Some other template. Pose and expression, as in @orig: he kneads the dough. A line of the template's.";
        let record = |c: &str| fs::read(pose::record_path(&run, c)).unwrap();
        // A whole prompt of the worker's own is refused, saying why.
        let was = record("R02");
        let e = worker_call(
            &run,
            "R02",
            &sent(),
            "Draw a baker.",
            true,
            None,
            None,
            true,
        )
        .unwrap_err();
        assert!(
            e.contains("--enhance-words") && e.contains("pose's own slots"),
            "{e}"
        );
        assert_eq!(record("R02"), was);
        // A pose that has its pose sentence keeps it; the shared words are
        // the layers', whatever the call's own template says.
        let p = worker_call(&run, "R02", &sent(), made, false, None, None, true)
            .unwrap()
            .unwrap();
        assert_eq!(p, text(&run, "R02"));
        assert!(p.contains(&pose_of("he kneads")) && !p.contains("Some other template"));
        assert_eq!(record("R02"), was);
        // One with none yet takes the call's, and an added line goes to
        // its additions, once.
        set_own(
            &run,
            "R02",
            &Own {
                pose: Some(String::new()),
                ..Own::default()
            },
        )
        .unwrap();
        // A dry run keeps nothing.
        let dry = record("R02");
        let p = worker_call(
            &run,
            "R02",
            &sent(),
            made,
            false,
            Some("No glow."),
            None,
            false,
        )
        .unwrap()
        .unwrap();
        assert!(p.contains("he kneads the dough") && p.ends_with("No glow."));
        assert_eq!(record("R02"), dry);
        for _ in 0..2 {
            let p = worker_call(
                &run,
                "R02",
                &sent(),
                made,
                false,
                Some("No glow."),
                None,
                true,
            )
            .unwrap()
            .unwrap();
            assert_eq!(p.matches("No glow.").count(), 1);
            assert!(p.contains(GLOBAL) && p.contains(BAKER) && p.contains(YARD_ONLY));
        }
        let mine = pose::read(&run, "R02").unwrap().layers.unwrap();
        assert_eq!(
            mine.pose,
            "Pose and expression, as in @orig: he kneads the dough."
        );
        assert_eq!(mine.extra, "No glow.");
        assert_eq!(read(&run).unwrap(), chalk());
        // An approved pose's parts are not written, nor its words changed.
        approve_now(&run, d.path(), "R01");
        let was = record("R01");
        let p = worker_call(
            &run,
            "R01",
            &sent(),
            made,
            false,
            Some("No glow."),
            None,
            true,
        )
        .unwrap()
        .unwrap();
        assert!(!p.contains("No glow."));
        assert_eq!(record("R01"), was);
        // A pose that keeps a whole prompt is not this rule's.
        assert_eq!(
            worker_call(&run, "S01", &sent(), made, true, None, None, true).unwrap(),
            None
        );
    }

    /// GitHub issue 111, its first part: a layered pose's reply compares
    /// the prompt it composes now with the words that made its approved
    /// picture, not the whole prompt its record kept from before the
    /// layers, and shows the composed prompt as its prompt.
    #[test]
    fn an_approved_layered_pose_is_compared_by_the_prompt_it_composes() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        // The record still keeps what the pose sent before the layers.
        let stale = "Draw a baker the old way.";
        let mut r = pose::read(&run, "R01").unwrap();
        r.prompt = stale.into();
        pose::write(&run, &r).unwrap();
        let made_with = approve_now(&run, d.path(), "R01");
        let v = pose::show(&run, "R01");
        assert_eq!(v["approved_prompt"], made_with);
        assert_eq!(v["approved_differs"], false, "{v}");
        assert_eq!(
            v["approved_diff"],
            serde_json::json!({"added": [], "dropped": []})
        );
        assert_eq!(v["prompt"], made_with);
        // The reply changes nothing of the record.
        assert_eq!(pose::read(&run, "R01").unwrap().prompt, stale);
        // A layer saved since: the picture was made with other words, and
        // the reply names the sentence.
        save(
            &run,
            "character:baker",
            "He is a baker: a red hat.",
            "person",
        )
        .unwrap();
        let v = pose::show(&run, "R01");
        assert_eq!(v["approved_differs"], true);
        assert_eq!(v["approved_diff"]["dropped"], serde_json::json!([BAKER]));
        assert_eq!(
            v["approved_diff"]["added"],
            serde_json::json!(["He is a baker: a red hat."])
        );
        // A caller that knows what the next call sends composes with that:
        // a reference taken off since takes its text out.
        save(&run, "character:baker", BAKER, "person").unwrap();
        let v = pose::show_sent(&run, "R01", Some(&tags(&["orig", "look"])));
        assert_eq!(v["approved_differs"], true);
        assert_eq!(v["approved_diff"]["dropped"], serde_json::json!([OUTLINE]));
        // A pose that keeps a whole prompt is compared by it, as before.
        let v = pose::show(&run, "S01");
        assert_eq!(v["prompt"], "Draw a sign.");
    }

    /// GitHub issue 111, its second part: a reference's text is used by the
    /// poses whose composed prompt holds it, the ones whose call sends that
    /// reference; the others are listed beside them as those that would.
    #[test]
    fn a_reference_text_is_used_by_the_poses_that_send_the_reference() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        // R02 alone sends a face, and the cat sends no look.
        let sent_of = |c: &str| match c {
            "R02" => tags(&["orig", "outline", "look", "face"]),
            "C01" => tags(&["orig", "outline"]),
            _ => sent(),
        };
        let v = overview(&run, &sent_of).unwrap();
        let row = |key: &str| {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == key)
                .unwrap_or_else(|| panic!("no row {key} in {v}"))
                .clone()
        };
        let cells = |x: &serde_json::Value| -> Vec<String> {
            x.as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(row("ref:face")["used_by"], serde_json::json!(["R02"]));
        assert_eq!(
            row("ref:face")["would_use"],
            serde_json::json!(["R01", "C01"])
        );
        assert_eq!(
            row("ref:look")["used_by"],
            serde_json::json!(["R01", "R02"])
        );
        assert_eq!(row("ref:look")["would_use"], serde_json::json!(["C01"]));
        assert_eq!(
            row("character:cat:look_features")["used_by"],
            serde_json::json!([])
        );
        assert_eq!(
            row("character:cat:look_features")["would_use"],
            serde_json::json!(["C01"])
        );
        // The words every pose sends are counted as before.
        assert_eq!(
            row("global")["used_by"],
            serde_json::json!(["R01", "R02", "C01"])
        );
        assert_eq!(row("global")["would_use"], serde_json::json!([]));
        assert_eq!(row("character:cat")["used_by"], serde_json::json!(["C01"]));
        // The count is the composed prompts that hold the text.
        for key in ["ref:face", "ref:look", "ref:outline"] {
            let words = shared_text(&chalk(), &own("baker", "yard", ""), &key.replace(':', "."));
            let start = words.split('{').next().unwrap();
            let holding: Vec<String> = ["R01", "R02", "C01"]
                .into_iter()
                .filter(|c| prompt(&run, c, &sent_of(c)).unwrap().text.contains(start))
                .map(str::to_owned)
                .collect();
            assert_eq!(cells(&row(key)["used_by"]), holding, "{key}");
        }
        // A pose that leaves the face text out for itself neither uses it
        // nor would.
        set_own(
            &run,
            "R01",
            &Own {
                off: Some(vec!["ref.face".into()]),
                ..Own::default()
            },
        )
        .unwrap();
        let v = overview(&run, &sent_of).unwrap();
        let face = v["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == "ref:face")
            .unwrap();
        assert_eq!(face["would_use"], serde_json::json!(["C01"]));
        // The editor's band of the text counts the same poses.
        let r02 = view(&run, "R02", &sent_of).unwrap();
        let band = r02["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["slot"] == "ref.face")
            .unwrap();
        assert_eq!(band["used_by"], 1);
    }

    const DRAWS: &str = "Leave the {thing} out: the game puts it there itself. Keep the green ground where @orig has the {thing}.";

    /// GitHub issue 110: what the game draws itself is said once, in the
    /// theme's `game_draws` words, and a pose sends them by naming its
    /// thing. It is a shared layer like the others: composed after the pose
    /// sentence, counted by the poses that hold it, drafted, saved,
    /// restored, marked on an approved pose made with older words, left out
    /// or worded by one pose, and a worker may name the thing and nothing
    /// more. A theme with no such words composes as before.
    #[test]
    fn the_words_for_what_the_game_draws_go_to_the_poses_that_name_a_thing() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let sent_of = |_: &str| sent();
        let before: Vec<String> = ["R01", "R02", "C01"].map(|c| text(&run, c)).into();
        let theme_file = || fs::read_to_string(run.join("prompts/theme.toml")).unwrap();
        assert!(!theme_file().contains("game_draws"), "{}", theme_file());
        // A thing named in a theme with no words for it sends nothing.
        let named = Own {
            game_draws: Some("tray".into()),
            ..Own::default()
        };
        set_own(&run, "R02", &named).unwrap();
        assert_eq!(text(&run, "R02"), before[1]);
        set_own(
            &run,
            "R02",
            &Own {
                game_draws: Some(String::new()),
                ..Own::default()
            },
        )
        .unwrap();
        assert!(
            !fs::read_to_string(pose::record_path(&run, "R02"))
                .unwrap()
                .contains("game_draws")
        );

        // The words saved, and no pose names a thing: every prompt as it
        // was, and the pose's view lists the part as one it could send.
        save(&run, "game_draws", DRAWS, "person").unwrap();
        assert!(theme_file().contains("game_draws"));
        assert_eq!(read(&run).unwrap().theme.game_draws, DRAWS);
        for (c, was) in ["R01", "R02", "C01"].iter().zip(&before) {
            assert_eq!(&text(&run, c), was, "{c}");
        }
        let v = view(&run, "R02", &sent_of).unwrap();
        let left: Vec<(&str, &str)> = v["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| (x["slot"].as_str().unwrap(), x["why"].as_str().unwrap()))
            .collect();
        assert!(left.contains(&("game_draws", "no thing")), "{left:?}");

        // R02 names its thing: the words with the name in them, after its
        // pose sentence and before the scene's "only".
        set_own(&run, "R02", &named).unwrap();
        let said = "Leave the tray out: the game puts it there itself. Keep the green ground where @orig has the tray.";
        let c = prompt(&run, "R02", &sent()).unwrap();
        let slots: Vec<&str> = c.parts.iter().map(|p| p.slot.as_str()).collect();
        let at = slots.iter().position(|s| *s == "game_draws").unwrap();
        assert_eq!(slots[at - 1], "pose");
        assert_eq!(slots[at + 1], "scene.only");
        assert_eq!(c.parts[at].text, said);
        assert_eq!(c.parts[at].layer, "game_draws");
        assert!(!c.parts[at].own);
        assert_eq!(
            c.text,
            before[1].replace(YARD_ONLY, &format!("{said}\n{YARD_ONLY}"))
        );
        assert_eq!(text(&run, "R01"), before[0]);
        // A theme whose own order was written before the part has it right
        // after the pose sentence all the same, and not after the additions.
        let mut l = read(&run).unwrap();
        l.theme.order = tags(&[
            "global",
            "character",
            "ref.outline",
            "ref.look",
            "pose",
            "scene.proportions",
            "scene.only",
            "extra",
        ]);
        let o = order_of(&l);
        let i = o.iter().position(|s| *s == "game_draws").unwrap();
        assert_eq!((o[i - 1], o[i + 1]), ("pose", "scene.proportions"));
        let i = o.iter().position(|s| *s == "ref.own").unwrap();
        assert_eq!(o[i - 1], "ref.look");

        // Counted by the poses that hold it.
        let p2 = pose::read(&run, "R02").unwrap().layers.unwrap();
        let p1 = pose::read(&run, "R01").unwrap().layers.unwrap();
        assert!(uses(&p2, "game_draws") && holds(&p2, "game_draws", &sent()));
        assert!(!uses(&p1, "game_draws") && !holds(&p1, "game_draws", &sent()));
        let row = |v: &serde_json::Value| -> serde_json::Value {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == "game_draws")
                .cloned()
                .unwrap()
        };
        let o = overview(&run, &sent_of).unwrap();
        assert_eq!(row(&o)["used_by"], serde_json::json!(["R02"]));
        assert_eq!(row(&o)["text"], DRAWS);
        let v = view(&run, "R02", &sent_of).unwrap();
        let part = v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["slot"] == "game_draws")
            .cloned()
            .unwrap();
        assert_eq!(part["key"], "game_draws");
        assert_eq!(part["used_by"], 1);
        assert_eq!(v["game_draws"], "tray");
        // The versions a candidate keeps name the layer by its history's sha.
        let l = read(&run).unwrap();
        let vs = versions(&l, &p2, &sent());
        let kept = vs.iter().find(|x| x.layer == "game_draws").unwrap();
        assert_eq!(
            kept.sha256,
            history(&run, Some("game_draws")).last().unwrap().sha256
        );
        assert!(
            !versions(&l, &p1, &sent())
                .iter()
                .any(|x| x.layer == "game_draws")
        );

        // A draft tried on R02 changes its prompt for that call alone.
        let draft = "The game draws the {thing}: leave green ground in its place.";
        set_draft(&run, "game_draws", Some(draft), Some("R02")).unwrap();
        let tried = prompt_trying(&run, "R02", &sent(), "game_draws")
            .unwrap()
            .text;
        assert!(tried.contains("The game draws the tray: leave green ground in its place."));
        assert!(text(&run, "R02").contains(said));
        assert!(view(&run, "R02", &sent_of).unwrap()["drafts"]["game_draws"].is_object());

        // An approved pose made with the first words is marked when they
        // change, and the older words come back with RESTORE.
        approve_now(&run, d.path(), "R02");
        save(&run, "game_draws", draft, "person").unwrap();
        assert_eq!(
            view(&run, "R02", &sent_of).unwrap()["older"],
            serde_json::json!(["game_draws"])
        );
        assert_eq!(
            row(&overview(&run, &sent_of).unwrap())["older"],
            serde_json::json!(["R02"])
        );
        let h = history(&run, Some("game_draws"));
        assert_eq!(h.len(), 2);
        restore(&run, "game_draws", &h[0].sha256, "person").unwrap();
        assert_eq!(read(&run).unwrap().theme.game_draws, DRAWS);
        assert_eq!(history(&run, Some("game_draws")).len(), 3);
        assert_eq!(
            view(&run, "R02", &sent_of).unwrap()["older"],
            serde_json::json!([])
        );

        // A worker names the thing of an open pose, and the words stay the
        // theme's; an approved pose keeps its own.
        let made = "Some other template. Pose and expression, as in @orig: he stands.";
        let p = worker_call(&run, "R01", &sent(), made, false, None, Some("mug"), true)
            .unwrap()
            .unwrap();
        assert!(p.contains("Leave the mug out"), "{p}");
        assert_eq!(
            pose::read(&run, "R01").unwrap().layers.unwrap().game_draws,
            "mug"
        );
        assert_eq!(read(&run).unwrap().theme.game_draws, DRAWS);
        let p = worker_call(&run, "R02", &sent(), made, false, None, Some("cup"), true)
            .unwrap()
            .unwrap();
        assert!(p.contains("the tray") && !p.contains("cup"), "{p}");

        // One pose leaves the part out, or words it for itself.
        set_own(
            &run,
            "R01",
            &Own {
                off: Some(tags(&["game_draws"])),
                ..Own::default()
            },
        )
        .unwrap();
        assert_eq!(text(&run, "R01"), before[0]);
        set_own(
            &run,
            "R01",
            &Own {
                off: Some(Vec::new()),
                replace: Some(
                    [("game_draws".to_owned(), "No mug in his hand.".to_owned())]
                        .into_iter()
                        .collect(),
                ),
                ..Own::default()
            },
        )
        .unwrap();
        let c = prompt(&run, "R01", &sent()).unwrap();
        let part = c.parts.iter().find(|p| p.slot == "game_draws").unwrap();
        assert!(part.own && part.text == "No mug in his hand.");
        let p1 = pose::read(&run, "R01").unwrap().layers.unwrap();
        assert!(!uses(&p1, "game_draws"));
    }

    /// GitHub issue 110: a pose can send its own picked picture as `@own`,
    /// with the theme's words for it or, where the theme keeps none, gp's.
    /// The part goes where the look's goes and only when the call sends the
    /// picture, with the character's look features in it.
    #[test]
    fn a_pose_that_sends_its_own_picture_says_so_in_the_themes_words_or_gps() {
        let d = tempfile::tempdir().unwrap();
        let run = yard_run(d.path());
        let l = read(&run).unwrap();
        let p = pose::read(&run, "R01").unwrap().layers.unwrap();
        let with_own = tags(&["orig", "outline", "own"]);
        // Not sent: nothing of it, in the prompt or in the pose's view.
        let plain_prompt = compose(&l, &p, &tags(&["orig", "outline"]));
        assert!(!plain_prompt.text.contains("@own"));
        let v = view(&run, "R01", &|_: &str| tags(&["orig", "outline"])).unwrap();
        assert!(!v["left_out"].to_string().contains("ref.own"), "{v}");
        assert!(!v["parts"].to_string().contains("ref.own"), "{v}");
        // Sent: gp's words, with his look features, right where a look's
        // text goes.
        let c = compose(&l, &p, &with_own);
        let slots: Vec<&str> = c.parts.iter().map(|x| x.slot.as_str()).collect();
        let at = slots.iter().position(|s| *s == "ref.own").unwrap();
        assert_eq!(
            (slots[at - 1], slots[at + 1]),
            ("scene.proportions", "pose")
        );
        assert_eq!(
            c.parts[at].text,
            OWN_TEXT.replace(LOOK_FEATURES, "hat, apron and face")
        );
        assert_eq!(c.parts[at].layer, "ref:own");
        assert!(
            c.parts[at]
                .text
                .starts_with("@own is an earlier finished picture of him")
        );
        // The look features are held through the pose's own picture too.
        assert!(holds(&p, "character:baker:look_features", &with_own));
        assert!(!holds(
            &p,
            "character:baker:look_features",
            &tags(&["orig"])
        ));
        assert!(holds(&p, "ref:own", &with_own) && !holds(&p, "ref:own", &sent()));
        assert!(
            versions(&l, &p, &with_own)
                .iter()
                .any(|x| x.layer == "ref:own" && x.sha256 == pose::sha_of(OWN_TEXT))
        );
        // The PROMPTS list has its row once a pose sends its own.
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v["layers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["key"].as_str().unwrap().to_owned())
                .collect()
        };
        assert!(!keys(&overview(&run, &|_: &str| sent()).unwrap()).contains(&"ref:own".to_owned()));
        let sends = |c: &str| {
            if c == "R01" {
                tags(&["orig", "own"])
            } else {
                sent()
            }
        };
        let o = overview(&run, &sends).unwrap();
        let row = o["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == "ref:own")
            .unwrap();
        assert_eq!(row["text"], OWN_TEXT);
        assert_eq!(row["used_by"], serde_json::json!(["R01"]));
        // The theme's own words for it, once saved, with the words before
        // them in the history.
        save(
            &run,
            "ref:own",
            "@own is him, finished: match it.",
            "person",
        )
        .unwrap();
        assert_eq!(history(&run, Some("ref:own")).len(), 2);
        let c = prompt(&run, "R01", &with_own).unwrap();
        assert!(c.text.contains("@own is him, finished: match it."));
        assert!(!c.text.contains("earlier finished picture"));
    }
}
