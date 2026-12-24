//! Model baselines: a scripted input that plays one level of a model in
//! the interpreter, with the digest of its state hashes and the values
//! some model paths must have (docs/originals.md). They are the
//! baselines of a game that has no ROM, such as an original template, or
//! of a variant whose own play is recorded: they run on the model alone,
//! never on a console.
//!
//! A baseline names its level, and the model is started there (its
//! `start_level` set to it) so each level has a baseline of its own.

use std::path::Path;

use gp_evidence::frame_hashes::{self, FrameHash};
use gp_evidence::{Hash, InputLog};
use gp_model::Model;
use gp_runtime::InputFrame;
use serde::{Deserialize, Serialize};

use crate::Interp;

/// The format's version.
pub const FORMAT: &str = "0.1.0";
/// The format of one whose holds include an analog axis or the pointer
/// (`left_x=52@10-60`, `press=120,88@30-34`), and otherwise as [`FORMAT`].
pub const FORMAT_ANALOG: &str = "0.2.0";

/// The directory a template keeps its model baselines in.
pub const DIR: &str = "baselines";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelBaseline {
    pub format: String,
    /// The model's `model.name`.
    pub model: String,
    /// The level the run starts in.
    pub level: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// How the input was made: `search` (`gp interp reach --record`) or
    /// `hand`.
    pub recorded: String,
    pub frames: usize,
    /// Button spans, as `gp input-log generate --hold` takes them.
    pub holds: Vec<String>,
    /// The digest `gp interp run` prints for this input, from the level.
    pub digest: String,
    #[serde(default, rename = "expect", skip_serializing_if = "Vec::is_empty")]
    pub expects: Vec<Expect>,
}

/// A model path's value, as `gp interp run` prints it, after `frame`
/// frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub frame: usize,
    pub path: String,
    pub equals: String,
}

impl ModelBaseline {
    pub fn parse(text: &str) -> Result<Self, String> {
        let b: ModelBaseline = toml::from_str(text).map_err(|e| e.to_string())?;
        if ![FORMAT, FORMAT_ANALOG].contains(&b.format.as_str()) {
            return Err(format!(
                "format {} isn't {FORMAT} or {FORMAT_ANALOG}, the ones this gp reads",
                b.format
            ));
        }
        if b.format == FORMAT && format_of(&b.holds) != FORMAT {
            return Err(format!(
                "holds with an axis or the pointer need format {FORMAT_ANALOG}"
            ));
        }
        if let Some(e) = b.expects.iter().find(|e| e.frame > b.frames) {
            return Err(format!(
                "expect at frame {} is past the run's {} frames",
                e.frame, b.frames
            ));
        }
        Ok(b)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn to_toml(&self, comment: &str) -> String {
        let mut out = String::new();
        for line in comment.lines() {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&toml::to_string(self).expect("a baseline serializes"));
        out
    }

    pub fn input(&self) -> Result<InputLog, String> {
        let holds: Vec<&str> = self.holds.iter().map(String::as_str).collect();
        gp_evidence::input_log::generate(self.frames, &holds).map_err(|e| e.to_string())
    }
}

/// The input of a baseline file of either kind, and the level it starts in
/// when it names one: a game's own model baseline ([`ModelBaseline`], which
/// has a `format`) or a baseline recorded on a ROM
/// ([`gp_evidence::baseline::Baseline`], which has a `schema`).
pub fn read_input(path: &Path) -> Result<(InputLog, Option<String>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let own = text
        .parse::<toml::Table>()
        .is_ok_and(|t| t.contains_key("format") && !t.contains_key("schema"));
    let at = |e: String| format!("{}: {e}", path.display());
    if own {
        let b = ModelBaseline::parse(&text).map_err(at)?;
        let log = b.input().map_err(at)?;
        return Ok((log, Some(b.level)));
    }
    let b = gp_evidence::baseline::Baseline::parse(&text, path).map_err(|e| {
        let why = std::error::Error::source(&e).map_or(String::new(), |s| format!(": {s}"));
        format!("{e}{why}")
    })?;
    Ok((b.input().map_err(|e| at(e.to_string()))?, None))
}

/// The format a baseline with these holds is written in: [`FORMAT`] unless
/// one is of an axis or the pointer.
pub fn format_of(holds: &[String]) -> &'static str {
    if holds.iter().any(|h| gp_evidence::analog::is_span(h)) {
        FORMAT_ANALOG
    } else {
        FORMAT
    }
}

