//! The ladder's stages read the theme's verdicts (GitHub issue 209;
//! research report 116): a pose or an element counts as approved when a
//! verdict that stands approves its version, not by its record's
//! `[approved]` alone, and the Played stage is the person's verdict on
//! the theme as it is (its art.txt by hash). A theme with no
//! `THEME-src/verdicts.jsonl` yet (not migrated: `gp theme verdict
//! migrate`) is read by its records' flags, as before.

use std::collections::BTreeMap;
use std::path::Path;

use gp_theme_records::verdict::{self, Verdict};

use super::{Cat, name_of};
use crate::ladder::{Next, Stage, Who};

/// The theme's verdicts, when it has its file, with each pose's and
/// element's row of `cat` approved only when a verdict that stands
/// approves its version now. None (and `cat` as it was) with no file.
pub(super) fn apply(cat: &mut Cat, src: &Path) -> Option<Vec<Verdict>> {
    if !verdict::path(src).is_file() {
        return None;
    }
    let vs = verdict::read(src).ok()?;
    let (records, _) = verdict::theme_records(src);
    let version: BTreeMap<String, Option<String>> = records
        .iter()
        .map(|(a, p)| (a.clone(), verdict::approved_version(p)))
        .collect();
    for r in &mut cat.rows {
        let asset = match (&r.pose, &r.element) {
            (Some(c), _) => verdict::pose(c),
            (None, Some(e)) => verdict::element(e),
            _ => continue,
        };
        r.approved = version
            .get(&asset)
            .cloned()
            .flatten()
            .is_some_and(|sha| verdict::approved(&vs, &asset, &sha));
    }
    Some(vs)
}

/// Played: the person played the theme and approved it as it is now, by
/// a verdict on `theme` whose version is art.txt's hash.
pub(super) fn played(g: &str, t: &str, art: &Path, vs: &[Verdict]) -> Stage {
    let q = "did the owner play the theme and accept this version?";
    let now = std::fs::read(art).ok().map(|b| verdict::sha256_hex(&b));
    let stands = now
        .as_deref()
        .is_some_and(|sha| verdict::approved(vs, verdict::THEME, sha));
    let earlier = vs
        .iter()
        .filter(|v| v.what.asset == verdict::THEME && v.kind.approves())
        .count();
    let not_done = if stands {
        Vec::new()
    } else if earlier > 0 {
        vec!["the theme changed since the owner last accepted it as played".to_owned()]
    } else {
        vec!["the owner has not accepted the theme as played".to_owned()]
    };
    Stage::counted("played", name_of("played"), q, "theme", 1, not_done)
        .note("open reports from play are not read here yet")
        .step(|| Next {
            who: Who::Person,
            says: "Play the theme, and say yes to it as it is.".to_owned(),
            why: "a theme is played when its owner accepts the version that is there".to_owned(),
            cli: Some(format!(
                "gp theme verdict give {g} {t} approve theme --reason \"WORDS\""
            )),
            page: None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn played_stands_only_on_the_art_it_was_given_on() {
        let d = tempfile::tempdir().unwrap();
        let art = d.path().join("art.txt");
        std::fs::write(&art, "pic a a.png\n").unwrap();
        let s = played("agame", "alook", &art, &[]);
        assert!(!s.finished && s.next.is_some());
        let v = Verdict::new(
            verdict::THEME,
            &verdict::sha256_hex(b"pic a a.png\n"),
            verdict::Kind::Approve,
            "",
            verdict::OWNER,
            1,
        );
        assert!(played("agame", "alook", &art, std::slice::from_ref(&v)).finished);
        std::fs::write(&art, "pic a b.png\n").unwrap();
        let s = played("agame", "alook", &art, &[v]);
        assert!(!s.finished);
        assert!(s.not_done[0].contains("changed since"), "{:?}", s.not_done);
    }
}
