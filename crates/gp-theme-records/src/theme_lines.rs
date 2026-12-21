//! The lines of a theme's built files that are the theme's own, made from
//! its settings' `[build]` in place of copied text (GitHub issue 309):
//!
//! - `[build.head]`: art.txt's head, `gp-art 1`, `scale` and `#+
//!   draw_scale`;
//! - `[build.limit]`: the `limit` line;
//! - `[[build.scene]]`: a `#+ scene` line and its `#+ scene_when` lines;
//! - `[build.made]`: the made-from facts' head, `gp-made-from 1`, `sheets`
//!   and `made-with`.
//!
//! The plan's entries `head`, `limit` and `scenes` place them. Each takes
//! a `note`, written as note lines above its line
//! ([`crate::shown::note_lines`]).

use serde::{Deserialize, Serialize};

use crate::build::Stream;
use crate::shown::{Note, Test, note_lines, test_words};

/// The first line of each built file.
pub const ART_FORMAT: &str = "gp-art 1";
pub const MADE_FROM_FORMAT: &str = "gp-made-from 1";
pub const FRAME_CHECKS_FORMAT: &str = "gp-frame-checks 1";

/// The plan's entries that place the theme's own made lines.
pub const HEAD: &str = "head";
pub const LIMIT: &str = "limit";
pub const SCENES: &str = "scenes";

/// `[build.head]`: art.txt's head after its first line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    /// Written under the first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// The art's pixels to one of the game's (`scale N`), 1 to 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// The scale it is drawn at when none is picked (`#+ draw_scale N`),
    /// 1 to 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_scale_note: Note,
}

/// `[build.limit]`: whether the board's limit of sprites a line holds
/// (`limit on`) or not (`limit off`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.scene]]`: a scene of the theme's own, its file in the theme
/// and the settings screen's line that plays it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// When the game plays it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<SceneWhen>,
}

