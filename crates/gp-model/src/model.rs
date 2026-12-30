//! The model core schema, version [`CORE_VERSION`], as Rust types. The JSON
//! Schema in `schema/model-core.json` is generated from them
//! (`gp model schema core`), and docs/model.md describes each part.
//!
//! Units: positions and sizes are pixels, times are frames, speeds are
//! pixels per frame. Positions grow right and down. Every number the
//! simulation reads is a [`Fixed`].

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::fixed::Fixed;
use crate::platformer;
use crate::topdown;

/// The model core schema's version, `major.minor`. It bumps only for a
/// breaking change, once per release; an optional part added since is a
/// named feature ([`crate::features`]), not a bump. A model names the
/// version it was written for in `model.schema` (a patch there, as in
/// "0.4.23", is from before features and is read as "0.4").
pub const CORE_VERSION: &str = "0.4";

/// A whole game model: one `model.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Game Printer model core schema 0.4")]
pub struct Model {
    /// What the model is and which schema versions it uses.
    pub model: Header,
    /// Named actions and the buttons that trigger them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Input>,
    /// Asset slots by name: what each holds, its role, and where it's filled from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, AssetSlot>,
    /// Entity types by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entities: BTreeMap<String, Entity>,
    /// Levels by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub levels: BTreeMap<String, Level>,
    /// Cameras by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cameras: BTreeMap<String, Camera>,
    /// The game's state machines by name, such as playing, dying and won.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Machine>,
    /// Numbers the game keeps across levels, such as deaths or score.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, Counter>,
    /// Feature `cost.frame`: the CPU cycles the original spends on a
    /// frame's work, as terms over the model's state, for a game that steps
    /// its random generator in the time the frame's work leaves
    /// (docs/cycles.md, "The cost model").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// Feature `stages`: the original game's stages in the order it plays
    /// them, for a model that holds fewer levels than the game has stages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stages: Option<Stages>,
    /// Feature `scene`: scripted scenes by name, each a list of steps a
    /// script plays rather than the player (crate::scene,
    /// docs/scripted-scenes.md).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scenes: BTreeMap<String, crate::scene::Scene>,
    /// Feature `timer.list`: lists of scene calls put off by a delay, by
    /// name ([`crate::work`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timers: BTreeMap<String, crate::work::TimerList>,
    /// Feature `sound.requests`: what the game asks its sound board for
    /// ([`crate::work`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_requests: Option<crate::work::SoundRequests>,
    /// How the game is shown: the screen, the HUD and palette changes over
    /// time. Presentation only: the simulation never reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present: Option<Present>,
    /// Where each fact comes from, by model path. An entry covers the part
    /// it names and everything under it, unless a more specific entry
    /// covers that.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub evidence: BTreeMap<String, Evidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// The core schema version the model is written for, such as "0.4.1".
    pub schema: String,
    /// A short name: letters, digits and `_`.
    pub name: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The source ID the model was made from, as in sources/*.toml or an
    /// asset map, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub view: View,
    /// Frames per second as presented: "60", or a ratio such as
    /// "39375000/655171" (the NTSC NES). The simulation counts frames and
    /// never reads it.
    pub frame_rate: Ratio,
    /// The genre extensions the model uses, with their versions.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, String>,
    /// The optional features the model uses, by name, such as
    /// `launcher` or `contact.touch_edges` ([`crate::features`]). A reader
    /// refuses a model listing one it doesn't know. Without the list the
    /// features are derived from the fields the model sets; with it, each
    /// one used must be listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// The order the systems run in each frame: every system of the core
    /// and of each declared extension, once each ([`CORE_SYSTEMS`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    /// Feature `frame.order`: the order the `scenes` and `rules` systems
    /// take their scenes and machines in ([`crate::work::FrameOrder`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_order: Option<crate::work::FrameOrder>,
    /// The level the game starts in. Needed when there's more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_level: Option<String>,
    /// Events of the model's own, which `ext` hooks fire and transitions
    /// and counter changes name, such as `ladder.grabbed`. One fired with
    /// an entity concerns only that instance's machine; one fired without
    /// concerns every instance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
    /// The profile the model was built in (core 0.4.5), such as "normal":
    /// set only by applying one from the template's `profiles.toml`
    /// ([`crate::profile`]), never in a `model.toml`. Absent, the model is
    /// its base profile, "retro". Runtimes put it in the state hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

/// The core's systems, which `model.systems` puts in order with the
/// extensions' systems. Each runs once a frame, in that order:
///
/// - `rules`: the game's state machines count time and take `after`
///   transitions.
/// - `entity_states`: the same for each entity's own state machine.
/// - `counters`: counters with an `every` change count time and change.
/// - `spawn`: entities whose spawn comes within the level's `spawn_ahead`
///   of the view appear, and those `despawn_behind` it go.
/// - `exits`: the player takes an exit it's in the `take` box of.
/// - `camera`: cameras follow.
///
/// Transitions on events and counter changes on events don't wait for
/// their system: they happen when the event fires, so the systems after it
/// in the same frame see the new state. Freezing is the exception: whether
/// the world is frozen is settled at the start of each frame, so entering a
/// `freeze` state stops the world from the next frame, and leaving one
/// starts it again from the next frame.
pub const CORE_SYSTEMS: &[&str] = &[
    "rules",
    "entity_states",
    "counters",
    "spawn",
    "exits",
    "camera",
];

/// How the world is seen. Isometric arrives with its projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// A side view: down is the direction gravity pulls.
    Side,
    TopDown,
}

/// A positive ratio of whole numbers, written "N" or "N/D".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    pub num: u64,
    pub den: u64,
}

impl Ratio {
    pub fn parse(text: &str) -> Result<Self, String> {
        let (n, d) = text.split_once('/').unwrap_or((text, "1"));
        let num = |s: &str| -> Result<u64, String> {
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("`{text}` isn't \"N\" or \"N/D\""));
            }
            s.parse().map_err(|_| format!("`{text}` is out of range"))
        };
        let r = Ratio {
            num: num(n)?,
            den: num(d)?,
        };
        if r.num == 0 || r.den == 0 {
            return Err(format!("`{text}` must be above zero"));
        }
        // In lowest terms, so "120/2" and "60" are the same text.
        let (mut a, mut b) = (r.num, r.den);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Ok(Ratio {
            num: r.num / a,
            den: r.den / a,
        })
    }

    /// As a frame rate, in frames a second times 1000, rounded to the
    /// nearest: 60099 for the NES's 39375000/655171, 30000 for a 30 Hz
    /// board. The tools turn seconds into a game's frames with it.
    pub fn milli(&self) -> u64 {
        ((self.num as u128 * 1000 + self.den as u128 / 2) / self.den.max(1) as u128) as u64
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

impl Serialize for Ratio {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Ratio {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ratio::parse(&s).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Ratio {
    fn schema_name() -> Cow<'static, str> {
        "Ratio".into()
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A positive ratio of whole numbers: \"N\" or \"N/D\".",
            "type": "string",
            "pattern": "^[0-9]+(/[0-9]+)?$"
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub device: Device,
    /// Action names to buttons. Extensions read actions by name. A game
    /// played with the axes or the pointer alone may have none.
    #[serde(default)]
    pub actions: BTreeMap<String, Button>,
    /// Feature `input.keep_direction`: the pad's directions are latched as
    /// a game filters them. A direction that acted on the frame before and
    /// is still held stays the only one, and newly held ones wait until it
    /// is let go; with none of them held, every direction held acts.
    /// One single-screen game's pad routine ($F549) keeps the old
    /// directions that are still held, so Up added while walking left doesn't climb until Left
    /// is let go.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_direction: bool,
    /// Feature `input.turn`: in a game whose players take turns, the
    /// player whose turn it is plays from their own controller. While the
    /// counter is k, these actions read controller k + 1; every other
    /// action reads controller 1. One single-screen game's player routine
    /// reads the pad at $15 + 2 times the player in $52 ($D175), so player 2 plays
    /// from controller 2, while Start and Select are read from controller
    /// 1 only ($CF42, $CE8B).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
    /// Feature `input.four_way`: the stick is filtered to four ways, as a
    /// cabinet's restrictor plate or an emulator's four-way filter does.
    /// Opposite directions held together cancel; a diagonal keeps the
    /// direction that just changed (with right held, up added moves up),
    /// and a diagonal reached from rest or from the other diagonal keeps
    /// its left or right. The filter runs on the pad as it comes in,
    /// before `keep_direction` and `from_counter`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub four_way: bool,
    /// Feature `input.from_counter`: input actions the game takes from a
    /// counter's bits in place of the pad while the counter tests hold, as
    /// an attract mode's demo plays from a list of recorded presses. The
    /// first entry whose tests hold gives its actions' bits; the pad's
    /// other actions pass as they are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_counter: Vec<FromCounter>,
    /// Feature `input.axes`: the analog axes the game's code reads
    /// (`ExtCx::axis`), each with what it does. A page samples and shows
    /// only these, and a run that holds another is refused.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub axes: BTreeMap<AnalogAxis, AxisUse>,
    /// Feature `input.pointer`: the game's code reads a mouse or a finger
    /// (`ExtCx::pointer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<PointerUse>,
    /// Feature `input.hints`: what an action does, by its name, in a few
    /// words the page's legend and How to play show beside its keys
    /// ("the left lane").
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hints: BTreeMap<String, String>,
    /// Feature `input.touch`: the buttons a page draws on a touch screen
    /// for the game, each pressing one of its actions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touch: Option<TouchUse>,
}

/// Feature `input.touch`: the on-screen buttons of a game, as a page that
/// plays it lays them out on a touch screen. Each is at least 64 by 72 CSS
/// pixels, inside the screen's safe area, and each finger is a press of
/// its own, so several are held at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TouchUse {
    /// Where the buttons are.
    pub layout: TouchLayout,
    /// The action each button presses, in the layout's order: one to
    /// five of `input.actions`, none twice.
    pub buttons: Vec<String>,
    /// What is written on each button, in the same order: a few letters
    /// each (eight at most). Without it the buttons are bare.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}

/// Feature `input.touch`: where a game's on-screen buttons are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TouchLayout {
    /// One row along the bottom edge, left to right, as wide as the
    /// screen.
    Row,
}

/// Feature `input.axes`: an analog axis of controller 1. A stick's axis is
/// -127 to 127, right and down positive; a trigger's is 0 to 127.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AnalogAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

impl AnalogAxis {
    /// Every axis, in the order an input frame holds them
    /// (`gp_runtime::AXES`).
    pub const ALL: [AnalogAxis; 6] = [
        Self::LeftX,
        Self::LeftY,
        Self::RightX,
        Self::RightY,
        Self::LeftTrigger,
        Self::RightTrigger,
    ];

    /// Its name in the model.
    pub fn name(self) -> &'static str {
        match self {
            Self::LeftX => "left_x",
            Self::LeftY => "left_y",
            Self::RightX => "right_x",
            Self::RightY => "right_y",
            Self::LeftTrigger => "left_trigger",
            Self::RightTrigger => "right_trigger",
        }
    }
}

/// Feature `input.axes`: what the game does with an axis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AxisUse {
    /// What it does, in a few words after the control's name on the page
    /// ("rolls the ball"). Two axes of one stick with the same words are
    /// shown once.
    pub hint: String,
}

/// Feature `input.pointer`: what the game does with a mouse or a finger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointerUse {
    /// What a press does, in a few words after "a click or a tap" on the
    /// page ("sends the ball there").
    pub hint: String,
    /// What to do in its place with a pad, in a few words after "with a
    /// pad" ("aim with the right stick"). Without it the page says the
    /// game needs a mouse or a finger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// What its place is measured in.
    #[serde(default, rename = "in", skip_serializing_if = "PointerPlane::is_level")]
    pub plane: PointerPlane,
}

/// Feature `input.pointer`: what a pointer's place is measured in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PointerPlane {
    /// The level's pixels, through the view: the place in the world under
    /// the pointer.
    #[default]
    Level,
    /// The screen's pixels, from the picture's top left corner.
    Screen,
}

impl PointerPlane {
    fn is_level(&self) -> bool {
        *self == Self::Level
    }
}

/// Feature `input.from_counter`: one source of presses that stand in for
/// the pad's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FromCounter {
    /// The counter whose bits are the presses.
    pub counter: String,
    /// Each action it gives, by name, and the bit mask of the counter that
    /// holds it: the action is held while any of those bits is set.
    pub actions: BTreeMap<String, u32>,
    /// Counter tests that must all hold for the counter to stand in for
    /// the pad (an attract mode's flag). None: always.
    #[serde(default, rename = "if", skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<Guard>,
}

/// Feature `stages`: the original's stages in order, each played by the
/// level of its name or, for a stage the model doesn't hold yet, by a
/// stand-in level. A counter the model's rules step as the game does says
/// which stage is being played; `next-level` and `restart-level` start the
/// level that plays it. One single-screen game plays three stages and
/// then the first again a loop harder ($D096-$D0AE); a model with the
/// first stage only plays it in each slot, while the stage counter, the loops and what they
/// change (the bonus, the difficulty, the level number) go on as the
/// game's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The stages in the order the game plays them: each a level's name,
    /// or the name of a stage the model has no level for yet.
    pub order: Vec<String>,
    /// The level that plays a stage of `order` the model has no level for.
    pub stand_in: String,
    /// The counter holding the index in `order` of the stage being
    /// played, 0 the first. The model's rules step it, as the game steps
    /// its own stage number.
    pub counter: String,
    /// Feature `stages.skip`: stages of `order` the game passes over.
    /// When the rules step the counter onto one, it steps on again the
    /// same way (past the end with its wrap), so no level plays it.
    /// One game's first release has no second stage and steps its stage
    /// number $53 from 1 to 3; a later edition's model, which has that
    /// stage, loaded with the first release's ROM skips the stage's place
    /// rather than playing a stand-in in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

/// Feature `input.turn`: which controller each turn plays from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// The counter that says whose turn it is: 0 the first player.
    pub counter: String,
    /// The actions that read the turn's controller.
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Device {
    /// The standard NES controller.
    NesPad,
    /// An arcade cabinet's controls for one player: the coin slot, the
    /// one-player start button, a joystick and one button. The runtime
    /// protocol's bits are coin, start1, right, left, down, up and
    /// button1 from bit 0 (gp-arcade's order, MAME's oracle log's).
    Arcade,
    /// Four lane buttons, two for each hand, beside A, B, Select and
    /// Start: `lane1` to `lane4`, left to right. They take the bits of
    /// the pad's left, down, up and right, so a recording is a pad's, and
    /// an input log's `left`, `down`, `up` and `right` are the lanes in
    /// order. A page's keys are D, F, J and K (or the arrows left, down,
    /// up and right), a controller's the d-pad's left and up and the top
    /// and the right face buttons (docs/controls.md).
    #[serde(rename = "lanes-4")]
    Lanes4,
}

impl Device {
    /// The buttons the device has, in the order of their runtime bits.
    pub fn buttons(self) -> &'static [Button] {
        match self {
            Self::NesPad => &[
                Button::A,
                Button::B,
                Button::Select,
                Button::Start,
                Button::Up,
                Button::Down,
                Button::Left,
                Button::Right,
            ],
            Self::Arcade => &[
                Button::Coin,
                Button::Start1,
                Button::Right,
                Button::Left,
                Button::Down,
                Button::Up,
                Button::Button1,
            ],
            Self::Lanes4 => &[
                Button::A,
                Button::B,
                Button::Select,
                Button::Start,
                Button::Lane3,
                Button::Lane2,
                Button::Lane1,
                Button::Lane4,
            ],
        }
    }

    /// The bit a button is in the runtime protocol's `buttons`, or none
    /// when the device hasn't that button.
    pub fn bit(self, b: Button) -> Option<u8> {
        self.buttons().iter().position(|&x| x == b).map(|i| 1 << i)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    A,
    B,
    Select,
    Start,
    Up,
    Down,
    Left,
    Right,
    /// An arcade coin slot.
    Coin,
    /// An arcade one-player start button.
    Start1,
    /// An arcade player's first button (an arcade game's one action button).
    Button1,
    /// The `lanes-4` device's lane buttons, left to right.
    Lane1,
    Lane2,
    Lane3,
    Lane4,
}

/// A named place for an asset. The model refers to assets only by slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetSlot {
    pub kind: AssetKind,
    /// What the asset is for (docs/model.md lists the roles).
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The lifting recipe that fills the slot: an asset of an asset map
    /// (assets/<source>.toml). A commercial-game template ships the slot
    /// empty with only this recipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<AssetSource>,
    /// A role for each item in the asset, in order (each metatile of a
    /// tileset, each palette of a palettes slot), for themes and the
    /// readability check. Required for metatiles and palettes slots from
    /// core 0.3.1 on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_roles: Vec<String>,
    /// For a `spawn-objects` slot: the entity type each object kind number
    /// places, by entity name. An object whose number isn't listed places
    /// nothing in the model.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entities: BTreeMap<String, Vec<u32>>,
    /// For a `songs` or `sound-effects` slot: the capture that fills it,
    /// a recording's frames read by `gp sound capture`. Like `from`, a
    /// recipe: the songs are game content and stay outside the repo.
    /// Since core 0.4.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<SoundCapture>,
    /// For a `screen-text` slot: the `tiles` slot its layouts are drawn
    /// with where a screen shows them (`present.screens`), in place of
    /// the level's (feature `assets.screen_tiles`): a screen the game
    /// draws with another pattern table or CHR bank. One game's later
    /// edition draws its title with CHR bank 1 (the hook at $C8F3).
    /// For a `level-objects` slot filled from update strings: the `tiles`
    /// slot a level drawn from it uses, in place of the level's (feature
    /// `assets.layout_tiles`); that edition draws a stage with CHR bank 1
    /// ($CB5D -> $838A). Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiles: Option<String>,
}

/// Where a sound slot's songs are captured from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundCapture {
    /// The recording's ID (or a unique prefix of it).
    pub recording: String,
    /// Its frames, as `gp sound capture --frames` takes them (`A..B`).
    pub frames: String,
    /// The capture's name, which its files are kept under.
    pub name: String,
}

/// One entry of an asset that holds a list per entry, such as one area's
/// objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntryRef {
    /// The slot.
    pub slot: String,
    /// The entry's `name` in the asset map.
    pub entry: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AssetKind {
    /// 8x8 tiles (the asset map format `chr-2bpp`).
    Tiles,
    /// Palettes (`palette`).
    Palettes,
    /// Metatiles with their properties (`metatiles`).
    Metatiles,
    /// A grid of metatile numbers (`level-grid`).
    LevelGrid,
    /// Rows of numbers (`table`).
    Table,
    /// Lists of objects that build a level's tiles, one list per entry
    /// (the asset map's area, level and screen object formats).
    LevelObjects,
    /// Lists of objects that place entities in a level, one list per entry
    /// (the asset map's enemy object and spawn formats).
    SpawnObjects,
    /// Rows of bytes, such as a game's sprite frames (`byte-rows`).
    Rows,
    /// A text encoding: which tile stands for each character, read from
    /// the `charset` of a text asset (`ppu-strings`). Presentation only.
    Font,
    /// Tiles written to places on the screen, as a console's update
    /// strings write them (`ppu-strings`): a status bar's fixed text.
    /// Presentation only.
    ScreenText,
    /// Sprite frames as layouts of tiles, each tile with its own place in
    /// pixels, flips, palette and tiles slot, with the sprite palettes
    /// each level showed (`sprite-set`, written by `gp sprites capture`
    /// from a game's sprite tables and recordings; docs/formats/sprite-set.md).
    /// Presentation only. Since core 0.4.2.
    SpriteSet,
    /// Songs as notes per channel, with their patterns, instruments and
    /// tempo in frames (`gp-songs`, written by `gp sound capture` from a
    /// recording's APU register log; docs/formats/songs.md). Presentation only. Since
    /// core 0.4.3.
    Songs,
    /// Sound effects in the same form, each tied to the model event it
    /// marks. Presentation only. Since core 0.4.3.
    SoundEffects,
    /// An arcade board's background tiles, as its graphics chips hold
    /// them (`mcr-tiles`, lifted from the player's romset): what a level's
    /// `present.board.screen` is drawn with. Presentation only. Feature
    /// `asset.board` (docs/formats/board-art.md).
    BoardTiles,
    /// An arcade board's sprites (`mcr-sprites`): what an entity's
    /// `board_sprite` is drawn with. Presentation only. Feature
    /// `asset.board`.
    BoardSprites,
    /// A whole screen of the board's background tile layer, each cell its
    /// tile, flips, colour bank and priority as the board's video RAM
    /// holds them (`mcr-screen`, a table of the program lifted from the
    /// player's romset): a level's stage. Presentation only. Feature
    /// `asset.board`.
    BoardScreen,
    /// The board's 64 colours as its palette RAM holds them (`mcr-palette`,
    /// a table of the program lifted from the player's romset).
    /// Presentation only. Feature `asset.board`.
    BoardPalette,
    /// Background tiles of the board that draw text, with the tile for
    /// each character (`mcr-font`, its `charset` counted from the asset's
    /// first tile): the letters a theme or a new game draws text with on
    /// the board, as an NES model's `font` slot. Presentation only.
    /// Feature `asset.board`.
    BoardFont,
}

impl AssetKind {
    /// The asset map formats that lift into this kind of slot. Each object
    /// list format has a builder in the runtimes (docs/model.md, "Asset
    /// slots"); a runtime refuses a format it has no builder for.
    pub fn map_formats(self) -> &'static [&'static str] {
        match self {
            Self::Tiles => &["chr-2bpp"],
            Self::Palettes => &["palette"],
            Self::Metatiles => &["metatiles"],
            Self::LevelGrid => &["level-grid"],
            Self::Table => &["table"],
            Self::LevelObjects => &[
                "nes-area-objects-v1",
                "nes-area-objects-v2",
                "nes-screens-v1",
                "ppu-strings",
            ],
            Self::SpawnObjects => &[
                "nes-spawn-objects-v1",
                "nes-spawn-objects-v2",
                "nes-spawn-objects-v3",
            ],
            Self::Rows => &["byte-rows"],
            // A font is a charset: a string asset's, or a tile asset's own.
            Self::Font => &["ppu-strings", "chr-2bpp"],
            Self::ScreenText => &["ppu-strings"],
            Self::SpriteSet => &["sprite-set"],
            Self::Songs | Self::SoundEffects => &["gp-songs", "nes-music-v1"],
            Self::BoardTiles => &["mcr-tiles"],
            Self::BoardSprites => &["mcr-sprites"],
            Self::BoardScreen => &["mcr-screen"],
            Self::BoardPalette => &["mcr-palette"],
            Self::BoardFont => &["mcr-font"],
        }
    }

    /// Whether an asset map format lifts into this kind of slot.
    pub fn takes(self, format: &str) -> bool {
        self.map_formats().contains(&format)
    }

    /// The first of [`AssetKind::map_formats`], for messages.
    pub fn map_format(self) -> &'static str {
        self.map_formats()[0]
    }

    /// The kind's name as a slot's `kind` writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tiles => "tiles",
            Self::Palettes => "palettes",
            Self::Metatiles => "metatiles",
            Self::LevelGrid => "level-grid",
            Self::Table => "table",
            Self::LevelObjects => "level-objects",
            Self::SpawnObjects => "spawn-objects",
            Self::Rows => "rows",
            Self::Font => "font",
            Self::ScreenText => "screen-text",
            Self::SpriteSet => "sprite-set",
            Self::Songs => "songs",
            Self::SoundEffects => "sound-effects",
            Self::BoardTiles => "board-tiles",
            Self::BoardSprites => "board-sprites",
            Self::BoardScreen => "board-screen",
            Self::BoardPalette => "board-palette",
            Self::BoardFont => "board-font",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetSource {
    /// The asset map's `source`.
    pub source: String,
    /// The asset's `name` in the map.
    pub asset: String,
}

/// An entity type: core fields plus components from extensions.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub core: EntityCore,
    pub platformer: platformer::EntityComponents,
    pub topdown: topdown::EntityComponents,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityCore {
    /// What the entity is for (docs/model.md lists the roles).
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Width and height.
    pub size: [Fixed; 2],
    /// The box that touches other entities and tiles, from the entity's
    /// position (its top left corner).
    pub hitbox: Rect,
    /// Stops against solid tiles and stands on them.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tile_collision: bool,
    /// The box that touches tiles, when it isn't `hitbox`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_hitbox: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<Sprite>,
    /// Feature `sprite.board`: on an arcade board, the body is one of the
    /// board's own sprites, its picture and flags read as the board reads
    /// a sprite RAM entry, drawn by the board's sprite layer where the
    /// board draws an entry whose bytes are the body's position
    /// (docs/formats/board-art.md). Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_sprite: Option<BoardSprite>,
    /// The entity's own state machine (small and big, walking and in its
    /// shell). Each instance runs its own copy. A state's `set` changes
    /// the entity's fields while in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Machine>,
    /// A hand-written behavior behind the `ext` boundary, by name, for what
    /// the components can't say. It runs in the system of the entity's
    /// role: `platformer.player` for the player, `platformer.enemies` for
    /// the rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
    /// The numbers the `ext` hook reads, by name: speeds, timers, offsets.
    /// Each is a fact with evidence, like any other, and a state's `set`
    /// can change them. Only an entity with `ext` has them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ext_params: BTreeMap<String, Fixed>,
    /// Feature `entity.plays`: the pose sequences the `ext` hook starts on
    /// this entity by name (`ExtCx::play`), and the word of the body that
    /// keeps the one started. Only an entity with `ext` has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<Plays>,
    /// The tables the `ext` hook reads, by name: each a column of one of
    /// the model's `table` asset slots, as `<slot>.<column>`, so indexed
    /// data the hook needs is lifted from the original like any asset.
    /// Only an entity with `ext` has them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ext_tables: BTreeMap<String, String>,
    /// Feature `entity.ext_rows`: more tables the `ext` hook reads, by
    /// name, each a `rows` asset slot whose rows' numbers, in order, are
    /// one table, for a hook that reads by address a span the model lifts
    /// as rows. Only an entity with `ext` has them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ext_rows: BTreeMap<String, String>,
    /// Takes none of a level's `spawn_slots`: a scrolling game's hammers
    /// and a firebar's fireballs, which the game keeps outside its enemy
    /// slots. Since core 0.4.10.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_slot: bool,
    /// Feature `entity.hook_through_stops`: its `ext` hook still runs on a
    /// frame a state's `stops` lists the system it runs in (not under a
    /// `freeze`). One game's oil drum hook keeps the game's frame timers,
    /// which count on through a death while the fires stand still.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hook_through_stops: bool,
    /// Feature `entity.hook_frame_start`: its `ext` hook's `frame_start`
    /// runs at the start of every frame, before the first system, frozen
    /// or not, as a game's NMI runs its sound driver before anything else.
    /// One single-screen game's sound driver steps there.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hook_frame_start: bool,
    /// Feature `entity.hook_first`: its `ext` hook runs at the start of the
    /// `platformer.player` system, before the player moves, rather than in
    /// `platformer.enemies` after it: a game routine that sets what the
    /// player's routine reads. One game's attract demo ($EBDA) puts the
    /// script's direction in $56 just before the player's routine reads it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hook_first: bool,
    /// Feature `entity.hook_last`: its `ext` hook runs once at the end of
    /// every frame, after every system, frozen, stopped or a level start
    /// alike, and not in `platformer.enemies`: a game's idle loop, which
    /// runs after the frame's work whatever it was. One game's ($C7E1)
    /// steps its random register once a pass while it waits for the NMI.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hook_last: bool,
    /// More of a level's `spawn_slots` it takes besides its own, numbered
    /// slots included: a scrolling game's long firebar, for which
    /// DuplicateEnemyObj takes the next free enemy slot.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub extra_slots: u32,
    /// Its own `despawn_behind`, in place of the level's: a scrolling
    /// game's pipe plants and hammer throwers go sooner than the rest
    /// (OffscreenBoundsCheck). Since core 0.4.10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_behind: Option<Fixed>,
    /// `[from, behind]`: while the view's left edge is `from` or more into
    /// its 256-pixel page, `behind` stands in for `despawn_behind`. A
    /// scrolling game's OffscreenBoundsCheck adds 57 to the edge's low byte and
    /// the carry out of that takes a whole page off the limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_behind_wrap: Option<[u32; 2]>,
    /// Its own `despawn_ahead`, in place of the level's: a scrolling game's
    /// cannon shell flies off to the right and goes past the same line
    /// (OffscreenBoundsCheck), where a level's would also take what a start
    /// or a layout leaves out there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_ahead: Option<Fixed>,
    /// Feature `bodies.slot_order`: its bodies are taken in the order of a
    /// slot number one of their fields holds ([`crate::objects`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_order: Option<crate::objects::SlotOrder>,
    /// Feature `move.byte_wrap`: it moves across by an 8.8 speed, its x a
    /// byte that wraps ([`crate::objects`]). A state's `set` can change it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_move: Option<crate::objects::ByteMove>,
}

impl Entity {
    /// The entity as it is in one of its own states: its fields with that
    /// state's `set` merged in.
    pub fn in_state(&self, state: &str) -> Result<Entity, String> {
        let s = self
            .core
            .machine
            .as_ref()
            .and_then(|m| m.states.get(state))
            .ok_or_else(|| format!("no state named `{state}`"))?;
        if s.set.is_empty() {
            return Ok(self.clone());
        }
        let mut t = toml::Table::try_from(self).map_err(|e| e.to_string())?;
        merge_into(&mut t, &s.set);
        toml::Value::Table(t).try_into::<Entity>().map_err(|e| {
            format!(
                "with `set` merged in, the entity doesn't parse: {}",
                e.message()
            )
        })
    }

    /// Rewrites each state's `set` values in canonical form, as the
    /// entity's own fields are written. A state whose `set` doesn't fit is
    /// left for validation to report.
    pub(crate) fn canonicalize_sets(&mut self) {
        let Some(m) = &self.core.machine else { return };
        let mut canonical = Vec::new();
        for (name, state) in &m.states {
            let Ok(e) = self.in_state(name) else { continue };
            let Ok(t) = toml::Table::try_from(&e) else {
                continue;
            };
            canonical.push((name.clone(), restrict(&state.set, &t)));
        }
        let m = self.core.machine.as_mut().expect("checked above");
        for (name, set) in canonical {
            m.states.get_mut(&name).expect("a state").set = set;
        }
    }
}

/// Merges `set` into `t`: a table into a table key by key, anything else
/// replacing.
fn merge_into(t: &mut toml::Table, set: &BTreeMap<String, toml::Value>) {
    for (k, v) in set {
        match (t.get_mut(k), v) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(sub)) => {
                let sub: BTreeMap<String, toml::Value> =
                    sub.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                merge_into(inner, &sub);
            }
            _ => {
                t.insert(k.clone(), v.clone());
            }
        }
    }
}

/// The keys of `set`, with their values taken from `from`.
fn restrict(
    set: &BTreeMap<String, toml::Value>,
    from: &toml::Table,
) -> BTreeMap<String, toml::Value> {
    let mut out = BTreeMap::new();
    for (k, v) in set {
        let canon = match (v, from.get(k)) {
            (toml::Value::Table(sub), Some(toml::Value::Table(f))) => {
                let sub: BTreeMap<String, toml::Value> =
                    sub.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                toml::Value::Table(restrict(&sub, f).into_iter().collect())
            }
            (_, Some(f)) => f.clone(),
            (v, None) => v.clone(),
        };
        out.insert(k.clone(), canon);
    }
    out
}

/// Fields of [`EntityCore`], so an entity's other keys can go to the
/// extensions. A test checks the list against the type.
pub const ENTITY_CORE_FIELDS: &[&str] = &[
    "role",
    "description",
    "size",
    "hitbox",
    "tile_collision",
    "tile_hitbox",
    "sprite",
    "board_sprite",
    "machine",
    "ext",
    "ext_params",
    "plays",
    "ext_tables",
    "ext_rows",
    "no_slot",
    "hook_through_stops",
    "hook_frame_start",
    "hook_first",
    "hook_last",
    "extra_slots",
    "despawn_behind",
    "despawn_behind_wrap",
    "despawn_ahead",
    "slot_order",
    "byte_move",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: Fixed,
    pub y: Fixed,
    pub w: Fixed,
    pub h: Fixed,
}

/// A sprite's second picture (`copy`), in pixels. Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpriteCopy {
    /// How far below the first it is.
    pub below: u32,
    /// Its height wraps at this y.
    pub wrap: u32,
    /// Neither picture shows with its top above this y.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub above: u32,
}

/// How an entity is drawn. Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sprite {
    /// A slot of kind `tiles`.
    pub slot: String,
    /// Tile numbers, row by row. Give these or `frame`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<u32>,
    /// The tile numbers from a lifted table instead: a row of a `rows`
    /// slot, such as one of the game's sprite frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<RowRef>,
    /// Tiles per row.
    pub width: u32,
    /// Which palette of the game's palettes the tiles use.
    pub palette: u32,
    /// Mirrored left to right while the entity faces left.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_when_facing_left: bool,
    /// Since core 0.4.20: a second picture below the first (a scrolling game's
    /// DrawSmallPlatform draws a small lift twice).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<SpriteCopy>,
    /// Each tile's own flips and palette, in the order of the tiles: the
    /// sprite as a layout of tiles, as a console's sprite attribute bytes
    /// give it. A game that saves tiles by mirroring half a sprite says so
    /// here. Without it every tile is drawn as it is, in `palette`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
    /// Colors of its own for `palette`: one palette of a `palettes` slot,
    /// such as a power-up's colors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<PaletteRef>,
    /// Animation: the first clip whose `when` holds is drawn; when none
    /// does, the frame above is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// Hidden on every other run of `every` frames while `when` holds,
    /// whatever it shows otherwise: a hurt entity's blink. Counted by the
    /// game's frames. Since core 0.4.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink: Option<Blink>,
    /// The picture's top left in pixels from the entity's position, in
    /// place of standing it on the entity's bottom edge; mirrored about
    /// the middle of the hitbox when it faces left, as a sprite-set frame
    /// is. A console that shows a sprite a line below where its table puts
    /// it (the NES) is drawn at `[0, 1]`. Since core 0.4.18.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[i32; 2]>,
    /// Drawn behind the level's picture: its pixels show only where the
    /// level draws its backdrop, as the NES's sprite priority bit does. A
    /// plant in a pipe. A state's `set` can turn it on and off. Since core
    /// 0.4.18.
    #[serde(default, skip_serializing_if = "is_false")]
    pub behind: bool,
    /// Drawn behind the level's picture, as `behind`, on the frames this
    /// holds: a game that sets a sprite's priority bit by where the object
    /// is or what it is doing, as one single-screen game gives a barrel rolling on
    /// the bottom girder left of x $30 attribute $23, behind the oil drum
    /// ($DFC3). Presentation only. Feature `sprite.behind_when`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind_when: Option<When>,
    /// A part of the picture held where the body is while the rest is
    /// drawn moved by two counters' values: a game that moves one of an
    /// object's hardware sprites and leaves the others where its last
    /// draw put them for a frame, as one game moves only the player's first
    /// sprite on the frame they walk off a girder's end with the hammer
    /// ($D70A/$D710, $D72B) and draws none of the others. Presentation
    /// only. Feature `sprite.split`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
    /// Drawn as the picture the body it replaced showed last: a body a
    /// defeat leaves (`health.defeat.becomes`) looks like the enemy it
    /// was, turned over with `flip_y`, as a scrolling game's defeated
    /// enemies fall upside down. A body with nothing to copy (one a start
    /// carried in) draws the sprite's own frame. Since core 0.4.21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced: Option<Replaced>,
    /// Drawn over every body without it, whatever their order: a console
    /// draws its first sprites over the rest, and a scrolling game puts
    /// the player's first (Player_SprDataOffset, DefaultSprOffsets' $04).
    /// Since core 0.4.21.
    #[serde(default, skip_serializing_if = "is_false")]
    pub front: bool,
    /// Tiles the game writes into the background's name table rather
    /// than sprites, drawn as a body: one game's large ape is background
    /// tiles, its poses rewritten in place. The screen measure counts its pixels as
    /// the background's, and the sprite limit doesn't count it. Feature
    /// `sprite.name_table`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub name_table: bool,
    /// Mirrored where it is, as a console flips a sprite by its attribute
    /// bits: a facing or clip flip leaves the picture's left edge at
    /// `offset` instead of turning it about the middle of the hitbox.
    /// One game draws its player facing left at the same $0203 as facing
    /// right. Feature `sprite.flip_in_place`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_in_place: bool,
    /// The picture a body that replaces this one draws, when its sprite
    /// has `replaced`, in place of this one's last picture turned over: a
    /// game that draws a defeated enemy with a frame of its own, as a
    /// scrolling game's shelled enemies fall as an upside-down shell
    /// (CheckUpsideDownShell). Its slot, frame, width, palette, cells and
    /// offset are read. Since core 0.4.21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<serde_json::Value>")]
    pub leaves: Option<Box<Sprite>>,
}

/// Feature `sprite.board`: a body drawn as one of an arcade board's
/// sprites. The board draws a sprite from four bytes of its sprite RAM (y,
/// flags, picture, x); the body's position stands for y and x, and this
/// says where the other two come from: the body's words, which a state
/// mapping loads from the game's object slots (the program copies those
/// bytes to sprite RAM), or numbers the model fixes. Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardSprite {
    /// A slot of kind `board-sprites`.
    pub slot: String,
    /// The picture byte (byte 2 of the entry): the sprite's number, its
    /// ninth bit in the flags. A byte source: a word's byte or a number,
    /// and (feature `sprite.board.values`) a row of a slot, the code, a
    /// counter or another body's word.
    pub picture: BoardSource,
    /// The flags byte (byte 1 of the entry), as the board reads it: bit 3
    /// the picture's ninth bit, bits 0 and 1 the colour bank inverted,
    /// bit 4 a flip left to right, bit 5 a flip top to bottom. Without
    /// it, 0. A byte source, as `picture`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<BoardSource>,
    /// Mirrored left to right, on top of the flags' flip, while the body
    /// faces left.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_when_facing_left: bool,
    /// Feature `sprite.board.extra`: more sprites the board draws for the
    /// same object, as a program that copies an object's second sprite
    /// (something it holds) into the next entry of sprite RAM. Each is
    /// drawn while its picture isn't 0: the k-th drawn in the entry k+1
    /// after the body's own, or when that one is taken in the lowest
    /// entry free after every body's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<BoardSpriteExtra>,
    /// Feature `sprite.board.hidden`: the frames the board draws none of
    /// the body's sprites (its own and its `extra`) while the body stays
    /// where it is, as a program that empties its draw list for a frame
    /// and so copies none of an object it still places: one arcade game's
    /// bar setup ($4937 calls $5E99, which empties the list at $E11A)
    /// leaves its player out of sprite RAM for a frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<BoardHidden>,
    /// Feature `sprite.board.gone_next`: the frames after which the game
    /// empties the object, so the board's picture of the next frame, drawn
    /// from this frame's copy (its sprites a frame late), has none of its
    /// sprites, while this frame's own picture still has them. Read as
    /// `hidden` is on a frame drawn from the frame before's bodies; a
    /// frame drawn from its own (a clip's frame 0, a loaded state, a jump)
    /// ignores it, its sprite RAM having been copied before the game
    /// emptied anything. One arcade game's last frame before a bonus round
    /// or the game over ($5F31 empties every object).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone_next: Option<BoardHidden>,
    /// Feature `sprite.board.poses`: the body's poses, each the picture
    /// codes a column of a `rows` table holds, so a theme kit names each
    /// code by its pose from the model (`gp theme kit GAME --rom ROM`)
    /// in place of a list written by hand from contact sheets. What the
    /// program draws is still read from `picture`; this only names it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<BoardPose>,
    /// Feature `sprite.board.figures`: the poses of a figure the board
    /// draws as several sprites (a body and its head over it, the thing it
    /// holds, another object placed beside it), each the poses of its
    /// parts, read from the same row of their tables, at their places. A
    /// theme kit asks for each pose as one picture of the whole figure and
    /// cuts it into each part's picture at its seams. Names only, as
    /// `poses`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<BoardFigure>,
    /// Feature `sprite.board.clips`: pictures the body's own sprite takes
    /// in turn while a test holds, as a routine that sets an object's
    /// picture from a list every few frames. The first clip whose `when`
    /// holds draws; with none the sprite is drawn from `picture` and
    /// `flags`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<BoardClip>,
    /// Feature `sprite.board.clips.turns`: a down-counter of the body's,
    /// as a byte source. Each time it runs out the body's count of turns
    /// goes up by 1, and a clip with `clock = "turns"` goes by that count.
    /// It runs out on a frame that ends with it at 0, or above where it
    /// was (it wrapped or was loaded again), and wasn't at 0 the frame
    /// before. The world keeps each body's count and the byte it last saw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_on: Option<BoardSource>,
    /// Feature `sprite.board.clips.turns`: the count of turns a body
    /// starts with, read when it comes into play or a start loads it.
    /// Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_from: Option<BoardSource>,
}

/// Pictures a body's sprite takes in turn (feature `sprite.board.clips`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardClip {
    /// What must hold for the clip to draw. Empty: always.
    #[serde(default, skip_serializing_if = "BoardWhen::is_empty")]
    pub when: BoardWhen,
    /// Its pictures, in order, going round.
    pub frames: Vec<BoardFrame>,
    /// The frames each picture lasts. Give this or `every_from`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// The frames each picture lasts, from a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every_from: Option<BoardSource>,
    /// Which count of frames picks the picture: `body` (the default), the
    /// frames the body has been in play, or `slot`, the frames any body
    /// has been in play in this body's place in the list of bodies, which
    /// outlasts the body. Or (feature `sprite.board.clips.turns`) `turns`:
    /// the times the sprite's `turn_on` has run out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<String>,
    /// Feature `sprite.board.clips.from_byte`: the frame the clip starts
    /// on, from a value. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_from: Option<BoardSource>,
    /// Feature `sprite.board.clips.from_byte`: the count of frames that
    /// picks the picture, from a value, in place of the clock: a byte the
    /// game keeps for its own picture's count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_from: Option<BoardSource>,
}

/// One picture of a clip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardFrame {
    pub picture: BoardSource,
    /// Without it, the sprite's own `flags`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<BoardSource>,
    /// Mirrored left to right, on top of the flags' flip.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
}

/// A byte the board's picture reads: exactly one of `number`, `word` (a
/// byte of the body's words), `slot` (a byte of a `rows` slot), `imm` (a
/// byte of the ROM's code) and `counter` (a byte of a counter's value).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// One of the body's `ext` words, 0 to 3, read at `byte`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<u32>,
    /// The byte of `word` or of `counter`, 0 the lowest.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub byte: u32,
    /// Feature `sprite.board.from_entity`: `word` is read from the first
    /// live body of this entity, in place of the drawn body. With none
    /// it reads 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// Feature `sprite.board.from_counter`: a counter of the model, read
    /// at `byte`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// A slot of kind `rows`, read at `row` and `column`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
    /// A value added to `row`: a byte source of its own. A byte of the
    /// body's words, another body's or a counter's; and (feature
    /// `sprite.board.arithmetic`) a sum, as `{ word = 1, times = 16, plus
    /// = { word = 2 } }`, read whole and not cut to a byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_from: Option<Box<BoardSource>>,
    /// An address of the ROM's code, read from the `code` slots as a
    /// scene's `imm` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imm: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// Feature `sprite.board.arithmetic`: the value times this. Each of
    /// `times`, `plus`, `minus`, `and`, `or` and `xor` is a number or a
    /// byte source, and they apply in that order. A picture or a flags
    /// byte keeps the low 8 bits of the result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<BoardOperand>,
    /// Feature `sprite.board.arithmetic`: this added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plus: Option<BoardOperand>,
    /// Feature `sprite.board.arithmetic`: this taken away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minus: Option<BoardOperand>,
    /// Feature `sprite.board.arithmetic`: only the bits set in this kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub and: Option<BoardOperand>,
    /// Feature `sprite.board.arithmetic`: the bits of this set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub or: Option<BoardOperand>,
    /// Feature `sprite.board.arithmetic`: the bits of this flipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xor: Option<BoardOperand>,
}

impl BoardSource {
    /// Whether it is only a fixed number or a byte of the drawn body's own
    /// words, all a sprite's `picture` and `flags` took before feature
    /// `sprite.board.values`.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.slot.is_none()
            && self.imm.is_none()
            && self.counter.is_none()
            && self.entity.is_none()
            && self.row_from.is_none()
            && self.code.is_empty()
            && self.row == 0
            && self.column == 0
            && self.ops().next().is_none()
    }

    /// Its arithmetic (feature `sprite.board.arithmetic`), in the order it
    /// applies: each key's name and its operand.
    pub fn ops(&self) -> impl Iterator<Item = (&'static str, &BoardOperand)> {
        [
            ("times", &self.times),
            ("plus", &self.plus),
            ("minus", &self.minus),
            ("and", &self.and),
            ("or", &self.or),
            ("xor", &self.xor),
        ]
        .into_iter()
        .filter_map(|(k, o)| o.as_ref().map(|o| (k, o)))
    }

    /// The sources it reads beside itself: its `row_from` and the sources
    /// of its arithmetic, and theirs in turn.
    pub fn nested(&self) -> Vec<&BoardSource> {
        let mut out = Vec::new();
        let mut todo: Vec<&BoardSource> = vec![self];
        while let Some(s) = todo.pop() {
            let inner =
                s.row_from
                    .as_deref()
                    .into_iter()
                    .chain(s.ops().filter_map(|(_, o)| match o {
                        BoardOperand::Number(_) => None,
                        BoardOperand::From(f) => Some(&**f),
                    }));
            for i in inner {
                out.push(i);
                todo.push(i);
            }
        }
        out
    }
}

/// An operand of a byte source's arithmetic (feature
/// `sprite.board.arithmetic`): a number, or a byte source read whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum BoardOperand {
    Number(u32),
    From(Box<BoardSource>),
}

impl<'de> Deserialize<'de> for BoardOperand {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = BoardOperand;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number or a byte source table")
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<BoardOperand, E> {
                u32::try_from(v)
                    .map(BoardOperand::Number)
                    .map_err(|_| E::custom("an operand is a number 0 or more"))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<BoardOperand, E> {
                u32::try_from(v)
                    .map(BoardOperand::Number)
                    .map_err(|_| E::custom("an operand is a 32-bit number"))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                m: A,
            ) -> Result<BoardOperand, A::Error> {
                BoardSource::deserialize(serde::de::value::MapAccessDeserializer::new(m))
                    .map(|s| BoardOperand::From(Box::new(s)))
            }
        }
        d.deserialize_any(V)
    }
}

/// An extra sprite's offset on one axis (feature `sprite.board.values`):
/// a number, or a byte source read as a number 0 to 255.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum BoardOffset {
    Number(i32),
    From(Box<BoardSource>),
}

impl Default for BoardOffset {
    fn default() -> Self {
        Self::Number(0)
    }
}

impl BoardOffset {
    /// The number it fixes; 0 for one read from a source.
    #[must_use]
    pub fn fixed(&self) -> i32 {
        match self {
            Self::Number(n) => *n,
            Self::From(_) => 0,
        }
    }
}

impl<'de> Deserialize<'de> for BoardOffset {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = BoardOffset;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number or a byte source table")
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<BoardOffset, E> {
                i32::try_from(v)
                    .map(BoardOffset::Number)
                    .map_err(|_| E::custom("an offset is a 32-bit number"))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<BoardOffset, E> {
                i32::try_from(v)
                    .map(BoardOffset::Number)
                    .map_err(|_| E::custom("an offset is a 32-bit number"))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                m: A,
            ) -> Result<BoardOffset, A::Error> {
                BoardSource::deserialize(serde::de::value::MapAccessDeserializer::new(m))
                    .map(|s| BoardOffset::From(Box::new(s)))
            }
        }
        d.deserialize_any(V)
    }
}

fn is_zero_offsets(p: &[BoardOffset; 2]) -> bool {
    p.iter().all(|o| *o == BoardOffset::Number(0))
}

/// Tests the board's picture makes of the game and of one body: every one
/// given must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardWhen {
    /// For each game machine named, the states it may be in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Vec<String>>,
    /// The states of the body's own machine it may be in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// Tests of bytes of the body's words, another body's or a counter's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bytes: Vec<BoardByteTest>,
    /// Counter tests.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<Guard>,
}

impl BoardWhen {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
            && self.states.is_empty()
            && self.bytes.is_empty()
            && self.counters.is_empty()
    }
}

/// A test of one byte: of a word of the body's (`word`), of a word of
/// another entity's first live body (`word` and `entity`), of a
/// counter's value (`counter`) or of a `rows` slot (`slot`). Every key
/// given must hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardByteTest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub byte: u32,
    /// Feature `sprite.board.from_entity`: `word` of the first live body
    /// of this entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// Feature `sprite.board.from_counter`: a byte of a counter's value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Feature `sprite.board.when_slot`: a byte of a `rows` slot, read at
    /// `row` (plus `row_from`) and `column`, as a byte source's `slot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_from: Option<Box<BoardSource>>,
    /// Some bit of the mask is set in the byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<u32>,
    /// Feature `sprite.board.when_clear`: every bit of this mask is clear
    /// in the byte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<u32>,
}

/// An extra sprite's place in named states of its body's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardNudge {
    pub states: Vec<String>,
    /// Added to the extra's offset.
    pub offset: [i32; 2],
}

/// An extra sprite drawn several times, each a `step` from the one before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardExtraRepeat {
    /// How many are drawn.
    pub count: BoardSource,
    /// The most drawn, whatever `count` says.
    pub max: u32,
    pub step: [i32; 2],
}

/// The body an extra sprite is placed from, in place of its own: one of
/// another entity's bodies in play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardAnchor {
    pub entity: String,
    /// Which of them, counting from 0 in the order of the bodies. With no
    /// such body the extra isn't drawn.
    pub index_from: BoardSource,
}

/// The sprite entries an extra sprite is drawn in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardEntry {
    /// A name of `present.board.entry_pools`.
    pub pool: String,
}

/// Blocks of sprite entries bodies take in turn (feature
/// `present.board.entry_pools`): `blocks` blocks of `size` entries from
/// entry `first`. A body with an extra sprite that draws in the pool takes
/// the first block no body holds and keeps it while one of those sprites
/// shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardEntryPool {
    pub first: u32,
    pub size: u32,
    pub blocks: u32,
}

/// Objects the board draws that are no body (feature
/// `present.board.groups`): `count` objects read from a row of a `rows`
/// slot, four bytes each (y, flags, picture, x, as a sprite entry holds
/// them), drawn and named as `entity`'s sprites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardGroup {
    /// An entity with a `board_sprite`.
    pub entity: String,
    pub count: u32,
    /// A slot of kind `rows`.
    pub rows: String,
    /// The row, without `row_via`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    /// The first object's byte in the row.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
    /// The row found from a counter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_via: Option<BoardRowVia>,
    /// The first sprite entry they take; later ones follow.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub entry: u32,
    /// Drawn only while every one of these counter tests holds.
    #[serde(default, rename = "while", skip_serializing_if = "Vec::is_empty")]
    pub while_: Vec<Guard>,
}

/// A row found by following addresses: the counter's value is a row of
/// the first of `words`; the two bytes there, low first, are the address
/// of a row of the next, and the last one's are the address of the row
/// wanted. An address that is no row of its table draws nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardRowVia {
    pub counter: String,
    pub words: Vec<RowWord>,
}

/// Two bytes of each row of a `rows` slot, an address low byte first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowWord {
    pub slot: String,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
}

/// The screen a counter picks (feature `present.board.screen_by`): the
/// counter's value is a row of `words`, and the address there is that of
/// one of the model's `board-screen` slots, drawn in place of the look's
/// screen. An address that is no such slot leaves the look's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardScreenBy {
    pub counter: String,
    pub words: RowWord,
    /// Only while every one of these counter tests holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// One pose of a figure made of several board sprites (feature
/// `sprite.board.figures`): each part a pose of this body or of another
/// board-drawn entity, at its place in the figure. Row r of one part's
/// table goes with row r of the others' (a part whose pose has a `row`
/// goes with every row), and a toggled code with the toggled code of the
/// others.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardFigure {
    /// The figure's pose, in words a theme maker reads (`standing`).
    pub name: String,
    /// Its parts, the first the one it is placed by.
    pub parts: Vec<BoardFigurePart>,
    /// The pose of this body's figures that this one is drawn as, flipped
    /// left to right (the same figure facing the other way, drawn with
    /// its own codes): it gets no picture of its own to make, and its
    /// parts are cut from that pose's picture flipped. Its parts make a
    /// figure of the same size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_of: Option<String>,
}

/// A part of a figure's pose (feature `sprite.board.figures`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardFigurePart {
    /// The board-drawn entity whose pose it is. Without it, this body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// One of that entity's `poses`, by name.
    pub pose: String,
    /// The top left of its picture from the figure's, in the board's
    /// picture's pixels (a sprite's picture is 32 by 32).
    #[serde(default, skip_serializing_if = "is_zero_pair")]
    pub at: [i32; 2],
    /// The board draws this part flipped left to right (a symmetric face
    /// drawn as one sprite and the same sprite flipped beside it): a theme
    /// kit draws it so in the figure, and cuts it back flipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

/// One pose of a board-drawn body (feature `sprite.board.poses`): its
/// codes are byte `column` of each row of the `rows` table `rows` (or of
/// row `row` alone), plus `plus`, and with `toggle` each code xor it too,
/// as a program that flips a code's low bit for a two-picture walk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardPose {
    /// The pose's name, in words a theme maker reads (`walking`).
    pub name: String,
    /// A slot of kind `rows` the codes are read from.
    pub rows: String,
    /// The byte of each row that holds the code.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
    /// Only this row of the table. Without it, every row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    /// A number added to the byte (0x100 for the picture's ninth bit, or
    /// the distance from a row's first code). Default 0; a code is 0 to
    /// 0x1ff.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub plus: u32,
    /// Each code xor this is the pose too (1 for a code and the one beside
    /// it, shown in turn).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle: Option<u32>,
    /// How the table's rows group, outermost first: row r is in group
    /// `(r / every) % of + 1` of each (`room 2, kind 3`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<BoardPoseGroup>,
    /// Which of the body's sprites shows it: the k-th of `extra` (from 0).
    /// Without it, the body's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<u32>,
    /// The byte of each row that holds the colour bank the body is drawn
    /// in (its low two bits, the number a sprite's flags carry), for a
    /// table whose rows each start one body with its own colours: one
    /// arcade game's guests, each kind drawn in three banks by the slot.
    /// With it a theme's tools know every code and bank the table gives,
    /// where the recorded plays showed only some. Without it, the banks
    /// are those the plays showed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_column: Option<u32>,
}

/// A way a pose's table's rows group (feature `sprite.board.poses`): each
/// `every` rows one group, numbered from 1, `of` groups before the
/// numbers start again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardPoseGroup {
    /// What a group is (`room`, `kind`).
    pub name: String,
    /// Rows a group. Default 1.
    #[serde(default = "one_u32", skip_serializing_if = "is_one_u32")]
    pub every: u32,
    /// Groups before the numbering starts again. Without it, never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u32>,
}

impl BoardPose {
    /// Each code this pose names in a table's rows, with the row it was
    /// read from, in row order (a code once a row; 0 isn't a code). A row
    /// too short for `column` names none.
    pub fn codes(&self, rows: &[Vec<u32>]) -> Vec<(u32, u16)> {
        let mut out = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let r = r as u32;
            if self.row.is_some_and(|w| w != r) {
                continue;
            }
            let Some(b) = row.get(self.column as usize) else {
                continue;
            };
            let c = ((b & 0xff) + self.plus) & 0x1ff;
            let mut cs = vec![c];
            if let Some(t) = self.toggle {
                cs.push((c ^ t) & 0x1ff);
            }
            cs.dedup();
            out.extend(cs.into_iter().filter(|c| *c != 0).map(|c| (r, c as u16)));
        }
        out
    }

    /// Each code this pose names with the colour bank its row gives it
    /// (`bank_column`), and the row: empty without a bank column, and a
    /// row too short for it names none.
    pub fn banked_codes(&self, rows: &[Vec<u32>]) -> Vec<(u32, u16, u8)> {
        let Some(bc) = self.bank_column else {
            return Vec::new();
        };
        self.codes(rows)
            .into_iter()
            .filter_map(|(r, c)| {
                let b = rows.get(r as usize)?.get(bc as usize)?;
                Some((r, c, (b & 3) as u8))
            })
            .collect()
    }

    /// The groups' words for row `r` (`room 2, kind 3`), empty with none.
    pub fn group_of(&self, r: u32) -> String {
        self.groups
            .iter()
            .map(|g| {
                let n = r / g.every.max(1);
                let n = g.of.map_or(n, |o| n % o.max(1));
                format!("{} {}", g.name, n + 1)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// When a body's board sprites are left out (feature
/// `sprite.board.hidden`): while bit `bit` of byte `byte` of the body's
/// `ext` word `word` is set, or without `bit` while that byte isn't 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardHidden {
    /// The `ext` word (0 to 3) that holds it.
    pub word: u32,
    /// Which byte of the word, 0 the lowest. Default 0.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub byte: u32,
    /// Which bit of the byte (0 to 7): hidden while it is set. Without
    /// it, hidden while the byte isn't 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit: Option<u32>,
}

/// Another sprite a body is drawn with (feature `sprite.board.extra`): its
/// place from the body's, and its picture and flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardSpriteExtra {
    /// Its x and y from the body's, in the body's position units. Each a
    /// number or (feature `sprite.board.values`) a byte source.
    #[serde(default, skip_serializing_if = "is_zero_offsets")]
    pub offset: [BoardOffset; 2],
    /// The picture byte, a byte source as the body's own. A picture of 0
    /// draws nothing.
    pub picture: BoardSource,
    /// The flags byte, as the body's own. Without it, 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<BoardSource>,
    /// Mirrored left to right, on top of the flags' flip, while the body
    /// faces left.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_when_facing_left: bool,
    /// Drawn only while this holds.
    #[serde(default, skip_serializing_if = "BoardWhen::is_empty")]
    pub when: BoardWhen,
    /// The states of the body's machine it isn't drawn in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_states: Vec<String>,
    /// Its y, in place of the body's y and the offset's. A y of 0 draws
    /// nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<BoardSource>,
    /// The offset while the body faces left, in place of `offset`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_facing_left: Option<[BoardOffset; 2]>,
    /// More offset in named states of the body's machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nudge: Vec<BoardNudge>,
    /// Drawn several times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<BoardExtraRepeat>,
    /// Placed from another entity's body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<BoardAnchor>,
    /// Drawn in a block of a pool of sprite entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<BoardEntry>,
}

/// Feature `level.board`: a level drawn as an arcade board draws its
/// picture: the board's background tile layer from a whole screen, and
/// the board's colours, which the bodies' board sprites are drawn in too
/// (docs/formats/board-art.md). Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardLook {
    /// A slot of kind `board-palette`: the 64 colours.
    pub palette: String,
    /// A slot of kind `board-tiles`, which `screen` is drawn with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiles: Option<String>,
    /// A slot of kind `board-screen`: the stage. Without it the tile layer
    /// is tile 0 everywhere, in colour bank 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// Bytes the program writes into palette RAM after loading `palette`,
    /// in order, each from a byte of a `rows` slot: a colour it pokes on
    /// its own, or a level's colours from a table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette_writes: Vec<PaletteWrite>,
    /// Feature `level.board.looks`: the level's other looks, each chosen
    /// while its counter tests hold (the first that does), as the game
    /// picks a stage and its colours by its own counters. Each frame is
    /// drawn with the look its counters choose then, so a hook that
    /// changes a counter changes the look with no new level and nothing
    /// placed again. With none holding, the look above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<BoardLookWhen>,
    /// Feature `level.board.counters`: counters drawn as digits in the
    /// tile layer, as a game's vblank writes its score into video RAM.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<BoardCounter>,
    /// Feature `level.board.counters`: counters drawn as one tile
    /// repeated, as lives are shown as a row of pictures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeats: Vec<BoardRepeat>,
    /// Feature `level.board.counters`: strings drawn into the tile layer
    /// while counters say so, as a game's text routine writes a message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<BoardText>,
    /// Feature `level.board.cycles`: the board's colour cycles, each a
    /// list of steps the program walks to flash or fade a colour (a light
    /// that blinks, a sky that darkens). Listed in a theme kit's local part
    /// so a theme's flashes keep the board's time; the model draws the
    /// level's colours without them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<BoardCycle>,
}

/// A colour cycle of a level drawn by its arcade board (feature
/// `level.board.cycles`): a list of steps in the player's romset, each
/// three bytes, the frames the step waits, the colour slot it writes and
/// the colour, ending at a zero frames byte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardCycle {
    /// Where the list starts, lifted: a `rows` slot's row, read from
    /// `column` three bytes a step up to a zero frames byte or the row's
    /// end.
    pub steps: RowByte,
    /// Feature `level.board.cycles.played`: the cycle is played, its
    /// colours written as the board's program writes them, while every
    /// one of these counter tests holds. A step whose frames byte is N
    /// shows for N + 1 frames. Without `when` the cycle is only listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Vec<Guard>>,
}

/// A string drawn in an arcade board's tile layer (feature
/// `level.board.counters`), as a game's text routine writes one into
/// video RAM: one cell a byte, left to right from `at`, until a zero byte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardText {
    /// Where the string starts, lifted: a `rows` slot's row, read from
    /// `column` up to a zero byte or the row's end. Each byte is one
    /// cell's tile code, and a space (0x20) is drawn as tile 0, as the
    /// routine writes it.
    pub text: RowByte,
    /// Column and row of the first character's cell.
    pub at: [u32; 2],
    /// The cells' high byte, lifted: the colour bank and flips the routine
    /// writes beside each character.
    pub high: RowByte,
    /// Drawn only while every one of these counter tests holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// Another look of a level drawn by its arcade board (feature
/// `level.board.looks`): what it changes from the level's own look while
/// every test of `when` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardLookWhen {
    /// The model's counters this look is chosen by, as a HUD field's
    /// `when`: every test must hold.
    pub when: Vec<Guard>,
    /// A slot of kind `board-palette`, loaded in place of the level's: the
    /// level's `palette_writes` aren't written over it then, only this
    /// look's, as a program that loads its colours again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    /// A slot of kind `board-screen`, in place of the level's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// Feature `level.board.looks.clear`: the tile layer cleared, tile 0
    /// everywhere in colour bank 0, in place of any screen, as a program
    /// that clears video RAM for an interlude. The counters, repeats and
    /// texts still draw over it. Not with `screen`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear: bool,
    /// Feature `level.board.looks.sprites_off`: no sprite drawn, as a
    /// program that blanks the screen while its objects stay in RAM (the
    /// bodies stay in play, only their sprites aren't drawn). The tile
    /// layer is drawn as the look says.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sprites_off: bool,
    /// More bytes written into palette RAM, after the level's own
    /// `palette_writes` (or, with `palette`, after loading it): a bar's
    /// colours by the bar shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette_writes: Vec<PaletteWrite>,
}

/// A byte of a `rows` slot lifted from the player's romset, such as the
/// tile code a game's code adds a digit to: byte `column` of row `row`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowByte {
    /// A slot of kind `rows`.
    pub slot: String,
    /// Its row (default 0).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    /// Its byte in the row (default 0).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
}

/// A counter drawn as digits in an arcade board's tile layer (feature
/// `level.board.counters`): each digit a cell of video RAM, its low byte
/// the digit's tile code and its high byte `high`, over the screen's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardCounter {
    /// The counter, by name.
    pub counter: String,
    /// Added to the counter before it is drawn: 1 for a level number
    /// kept as the levels cleared. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plus: i64,
    /// Column and row of the first (leftmost) digit's cell, 0 to 31 and
    /// 0 to 29.
    pub at: [u32; 2],
    /// How many digits, 1 to 10. A number too long for them shows its
    /// last digits; one below zero is drawn as zero.
    pub digits: u32,
    /// The tile code (bits 0 to 7 of the cell) of the digit 0, lifted:
    /// digit d's is this plus d, as a game's code adds the digit to a
    /// code (`add a,$30`). With `table`, the first of ten codes.
    pub tile: RowByte,
    /// `tile` is a table of the ten digits' codes, digit d's at `column +
    /// d`, for a game that keeps one.
    #[serde(default, skip_serializing_if = "is_false")]
    pub table: bool,
    /// The cells' high byte (tile bits 8 and 9, the flips, the colour bank
    /// and the priority), lifted.
    pub high: RowByte,
    /// Leading zeros are drawn as `0`. Without it, they are left out and
    /// those cells show the screen's own tiles, as a game that skips them
    /// leaves them; the last digit is always drawn.
    #[serde(default, skip_serializing_if = "is_false")]
    pub zeros: bool,
    /// Drawn only while every one of these counter tests holds, as a HUD
    /// field's `when`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// A counter drawn as one tile repeated in an arcade board's tile layer
/// (feature `level.board.counters`), as a row of lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoardRepeat {
    /// The counter, by name: how many are drawn.
    pub counter: String,
    /// Added to the counter first: -1 for the lives left besides the one
    /// in play. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plus: i64,
    /// Column and row of the first one's cell.
    pub at: [u32; 2],
    /// Columns and rows from one to the next: `[-1, 0]` for a row drawn
    /// leftward. Default `[1, 0]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<[i32; 2]>,
    /// The most drawn.
    pub most: u32,
    /// The tile code (bits 0 to 7 of the cell), lifted.
    pub tile: RowByte,
    /// The cells' high byte, lifted.
    pub high: RowByte,
    /// Drawn only while every one of these counter tests holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// One byte written into an arcade board's palette RAM (`level.board`):
/// the board's colour `at / 2` takes the byte as its low 8 bits, and as
/// its ninth bit 1 when `at` is odd, 0 when even, as the board's palette
/// RAM does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaletteWrite {
    /// The byte of palette RAM written, 0 to 127.
    pub at: u32,
    /// A slot of kind `rows` holding the byte.
    pub slot: String,
    /// Its row (default 0).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    /// Its byte in the row (default 0).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub column: u32,
}

/// How a body draws the picture of the body it replaced. Presentation
/// only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replaced {
    /// The picture mirrored top to bottom.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
}

/// A sprite's blink. Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blink {
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
    /// Frames shown, then as many hidden.
    pub every: u32,
}

/// A sprite's `split` (feature `sprite.split`): the part `keep` (left,
/// top, width and height in pixels from the picture's top left as drawn,
/// after any flip) stays where the body's picture is, and the rest of the
/// picture is drawn moved by `x` and `y`, counters' values (0 without
/// one). The kept part is drawn over the rest, as a console draws its
/// first sprites over later ones. While both values are 0 the picture is
/// drawn whole as usual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub keep: [u32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<String>,
}

/// One tile of a sprite's layout. Presentation only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    /// Mirrored left to right.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    /// Mirrored top to bottom.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// A palette for this tile instead of the sprite's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    /// Where the tile goes, as a column and row of 8-pixel tiles from the
    /// picture's top left, instead of its place in the rows of `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u32; 2]>,
}

/// One palette of a `palettes` slot, by number from 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PaletteRef {
    pub slot: String,
    pub palette: u32,
}

/// A run of frames a sprite shows while its `when` holds. Presentation
/// only: it reads the entity's state and never changes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    /// What must hold for the clip to show. Empty: always.
    #[serde(default, skip_serializing_if = "When::is_always")]
    pub when: When,
    /// The frames, shown in turn and then from the first again.
    pub frames: Vec<ClipFrame>,
    /// Frames each picture shows for. Give this or `by_speed`; with
    /// neither, a clip of one frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// Frames each picture shows for, by the entity's speed: the first
    /// step whose `at_least` its speed reaches (a step without one always
    /// does). The time is picked again each time the picture changes, so a
    /// faster entity steps faster.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_speed: Vec<SpeedStep>,
    /// `by_speed` reads the speed the entity had on the frame before, as
    /// a game that picks its animation's time before it moves. A scrolling
    /// game's GetPlayerAnimSpeed runs before ImposeFriction. Since core
    /// 0.4.18.
    #[serde(default, skip_serializing_if = "is_false")]
    pub speed_before: bool,
    /// What counts the time: `own` (the default), a timer per entity that
    /// starts when the clip does; `game`, the frames the game has run,
    /// so every entity showing the clip changes picture together; or
    /// (since core 0.4.9) `body`, one timer per entity that runs down
    /// whatever clip shows, as a game keeps one animation timer per
    /// object: the clip steps after drawing a picture when the timer has
    /// run out, and sets it again.
    #[serde(default, skip_serializing_if = "Clock::is_own")]
    pub clock: Clock,
    /// Keeps changing pictures while the world is frozen. Without it the
    /// clip stops while a `freeze` state holds the world.
    #[serde(default, skip_serializing_if = "is_false")]
    pub while_frozen: bool,
    /// Never changes picture: it keeps the picture the entity showed when
    /// the clip started, when that is one of its frames, and else shows
    /// its first. A walk cycle that stops in the air is a held clip of the
    /// walk's frames. Since core 0.4.2.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hold: bool,
    /// Shown while this pose sequence plays: one of the entity's `plays`,
    /// which its `ext` hook starts by name. Its picture is worked out from
    /// the frame the sequence started on, which is in the body, so a loaded
    /// game shows the same one; it counts every frame, frozen or not.
    /// Feature `entity.plays`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<String>,
    /// With `play`: its pictures are shown once and then the clip is over,
    /// so the next clip that holds is drawn. Without it they go round until
    /// the hook stops the sequence or starts another.
    #[serde(default, skip_serializing_if = "is_false")]
    pub once: bool,
}

/// The pose sequences a hook starts on an entity by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Plays {
    /// The word of the body (0 to 3) that holds the sequence started and
    /// the frame it started on. The hook keeps nothing else in it.
    pub word: u8,
    /// Their names. A clip draws one with `play`, and a theme may draw one
    /// its own way, or one no clip draws.
    pub names: Vec<String>,
}

/// Conditions on an entity's state for a clip. Each one given must hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// Standing on something (true) or in the air (false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<bool>,
    /// Moving sideways at all (true) or still (false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moving: Option<bool>,
    /// Moving sideways against the way it faces (true), or not (false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skidding: Option<bool>,
    /// Moving up (true), or not (false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rising: Option<bool>,
    /// Its sideways speed, either way, is at least this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_at_least: Option<Fixed>,
    /// In the air after a jump (true), or not (false): falling off a ledge
    /// is in the air without a jump. Since core 0.4.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jumped: Option<bool>,
    /// In frames where no hurt counts, as after being hurt (true), or not
    /// (false). Since core 0.4.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invulnerable: Option<bool>,
    /// On a ladder or vine (true), or not (false). Since core 0.4.2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub climbing: Option<bool>,
    /// One of the entity's `ext` hook's words is in a range, such as
    /// a scrolling game's cloud rider ducking into its cloud while its copy of
    /// FrenzyEnemyTimer is below 16. Since core 0.4.21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<WordTest>,
    /// More word tests, each of which must hold too, for a hook that keeps
    /// what a picture depends on in two words (one game's barrels: their
    /// state and their girder). Feature `clip.when_words`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<WordTest>,
    /// The model's counters are in ranges, each one given, for a picture
    /// the game picks by a timer or a flag the model keeps as a counter
    /// (one game's oil drum burns while `drum` is above 0). Presentation
    /// reads the counters; nothing in the simulation reads the clip.
    /// Feature `clip.when_counter`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterTest>,
    /// Counters named by the body's slot, each in its range: the test's
    /// `name` followed by the number of the slot the body is in (one
    /// game's `barrel_tile` names `barrel_tile0` for the barrel in slot
    /// 0), for a picture the game keeps per object slot. A body in no slot
    /// fails it. Presentation only. Feature `clip.when_slot_counter`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_counters: Vec<CounterTest>,
    /// The entity's x in whole pixels is at least this, for a picture the
    /// game picks by where the object is on the screen (one game's
    /// barrel goes behind the oil drum left of x $30, $DFC3). Presentation
    /// only. Feature `clip.when_x`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_at_least: Option<i64>,
    /// The entity's x in whole pixels is below this. Feature
    /// `clip.when_x`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_below: Option<i64>,
}

/// A test on one of the model's counters. Presentation only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CounterTest {
    /// The counter, by name.
    pub name: String,
    /// The counter is at least this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i64>,
    /// The counter is below this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<i64>,
}

/// A test on one of a body's `ext` hook words. Presentation only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WordTest {
    /// The word, 0 to 3.
    pub index: u8,
    /// The word is at least this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i64>,
    /// The word is below this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<i64>,
}

impl When {
    pub fn is_always(&self) -> bool {
        *self == When::default()
    }
}

/// One frame of a clip: a row of the sprite's `frame` slot or tile
/// numbers, or else the sprite's own frame, with flips and a layout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClipFrame {
    /// A row of the slot the sprite's `frame` names, or of `slot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    /// The `rows` slot `row` is read from, in place of the sprite's frame
    /// slot, for a game that keeps its pictures in tables of their own
    /// (one game's poses, each behind a size byte). Feature
    /// `clip.frame_slot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// Tile numbers, row by row, in the sprite's `width`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<u32>,
    /// The whole picture mirrored left to right, on top of any facing flip.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    /// The whole picture mirrored top to bottom.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// Its tiles' flips, palettes and places, as the sprite's `cells`;
    /// without them, the sprite's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
    /// Its picture's top left from the entity's position, as the sprite's
    /// `offset`, for a game that places each picture of a turn apart
    /// (a scrolling game's hammer, DrawHammer). Without it, the sprite's.
    /// Since core 0.4.21.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[i32; 2]>,
    /// Frames this picture shows for, in place of the clip's `every`, for
    /// a game that holds some pictures longer than others (one game's
    /// captive calls for help in eight 16-frame steps, then waits). Every
    /// frame of the clip gives one, or none does. Feature
    /// `clip.frame_every`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// Its colors, as the sprite's `colors`, for a game that writes a
    /// sprite palette while something lasts (one game's last stage turns
    /// the fires' palette blue from a hammer's touch to its end, $D89A and
    /// $D7F2). Without it, the sprite's. Feature `clip.frame_colors`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<PaletteRef>,
}

/// Frames per picture at and above a speed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpeedStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Fixed>,
    pub every: u32,
}

/// What counts a clip's time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Clock {
    #[default]
    Own,
    Game,
    /// Since core 0.4.9.
    Body,
}

impl Clock {
    pub fn is_own(&self) -> bool {
        *self == Clock::Own
    }
}

/// One row of a lifted table, by number from 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RowRef {
    pub slot: String,
    pub row: u32,
}

/// How a level looks: presentation only, which the simulation never reads
/// and a theme may replace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelPresent {
    /// A slot of kind `palettes`: the level's palettes, background first,
    /// then sprites. Without it the level has the model's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palettes: Option<String>,
    /// The background color: a row of a `table` slot whose first column is
    /// a color number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<RowRef>,
    /// The level's name as the HUD shows it, such as "1-1".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Palette colors that change over time in this level, instead of the
    /// model's `present.cycles`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<ColorCycle>,
    /// Feature `present.sprite_order`: each entity's place in the
    /// console's sprite table in this level, by entity name, which the
    /// sprite limit (`present.screen.sprite_limit`) reads: on a line past
    /// the limit the sprites that come last in the table are the ones not
    /// drawn. Entities not named come after those named, in body order.
    /// Presentation only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sprite_order: BTreeMap<String, SpriteOrder>,
    /// Feature `present.effect_order`: each effect's place in the same
    /// table, by the event that starts it, so it is painted under or over
    /// the bodies as the console draws it. One game's points sprites
    /// are $02C0 and $02C8 ($CFC6), sprites 48 and 50, over the hammers'
    /// 52 and under the barrels' 12 on. Presentation only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effect_order: BTreeMap<String, EffectOrder>,
    /// Feature `level.board`: the level drawn as an arcade board draws its
    /// picture, its stage and its colours. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<BoardLook>,
}

/// Feature `present.effect_order`: an effect takes the table's sprites
/// from `at + step * k`, k being the place of the counter its phase took
/// among the phase's `until_counters` (the points sprite a game with two
/// gave it), else 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectOrder {
    /// The first hardware sprite's number in the table (0 to 63).
    pub at: u32,
    /// Hardware sprites each of its places takes (default 4).
    #[serde(default = "four")]
    pub step: u32,
}

/// Feature `present.sprite_order`: body k of an entity takes the table's
/// sprites from `at + step * k`, k being its slot (its `ext` word `word`
/// less one, for a hook that keeps the slot there, when set; else the
/// level's numbered spawn slot it is in) or else its count among the
/// entity's drawn bodies before it. One game's first stage keeps the
/// player at 0, the fires from 4, the barrels from 12 ($0230 + 16 * X), the
/// hammers at 52, the drum's flame at 56 and the captive at 58. Its later
/// edition's second stage lays its table out as the player 0, the fires
/// from 4 ($0210, 16 bytes a
/// slot, $EFE7), the pies from 12 ($0230 + 16 * $5D, $EFD5), the moving
/// ladders from 48 ($02C0 + 16 * X, $8899) and the hammers at 60.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpriteOrder {
    /// The first hardware sprite's number in the table (0 to 63 on the
    /// NES; on an arcade board drawn with `level.board`, its sprite RAM's
    /// entry, 0 to 127).
    pub at: u32,
    /// Hardware sprites a body takes (default 4).
    #[serde(default = "four")]
    pub step: u32,
    /// The `ext` word that holds the body's slot plus one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<u32>,
    /// The game copies the slots into the table starting from a slot that
    /// turns: k is the slot less this counter's value, around `count`
    /// slots. One game's second stage copies its seven pie slots from
    /// $0493, one further each frame ($895F), so the pie a crowded line
    /// drops takes turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<SpriteTurn>,
}

/// Feature `present.sprite_order`: the counter whose value is the first
/// slot copied, and the slots' count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpriteTurn {
    pub counter: String,
    pub count: u32,
}

fn four() -> u32 {
    4
}

/// How the game is shown. Presentation only: the simulation never reads
/// it, and a theme may replace any of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Present {
    /// The picture the game puts out: its size, its pixels' shape and the
    /// edges a television hides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    /// The heads-up display drawn over the view, such as a status bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hud: Option<Hud>,
    /// Palette colors that change over time in every level whose `present`
    /// doesn't give its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cycles: Vec<ColorCycle>,
    /// What plays: music by level and by rule state, sound effects by
    /// event. Since core 0.4.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound>,
    /// The feature `present.cells`: how a cell the game changes is drawn (a coin
    /// taken, a block used), and a held cell's bump.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<CellsPresent>,
    /// The feature `present.effects`: short-lived pictures the model's events start,
    /// such as a coin popping out of a block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<EffectPresent>,
    /// Feature `present.screens`: whole screens shown in place of the
    /// level, its bodies and the HUD while a rule state holds, such as a
    /// title and its menu.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<StateScreen>,
    /// Feature `present.hidden`: bodies the game doesn't draw while a
    /// rule state holds and counters are in ranges, though they are
    /// still in play, such as one game's sprites from a death's 13th
    /// divider wrap ($F08C) until the 21st draws the stage's objects
    /// again ($CC34).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Hidden>,
    /// Feature `present.text`: words put on the picture, at a place of the
    /// screen, of the level or of a body (a score, a shout where a thing
    /// happened, a banner). A theme with a font of its own writes them in
    /// it (`#+ type`); one with none draws none of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text: Vec<PresentText>,
    /// Feature `present.board.sprites_lag`: how an arcade board's picture
    /// stands to the model's state, for the levels drawn by the board
    /// (`levels.*.present.board`). Without it, the board's defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<PresentBoard>,
}

/// How an arcade board's picture stands to the model's state, for every
/// level the board draws (docs/formats/board-art.md). Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresentBoard {
    /// Feature `present.board.sprites_lag`: the frames the board's sprites
    /// are behind its state, 0 or 1. A game that copies its objects into
    /// sprite RAM as a frame starts, before it moves them, shows each
    /// frame's objects as they stood a frame before while its tile layer
    /// is the frame's own: 1, the default. 0 for a game that copies them
    /// after it moves them, so a frame's sprites are its own bodies.
    #[serde(default = "one_frame")]
    pub sprites_lag: u32,
    /// Feature `present.board.entry_pools`: blocks of sprite entries, by
    /// name, that extra sprites draw in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entry_pools: BTreeMap<String, BoardEntryPool>,
    /// Feature `present.board.groups`: objects drawn that are no body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<BoardGroup>,
    /// Feature `present.board.screen_by`: the screen a counter picks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen_by: Option<BoardScreenBy>,
}

impl Default for PresentBoard {
    fn default() -> Self {
        Self {
            sprites_lag: one_frame(),
            entry_pools: BTreeMap::new(),
            groups: Vec::new(),
            screen_by: None,
        }
    }
}

impl PresentBoard {
    /// The model's `present.board`, if it has one.
    #[must_use]
    pub fn of(model: &Model) -> Option<&Self> {
        model.present.as_ref().and_then(|p| p.board.as_ref())
    }

    /// Every `rows` slot the board's play reads (clips, extras, groups,
    /// the screen a counter picks and the cycles played): the simulation
    /// keeps their clocks, blocks and steps, so its lift holds them.
    #[must_use]
    pub fn play_slots(model: &Model) -> Vec<&str> {
        fn source<'a>(out: &mut Vec<&'a str>, s: &'a BoardSource) {
            for s in std::iter::once(s).chain(s.nested()) {
                out.extend(s.slot.as_deref());
                out.extend(s.code.iter().map(String::as_str));
            }
        }
        fn when<'a>(out: &mut Vec<&'a str>, w: &'a BoardWhen) {
            for t in &w.bytes {
                out.extend(t.slot.as_deref());
                if let Some(r) = &t.row_from {
                    source(out, r);
                }
            }
        }
        let mut out = Vec::new();
        for e in model.entities.values() {
            let Some(b) = &e.core.board_sprite else {
                continue;
            };
            for s in [&b.turn_on, &b.turn_from].into_iter().flatten() {
                source(&mut out, s);
            }
            for x in &b.extra {
                when(&mut out, &x.when);
            }
            for c in &b.clips {
                when(&mut out, &c.when);
                for f in &c.frames {
                    source(&mut out, &f.picture);
                    if let Some(fl) = &f.flags {
                        source(&mut out, fl);
                    }
                }
                for e in [&c.every_from, &c.first_from, &c.count_from]
                    .into_iter()
                    .flatten()
                {
                    source(&mut out, e);
                }
            }
            source(&mut out, &b.picture);
            if let Some(f) = &b.flags {
                source(&mut out, f);
            }
            for x in &b.extra {
                source(&mut out, &x.picture);
                if let Some(f) = &x.flags {
                    source(&mut out, f);
                }
                for o in x.offset.iter().chain(x.offset_facing_left.iter().flatten()) {
                    if let BoardOffset::From(s) = o {
                        source(&mut out, s);
                    }
                }
                if let Some(y) = &x.y {
                    source(&mut out, y);
                }
                if let Some(r) = &x.repeat {
                    source(&mut out, &r.count);
                }
                if let Some(a) = &x.anchor {
                    source(&mut out, &a.index_from);
                }
            }
        }
        if let Some(b) = Self::of(model) {
            for g in &b.groups {
                out.push(g.rows.as_str());
                for w in g.row_via.iter().flat_map(|v| &v.words) {
                    out.push(w.slot.as_str());
                }
            }
            if let Some(s) = &b.screen_by {
                out.push(s.words.slot.as_str());
            }
        }
        for l in model.levels.values() {
            let Some(b) = l.core.present.as_ref().and_then(|p| p.board.as_ref()) else {
                continue;
            };
            for c in b.cycles.iter().filter(|c| c.when.is_some()) {
                out.push(c.steps.slot.as_str());
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl PresentBoard {
    /// Whether the board's sprites are a frame behind its state: the
    /// model's `present.board.sprites_lag`, or the default (1) when it
    /// gives none.
    #[must_use]
    pub fn sprites_lag_of(model: &Model) -> bool {
        model
            .present
            .as_ref()
            .and_then(|p| p.board.as_ref())
            .map_or(one_frame(), |b| b.sprites_lag)
            > 0
    }
}

fn one_frame() -> u32 {
    1
}

/// Bodies not drawn while one of the rule states holds and every counter
/// test does (feature `present.hidden`). Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hidden {
    /// The rule states, as `<machine>.<state>`.
    pub states: Vec<String>,
    /// The model's counters in ranges, each of which must hold too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<CounterTest>,
    /// The entity types hidden, whichever layer they are drawn in. None
    /// given: the console's sprite layer, every body but those drawn as
    /// name-table tiles and the HUD's sprites, as `present.sprites_off`,
    /// unless `hud` is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    /// The HUD not drawn either: its layer, its fields and its sprites,
    /// as one game's last stage's ending blanks the status rows ($C6E4, entry
    /// $0A of $C03C). With no `kinds`, only the HUD.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hud: bool,
}

/// A screen shown in place of the level while a rule state holds
/// (feature `present.screens`): its picture, drawn from update strings as
/// the game writes its name table and palettes, and sprites fixed on it,
/// each moved by a counter. One game's title is the string the title
/// routine draws ($C807 with 8) and a cursor sprite 16 lines down a menu
/// line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StateScreen {
    /// The rule states it shows in, as `<machine>.<state>`.
    pub states: Vec<String>,
    /// The model's counters in ranges, each of which must hold too
    /// (feature `present.screens_when`): one game's screen is blank
    /// while a death's wait $43 is in the stage setup's part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<CounterTest>,
    /// An entry of a `screen-text` (update strings) slot: the screen's
    /// name table, attributes and palettes as the game writes them. The
    /// palettes it doesn't write are the first level's. A screen gives it
    /// or `blank`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<EntryRef>,
    /// The screen is the first level's backdrop color alone, as a console
    /// shows with its picture turned off, in place of a layout (feature
    /// `present.screens_blank`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blank: bool,
    /// With `blank`: the screen line the picture goes off at (feature
    /// `present.screens_from_line`). The lines above it show the frame as
    /// it would be drawn without this screen, the level, its bodies and
    /// the HUD, and the lines from it the backdrop, as a console whose
    /// picture is turned off partway down the frame. One game's stage
    /// clear turns it off at line 34 ($CBB7 -> $D19A on the clear script's
    /// $7A step), so the status rows show on that frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_line: Option<u32>,
    /// Sprites over it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprite: Vec<ScreenSprite>,
    /// Text written into its name table over the layout or the blank
    /// (feature `present.screens_text`), in the characters of the HUD's
    /// font (`present.hud.font`): one game's turn screen, PLAYER I or
    /// PLAYER II on a cleared name table ($CBCA, $C6AA).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text: Vec<ScreenText>,
}

/// Words put on the picture (feature `present.text`). Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresentText {
    /// The name a theme gives it a font, a size and a color by. No other
    /// text of the model has it.
    pub name: String,
    /// What it says: one line, or more of which `pick` shows one. `{NAME}`
    /// in a line is the counter's number now, `{NAME:3}` the number padded
    /// with 0 to 3 digits, and on a body `{word.0}` to `{word.3}` its
    /// mechanic words, which its hook writes.
    pub words: Vec<String>,
    /// The number of the line shown, from 0: a counter by name or, on a
    /// body, `word.0` to `word.3`. A number past the lines, or below 0,
    /// shows none. Default the first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<String>,
    /// The point its line is lined up on, on the line the letters stand
    /// on, in game pixels: from the screen's top left, the level's (with
    /// `level`) or the body's place (with `on`).
    pub at: [i32; 2],
    /// An entity type: the words stand at each body of it in play, where
    /// the theme's view puts the body and at the size it has there. One
    /// with no `sprite` is the words alone: it has no picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// `at` is a place of the level, so the words move with the camera.
    #[serde(default, skip_serializing_if = "is_false")]
    pub level: bool,
    /// How the line is lined up on the point. Default left: it starts
    /// there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    /// Shown only while every one of these counter tests holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// How a line of words is lined up on its point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// A line of text on a [`StateScreen`], written into its name table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenText {
    /// The first character's tile column and row.
    pub at: [u32; 2],
    /// The characters, each one of the HUD font's.
    pub text: String,
    /// The background palette its cells are drawn in, 0 to 3, in place
    /// of the attribute bytes'. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
}

/// One sprite tile on a [`StateScreen`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScreenSprite {
    /// The tile's top left corner, in screen pixels, with the counter at 0.
    pub at: [i32; 2],
    /// A slot of kind `tiles`: the sprite tiles.
    pub tiles: String,
    /// The tile's number in that slot.
    pub tile: u32,
    /// The sprite palette, 0 to 3. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    /// A counter that moves it: `step` pixels for each 1 of its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Pixels across and down for each 1 of the counter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<[i32; 2]>,
}

/// How the cells the game changes are drawn (the feature `present.cells`). Presentation
/// only: the simulation changes the cells' kinds, and this says which
/// picture each new kind shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CellsPresent {
    /// By tile kind (`empty`, `solid`, ...): the metatile a cell changed
    /// to that kind is drawn with, by its number in the level's tileset
    /// (a grid level's `metatiles` slot, or a layout's metatile sets).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, u32>,
    /// The metatile a cell shows while a head hit holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<u32>,
    /// While a head hit holds a cell, the picture it will show (or its
    /// own, when it stays as it was) rises and falls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bump: Option<BumpPresent>,
}

/// A held cell's bump: how it moves, where its picture is, and the
/// picture by the kind it will have, as a game draws the bouncing block
/// as sprites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BumpPresent {
    pub speed: Fixed,
    pub gravity: Fixed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_fall: Option<Fixed>,
    /// The picture's top left in pixels from the cell's.
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [i32; 2],
    /// By the tile kind the cell will have: the bump's picture, tiles
    /// from a `tiles` slot as a sprite's (`slot`, `tiles`, `width`,
    /// `palette`, `cells`). A kind without one draws the cell's metatile
    /// with its backdrop clear.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sprites: BTreeMap<String, TilesPicture>,
}

/// A picture of tiles, as a sprite lays them out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TilesPicture {
    /// A slot of kind `tiles`.
    pub slot: String,
    /// Tile numbers, row by row.
    pub tiles: Vec<u32>,
    /// Tiles per row.
    pub width: u32,
    /// A palette of the level's palettes (4 to 7 for the sprite ones).
    pub palette: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
}

/// A move up and down: each frame the place goes by `speed`, then the
/// speed by `gravity`, at most `max_fall`. Down is positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MotionPresent {
    pub speed: Fixed,
    pub gravity: Fixed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_fall: Option<Fixed>,
}

/// Where an effect starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EffectAt {
    /// The cell a head hit took on the event's frame.
    Hit,
    /// The event's entity's position.
    Entity,
}

/// A short-lived picture an event starts (the feature `present.effects`): its phases in
/// turn, then gone. Presentation only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectPresent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// An event of the model.
    pub event: String,
    pub at: EffectAt,
    /// The picture's top left in pixels from the cell's top left or the
    /// entity's position.
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [i32; 2],
    /// Shown in turn. None for an effect that is an `emitter`'s burst alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<EffectPhase>,
    /// A burst of particles it starts too, by the name of a theme's emitter:
    /// what they look like and how they fly is the theme's to say, and a
    /// theme with none of the name draws none (feature
    /// `present.effects.emitter`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emitter: Option<String>,
}

/// One phase of an effect: its pictures, how it moves and when it ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectPhase {
    /// A slot of kind `tiles`.
    pub slot: String,
    /// The pictures, each a list of tile numbers row by row, shown in turn
    /// by the game's frames.
    pub frames: Vec<Vec<u32>>,
    /// Frames each picture shows for. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// Tiles per row.
    pub width: u32,
    /// A sprite palette of the level's palettes, as a sprite's.
    pub palette: u32,
    /// Each tile's flips, palette and place, as a sprite's `cells`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
    /// How it moves up and down. The first phase's speed is the start's;
    /// a later phase with a motion starts at its own speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<MotionPresent>,
    /// Rises a pixel on each frame whose count is a multiple of this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise_every: Option<u32>,
    /// Moves across as the camera does, so it keeps its place on screen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub with_camera: bool,
    /// Ends on the frame its speed's whole part reaches this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_speed: Option<Fixed>,
    /// Ends after this many frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    /// Goes on while a state freezes the world, as a game object the
    /// freeze doesn't stop; its pictures and rise count the world's
    /// frames.
    #[serde(default, skip_serializing_if = "is_false")]
    pub while_frozen: bool,
    /// Ends on the frame after one on which this counter is 0 or less, as
    /// a game that hides a sprite by a timer it reads before the frame's
    /// timers step (feature `present.effects.until_counter`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_counter: Option<String>,
    /// As `until_counter`, with the one of these counters that is highest
    /// as the phase starts: the timer the event's picture took, for a game
    /// that shows it in whichever of several slots is free (feature
    /// `present.effects.until_counters`). One game's points sprites:
    /// `points_timer` and `points_timer_2` ($41, $42; $CFC6 takes the
    /// first free).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub until_counters: Vec<String>,
    /// Ends on the frame the event's entity is gone, and the next phase
    /// starts on that frame (feature `present.effects.until_gone`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub until_gone: bool,
}

fn is_zero2(v: &[i32; 2]) -> bool {
    *v == [0, 0]
}

/// Music and sound effects, bound to the model. Presentation only: no
/// state hash depends on them, and a theme may restyle them by the `sound`
/// role group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sound {
    /// Songs and the levels or rule states they play in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub music: Vec<MusicBinding>,
    /// Effects and the events they mark.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sfx: Vec<SfxBinding>,
    /// Feature `present.sound_roles`: the game's sound requests named as
    /// sound roles, each cued by a counter that holds the request. A theme
    /// replaces a role's sound with a file (docs/formats/theme.md, "Sound
    /// replacements"), played on the role's cue in place of what the
    /// model's own sound plays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<SoundRole>,
    /// Feature `present.sound_silent_while`: counter tests while any of
    /// which the game makes no sound, though it asks for some (an attract
    /// demo that sets its tune's request with the sound channels off). A
    /// theme's sound per role is silent then too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub silent_while: Vec<SoundTest>,
}

/// A counter test for the sound (feature `present.sound_silent_while`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundTest {
    pub counter: String,
    /// The bits tested (default every bit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<i64>,
    /// The masked counter equals this (default: any value but 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<i64>,
    /// Why, in plain words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// A sound role (feature `present.sound_roles`): a request the game makes,
/// named, with the counter test that marks it. The cue reads the world
/// after a tick, as every other presentation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundRole {
    /// The role's name: lowercase letters, digits and `_`, such as `jump`.
    pub name: String,
    /// `music` or `sfx`.
    pub kind: SoundRoleKind,
    /// The counter that holds the request.
    pub counter: String,
    /// The bits of the counter tested (default every bit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<i64>,
    /// The masked counter equals this for the cue (default: any value but
    /// 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<i64>,
    /// The request stays set while the sound plays (a held tune): the cue
    /// starts the role on the first frame the test holds and stops it on
    /// the first that it doesn't. Otherwise the game clears the request
    /// each frame, and every frame the test holds starts the role again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// The sound repeats until another music role starts or a held role
    /// stops.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loops: bool,
    /// The sound is where the counter says: while the cue holds, the frame
    /// of the sound that plays is the counter's value less one, so it
    /// stands silent while the counter stands and jumps when the counter
    /// does (a state put back, a rewind). For a held music role cued by a
    /// counter of frames, such as a song a routine is danced to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
    /// Its usual length in frames, as a theme maker's guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    /// When it plays, in plain words and without any character's name: a
    /// theme maker's prompt starts from it.
    pub description: String,
}

/// What a sound role is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SoundRoleKind {
    Music,
    Sfx,
}

/// A song in a `songs` slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SongRef {
    pub slot: String,
    /// The song's name in the slot's set.
    pub song: String,
}

/// A song that plays while a level plays, or while a rule state holds (a
/// state's music takes over from the level's).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MusicBinding {
    #[serde(flatten)]
    pub song: SongRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// `<rules machine>.<state>`, such as `game.dying`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// An effect played when an event fires.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SfxBinding {
    pub event: String,
    pub slot: String,
    /// The effect's name in the slot's set.
    pub effect: String,
}

/// The screen a game draws to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    /// Width and height in pixels, as the console puts them out (256 by
    /// 240 for the NES).
    pub size: [u32; 2],
    /// A pixel's width over its height on the display the game was made
    /// for ("8/7" for the NTSC NES). Default "1".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_aspect: Option<Ratio>,
    /// Pixels hidden at the left, top, right and bottom edges, as a
    /// television's frame hides them. Default none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overscan: Option<[u32; 4]>,
    /// Since core 0.4.14: the console draws at most this many sprites on
    /// a line, and the game's own sprites past it drop out or flicker.
    /// Presentation only; a player can turn it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_limit: Option<SpriteLimit>,
    /// Rule states, each `<machine>.<state>`, in which the console's
    /// sprite layer is off: the level, the HUD's tiles and the bodies
    /// drawn as name-table tiles show, and no sprite does. One game
    /// turns its sprites off once a Start pause's 64 frames are out
    /// ($CFA1 sets bit 4 of $11, which the NMI writes to $2001 inverted).
    /// Presentation only. Feature `present.sprites_off`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprites_off: Vec<String>,
    /// The console's sprite x is a byte, so a sprite the game places left
    /// of the screen (x below 0) shows at x + 256, at the right edge: each
    /// hardware sprite of a body's picture (8 pixels across) whose left
    /// column is left of the screen is drawn 256 pixels on. One game's
    /// hammer swung left of the player at the screen's left edge puts its head
    /// at x 255 ($02D3 wraps). Presentation only, for a game that never
    /// scrolls. Feature `present.sprite_x_wraps`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sprite_x_wraps: bool,
}

/// How many sprites the console draws on one line (core 0.4.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpriteLimit {
    /// Hardware sprites a line holds (8 on the NES).
    pub per_line: u32,
    /// A hardware sprite's width in pixels (default 8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_width: Option<u32>,
    /// The game turns its sprites' order each frame, so the ones past the
    /// limit take turns and flicker (default false: the same ones drop).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flicker: bool,
}

/// A heads-up display: fixed tiles and fields bound to counters and the
/// level, drawn in screen positions over the view. Its role is `hud`, for
/// themes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hud {
    /// A slot of kind `tiles`: the tiles the HUD is drawn with.
    pub tiles: String,
    /// A slot of kind `font`: the tile for each character the fields show.
    pub font: String,
    /// An entry of a `screen-text` slot: the HUD's fixed tiles and their
    /// palettes, such as the status bar's names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<EntryRef>,
    /// Width and height in tiles of the part of the screen the HUD covers,
    /// from the top left. Default the whole screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[u32; 2]>,
    /// Text drawn from the game's state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub field: Vec<HudField>,
    /// Pictures the game draws as sprites over its status bar, such as the
    /// one it uses to split the screen. Since core 0.4.7.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sprite: Vec<HudSprite>,
}

/// One sprite tile fixed on the screen, drawn over the HUD. The screen
/// measure counts its pixels as the sprite layer's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HudSprite {
    /// The tile's top left corner, in screen pixels.
    pub at: [i32; 2],
    /// A slot of kind `tiles`: the sprite tiles.
    pub tiles: String,
    /// The tile's number in that slot.
    pub tile: u32,
    /// The sprite palette, 0 to 3. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    /// Behind the background, as the NES's priority bit puts a sprite: its
    /// pixels show only where the HUD's fixed layer draws nothing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub behind: bool,
}

/// One piece of HUD text: a counter, the level's label or fixed text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HudField {
    /// Column and row of its first character, in tiles from the screen's
    /// top left.
    pub at: [u32; 2],
    /// A counter, by name, shown as a number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Shows the current level's `present.label`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub level_label: bool,
    /// Fixed text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// For a counter: how many digits, padded on the left with `pad`. A
    /// number too long for them shows its last digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digits: Option<u32>,
    /// For a counter: shown divided by this, rounding down, for a game
    /// that keeps a number's last digit fixed in the HUD's layer (a score
    /// whose ones are always 0). Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divide: Option<u32>,
    /// The character a counter is padded with. Default "0".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// The background palette its tiles use, or with `sprite` the sprite
    /// palette. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<u32>,
    /// Drawn as sprites, one 8x8 sprite a character, as a game that puts
    /// its counters in the sprite table does (Moss Hop): the screen
    /// measure counts its pixels as the sprite layer's, like a HUD sprite.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sprite: bool,
    /// Feature `present.hud.field_when`: drawn only while every one of
    /// these counter tests holds. One game draws player 2's label and
    /// score only in a two-player game, and each player's score in its own
    /// place whoever's turn it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Guard>,
}

/// A palette color that steps through a list over time, as a game's
/// palette rotation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColorCycle {
    /// The background palette, 0 to 3.
    pub palette: u32,
    /// The color within it, 1 to 3.
    pub index: u32,
    /// A `table` slot whose first column lists the colors in turn.
    pub colors: String,
    /// Frames each color shows for.
    pub every: u32,
    /// Since core 0.4.7: a counter whose value picks the color instead of
    /// the frame count, for a game that keeps its color rotation's place in
    /// a variable (a mapping can then carry the place into a clip's start).
    /// The cycle's own `every` is then ignored. Give the counter a `max`
    /// of the list's length less one, `wrap`, and an `every` change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// With `counter`: added to its value (modulo the list's length) to
    /// find the color shown, for a game whose counter has already stepped
    /// past the color on screen (-1). Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<i32>,
}

/// A level: core fields plus fields from extensions.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub core: LevelCore,
    pub platformer: platformer::LevelFields,
    pub topdown: topdown::LevelFields,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelCore {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A slot of kind `level-grid`: the level's tiles. A level has either
    /// a grid or a `layout`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<String>,
    /// An entry of a `level-objects` slot: the objects that build the
    /// level's tiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<EntryRef>,
    /// Feature `level.empty`: a level of `size` empty cells, with no grid
    /// and no layout. A new game's skeleton (`gp game new`) starts with one,
    /// so its model runs and its clips can be scored before the level is
    /// lifted from the game.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub empty: bool,
    /// A slot of kind `metatiles`: what each grid number is. Needed with
    /// `grid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tileset: Option<String>,
    /// The tileset property that makes a tile solid. Needed with `grid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid_property: Option<String>,
    /// With `grid`: the tileset property whose value `tile_kinds` reads,
    /// instead of solid or not by `solid_property`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind_property: Option<String>,
    /// The kind of tile each value is: of `kind_property` for a grid, or of
    /// the object format's collision class for a layout (one game's
    /// stage classes). Keys are the values in decimal. A value not listed
    /// keeps the kind the format gives it (solid or empty).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tile_kinds: BTreeMap<String, TileKind>,
    /// Feature `level.tile_surfaces`: for a tile value, the pixel row
    /// inside its cell where a top-only or ladder tile stands (0 is the
    /// cell's top). A body standing on such tiles follows the surface as
    /// it walks, a pixel at a time (one game's sloped girders). Keys are
    /// tile values in decimal, as `tile_kinds`'.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tile_surfaces: BTreeMap<String, u8>,
    /// The level's place in a stage of several levels (rooms), in pixels:
    /// what a state mapping adds to a position in it to compare with a
    /// game that counts positions across the whole stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<[Fixed; 2]>,
    /// How the cameras move in this level, where it differs from each
    /// camera's own settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<LevelCamera>,
    /// Feature `level.halfway`: where `restart-level` starts this level again,
    /// rather than the level last started, once the view got far enough
    /// in it (a checkpoint).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub halfway: Option<Halfway>,
    /// Width and height of a grid cell in pixels.
    pub tile_size: u32,
    /// Width and height in grid cells.
    pub size: [u32; 2],
    /// Where entities start, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawn: Vec<Spawn>,
    /// An entry of a `spawn-objects` slot: more entities, placed by the
    /// slot's `entities`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn_objects: Option<EntryRef>,
    /// Entities other than the player appear when their spawn's x comes
    /// within this many pixels right of the view (along y, below it, when
    /// the level's camera follows y only). Without it every entity appears
    /// when the level starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn_ahead: Option<Fixed>,
    /// Entities other than the player go when their right edge is this many
    /// pixels left of the view. Without it they stay. Along y (their bottom
    /// edge above the view) when the level's camera follows y only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_behind: Option<Fixed>,
    /// Entities other than the player go when their left edge is this many
    /// pixels right of the view's right edge (along y: their top below the
    /// view's bottom). Without it they stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_ahead: Option<Fixed>,
    /// An entity that leaves by `despawn_behind` or `despawn_ahead` waits at
    /// its spawn to appear again when the view comes back within
    /// `spawn_ahead` of it, rather than going for good.
    #[serde(default, skip_serializing_if = "is_false")]
    pub respawn: bool,
    /// At most this many entities other than the player (and those with
    /// `no_slot`) are in the level at once: one whose spawn comes within
    /// reach of the view while all are taken waits, and a `drawn` one is
    /// left out. A scrolling game's five enemy slots. Since core 0.4.10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn_slots: Option<u32>,
    /// What `despawn_behind` and `despawn_ahead` measure from the view's
    /// edges: `edge` (the default), the entity's far edge behind and its
    /// near edge ahead; or `position`, its position's whole pixels both
    /// ways (a scrolling game's OffscreenBoundsCheck compares
    /// Enemy_X_Position). Since core 0.4.10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despawn_at: Option<DespawnAt>,
    /// `despawn_behind` and `despawn_ahead` are tested after the enemies
    /// system has moved everything, rather than in the `spawn` system:
    /// A scrolling game's RunNormalEnemies ends in OffscreenBoundsCheck, so
    /// an enemy goes on the frame its own step takes it past the line.
    /// Since core 0.4.18.
    #[serde(default, skip_serializing_if = "is_false")]
    pub despawn_after_move: bool,
    /// Entities appear by the view in the order of their spawns (the
    /// `drawn` ones aside), at most one for each free slot a frame: one
    /// waits for those before it, and one whose spawn is already left of
    /// the view's last column when its turn comes never appears. A
    /// scrolling game's ProcessEnemyData. Since core 0.4.10.
    #[serde(default, skip_serializing_if = "is_false")]
    pub spawn_in_order: bool,
    /// An entity that appears by the view first moves on the frame after,
    /// as a game that fills an enemy slot instead of running it does.
    /// Since core 0.4.10.
    #[serde(default, skip_serializing_if = "is_false")]
    pub appear_still: bool,
    /// With `spawn_slots`, the slots are numbered and keep what their last
    /// entity left: an entity that appears takes the lowest free one and
    /// starts with that entity's speed up and down and the fraction of
    /// its place across, as a scrolling game's enemy init routines leave
    /// Enemy_Y_Speed and Enemy_X_MoveForce as the slot had them. A level
    /// starts with them 0. The slots are world state. Since core 0.4.11.
    #[serde(default, skip_serializing_if = "is_false")]
    pub slot_rest: bool,
    /// The width, in pixels, an entity's touches use in this level in place
    /// of its hitbox's, by entity name, as a scrolling game's SPBBox picks
    /// a narrower box for lifts in castles and hard mode.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hit_widths: BTreeMap<String, u32>,
    /// The level is drawn ahead of the view in sets of columns, and a
    /// spawn marked `drawn` appears as its column is drawn. Since core
    /// 0.4.10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw: Option<Draw>,
    /// With `draw`: what drawing one column does. A scrolling game's
    /// ScrollLockObject_Warp, a warp zone's area object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_stop: Option<ScrollStop>,
    /// With `draw`: places the level tests the player as it is drawn, and
    /// sends them back if they aren't where it wants them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_back: Option<LoopBack>,
    /// Feature `level.drop_removed`: once this many removed entities made
    /// during play (past the level's own spawns) are held, they leave the
    /// world as the next frame starts, and the entities after them close
    /// the gap in the same order. Play is the same; the state stops
    /// growing in a game whose hooks make and remove entities all through
    /// a level (one bar game keeps 4914 removed beside 77 live after 40000
    /// frames). Every index the world holds follows (slots, riders,
    /// carriers, bumps). An entity's index is its id only from one frame
    /// start to the next, so a hook must not keep one in its words, and a
    /// model with `orbit_part`, whose parts keep their pivot's, is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_removed: Option<u32>,
    /// Values counters take when the level starts, by counter name, such as
    /// the time limit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, i64>,
    /// The level the `next-level` action goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// Ways to other levels besides `next`, for the progression graph.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exit: Vec<Exit>,
    /// How the level looks. Presentation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present: Option<LevelPresent>,
}

/// A way from one level to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exit {
    /// The level it leads to.
    pub to: String,
    pub via: Via,
    /// What takes it. Without it the exit is only in the progression
    /// graph and nothing in the game takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<Take>,
    /// Where the player comes out in `to`, its top left corner. Without it,
    /// the player's spawn there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<Enter>,
    /// Taking it starts `to` as a level, as `next-level` does (its counter
    /// values, `level.started`, and `restart-level` starts it again),
    /// rather than entering it as a room of the level being played. A
    /// pipe intro's pipe and a warp zone's pipes are.
    #[serde(default, skip_serializing_if = "is_false")]
    pub start: bool,
    /// The player's coordinate on this axis keeps its place in the view
    /// across the exit (its position less the view's corner), as a room
    /// change that scrolls does; `enter` gives the other one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<KeepAxis>,
    /// The exit takes this many frames, as a room change that scrolls the
    /// view does: the world is frozen and the player held until they're
    /// over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What takes an exit: the player's hitbox overlapping `at`, with `hold`
/// held, and standing if `standing`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Take {
    /// A box in the level, in pixels.
    pub at: Rect,
    /// An input action that must be held, such as `down` on a pipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub standing: bool,
    /// A counter condition that must also hold, as a transition's `if`:
    /// a door that needs a key.
    #[serde(default, rename = "if", skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
}

/// Which coordinate an exit keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum KeepAxis {
    X,
    Y,
}

/// What kind of tile a cell is. The simulation collides by kind: `solid`
/// stops from every side, `top` only an entity moving down onto its top
/// row, `ladder` is climbed (and its top stands, for a climber that says
/// so), `hazard` touches the player as the level's `hazard` says, `water`
/// and `ice` change falling and running as the level's `water` and `ice`
/// say. Since core 0.4.6, `coin_block`, `item_block` and `brick` are
/// solid like `solid`, and a head hit (platformer `jump.head`) tells them
/// apart: a block with a coin in it, one with an item, a brick. Since core
/// 0.4.16, `coin` stops nothing and a pickup (platformer `jump.pickup`)
/// takes it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum TileKind {
    Empty,
    Solid,
    Top,
    Ladder,
    Hazard,
    Water,
    Ice,
    #[serde(rename = "coin_block")]
    CoinBlock,
    #[serde(rename = "item_block")]
    ItemBlock,
    Brick,
    Coin,
}

impl TileKind {
    /// The kind by its name in a model, such as `coin_block`.
    pub fn parse(name: &str) -> Option<Self> {
        use serde::de::IntoDeserializer;
        let d: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
            name.into_deserializer();
        Self::deserialize(d).ok()
    }
}

/// A level's checkpoint (feature `level.halfway`): when `restart-level` starts the
/// level again while the first camera's x is at least `from`, that camera
/// starts at `from` and the player at `at`, and the entities come as the
/// view reaches them from there. A scrolling game's PlayerLoseLife sets
/// HalfwayPage from HalfwayPageNybbles when ScreenLeft_PageLoc has reached
/// the level's page, and InitializeArea starts the area at that page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Halfway {
    pub from: Fixed,
    pub at: [Fixed; 2],
}

/// What despawning by the view measures (core 0.4.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DespawnAt {
    /// The far edge behind the view, the near edge ahead of it.
    Edge,
    /// The entity's position, in whole pixels, both ways.
    Position,
}

/// How a level is drawn ahead of the view (a scrolling game's area
/// parser): when it starts, every column left of `ahead` pixels past the
/// view's far edge; then, each time the view's near edge passes a whole
/// `step` (counted from the level's left edge), the next `step` pixels of
/// columns, one column every `every` frames from that frame. Since core
/// 0.4.10.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    /// Pixels drawn past the view's far edge when the level starts.
    pub ahead: Fixed,
    /// Pixels of columns in a set: a whole number of tiles.
    pub step: u32,
    /// Frames from one column of a set to the next.
    pub every: u32,
    /// Frames after a set starts on which no entity appears by the view
    /// but `drawn` ones (a scrolling game's enemy loop leaves while
    /// AreaParserTaskNum is 7).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub pause: u32,
}

/// A level's column that stops the scroll when it is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScrollStop {
    /// Where the column is along the level's axis, in pixels. From the
    /// frame after it is drawn no camera moves in this level.
    pub at: Fixed,
    /// Entities of these kinds in the level as the column is drawn go,
    /// with no event (KillEnemies clears the enemy slots holding one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removes: Vec<String>,
}

/// A level that loops: when its draw finishes a check's column with a slot
/// free, a player who isn't standing at the check's height goes back
/// `back` pixels with the view and the draw, the level's other entities go
/// and wait at their spawns (a `drawn` spawn behind the draw never comes
/// back), and the last `keep` columns drawn go back with the view. A
/// scrolling game's castle mazes (ProcLoopCommand, ExecGameLoopback).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopBack {
    /// Pixels back: a whole number of the draw's steps and of tiles.
    pub back: u32,
    /// Columns behind the draw that go back with the view: the columns the
    /// game's tile buffer holds.
    pub keep: u32,
    pub checks: Vec<LoopCheck>,
}

/// One place a [`LoopBack`] tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopCheck {
    /// The column, in pixels, the draw has reached.
    pub x: u32,
    /// The player's whole pixels down that pass, standing.
    pub y: u32,
}

/// A level's camera settings, for every camera while that level plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelCamera {
    /// The axes it follows along, instead of the camera's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Axis>,
    /// The lead, instead of the camera's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<[Fixed; 2]>,
    /// The most pixels it moves in a frame; without it, it moves at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Fixed>,
    /// While it's more than `step` from where it's going, the followed
    /// entity doesn't move: a game that scrolls in steps and holds the
    /// player meanwhile.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hold_player: bool,
    /// Feature `level.camera.keep_in_view`: the followed entity's bounds
    /// in the view across while this level plays, instead of the camera's
    /// `keep_in_view` and its `keep_in_view_rows`. One game's walk
    /// stops at a stage's own edges ($D99D reads them by $53 from $C1B4):
    /// sprite x 16 to 224 on the first stage, 8 to 232 on the second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_view: Option<[Fixed; 2]>,
    /// Feature `level.camera.keep_in_view_rows`: with `keep_in_view`, other
    /// bounds while the followed entity's row is in a range, as a camera's
    /// `keep_in_view_rows`. One game's $D990 stops a walk left at sprite
    /// x 104 on the third stage's fifth girder as on the first's sixth ($D9C3-$D9DB).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_in_view_rows: Vec<KeepRow>,
}

/// Where the player comes out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Enter {
    pub x: Fixed,
    pub y: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// A pipe or door entered by pressing a direction on it.
    Pipe,
    /// A vine or ladder climbed out of the view.
    Vine,
    /// A pipe or door that skips ahead past the next level.
    Warp,
    /// Walking or falling off an edge of the level.
    Edge,
}

/// Fields of [`LevelCore`]; a test checks the list against the type.
pub const LEVEL_CORE_FIELDS: &[&str] = &[
    "description",
    "grid",
    "tileset",
    "solid_property",
    "kind_property",
    "tile_kinds",
    "tile_surfaces",
    "origin",
    "camera",
    "halfway",
    "layout",
    "empty",
    "tile_size",
    "size",
    "spawn",
    "spawn_objects",
    "spawn_ahead",
    "despawn_behind",
    "despawn_ahead",
    "respawn",
    "spawn_slots",
    "despawn_at",
    "despawn_after_move",
    "spawn_in_order",
    "appear_still",
    "slot_rest",
    "hit_widths",
    "draw",
    "scroll_stop",
    "loop_back",
    "drop_removed",
    "counters",
    "next",
    "exit",
    "present",
];

/// Entities placed in a level: one at `x` and `y`, or one per row of a
/// table slot, with `columns` naming the column each field is read from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spawn {
    /// The entity type.
    pub entity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<Fixed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<Fixed>,
    /// A slot of kind `table`, one entity per row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    /// Field name to the table column it's read from (`x`, `y`, or a
    /// parameter).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub columns: BTreeMap<String, String>,
    /// Per-entity parameters extensions define, such as `patrol_end`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Fixed>,
    /// It appears when the level's `draw` draws the column its x is in,
    /// rather than by `spawn_ahead`, and only if a slot is free then:
    /// a scrolling game's pipe plants, which VerticalPipe makes as it
    /// draws the pipe's first column. Since core 0.4.10.
    #[serde(default, skip_serializing_if = "is_false")]
    pub drawn: bool,
    /// When it appears it is placed this many pixels past the view's last
    /// column along the level's axis, instead of at its x (or y), which is
    /// then only where the view reaches it: a scrolling game's group
    /// enemies, which HandleGroupEnemies starts at the screen's right edge
    /// and 24 pixels apart. Since core 0.4.11.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_edge: Option<Fixed>,
    /// With the level's `appear_still`, it moves on the frame it appears
    /// all the same: a group's members after the first, which
    /// HandleGroupEnemies puts in slots the enemy loop runs later in the
    /// same frame. Since core 0.4.11.
    #[serde(default, skip_serializing_if = "is_false")]
    pub appear_moving: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The entity type it follows (the first one spawned).
    pub follow: String,
    /// The axes it moves along.
    pub axis: Axis,
    /// Width and height of the view in pixels.
    pub size: [u32; 2],
    /// How far the followed entity's position is kept from the view's top
    /// left corner, on each axis it moves along.
    pub lead: [Fixed; 2],
    /// Keeps the view inside the level.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clamp_to_level: bool,
    /// Can move back left (or up). A scrolling game's camera may not.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub scroll_back: bool,
    /// Moves by the followed entity's move instead of keeping it `lead`
    /// from the corner; `lead` places it when a level starts. Since core
    /// 0.4.4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_move: Option<ByMove>,
    /// Since core 0.4.12: the followed entity's whole-pixel place in the
    /// view across stays from the first to the second, checked each frame
    /// after the camera's step, whether the camera moves or not. Past
    /// either, the entity is put back at it, keeping the fraction of its
    /// place, and its speed's whole steps across become 0 unless only the
    /// direction away from that edge is held (its `run` actions). A
    /// scrolling game's ScrollHandler ends in ChkPOffscr and KeepOnscr: 0 and
    /// 239, the screen's right edge less 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_in_view: Option<[i64; 2]>,
    /// Since core 0.4.17: `keep_in_view`'s first bound acts when the place
    /// reaches it, not only past it, so an entity at that edge loses its
    /// speed as one past it does. A scrolling game's GetXOffscreenBits
    /// sets bit 7 from a difference of 0, while the right edge's test
    /// starts a pixel past its bound.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_in_view_touch: bool,
    /// Feature `camera.keep_in_view_turn`: an entity in the air at either
    /// bound (or past it) moving toward it turns around, its speed across
    /// reversed, instead of losing its speed there. One game's jump
    /// ($D547) flips the player's way ($56) at the screen's edge ($D990).
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_in_view_turn: bool,
    /// Feature `camera.keep_in_view_rows`: other bounds for `keep_in_view`
    /// while the followed entity's row is in a range: its whole y on the
    /// ground, and in the air the height it took off from when
    /// `jump.fatal_drop` keeps it (mechanic word 3), else its y. The first
    /// row that holds gives the bounds. One game's edge test $D990 also
    /// stops a walk left on the first stage's sixth girder ($59 = 6) at
    /// sprite x 104, short of the ape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_in_view_rows: Vec<KeepRow>,
}

/// A row of a camera's `keep_in_view_rows`: from `rows[0]` to `rows[1]`
/// (whole pixels down, both in), the bounds are `bounds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeepRow {
    pub rows: [i64; 2],
    pub bounds: [i64; 2],
}

/// A camera that moves forward (right or down) by the followed entity's
/// whole-pixel move this frame, by where the entity was in the view on the
/// frame before, in whole pixels from the view's top left corner: not at
/// all while that place is under `from`, the move less `short_by` (but at
/// least a pixel) from `from`, and the whole move from `full` on. A move
/// back or none doesn't move it. A scrolling game's ScrollHandler is 80,
/// 112 and 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ByMove {
    /// The place in the view, in pixels, where it starts to move.
    pub from: Fixed,
    /// The place where it moves by the whole move.
    pub full: Fixed,
    /// How much less than the move it moves between `from` and `full`.
    pub short_by: Fixed,
    /// Since core 0.4.11: after the followed entity is pushed out of a
    /// wall (a platformer `run.walls` point or `jump.land_depth`), the
    /// camera doesn't move on this many frames less one, from the next.
    /// A scrolling game's ImpedePlayerMove sets SideCollisionTimer to $10,
    /// which ScrollHandler waits for, and DecTimers counts it down at the
    /// start of each frame. The frames left are world state
    /// (`cameras.<name>.hold`).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub push_hold: u32,
    /// Since core 0.4.12: on a frame when a state stops the followed
    /// entity's system (`stops`) and not the camera's, the camera moves as
    /// if the entity had moved by its last move again. A scrolling game's
    /// ScrollHandler reads Player_X_Scroll, which only the player's
    /// movement routines set, so the screen goes on scrolling while the
    /// player shrinks. The last move is world state (`cameras.<name>.move`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_move: bool,
    /// Since core 0.4.23: `push_hold` is a frame timer: it counts down on
    /// every frame the `counters` system runs (not frozen, not stopped by a
    /// state), whether a state stops the camera or not, and on no other.
    /// A scrolling game's DecTimers counts SideCollisionTimer down at the
    /// start of each frame unless TimerControl is set, and ScrollLock, which
    /// stops ScrollHandler, doesn't stop it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hold_with_counters: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Both,
}

/// A state machine: the game's (`rules`) or an entity's (`states`). The
/// current state's first transition whose event fires, or whose time is up,
/// and whose `if` holds, moves it to another state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub initial: String,
    pub states: BTreeMap<String, State>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Nothing in the world moves on a frame that starts with the game, or
    /// any entity, in this state: entering it stops the world from the
    /// next frame, and leaving it starts it again from the next frame.
    /// State machines and timers still run.
    #[serde(default, skip_serializing_if = "is_false")]
    pub freeze: bool,
    /// Since core 0.4.12: a part freeze. These systems (names from
    /// `model.systems` that move things) don't run on a frame that starts
    /// in this state, from the next frame as with `freeze`, while the
    /// others do. A scrolling game's injury: TimerControl stops the enemies
    /// and the frame timers while the player routine runs on its own
    /// schedule. With `freeze` it is ignored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<String>,
    /// Since core 0.4.12: of the systems this state stops (all that move,
    /// with `freeze`), these also stop for the rest of the frame it is
    /// entered in, when they haven't run yet: InjurePlayer sets
    /// TimerControl inside the enemy loop, so the enemy that hurt the player
    /// and the ones after it don't move that frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops_at_once: Vec<String>,
    /// Since core 0.4.12: counters whose `every` changes wait while the
    /// world starts a frame in this state: the frames still count, up to
    /// the change, and the change is made on the first frame after the
    /// state that comes round to it. A scrolling game's RunGameTimer leaves
    /// while the player is below the screen, though DecTimers goes on counting
    /// GameTimerCtrlTimer down to 0.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holds: Vec<String>,
    /// Since core 0.4.12: entering this state keeps the frames counted in
    /// the state before, so its `after` counts from when the earlier state
    /// was entered. A run of states that time one span, such as the parts
    /// of a pause, says each part's end from the span's start.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_time: bool,
    /// Feature `state.stops_machines`: while a frame begins in this state,
    /// the entities' own machines don't run (their time, their
    /// transitions and a `step_word`), as the game machines still do.
    /// One game's Start pause stops the player's routine, its death spin's
    /// counter included, and only the Start check runs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stops_machines: bool,
    /// Feature `state.hides_next`, a game machine's state: entities, each
    /// with a `board_sprite.gone_next`, whose bodies are left out of the
    /// next frame's picture on every frame that ends in this state, as a
    /// game that empties its objects on every frame of a screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hides_next: Vec<String>,
    /// Feature `state.frees_at_once`, a game machine's state: systems that
    /// move things which run for the rest of the frame on which the state
    /// is left, from the system after the one that left it, though the
    /// frame began frozen in it. One game's unpause clears $0516 in the
    /// Start check and then counts the frame timers on that frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frees_at_once: Vec<String>,
    /// Since core 0.4.12, an entity's state only: while a camera `by_move`
    /// follows the entity in this state, it keeps the entity's place in
    /// its view only on frames whose number is a multiple of this, the
    /// frames the entity is drawn. A scrolling game's PlayerGfxHandler
    /// leaves on odd frames while InjuryTimer is set (the blink), before
    /// RenderPlayerSub sets Player_Pos_ForScroll, which ScrollHandler reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_every: Option<u32>,
    /// Since core 0.4.13, an entity's state only: what entering it does to
    /// the entity's standing. `leave` takes it off the ground, as a
    /// scrolling game's ForceInjury sets Player_State to 1 though the
    /// player stays where it is; `land` puts it back on the ground if there is ground
    /// under it, as PlayerBGCollision does on the first frame
    /// PlayerCtrlRoutine runs again, though PlayerMovementSubs doesn't move
    /// the player while it shrinks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<GroundOnEnter>,
    /// Since core 0.4.15, an entity's state only: entering it sets the
    /// entity's speed across and up and down. A scrolling game's
    /// KillPlayer stops the player across and sets its vertical speed to -4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter_speed: Option<[Fixed; 2]>,
    /// Since core 0.4.15, with `enter_speed`: the speed up and down keeps
    /// the fraction below a pixel it had, and only its whole pixels are
    /// set. KillPlayer stores Player_Y_Speed and leaves Player_Y_MoveForce
    /// as it was, so the player's speed is -4 plus the fraction of its last.
    #[serde(default, skip_serializing_if = "is_false")]
    pub enter_keeps_fraction: bool,
    /// Feature `state.step_word`, an entity's state only: on each frame
    /// the entity is in it, frozen or not, its mechanic word 0 (the step
    /// counter of `run.step_cycle`) goes up by one, back to 0 at this, before
    /// its transitions are tested. One game's death spin calls $D9E6
    /// every frame, so $88 goes on counting while the world stands still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_word: Option<u32>,
    /// An entity's state only: the entity's fields while in this state,
    /// written as the entity's own are (`hitbox = { ... }`,
    /// `walk = { speed = 2 }`). Tables merge into the entity's, key by key,
    /// and other values replace its.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(with = "BTreeMap<String, serde_json::Value>")]
    pub set: BTreeMap<String, toml::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transition: Vec<Transition>,
}

/// What entering a state does to an entity's standing (core 0.4.13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GroundOnEnter {
    Leave,
    Land,
}

/// Exactly one of `on` and `after`, or, in an entity's machine, `below`
/// (with or without `after`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub to: String,
    /// An event (docs/model.md lists them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// Frames after entering the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u32>,
    /// Feature `transition.after_from`: the frames from a value, in place
    /// of `after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_from: Option<AfterFrom>,
    /// Since core 0.4.12, with `after`: once the time is up, it is taken
    /// only on a frame whose number (the frame count from power-on) is a
    /// multiple of this. A scrolling game's HandleChangeSize steps the
    /// shrink on frames whose FrameCounter is a multiple of 4, so its end
    /// depends on that counter's phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<u32>,
    /// Feature `transition.align_to`, with `after`: once the time is up, it is taken
    /// only on a frame whose counter's first `every` clock has just come
    /// round (its count is 0), so the state lasts to a beat that clock
    /// keeps. A scrolling game's lives screen waits for ScreenTimer, an
    /// interval timer DecTimers counts down once every 21 frames, when
    /// IntervalTimerControl runs out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_to: Option<String>,
    /// Feature `transition.below`, in an entity's machine: taken once the entity's
    /// y is at or past this (and its `after` is up, with one). A scrolling
    /// game's PlayerHole ends a death once Player_Y_HighPos reaches 4,
    /// however high the player was hit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Fixed>,
    /// Feature `transition.word`, in an entity's machine with `after`:
    /// taken only on a frame on which one of the entity's mechanic words
    /// is in this range. One game's death spin ends on the frame $88
    /// comes round to 4, 120 frames or more after it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<WordTest>,
    /// Feature `transition.pressed`, without `on`: taken on a frame on
    /// which this input action is newly pressed (held, and not on the
    /// frame before), and with `after` only once that many frames have
    /// passed in the state. One game's Start pauses the game, and
    /// unpauses it once the pause's 64-frame timer ($0517) has run out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed: Option<String>,
    /// Feature `transition.held`, without `on` or `pressed`: taken on every
    /// frame on which this input action is held, and with `after` only
    /// once that many frames have passed in the state. One game's title
    /// sets its idle timer to 64 on each frame Select is held ($C95D).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// Feature `transition.released`, without `on`, `pressed` or `held`:
    /// taken on the frame this input action is let go (held on the frame
    /// before, not now), and with `after` only once that many frames have
    /// passed in the state. A slingshot that fires as its button comes
    /// up; a coin switch counted as it opens, with a `change:` action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
    /// Feature `action.set_from`: counters set as the transition is taken,
    /// before its `do`, each to a value read from the original's data or
    /// the largest of several (a settings table's byte and a number a
    /// profile changes), so the model holds no number of the ROM's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set_from: Vec<SetFrom>,
    /// A condition that must also hold.
    #[serde(default, rename = "if", skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
    /// Feature `contact.reach`, in an entity's machine without `on`: taken
    /// when a body of another entity is within reach ([`crate::objects`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<crate::objects::Reach>,
    /// Feature `transition.past_bound`, in an entity's machine without
    /// `on`: taken once the body's x is past a bound from a table row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub past: Option<crate::objects::Past>,
    /// Feature `machine.after_from_word`, in an entity's machine: taken
    /// only while this field of the body is above 0, and taking it lowers
    /// the field by one, a count of turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_down: Option<String>,
    /// Feature `spawn.first_free_slot`, in an entity's machine: taking it
    /// makes a body in the first free slot, from this body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<crate::objects::SlotSpawn>,
    /// Feature `bodies.set_where`: writes to every live body of an entity
    /// that passes tests, made as the transition is taken, before its `do`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set_where: Vec<crate::objects::SetWhere>,
    /// Actions to take on the way (docs/model.md lists them).
    #[serde(default, rename = "do", skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
}

/// Feature `action.set_from`: a counter set to the largest of `from`'s
/// values as a transition is taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetFrom {
    pub counter: String,
    /// One value or more: the counter takes the largest.
    pub from: Vec<ValueFrom>,
}

/// A number from the model or the original's data: exactly one of
/// `value`, `imm` (with `code`) and `table` (with `row`). Read once, as
/// the model loads (features `action.set_from` and `counter.carry`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueFrom {
    /// A number of the model's: a parameter a profile's switch can
    /// change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    /// The byte at this address of the ROM's code, read from the `code`
    /// slots as a scene's `imm` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imm: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// A column of a `table` slot, `SLOT.COLUMN`, at `row`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
}

/// A comparison of a counter with a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub counter: String,
    pub cmp: Cmp,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Cmp {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = "==")]
    Eq,
    #[serde(rename = "!=")]
    Ne,
    #[serde(rename = ">=")]
    Ge,
    #[serde(rename = ">")]
    Gt,
}

impl Cmp {
    pub fn holds(self, a: i64, b: i64) -> bool {
        match self {
            Self::Lt => a < b,
            Self::Le => a <= b,
            Self::Eq => a == b,
            Self::Ne => a != b,
            Self::Ge => a >= b,
            Self::Gt => a > b,
        }
    }
}

/// Feature `cost.frame`: a frame's CPU cycles in the original, `base`
/// plus each term whose tests hold, times the bodies of its `per` kind
/// that pass its `per_tests` when it has one. The simulation sums it at the end of each
/// frame, before the `hook_last` hooks, adds what the hooks added
/// (`ExtCx::add_cycles`), and a hook reads the sum
/// (`ExtCx::frame_cycles`): one game's idle loop steps its random
/// register in the cycles the frame's work leaves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Cycles every frame.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub base: i64,
    /// The terms, each a routine's part or a branch of one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<CostTerm>,
}

/// One term of a [`Cost`]: `cycles` on a frame every test holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CostTerm {
    /// The routine or branch it stands for, by the code's address, and
    /// why: informative.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub routine: String,
    pub cycles: i64,
    /// Each must hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<CostTest>,
    /// An entity kind: the term counts once for each active body of it
    /// that passes `per_tests`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per: Option<String>,
    /// Tests on each body of `per`: its `ext` words (`word`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub per_tests: Vec<CostTest>,
}

/// A test of a [`CostTerm`]: one thing it reads, in a range.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CostTest {
    /// A counter, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// With `counter`: read as the frame started (`start`, the default) or
    /// as it ends (`end`), for a routine that runs before or after the
    /// frame's other work changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// An input action held this frame (1) or not (0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
    /// An input action held the frame before (1) or not (0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_before: Option<String>,
    /// Feature `cost.frame_pad`: an input action's bits on controller 1 as
    /// pressed this frame (1) or not (0), before `keep_direction`, a turn's
    /// controller or a hook's held actions: the pad a controller routine
    /// reads, which runs on every frame of an attract demo too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    /// A game machine's state (`machine:state`) as the frame started: 1 in
    /// it, 0 not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// In `per_tests`: the body's `ext` word, 0 to 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<u8>,
    /// The value is at least this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i64>,
    /// The value is below this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<i64>,
}

/// A number the game keeps: score, coins, lives, time. It starts at
/// `start` when the game does, and a level's `counters` set it when the
/// level starts; restarting a level leaves it alone otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Counter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: i64,
    /// What changes it, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub change: Vec<Change>,
    /// It never goes below this. Reaching it fires `<counter>.reached_min`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    /// It never goes above this: a change past it stops at it, or with
    /// `wrap`, goes on from `min` (or 0) and fires `<counter>.wrapped`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub wrap: bool,
    /// Its `every` changes go on counting while the world is frozen
    /// (a scrolling game's color rotation, which runs while the player dies).
    /// Since core 0.4.8.
    #[serde(default, skip_serializing_if = "is_false")]
    pub runs_when_frozen: bool,
    /// Since core 0.4.20: the counter is a shift register: it steps every frame the `counters`
    /// system runs (a scrolling game's PseudoRandomBitReg, which the NMI
    /// rotates every frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<CounterShift>,
    /// Feature `counter.restarts_clock`: a level start that sets the counter (the level's
    /// `counters`) also starts its `every` clocks over, as a scrolling
    /// game's InitializeArea clears GameTimerCtrlTimer with the other frame
    /// timers when an area starts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub restarts_clock: bool,
    /// Feature `counter.high_of`: the counter keeps the highest value the
    /// named counter has had, raised as that one changes, as a top score
    /// does (one game's $21-$23, which $D03E raises from the score after
    /// every award).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_of: Option<String>,
    /// Feature `counter.kept`: the counter outlasts a power-off, as a high
    /// score table does. The simulation never reads this; a player keeps
    /// the counter's value where it plays (the browser's storage) and puts
    /// it back at the game's start (`gp_present::shell::kept`). A clip,
    /// a score and a comparison start from the state they are given.
    #[serde(default, skip_serializing_if = "is_false")]
    pub kept: bool,
    /// Feature `counter.of_state`: the counter is a number for each state
    /// of a game machine, and 0 in a state not listed. Nothing else
    /// changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of_state: Option<OfState>,
    /// Feature `counter.time_of`: the counter is the frames a game machine
    /// has been in its state. Nothing else changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_of: Option<TimeOf>,
    /// Feature `counter.carry`: on reaching a limit the counter goes back
    /// to 0 and adds to another counter, within that counter's `max`, as
    /// coins make a credit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<Carry>,
    /// Feature `test.any_body`: the counter is the number of an entity's
    /// live bodies that pass tests on their fields. Nothing else changes
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_of: Option<crate::objects::CountOf>,
}

/// Feature `counter.carry`: where a counter carries, and at what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Carry {
    /// The counter it adds to.
    pub to: String,
    /// The limit: a change that brings the counter to it or past puts it
    /// back to 0 and carries. A number (a parameter a profile can
    /// change), a code byte or a table's row.
    pub at: ValueFrom,
    /// What the carry adds to `to`. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<ValueFrom>,
}

/// A counter that says which state a game machine is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfState {
    /// The machine, a name of `rules`.
    pub machine: String,
    /// The counter's value in each state named.
    pub values: BTreeMap<String, i64>,
    /// `start` (the default): the state as the frame starts, so the frame
    /// a state is entered still reads the one before. `end`: the state as
    /// the frame ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// A counter that is a game machine's time in its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeOf {
    pub machine: String,
    /// `start` (the default) or `end`, as [`OfState::at`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// Where a transition's frames come from (feature
/// `transition.after_from`): exactly one of `imm`, `table` and `counter`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AfterFrom {
    /// The byte at this address of the ROM's code, read from the `code`
    /// slots as a scene's `imm` is. A game machine's transition only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imm: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// A column of a `table` slot, `SLOT.COLUMN`, at `row`. A game
    /// machine's transition only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub row: u32,
    /// A counter, read as the transition is tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Feature `machine.after_from_word`, an entity's machine: a field of
    /// the body (`word0.b1`), read as the transition is tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// With `field` and `by`: the field is read from the body of this
    /// entity (one with `slot_order`) whose slot number is the body's `by`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// A linear feedback shift register in a counter's low `bits` bits: each
/// step moves them one bit down, and the top bit becomes the exclusive-or of
/// the old bits at `taps`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CounterShift {
    pub bits: u32,
    pub taps: Vec<u32>,
}

/// One way a counter changes: when an event fires, or every so many
/// frames. Exactly one of `on` and `every`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// Frames between changes, counted in the `counters` system while
    /// nothing freezes the world (or always, with the counter's
    /// `runs_when_frozen`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    /// How much it changes by.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub by: i64,
    /// Since core 0.4.13, with `on`: only an event that concerns an entity
    /// of one of these kinds changes it. Default any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<String>,
    /// Since core 0.4.13, with `on`: the change is made this many frames
    /// after the event, counted every frame, frozen or not, from the next
    /// one. A scrolling game adds an enemy's points when its floatey
    /// number's timer, set to $30 by SetupFloateyNumber, reads $2b in
    /// FloateyNumbersRoutine, 5 frames after the kill. Default 0, at once.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub after: u32,
    /// Feature `change.if`, with `on`: the event changes the counter only
    /// while this counter condition holds, tested as the event fires.
    /// One game's points routine ($D008) adds nothing while the attract
    /// demo plays ($58), though the points sprite still shows.
    #[serde(default, rename = "if", skip_serializing_if = "Option::is_none")]
    pub guard: Option<Guard>,
}

/// Where a fact comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: Source,
    /// How sure, in percent.
    pub confidence: u8,
    /// What supports it: files with line numbers, baselines, recordings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<Ref>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Measured by the pipeline from recordings.
    Observed,
    /// Proposed by an agent.
    Inferred,
    /// Said by a person, in words or in the game's own source.
    Stated,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Inferred => "inferred",
            Self::Stated => "stated",
        }
    }
}

/// One piece of support. `at` is `path:line` for a file in the repo, which
/// `gp model check` checks, or any other reference (a recording ID).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ref {
    pub at: String,
    /// A pinned download the file is in rather than the repo, as
    /// `<name>@<revision>`, such as `rooftopdis@7e8e9777`: `at` is then a path
    /// within it.
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// Text the line must contain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_zero_pair(p: &[i32; 2]) -> bool {
    *p == [0, 0]
}
fn is_true(b: &bool) -> bool {
    *b
}
fn yes() -> bool {
    true
}
fn is_zero(n: &i64) -> bool {
    *n == 0
}
fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}
fn is_one(n: &i64) -> bool {
    *n == 1
}
fn one() -> i64 {
    1
}
fn is_one_u32(n: &u32) -> bool {
    *n == 1
}
fn one_u32() -> u32 {
    1
}

/// Splits a table into its core fields and the rest, which go to the
/// extensions.
fn split(table: toml::Table, core: &[&str]) -> (toml::Table, toml::Table) {
    table
        .into_iter()
        .partition(|(k, _)| core.contains(&k.as_str()))
}

fn merge<C: Serialize, E: Serialize>(core: &C, ext: &E) -> Result<toml::Table, String> {
    let mut t = toml::Table::try_from(core).map_err(|e| e.to_string())?;
    let ext = toml::Table::try_from(ext).map_err(|e| e.to_string())?;
    for (k, v) in ext {
        t.insert(k, v);
    }
    Ok(t)
}

macro_rules! extended {
    ($ty:ident, $core:ident, $fields:ident, $ext:path, $td:path, $td_names:expr, $what:literal) => {
        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                use serde::de::Error;
                let (core, ext) = split(toml::Table::deserialize(d)?, $fields);
                // The top-down extension's keys go to it, the rest to the
                // platformer's; their names never overlap.
                let (td, ext) = split(ext, $td_names);
                let core = toml::Value::Table(core).try_into::<$core>().map_err(|e| D::Error::custom(e.message().to_owned()))?;
                let platformer = toml::Value::Table(ext).try_into::<$ext>().map_err(|e| {
                    D::Error::custom(format!(
                        "{} (a key that isn't a core {} field must be a component of a declared extension)",
                        e.message(),
                        $what
                    ))
                })?;
                let topdown = toml::Value::Table(td).try_into::<$td>().map_err(|e| {
                    D::Error::custom(format!("{} (in the top-down extension's {} fields)", e.message(), $what))
                })?;
                Ok(Self { core, platformer, topdown })
            }
        }

        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let mut t = merge(&self.core, &self.platformer).map_err(serde::ser::Error::custom)?;
                let td = toml::Table::try_from(&self.topdown).map_err(serde::ser::Error::custom)?;
                t.extend(td);
                t.serialize(s)
            }
        }

        impl JsonSchema for $ty {
            fn schema_name() -> Cow<'static, str> {
                stringify!($ty).into()
            }
            fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
                let mut schema = $core::json_schema(generator);
                schema.insert(
                    "description".into(),
                    concat!(
                        "Core ",
                        $what,
                        " fields. Other keys are components of the genre extensions the model declares, each checked against its extension's schema."
                    )
                    .into(),
                );
                schema.insert("additionalProperties".into(), true.into());
                schema
            }
        }
    };
}

extended!(
    Entity,
    EntityCore,
    ENTITY_CORE_FIELDS,
    platformer::EntityComponents,
    topdown::EntityComponents,
    topdown::EXTENSION.entity_components,
    "entity"
);
extended!(
    Level,
    LevelCore,
    LEVEL_CORE_FIELDS,
    platformer::LevelFields,
    topdown::LevelFields,
    topdown::EXTENSION.level_fields,
    "level"
);

#[cfg(test)]
mod device_tests {
    use super::{Button, Device};

    #[test]
    fn each_device_gives_its_buttons_their_runtime_bits() {
        assert_eq!(Device::NesPad.bit(Button::A), Some(1));
        assert_eq!(Device::NesPad.bit(Button::Right), Some(0x80));
        assert_eq!(Device::NesPad.bit(Button::Coin), None);
        // gp-arcade's order: coin, start, right, left, down, up, tap.
        assert_eq!(Device::Arcade.bit(Button::Coin), Some(1));
        assert_eq!(Device::Arcade.bit(Button::Start1), Some(2));
        assert_eq!(Device::Arcade.bit(Button::Up), Some(0x20));
        assert_eq!(Device::Arcade.bit(Button::Button1), Some(0x40));
        assert_eq!(Device::Arcade.bit(Button::A), None);
        // The lanes take the bits of a pad's left, down, up and right.
        for (lane, pad) in [
            (Button::Lane1, Button::Left),
            (Button::Lane2, Button::Down),
            (Button::Lane3, Button::Up),
            (Button::Lane4, Button::Right),
        ] {
            assert_eq!(Device::Lanes4.bit(lane), Device::NesPad.bit(pad));
        }
        assert_eq!(Device::Lanes4.bit(Button::A), Some(1));
        assert_eq!(Device::Lanes4.bit(Button::Left), None);
    }
}
