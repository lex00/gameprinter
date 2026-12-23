//! `gp theme look fonts`: the font files a theme's rules name (`#+ font`)
//! and what is written in each (`#+ type`; docs/formats/theme.md, "Fonts"),
//! and the same checks for `gp theme look check`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Result, anyhow};
use gp_present::Present;
use gp_present::art::ArtRules;
use gp_present::art::typeface::{TypeRule, What};
use gp_present::font::Font;
use gp_present::words::{Of, Part};
use serde_json::json;

use super::{ART_FILE_DEFAULT, Folder};
use crate::Outcome;

/// What is wrong with a theme's fonts.
pub(super) struct Found {
    pub problem: bool,
    /// A word of the line of art.txt it is about.
    pub word: String,
    pub text: String,
}

/// A font as the theme has it.
struct Kept {
    bytes: u64,
    font: Result<Font, String>,
}

fn kept(theme: &Path, file: &str) -> Kept {
    match fs::read(theme.join(file)) {
        Ok(b) => Kept {
            bytes: b.len() as u64,
            font: if b.starts_with(b"version https://git-lfs") {
                Err("it is a Git LFS pointer: fetch the file (`git lfs pull`)".into())
            } else {
                Font::read(&b)
            },
        },
        Err(_) => Kept {
            bytes: 0,
            font: Err("the file isn't in the theme".into()),
        },
    }
}

/// The letters of `words` a font hasn't got, each once.
fn lacking(font: &Font, words: impl Iterator<Item = char>) -> String {
    words
        .filter(|c| !c.is_whitespace() && !font.has(*c))
        .collect::<BTreeSet<char>>()
        .into_iter()
        .collect()
}

/// Every letter the words of the model's text `n` may have.
fn letters(p: &Present, n: usize) -> impl Iterator<Item = char> {
    p.texts[n].lines.iter().flatten().flat_map(|part| {
        match part {
            Part::Words(w) => w.clone(),
            Part::Value(..) => "0123456789-".to_owned(),
        }
        .chars()
        .collect::<Vec<_>>()
    })
}

/// What is wrong with the fonts of the theme in `theme`: a file that isn't
/// there or isn't a font, one with no licence line, one nothing is written
/// in; and, with the game's presentation, a line for a text the model
/// hasn't got, a text no line writes, and letters a font lacks.
pub(super) fn found(theme: &Path, rules: &ArtRules, p: Option<&Present>) -> Vec<Found> {
    let t = &rules.typeface;
    let mut out = Vec::new();
    let mut say = |problem, word: &str, text: String| {
        out.push(Found {
            problem,
            word: word.to_owned(),
            text,
        });
    };
    for f in &t.fonts {
        let (name, file) = (&f.name, &f.file);
        if f.licence.is_none() {
            say(
                true,
                name,
                format!(
                    "the font {name} has no licence line, and a theme carries a font file only by its licence. Add `#+ font_licence {name} ` and the licence, whose the font is and where it is from, after its `#+ font` line"
                ),
            );
        }
        let k = kept(theme, file);
        if let Err(e) = &k.font {
            say(
                true,
                file,
                format!(
                    "{file} can't be written in: {e}. What its lines are for is drawn as in a theme with no font"
                ),
            );
        }
        if !t.types.iter().any(|r| r.font == *name) {
            say(
                false,
                name,
                format!(
                    "nothing is written in the font {name}: a `#+ type WHAT {name} SIZE RRGGBB` line says what is"
                ),
            );
        }
    }
    let Some(p) = p else {
        return out;
    };
    for r in &t.types {
        match &r.what {
            What::Text(n) if !p.texts.iter().any(|x| x.name == *n) => {
                say(
                    true,
                    &format!("text:{n}"),
                    format!(
                        "the game has no text named {n} (`present.text` in its model), so `#+ type text:{n}` writes nothing"
                    ),
                );
            }
            What::Field(n) if p.hud.as_ref().is_none_or(|h| h.fields.len() <= *n) => {
                say(
                    true,
                    &format!("hud:{n}"),
                    format!(
                        "the game's HUD has no field {n} (from 0, in its model's order), so `#+ type hud:{n}` writes nothing"
                    ),
                );
            }
            _ => {}
        }
    }
    for (n, x) in p.texts.iter().enumerate() {
        let Some(r) = t.rule(p, Of::Text(n)) else {
            say(
                false,
                "",
                format!(
                    "the game's text {} is drawn only in a font of the theme's, and no line gives it one: `#+ type text:{} FONT SIZE RRGGBB`",
                    x.name, x.name
                ),
            );
            continue;
        };
        let file = t.fonts.iter().find(|f| f.name == r.font).map(|f| &f.file);
        if let Some(Ok(font)) = file.map(|f| kept(theme, f).font) {
            let none = lacking(&font, letters(p, n));
            if !none.is_empty() {
                say(
                    false,
                    &r.font,
                    format!(
                        "the font {} has no letter for {none:?} of the text {}, and draws its box for a missing letter there",
                        r.font, x.name
                    ),
                );
            }
        }
    }
    out
}

fn what(r: &TypeRule) -> String {
    let what = match &r.what {
        What::Fields => "hud".to_owned(),
        What::Field(n) => format!("hud:{n}"),
        What::Screens => "screen".to_owned(),
        What::Texts => "text".to_owned(),
        What::Text(n) => format!("text:{n}"),
    };
    let size = r.size as f64 / gp_present::art::ART_SUB as f64;
    let [a, b, c] = r.color;
    format!("{what} at {size} px in {a:02x}{b:02x}{c:02x}")
}