/// `[[build.scene.when]]`: the scene plays on the frame `then` holds,
/// `after` having held the frame before; `once` for the first time only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneWhen {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Test>,
    pub then: Vec<Test>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[build.made]`: the made-from facts' head after its first line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// The sheets' plan the cells are of (`sheets PATH`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheets: Option<String>,
    /// The tools that made the pictures (`made-with TOOL...`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_with: Vec<String>,
}

fn word(what: &str, w: &str, problems: &mut Vec<String>) {
    if w.is_empty() || w.chars().any(char::is_whitespace) {
        problems.push(format!("{what} {w:?} is not one word"));
    }
}

fn scale(what: &str, n: Option<u32>, problems: &mut Vec<String>) {
    if let Some(n) = n.filter(|n| !(1..=16).contains(n)) {
        problems.push(format!("{what} is {n}; it is 1 to 16"));
    }
}

/// A stream's head: its first line and what the record adds.
pub fn head_lines(
    s: Stream,
    head: Option<&Head>,
    made: Option<&Made>,
) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let lines = match s {
        Stream::Art => {
            let mut out = vec![ART_FORMAT.to_owned()];
            if let Some(h) = head {
                scale("[build.head]: scale", h.scale, &mut problems);
                scale("[build.head]: draw_scale", h.draw_scale, &mut problems);
                out.extend(note_lines(&h.note));
                out.extend(h.scale.map(|n| format!("scale {n}")));
                out.extend(note_lines(&h.draw_scale_note));
                out.extend(h.draw_scale.map(|n| format!("#+ draw_scale {n}")));
            }
            out
        }
        Stream::MadeFrom => {
            let mut out = vec![MADE_FROM_FORMAT.to_owned()];
            if let Some(m) = made {
                out.extend(note_lines(&m.note));
                if let Some(p) = &m.sheets {
                    word("[build.made]: sheets", p, &mut problems);
                    out.push(format!("sheets {p}"));
                }
                for t in &m.made_with {
                    word("[build.made]: made_with's tool", t, &mut problems);
                }
                if !m.made_with.is_empty() {
                    out.push(format!("made-with {}", m.made_with.join(" ")));
                }
            }
            out
        }
        Stream::FrameChecks => vec![FRAME_CHECKS_FORMAT.to_owned()],
    };
    (lines, problems)
}

/// The `limit` line.
pub fn limit_lines(l: &Limit) -> Vec<String> {
    let mut out = note_lines(&l.note);
    out.push(format!("limit {}", if l.on { "on" } else { "off" }));
    out
}

/// Each scene's `#+ scene` line and its `#+ scene_when` lines.
pub fn scene_lines(scenes: &[Scene]) -> (Vec<String>, Vec<String>) {
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (i, x) in scenes.iter().enumerate() {
        let what = format!("[[build.scene]] {}", x.name);
        word("[[build.scene]]: name", &x.name, &mut problems);
        word(&format!("{what}: file"), &x.file, &mut problems);
        if scenes[..i].iter().any(|y| y.name == x.name) {
            problems.push(format!("{what}: the name is another scene's"));
        }
        out.extend(note_lines(&x.note));
        out.push(match &x.settings {
            Some(t) if t.trim().is_empty() => {
                problems.push(format!("{what}: settings is empty"));
                continue;
            }
            Some(t) => format!("#+ scene {} {} settings {t}", x.name, x.file),
            None => format!("#+ scene {} {}", x.name, x.file),
        });
        for w in &x.when {
            let then = match test_words(&w.then) {
                Ok(t) => t,
                Err(_) => {
                    problems.push(format!("{what}: a `when` has no `then` test"));
                    continue;
                }
            };
            let mut l = format!("#+ scene_when {}", x.name);
            if w.once {
                l.push_str(" once");
            }
            if let Ok(a) = test_words(&w.after) {
                l.push_str(&format!(" after {a} then"));
            }
            out.extend(note_lines(&w.note));
            out.push(format!("{l} {then}"));
        }
    }
    (out, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(counter: &str, value: i64) -> Test {
        Test {
            counter: counter.to_owned(),
            cmp: "==".to_owned(),
            value,
        }
    }

    #[test]
    fn the_heads_are_made_from_their_records() {
        let h = Head {
            note: Some("Moss Hop in clay.".into()),
            scale: Some(8),
            draw_scale: Some(4),
            draw_scale_note: Some("Drawn at 4.".into()),
        };
        let (l, bad) = head_lines(Stream::Art, Some(&h), None);
        assert_eq!(
            l,
            [
                "gp-art 1",
                "# Moss Hop in clay.",
                "scale 8",
                "# Drawn at 4.",
                "#+ draw_scale 4"
            ]
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(head_lines(Stream::Art, None, None).0, ["gp-art 1"]);
        let m = Made {
            note: None,
            sheets: Some("sheets.json".into()),
            made_with: vec!["Runway".into(), "gen4_image".into()],
        };
        assert_eq!(
            head_lines(Stream::MadeFrom, None, Some(&m)).0,
            [
                "gp-made-from 1",
                "sheets sheets.json",
                "made-with Runway gen4_image"
            ]
        );
        assert_eq!(
            head_lines(Stream::FrameChecks, Some(&h), Some(&m)).0,
            ["gp-frame-checks 1"]
        );
        let far = Head {
            scale: Some(17),
            ..Head::default()
        };
        assert_eq!(head_lines(Stream::Art, Some(&far), None).1.len(), 1);
    }

    #[test]
    fn a_limit_and_a_scene_are_made_from_their_records() {
        let l = Limit {
            on: false,
            note: Some("--- end objects ---".into()),
        };
        assert_eq!(limit_lines(&l), ["# --- end objects ---", "limit off"]);
        let scenes = vec![Scene {
            name: "credits".into(),
            file: "scenes/credits.txt".into(),
            settings: Some("The Credits".into()),
            note: Some("After the last pond.".into()),
            when: vec![
                SceneWhen {
                    once: false,
                    after: vec![test("bonus", 1), test("shown", 0)],
                    then: vec![test("bonus", 0)],
                    note: Some("Every time.".into()),
                },
                SceneWhen {
                    once: true,
                    after: Vec::new(),
                    then: vec![test("pond", 3)],
                    note: None,
                },
            ],
        }];
        let (lines, bad) = scene_lines(&scenes);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            lines,
            [
                "# After the last pond.",
                "#+ scene credits scenes/credits.txt settings The Credits",
                "# Every time.",
                "#+ scene_when credits after bonus == 1 shown == 0 then bonus == 0",
                "#+ scene_when credits once pond == 3",
            ]
        );
        // A name is one scene's.
        let twice = [scenes[0].clone(), scenes[0].clone()];
        assert!(!scene_lines(&twice).1.is_empty());
    }
}