/// Button spans for a run of controller 1 buttons, one span per button
/// per stretch it's held, in the order they start.
pub fn holds_from_buttons(buttons: &[u8]) -> Vec<String> {
    const NAMES: [(u8, &str); 8] = [
        (gp_evidence::input_log::button::A, "a"),
        (gp_evidence::input_log::button::B, "b"),
        (gp_evidence::input_log::button::SELECT, "select"),
        (gp_evidence::input_log::button::START, "start"),
        (gp_evidence::input_log::button::UP, "up"),
        (gp_evidence::input_log::button::DOWN, "down"),
        (gp_evidence::input_log::button::LEFT, "left"),
        (gp_evidence::input_log::button::RIGHT, "right"),
    ];
    let mut spans: Vec<(usize, String)> = Vec::new();
    for (bit, name) in NAMES {
        let mut start = None;
        for (i, b) in buttons.iter().chain(std::iter::once(&0)).enumerate() {
            match (b & bit != 0, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    spans.push((s, format!("{name}@{s}-{}", i - 1)));
                    start = None;
                }
                _ => {}
            }
        }
    }
    spans.sort();
    spans.into_iter().map(|(_, s)| s).collect()
}

/// What a run of a baseline's input gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub digest: String,
    /// Each expectation's value, as printed, in the baseline's order.
    pub got: Vec<Option<String>>,
    /// Every model path's value after the last frame, as printed.
    pub last: Vec<(String, String)>,
}

/// The model started at `level`.
pub fn at_level(model: &Model, level: &str) -> Result<Model, String> {
    if !model.levels.contains_key(level) {
        return Err(format!("the model has no level `{level}`"));
    }
    let mut m = model.clone();
    m.model.start_level = Some(level.to_owned());
    Ok(m)
}

/// A runtime that can answer a baseline's reads: a model run through its
/// game's module or the interpreter.
pub trait Runs: gp_runtime::Runtime {
    fn run_spec(&self) -> &gp_sim::Spec;
    fn run_world(&self) -> gp_sim::World;
}

impl Runs for Interp {
    fn run_spec(&self) -> &gp_sim::Spec {
        self.spec()
    }
    fn run_world(&self) -> gp_sim::World {
        self.world().clone()
    }
}

