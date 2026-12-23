//! A theme's panels as records of `[build]` (GitHub issue 339):
//! `[[build.panel]]` makes a `#+ panel` line, a box of any size from one
//! small picture, each `[[build.panel.on]]` of it a `#+ panel_on` line, the
//! words it is drawn under, and each `[[build.panel.at]]` a `#+ panel_at`
//! line, a place it has with no words ([`gp_present::art::panel`]). The
//! plan's entry `panels` places them in art.txt.

use gp_present::art::panel::{Panel as Rule, PanelAt, PanelOn};
use serde::{Deserialize, Serialize};

use crate::shown::{Note, note_lines};

/// The entry of art.txt's order that places the panels' lines.
pub const PANELS: &str = "panels";

/// What fills a panel between its corners.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    #[default]
    Stretch,
    Repeat,
}

fn stretches(f: &Fill) -> bool {
    *f == Fill::Stretch
}

/// `[[build.panel]]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub name: String,
    /// The picture, a file of the theme's.
    pub art: String,
    /// The whole picture's width and height in game pixels.
    pub size: [i64; 2],
    /// How wide its left, right, top and bottom edges are, in game pixels.
    pub edges: [i64; 4],
    #[serde(default, skip_serializing_if = "stretches")]
    pub fill: Fill,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<On>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<At>,
}

/// `[[build.panel.on]]`: words the panel is drawn under.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct On {
    /// `hud`, `hud:N`, `screen`, `text` or `text:NAME`, as a `#+ type`
    /// line names them.
    pub words: String,
    /// How far it goes past the words left, right, up and down, in game
    /// pixels. Left out: its edges' widths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<[i64; 4]>,
    /// The least it is wide, in game pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.panel.at]]`: a place the panel is drawn at with no words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct At {
    /// Its left, top, width and height from the screen's corner, in game
    /// pixels.
    #[serde(rename = "box")]
    pub bounds: [i64; 4],
    /// Tests of the model's counters, `COUNTER CMP VALUE` one after another:
    /// it is drawn only while they all hold. Left out: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// Each panel's `#+ panel` line and its `#+ panel_on` and `#+ panel_at`
/// lines, and what is wrong with them.
pub fn panel_lines(panels: &[Panel]) -> (Vec<String>, Vec<String>) {
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (i, x) in panels.iter().enumerate() {
        let what = format!("[[build.panel]] {}", x.name);
        let mut bad = |t: String| problems.push(format!("{what}: {t}"));
        if panels[..i].iter().any(|y| y.name == x.name) {
            bad("the name is another panel's".into());
        }
        let rule = Rule {
            name: x.name.clone(),
            art: x.art.clone(),
            size: x.size,
            edges: x.edges,
            repeat: x.fill == Fill::Repeat,
        };
        let own = rule.problems();
        let line = format!("#+ panel {}", rule.words());
        // What is wrong with the numbers is said; the rest is the name or
        // the file, which the line's own reader refuses.
        if own.is_empty() && !read(&line) {
            bad(format!(
                "a name is letters, digits, - and _, and `art` a file in the theme's folder with no space in its name ({:?})",
                x.art
            ));
        }
        own.into_iter().for_each(&mut bad);
        out.extend(note_lines(&x.note));
        out.push(line);
        for on in &x.on {
            let mut l = format!("{} {}", on.words, x.name);
            if let Some([a, b, c, d]) = on.pad {
                l += &format!(" pad={a},{b},{c},{d}");
            }
            if let Some(n) = on.least {
                l += &format!(" least={n}");
            }
            if PanelOn::read(&l.split_whitespace().collect::<Vec<_>>()).is_none() {
                bad(format!(
                    "on {:?}: `words` is hud, hud:N, screen, text or text:NAME, each `pad` is -1024 to 1024 and `least` 1 to 1024",
                    on.words
                ));
            }
            out.extend(note_lines(&on.note));
            out.push(format!("#+ panel_on {l}"));
        }
        for at in &x.at {
            let [a, b, c, d] = at.bounds;
            let mut l = format!("{} {a} {b} {c} {d}", x.name);
            if let Some(t) = &at.when {
                l += &format!(" when {t}");
            }
            match PanelAt::read(&l.split_whitespace().collect::<Vec<_>>()) {
                None => bad(format!(
                    "at {:?}: `box` is X Y (-1024 to 1024) and W H (1 to 1024), and `when` tests of the model's counters, COUNTER CMP VALUE, CMP one of < <= == != >= >",
                    at.bounds
                )),
                Some(r) if !r.fits(&rule) => bad(format!(
                    "at {:?}: {c} by {d} is smaller than its corners",
                    at.bounds
                )),
                _ => {}
            }
            out.extend(note_lines(&at.note));
            out.push(format!("#+ panel_at {l}"));
        }
    }
    (out, problems)
}

