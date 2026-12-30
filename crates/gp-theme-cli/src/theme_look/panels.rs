//! What `gp theme look check` says of a theme's panels (`#+ panel`, `#+
//! panel_on`, `#+ panel_at`) and its bars (`#+ bar`; docs/formats/theme.md,
//! "Panels").

use std::collections::BTreeMap;

use gp_present::Present;
use gp_present::art::ArtRules;
use gp_present::art::typeface::What;
use gp_theme::pix::Rgba;

use super::fonts::{Found, absent};

/// What is wrong with a theme's panels: a picture whose edges fall between
/// its pixels, one never drawn, words that are in no font, and, with the
/// game's presentation and its model's counters, words and counters the game
/// hasn't got. `images` holds the theme's pictures that were read.
pub(super) fn found(
    rules: &ArtRules,
    images: &BTreeMap<String, Rgba>,
    p: Option<&Present>,
    counters: Option<&[String]>,
) -> Vec<Found> {
    let mut out = Vec::new();
    let mut say = |problem, word: &str, text: String| {
        out.push(Found {
            problem,
            word: word.to_owned(),
            text,
        });
    };
    for x in &rules.panels.panels {
        let [w, h] = x.size;
        if let Some(img) = images.get(&x.art) {
            let (iw, ih) = (i64::from(img.width), i64::from(img.height));
            if iw % w != 0 || ih % h != 0 {
                say(
                    false,
                    &x.art,
                    format!(
                        "the panel {}'s picture is {iw} by {ih} pixels for {w} by {h} of the game's: its edges fall between two of its pixels. Make it a whole number of times as large, or change the line's W H",
                        x.name
                    ),
                );
            }
        }
        if !rules.panels.on.iter().any(|o| o.panel == x.name)
            && !rules.panels.at.iter().any(|a| a.panel == x.name)
            && !rules
                .panels
                .bars
                .iter()
                .any(|b| b.panels().any(|n| n == x.name))
        {
            say(
                false,
                &x.name,
                format!(
                    "nothing is drawn on the panel {0}: a `#+ panel_on WHAT {0}` line says what is, and a `#+ panel_at {0} X Y W H` line draws it with no words",
                    x.name
                ),
            );
        }
    }
    for a in &rules.panels.at {
        for (c, ..) in &a.when {
            if counters.is_some_and(|all| !all.contains(c)) {
                let [x, y, w, h] = a.bounds;
                say(
                    true,
                    &format!("panel_at {} {x} {y} {w} {h}", a.panel),
                    format!(
                        "it tests the counter `{c}`, which the game's model hasn't got, so the panel is never drawn"
                    ),
                );
            }
        }
    }
    for b in &rules.panels.bars {
        let [x, y, w, h] = b.bounds;
        let line = format!("bar {} {} {} {x} {y} {w} {h}", b.counter, b.least, b.most);
        if counters.is_some_and(|all| !all.contains(&b.counter)) {
            say(
                true,
                &line,
                format!(
                    "it fills from the counter `{}`, which the game's model hasn't got, so the bar is always empty",
                    b.counter
                ),
            );
        }
        for (c, ..) in &b.when {
            if counters.is_some_and(|all| !all.contains(c)) {
                say(
                    true,
                    &line,
                    format!(
                        "it tests the counter `{c}`, which the game's model hasn't got, so the bar is never drawn"
                    ),
                );
            }
        }
    }
    for o in &rules.panels.on {
        let word = o.what.word();
        let line = format!("panel_on {word}");
        if let Some(why) = p.and_then(|p| absent(&o.what, p)) {
            say(
                true,
                &line,
                format!("{why}, so `#+ panel_on {word}` draws nothing"),
            );
            continue;
        }
        // Words in no font of the theme's have no panel.
        let covers = |t: &What| match (&o.what, t) {
            (What::Field(_) | What::Fields, What::Fields)
            | (What::Text(_) | What::Texts, What::Texts)
            | (What::Fields, What::Field(_))
            | (What::Texts, What::Text(_)) => true,
            (a, b) => a == b,
        };
        if !rules.typeface.types.iter().any(|t| covers(&t.what)) {
            say(
                true,
                &line,
                format!(
                    "a panel is drawn under words in a font of the theme's, and no line writes these in one, so `#+ panel_on {word}` draws nothing: `#+ type {word} FONT SIZE RRGGBB`"
                ),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::words::Text;

    const HEAD: &str = "gp-art 1\n#+ font round a.otf\n#+ font_licence round OFL\n\
        #+ type text:shout round 8 ffffff\n#+ panel plate art/plate.png 12 12 4 4 4 4\n";

    fn said(lines: &str, side: u32) -> Vec<(bool, String)> {
        let rules = ArtRules::read(&format!("{HEAD}{lines}")).unwrap();
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        let images = [("art/plate.png".to_owned(), Rgba::new(side, side))].into();
        let p = Present {
            texts: vec![Text {
                name: "shout".into(),
                ..Text::default()
            }],
            ..Present::default()
        };
        found(&rules, &images, Some(&p), Some(&["combo".to_owned()]))
            .into_iter()
            .map(|f| (f.problem, f.text))
            .collect()
    }

    #[test]
    fn a_panels_picture_and_its_words_are_held() {
        assert_eq!(said("#+ panel_on text:shout plate\n", 48), []);
        assert_eq!(said("#+ panel_on text plate\n", 48), []);
        let at = "#+ panel_at plate 0 0 30 20 when combo > 1\n";
        assert_eq!(said(at, 48), []);
        // A bar draws a panel too, and its counters are the model's.
        let bar = "#+ bar combo 0 8 0 0 30 20 right plate 202030 when combo > 1\n";
        assert_eq!(said(bar, 48), []);
        for (lines, side, problem, words) in [
            ("#+ panel_on text plate\n", 40, false, "fall between two"),
            ("", 48, false, "nothing is drawn on the panel plate"),
            (
                "#+ panel_on text:shot plate\n",
                48,
                true,
                "no text named shot",
            ),
            ("#+ panel_on hud:2 plate\n", 48, true, "no field 2"),
            (
                "#+ panel_at plate 0 0 30 20 when comb > 1\n",
                48,
                true,
                "the counter `comb`",
            ),
            (
                "#+ bar comb 0 8 0 0 30 20 right plate\n",
                48,
                true,
                "fills from the counter `comb`",
            ),
            (
                "#+ bar combo 0 8 0 0 30 20 right plate when comb > 1\n",
                48,
                true,
                "tests the counter `comb`",
            ),
            (
                "#+ panel_on screen plate\n",
                48,
                true,
                "no line writes these",
            ),
        ] {
            let s = said(lines, side);
            assert!(
                s.len() == 1 && s[0].0 == problem && s[0].1.contains(words),
                "{s:?}"
            );
        }
    }
}
