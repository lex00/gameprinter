//! A chart of presses (docs/moves.md, "A chart of presses"; GitHub issue
//! 453): the taps a routine wants of the player over its song, each in a
//! lane at a time in beats, and for a tap that is held how long. A routine
//! names its charts, one for each difficulty, and `gp move routine --table`
//! writes them as the game's third table.
//!
//! This file is the format and its check. What makes a chart from a song
//! is beside it (`chart_make.rs`; GitHub issue 454).

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------
// The format: `gp-chart 1`.
// ---------------------------------------------------------------------

pub(crate) const FORMAT: &str = "gp-chart 1";

/// A chart file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Chart {
    pub format: String,
    /// The song's file as given and its sha256, as the beats file keeps
    /// them. An empty sha256 is a chart written by hand: nothing is held
    /// to it.
    pub song: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    /// The beats file (`gp move beats`) the taps' times count, and its
    /// sha256, empty likewise.
    pub beats: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub beats_sha256: String,
    /// How many lanes: a tap's lane is 0 up to this.
    pub lanes: usize,
    /// A word for how hard it is (`easy`, `medium`, `hard`), for a person
    /// and a game's menu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level: String,
    /// What made it and from which seed, for a chart a command made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub made_by: String,
    /// The taps, in any order.
    #[serde(default)]
    pub tap: Vec<Tap>,
}

/// One press the chart wants.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tap {
    /// When, in beats from the song's first beat: 16.5 is half way from
    /// the seventeenth beat to the next.
    pub at: f64,
    /// Its lane, from 0.
    pub lane: usize,
    /// How long it is held, in beats. Default 0: a tap.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hold: f64,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl Chart {
    /// The chart of `file`, its format checked. [`Chart::fault`] checks
    /// its taps.
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let c: Self = toml::from_str(&text)
            .with_context(|| format!("{} is no chart file", file.display()))?;
        if c.format != FORMAT {
            bail!(
                "{}: format is {:?}, not {FORMAT:?}",
                file.display(),
                c.format
            );
        }
        Ok(c)
    }

    /// The chart as its file's text, for what makes one.
    #[allow(dead_code)]
    pub fn text(&self) -> Result<String> {
        toml::to_string(self).context("writing a chart")
    }

    /// The taps by time, then lane: the order a table has them in.
    pub fn sorted(&self) -> Vec<Tap> {
        let mut taps = self.tap.clone();
        taps.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.lane.cmp(&b.lane)));
        taps
    }

    /// The first thing wrong with it over a song of `beats` beats: None
    /// for a chart a game can play. It has a lane at least; every tap is in
    /// a lane below `lanes`, on the song (from its first beat to its last,
    /// a hold's end too) and held 0 beats or more; and no two taps of a
    /// lane are at once, a held one counting to its end.
    pub fn fault(&self, beats: usize) -> Option<String> {
        if self.lanes == 0 {
            return Some("a chart has a lane at least".into());
        }
        let last = beats.saturating_sub(1) as f64;
        let taps = self.sorted();
        for t in &taps {
            if t.lane >= self.lanes {
                return Some(format!(
                    "the tap at beat {} is in lane {}, past the chart's {} lanes (0 to {})",
                    t.at,
                    t.lane,
                    self.lanes,
                    self.lanes - 1
                ));
            }
            if t.hold.is_nan() || t.hold < 0.0 {
                return Some(format!("the tap at beat {} is held below 0 beats", t.at));
            }
            if t.at.is_nan() || t.at < 0.0 || t.at + t.hold > last {
                return Some(format!(
                    "the tap at beat {} is off the song, whose beats are 0 to {last}",
                    t.at
                ));
            }
        }
        for (i, a) in taps.iter().enumerate() {
            let clash = taps[i + 1..]
                .iter()
                .find(|b| b.lane == a.lane && b.at <= a.at + a.hold);
            if let Some(b) = clash {
                return Some(format!(
                    "lane {} has two taps at once: at beat {} and at beat {}",
                    a.lane, a.at, b.at
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_s_taps_are_in_its_lanes_on_the_song_and_one_at_a_time() {
        let text = r#"
format = "gp-chart 1"
song = "s.m4a"
beats = "s.beats.toml"
lanes = 4
level = "easy"
[[tap]]
at = 4.0
lane = 1
hold = 2.0
[[tap]]
at = 0.0
lane = 0
[[tap]]
at = 4.0
lane = 2
"#;
        let c: Chart = toml::from_str(text).unwrap();
        assert_eq!(c.fault(17), None);
        assert_eq!(c.sorted()[0].lane, 0, "by time");
        assert_eq!(toml::from_str::<Chart>(&c.text().unwrap()).unwrap(), c);
        let with = |t: Tap| {
            let mut c = c.clone();
            c.tap.push(t);
            c.fault(17).unwrap_or_default()
        };
        let tap = |at: f64, lane: usize, hold: f64| Tap { at, lane, hold };
        assert!(with(tap(8.0, 4, 0.0)).contains("past the chart's 4 lanes"));
        assert!(with(tap(16.5, 0, 0.0)).contains("off the song"));
        assert!(with(tap(15.0, 0, 2.0)).contains("off the song"));
        // A tap in a lane while that lane's tap is held.
        assert!(with(tap(6.0, 1, 0.0)).contains("two taps at once"));
        assert_eq!(with(tap(6.0, 3, 0.0)), "");
    }
}