/// Whether the art rules read a line.
fn read(line: &str) -> bool {
    gp_present::art::ArtRules::read(&format!("gp-art 1\n{line}\n"))
        .is_ok_and(|r| r.skipped.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate() -> Panel {
        toml::from_str(
            "name = \"plate\"\nart = \"art/plate.png\"\nsize = [24, 24]\nedges = [8, 8, 6, 6]\n\
             note = \"A sign.\"\n[[on]]\nwords = \"text:shout\"\npad = [8, 8, 4, 2]\n\
             [[on]]\nwords = \"hud:0\"\nleast = 60\n\
             [[at]]\nbox = [8, -4, 40, 30]\n[[at]]\nbox = [200, 8, 24, 24]\n\
             when = \"combo >= 2 lives != 0\"\nnote = \"The run's.\"\n",
        )
        .unwrap()
    }

    #[test]
    fn a_panel_is_made_from_its_record() {
        let (l, bad) = panel_lines(&[plate()]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            l,
            [
                "# A sign.",
                "#+ panel plate art/plate.png 24 24 8 8 6 6 stretch",
                "#+ panel_on text:shout plate pad=8,8,4,2",
                "#+ panel_on hud:0 plate least=60",
                "#+ panel_at plate 8 -4 40 30",
                "# The run's.",
                "#+ panel_at plate 200 8 24 24 when combo >= 2 lives != 0",
            ]
        );
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", l.join("\n")));
        let rules = rules.unwrap();
        assert!(rules.skipped.is_empty() && rules.panels.on.len() == 2);
        assert_eq!(rules.panels.at.len(), 2);
    }

    #[test]
    fn what_is_wrong_with_a_panel_is_named() {
        let says = |p: &[Panel], w: &str| {
            let bad = panel_lines(p).1;
            assert!(bad.iter().any(|b| b.contains(w)), "{w}: {bad:?}");
        };
        says(&[plate(), plate()], "another panel's");
        let with = |f: &dyn Fn(&mut Panel)| {
            let mut p = plate();
            f(&mut p);
            [p]
        };
        says(&with(&|p| p.edges = [12, 12, 6, 6]), "a middle of 0 by 12");
        says(
            &with(&|p| (p.edges, p.fill) = ([11, 11, 6, 6], Fill::Repeat)),
            "4 at least",
        );
        says(&with(&|p| p.art = "../a.png".into()), "a file in the theme");
        says(&with(&|p| p.name = "a plate".into()), "a name is letters");
        says(&with(&|p| p.on[0].words = "floor".into()), "on \"floor\"");
        says(&with(&|p| p.on[1].least = Some(0)), "`least` 1 to 1024");
        says(&with(&|p| p.at[0].bounds[2] = 0), "W H (1 to 1024)");
        says(
            &with(&|p| p.at[0].bounds[2] = 15),
            "smaller than its corners",
        );
        says(
            &with(&|p| p.at[1].when = Some("combo".into())),
            "COUNTER CMP VALUE",
        );
    }

    /// The entry `panels` places them in art.txt, and one left out is named.
    #[test]
    fn a_plan_places_its_panels() {
        use crate::build::{Records, Stream, assemble};
        let mut plan = crate::build::Plan {
            art_order: "head\npanels\n".into(),
            panels: vec![plate()],
            ..Default::default()
        };
        let made = |plan: &crate::build::Plan| {
            assemble(
                Stream::Art,
                &Records {
                    plan,
                    actors: &[],
                    rooms: &[],
                    behaviours: &[],
                    data: None,
                    view: None,
                    layers: &[],
                },
            )
        };
        let text = made(&plan).unwrap().unwrap();
        assert!(
            text.starts_with("gp-art 1\n# A sign.\n#+ panel plate "),
            "{text}"
        );
        plan.art_order = "head\n".into();
        let e = made(&plan).unwrap_err();
        assert!(
            e[0].contains("[[build.panel]] is placed by no `panels` entry"),
            "{e:?}"
        );
    }
}