/// Runs `input` on a runtime already at the level's start (a model edited by
/// [`at_level`]), reading the values of `expects` at their frames.
pub fn run_on<R: Runs>(rt: &mut R, input: &InputLog, expects: &[Expect]) -> Result<Run, String> {
    let hash = |rt: &R| {
        let h = Hash::from_bytes(rt.run_world().hash());
        FrameHash { state: h, ram: h }
    };
    let values = |rt: &R| -> Vec<(String, String)> {
        crate::state::leaves(rt.run_spec(), &rt.run_world())
            .iter()
            .map(|(p, v)| (gp_model::path::display(p), crate::mapping::show(v)))
            .collect()
    };
    let mut got = vec![None; expects.len()];
    let read = |frame: usize, rt: &R, got: &mut Vec<Option<String>>| {
        if expects.iter().any(|e| e.frame == frame) {
            let v = values(rt);
            for (i, e) in expects.iter().enumerate() {
                if e.frame == frame {
                    got[i] = v.iter().find(|(p, _)| *p == e.path).map(|(_, x)| x.clone());
                }
            }
        }
    };
    let mut hashes = vec![hash(rt)];
    read(0, rt, &mut got);
    for (i, f) in input.frames.iter().enumerate() {
        rt.step(std::slice::from_ref(&InputFrame::from(f)))?;
        hashes.push(hash(rt));
        read(i + 1, rt, &mut got);
    }
    Ok(Run {
        digest: Hash::of(&frame_hashes::encode(&hashes)).to_string(),
        got,
        last: values(rt),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_round_trip_through_the_input_log() {
        use gp_evidence::input_log::button::{A, B, RIGHT};
        let buttons = [0, RIGHT, RIGHT | B, RIGHT | B | A, A, 0, RIGHT];
        let holds = holds_from_buttons(&buttons);
        assert_eq!(holds, ["right@1-3", "b@2-3", "a@3-4", "right@6-6"]);
        let refs: Vec<&str> = holds.iter().map(String::as_str).collect();
        let log = gp_evidence::input_log::generate(buttons.len(), &refs).unwrap();
        let back: Vec<u8> = log.frames.iter().map(|f| f.pads[0]).collect();
        assert_eq!(back, buttons);
    }

    /// Either kind of baseline is read by one call: a game's own with its
    /// level, one recorded on a ROM with none.
    #[test]
    fn a_baseline_of_either_kind_gives_its_input() {
        let d = tempfile::tempdir().unwrap();
        let (own, rom) = (d.path().join("own.toml"), d.path().join("rom.toml"));
        std::fs::write(
            &own,
            "format = \"0.2.0\"\nmodel = \"m\"\nlevel = \"two\"\nrecorded = \"hand\"\n\
             frames = 5\nholds = [\"press=3,4@1-2\"]\ndigest = \"\"\n",
        )
        .unwrap();
        let zeros = "0".repeat(64);
        std::fs::write(
            &rom,
            format!(
                "schema = 0\nsha256 = \"{zeros}\"\nframes = 4\nholds = [\"a@1-2\"]\n\
                 frame_hashes = \"{zeros}\"\nlag_frames = 0\n"
            ),
        )
        .unwrap();
        let (log, level) = read_input(&own).unwrap();
        assert_eq!((log.frames.len(), level.as_deref()), (5, Some("two")));
        assert!(log.frames[1].analog.pointer.is_some_and(|p| p.down));
        let (log, level) = read_input(&rom).unwrap();
        assert_eq!((log.frames.len(), level), (4, None));
        std::fs::write(&own, "format = \"0.1.0\"\n").unwrap();
        assert!(read_input(&own).unwrap_err().contains("own.toml"));
    }

    #[test]
    fn a_baseline_round_trips_and_refuses_late_expectations() {
        let b = ModelBaseline {
            format: FORMAT.into(),
            model: "m".into(),
            level: "one".into(),
            description: Some("d".into()),
            recorded: "hand".into(),
            frames: 10,
            holds: vec!["right@0-9".into()],
            digest: "x".into(),
            expects: vec![Expect {
                frame: 10,
                path: "rules.game.state".into(),
                equals: "won".into(),
            }],
        };
        let text = b.to_toml("A comment");
        assert!(text.starts_with("# A comment\n"));
        assert_eq!(ModelBaseline::parse(&text).unwrap(), b);
        // An axis' span needs the format that has them.
        let analog = text.replace("right@0-9", "left_x=52@0-9");
        assert!(
            ModelBaseline::parse(&analog)
                .unwrap_err()
                .contains(FORMAT_ANALOG)
        );
        let analog = ModelBaseline::parse(&analog.replace(FORMAT, FORMAT_ANALOG)).unwrap();
        assert_eq!(format_of(&analog.holds), FORMAT_ANALOG);
        assert_eq!(analog.input().unwrap().frames[9].analog.axes[0], 52);
        let late = text.replace("frame = 10", "frame = 11");
        assert!(ModelBaseline::parse(&late).is_err());
    }
}