/// `gp theme look fonts DIR`.
pub(super) fn run(dir: &Path) -> Result<Outcome> {
    let folder = Folder::of(dir);
    let art = folder.theme.join(ART_FILE_DEFAULT);
    let text = fs::read_to_string(&art).map_err(|e| anyhow!("{}: {e}", art.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art.display()))?;
    let mut out = String::new();
    let mut list = Vec::new();
    for f in &rules.typeface.fonts {
        let k = kept(&folder.theme, &f.file);
        let licence = f.licence.as_deref();
        let writes: Vec<String> = rules
            .typeface
            .types
            .iter()
            .filter(|r| r.font == f.name)
            .map(what)
            .collect();
        let own = k.font.as_ref().ok().and_then(Font::name);
        // The letters of a keyboard: what a game's words are made of.
        let none = k
            .font
            .as_ref()
            .map(|x| lacking(x, ('!'..='~').chain(['\u{d7}'])))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{}  {}  {} bytes  {}",
            f.name,
            f.file,
            k.bytes,
            own.unwrap_or("not read")
        );
        let _ = writeln!(out, "  licence: {}", licence.unwrap_or("none"));
        let _ = writeln!(
            out,
            "  writes: {}",
            if writes.is_empty() {
                "nothing".to_owned()
            } else {
                writes.join(", ")
            }
        );
        if !none.is_empty() {
            let _ = writeln!(out, "  has no letter for: {none}");
        }
        list.push(json!({
            "name": f.name, "file": f.file, "bytes": k.bytes, "font": own,
            "licence": licence, "writes": writes, "lacks": none,
        }));
    }
    if list.is_empty() {
        out.push_str("the theme names no font (`#+ font NAME FILE`)\n");
    }
    let found = found(&folder.theme, &rules, None);
    for f in &found {
        let _ = writeln!(
            out,
            "{}: {}",
            if f.problem { "PROBLEM" } else { "warning" },
            f.text
        );
    }
    let problems = found.iter().filter(|f| f.problem).count();
    let said: Vec<_> = found
        .iter()
        .map(|f| json!({"problem": f.problem, "text": f.text}))
        .collect();
    Ok(Outcome {
        json: json!({"fonts": list, "found": said}),
        text: out,
        exit: u8::from(problems > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::words::{Text, Value};

    const LICENCE: &str = "#+ font_licence round OFL 1.1, its makers\n";

    fn theme(art: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("theme/fonts")).unwrap();
        fs::write(d.path().join("theme/art.txt"), format!("gp-art 1\n{art}")).unwrap();
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../gp-exts/scratch/words/themes/plate/fonts/LeagueSpartan-Bold.otf");
        fs::copy(scratch, d.path().join("theme/fonts/a.otf")).unwrap();
        fs::write(d.path().join("theme/fonts/b.otf"), "no font").unwrap();
        d
    }

    fn said(d: &tempfile::TempDir, p: Option<&Present>) -> Vec<(bool, String)> {
        let dir = d.path().join("theme");
        let rules = ArtRules::read(&fs::read_to_string(dir.join("art.txt")).unwrap()).unwrap();
        found(&dir, &rules, p)
            .into_iter()
            .map(|f| (f.problem, f.text))
            .collect()
    }

    #[test]
    fn a_font_needs_its_file_and_its_licence() {
        let whole = format!("#+ font round fonts/a.otf\n{LICENCE}#+ type hud round 8 ffffff\n");
        let d = theme(&whole);
        assert_eq!(said(&d, None), []);
        let o = run(d.path()).unwrap();
        assert_eq!(o.exit, 0);
        assert!(
            o.text.contains("licence: OFL 1.1, its makers"),
            "{}",
            o.text
        );
        assert!(o.text.contains("hud at 8 px in ffffff"), "{}", o.text);
        for (art, word) in [
            (whole.replace(LICENCE, ""), "no licence line"),
            (whole.replace("a.otf", "b.otf"), "can't be written in"),
            (whole.replace("a.otf", "c.otf"), "isn't in the theme"),
        ] {
            let d = theme(&art);
            let s = said(&d, None);
            assert!(s.len() == 1 && s[0].0 && s[0].1.contains(word), "{s:?}");
            assert_eq!(run(d.path()).unwrap().exit, 1);
        }
        assert_eq!(run(theme("").path()).unwrap().exit, 0);
    }

    #[test]
    fn a_games_texts_and_the_lines_for_them_are_held_together() {
        let p = Present {
            texts: ["shout", "banner"]
                .map(|n| Text {
                    name: n.into(),
                    lines: vec![vec![
                        Part::Words("\u{4e00}".into()),
                        Part::Value(Value::Counter(0), 0),
                    ]],
                    ..Text::default()
                })
                .into(),
            ..Present::default()
        };
        let d = theme(&format!(
            "#+ font round fonts/a.otf\n{LICENCE}#+ type text:shout round 8 ffffff\n\
             #+ type text:shot round 8 ffffff\n#+ type hud:3 round 8 ffffff\n"
        ));
        let s = said(&d, Some(&p));
        let has = |problem, w: &str| s.iter().any(|x| x.0 == problem && x.1.contains(w));
        assert_eq!(s.len(), 4, "{s:?}");
        assert!(has(true, "no text named shot"));
        assert!(has(true, "no field 3"));
        assert!(has(false, "text banner is drawn only in a font"));
        assert!(has(false, "no letter for"));
    }
}
