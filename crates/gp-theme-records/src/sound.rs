//! A theme's sound record (GitHub issue 179): the shape of the picture
//! record ([`crate::picture`]) for a sound, so a sound can be made again
//! the way a picture is. No theme has a sound of its own yet; this is the
//! format alone, `THEME-src/sounds/ID.toml`, `gp-sound 1`.
//!
//! - `id`: the sound's name, the file's too.
//! - `[plays]`: the game's sound roles it stands for, by the kit's names.
//! - `[source]`: where its samples came from: `prompt` (a call to a sound
//!   model, with the model and its version, the words, the references by
//!   hash, every setting sent and the seed where the model takes one),
//!   `derived` (other sounds and the steps alone) or `adopted` (a file
//!   kept as the theme ships it).
//! - `[[step]]` and `[[output]]`: the post-steps that turn the source into
//!   the theme's files, and the files with their hashes.
//! - `[approved]` and `[kept]`: the approval, with gp's version, and the
//!   decision that an adopted sound stays as it ships.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::element::{Adopted, ApprovedOutput, Input, Kept, Reference};

/// A sound's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sound {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<Plays>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, rename = "step", skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Output>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<Kept>,
}

/// The game's sound roles a sound stands for, by the kit's names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plays {
    pub roles: Vec<String>,
}

/// Where a sound's samples came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A paid call to a sound model.
    Prompt(Prompt),
    /// Made from other sounds by the steps alone.
    Derived(Derived),
    /// A file the theme ships that gp cannot make again.
    Adopted(Adopted),
}

/// All a regenerate sends again: as a picture's prompt source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub prompt: String,
    /// The call's key in the run's ledger.
    pub call: String,
    /// The result's sha256.
    pub result: String,
    /// Every setting the call sent, by name (length, format and the like).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, String>,
    #[serde(default, rename = "reference", skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
}

/// The sounds the steps start from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    #[serde(default, rename = "input", skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
}

/// One post-step of a sound, of a closed set. `on` and `as` as a
/// picture's step's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// The part from `start_ms` to `end_ms`.
    Trim {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        start_ms: u32,
        end_ms: u32,
    },
    /// Louder or softer, in thousandths (1000 as it is).
    Gain {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        thousandths: u32,
    },
    /// Faded in and out over so many milliseconds.
    Fade {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        on: String,
        #[serde(default, rename = "as", skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default)]
        in_ms: u32,
        #[serde(default)]
        out_ms: u32,
    },
}

/// One file a sound record writes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    /// The file, from the theme's `theme/` folder.
    pub file: String,
    /// The sound it is: `source`, an input's name, a step's `as`, or
    /// `shipped`.
    pub from: String,
    /// Its length in milliseconds.
    pub ms: u32,
    pub sha256: String,
    /// The roles it plays for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feeds: Vec<String>,
}

/// The approval: when, by which gp, and each output's hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gp: String,
    #[serde(default, rename = "output", skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<ApprovedOutput>,
}

/// A sound record as its file's text.
pub fn to_text(s: &Sound) -> Result<String, String> {
    record_format::toml_text(Kind::Sound, s)
}

/// A sound record from its file's text: an unknown field, kind or step
/// is refused by name.
pub fn from_text(text: &str) -> Result<Sound, String> {
    let (_, t) = record_format::toml_table(Kind::Sound, text)?;
    t.try_into()
        .map_err(|e: toml::de::Error| e.to_string().trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sound {
        Sound {
            id: "jump".into(),
            note: "The hop's jump.".into(),
            plays: Some(Plays {
                roles: vec!["sfx.jump".into()],
            }),
            source: Some(Source::Prompt(Prompt {
                model: "a-sound-model".into(),
                model_version: "2026-12".into(),
                seed: Some(7),
                prompt: "A short soft boing.".into(),
                call: "sound:jump@1".into(),
                result: "a".repeat(64),
                settings: BTreeMap::from([("seconds".to_owned(), "1".to_owned())]),
                references: Vec::new(),
            })),
            steps: vec![
                Step::Trim {
                    on: String::new(),
                    name: "cut".into(),
                    start_ms: 0,
                    end_ms: 400,
                },
                Step::Fade {
                    on: String::new(),
                    name: "soft".into(),
                    in_ms: 0,
                    out_ms: 50,
                },
                Step::Gain {
                    on: String::new(),
                    name: String::new(),
                    thousandths: 800,
                },
            ],
            outputs: vec![Output {
                file: "sound/jump.wav".into(),
                from: "soft".into(),
                ms: 400,
                sha256: "b".repeat(64),
                feeds: vec!["sfx.jump".into()],
            }],
            approved: Some(Approval {
                at_ms: 1,
                gp: "0.1.2".into(),
                outputs: vec![ApprovedOutput {
                    file: "sound/jump.wav".into(),
                    sha256: "b".repeat(64),
                }],
            }),
            kept: None,
        }
    }

    /// GitHub issue 179: a sound record of the picture record's shape is
    /// written with its format line and read back the same, and an
    /// unknown field is refused by name.
    #[test]
    fn a_sound_record_round_trips_and_refuses_an_unknown_field() {
        let s = sample();
        let t = to_text(&s).unwrap();
        assert!(t.starts_with("format = \"gp-sound 1\"\n"), "{t}");
        assert_eq!(from_text(&t).unwrap(), s);
        assert_eq!(to_text(&from_text(&t).unwrap()).unwrap(), t);
        let e = from_text(&t.replace("ms = 400", "seconds = 1")).unwrap_err();
        assert!(e.contains("seconds"), "{e}");
    }
}
