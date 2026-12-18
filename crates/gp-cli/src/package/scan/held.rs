//! A theme record's lines of its built files (GitHub issue 208): an
//! actor's, a room's and the theme settings' `[[art]]`, `[[made_from]]` and
//! `[[frame_checks]]` chunks hold lines of art.txt, made-from.txt and
//! frame-checks.txt as text (gp_theme_records::build). They are compared
//! as those files were: their numbers as a text's, not as a table's fields
//! (no group of them is looked at for a scaled or reordered run), and on
//! the made-from and frame-check lines gp writes, a number inside a name
//! (`sprite-customer-90@1`, `sheet-157`) is gp's name for a thing and is
//! left out, as theme_record_names leaves it out of those files.

use super::Num;
use super::fields::{Lexed, Span};

/// Whether `rel` is a record that holds lines of a theme's built files:
/// `THEME-src/actors/NAME.toml`, `THEME-src/rooms/NAME.toml` or
/// `THEME-src/theme.toml`.
pub(super) fn is_held_record(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [.., src, "theme.toml"] => src.ends_with("-src"),
        [.., src, "actors" | "rooms", file] => src.ends_with("-src") && file.ends_with(".toml"),
        _ => false,
    }
}

/// Which built file a field's path holds lines of, when it does.
fn held_kind(path: &str) -> Option<&'static str> {
    let p = path.strip_prefix("build.").unwrap_or(path);
    if !p.ends_with(".lines") {
        return None;
    }
    [
        ("art[", "art"),
        ("made_from[", "made_from"),
        ("frame_checks[", "frame_checks"),
    ]
    .into_iter()
    .find(|(pre, _)| p.starts_with(pre))
    .map(|(_, k)| k)
}

/// The byte spans of the names on gp's made-from and frame-check lines in
/// `text[start..end]`.
fn names(text: &str, start: usize, end: usize, kind: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut at = start;
    for line in text[start..end].split_inclusive('\n') {
        let from = at;
        at += line.len();
        let sep = |c: u8| c.is_ascii_whitespace() || matches!(c, b'(' | b')' | b';' | b',' | b'"');
        let words: Vec<&str> = line
            .split(|c: char| c.is_ascii() && sep(c as u8))
            .filter(|w| !w.is_empty())
            .collect();
        let (gp_line, names_on) = if kind == "made_from" {
            let gp = match words.first().copied() {
                Some("cell" | "fit" | "kept" | "placed" | "sheets" | "made-with") => true,
                Some("not") => words.get(1) == Some(&"placed"),
                _ => false,
            };
            (gp, usize::MAX)
        } else {
            let gp = words.len() >= 4
                && words[2].len() == 64
                && words[2].bytes().all(|c| c.is_ascii_hexdigit());
            (gp, 2)
        };
        if !gp_line {
            continue;
        }
        let b = line.as_bytes();
        let (mut i, mut seen) = (0, 0);
        while i < b.len() && seen < names_on {
            if sep(b[i]) {
                i += 1;
                continue;
            }
            let s = i;
            while i < b.len() && !sep(b[i]) {
                i += 1;
            }
            seen += 1;
            if b[s].is_ascii_alphabetic() {
                out.push((from + s, from + i));
            }
        }
    }
    out
}

/// The numbers and groups of a record that holds built lines, compared as
/// the module says.
pub(super) fn held(
    text: &str,
    lexed: &Lexed,
    nums: Vec<Num>,
    groups: Vec<Span>,
) -> (Vec<Num>, Vec<Span>) {
    let mut fields: Vec<Span> = Vec::new();
    let mut drop: Vec<Span> = Vec::new();
    for f in &lexed.fields {
        let Some(kind) = held_kind(&f.path) else {
            continue;
        };
        fields.push((f.start, f.end));
        if kind != "art" {
            drop.extend(names(text, f.start, f.end.min(text.len()), kind));
        }
    }
    if fields.is_empty() {
        return (nums, groups);
    }
    let groups = groups
        .into_iter()
        .filter(|&(s, e)| !fields.iter().any(|&(a, b)| s < b && a < e))
        .collect();
    let nums = nums
        .into_iter()
        .filter(|n| !drop.iter().any(|&(s, e)| s <= n.start && n.end <= e))
        .collect();
    (nums, groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_held_records_are_the_actors_rooms_and_settings_of_a_source_folder() {
        assert!(is_held_record("themes/dusk-src/actors/frog.toml"));
        assert!(is_held_record("themes/dusk-src/rooms/text.toml"));
        assert!(is_held_record("mosshop/themes/dusk-src/theme.toml"));
        assert!(!is_held_record("themes/dusk/theme/art.txt"));
        assert!(!is_held_record("themes/dusk-src/elements/frog.toml"));
    }

    #[test]
    fn the_lines_are_no_group_and_the_names_on_gps_lines_are_left_out() {
        let text = "format = \"gp-actor 1\"\nname = \"frog\"\n\n[[art]]\nlines = \"\"\"\npic sprite-frog-12@1 art/f.png 32 32 0 0\"\"\"\n\n[[made_from]]\nlines = \"\"\"\nplaced sprite-frog-12@1 sprite-frog-13@1\nfit model 7 8 9\"\"\"\n";
        let lexed = super::super::fields::lex(text);
        let nums = super::super::rom_match::numbers(text);
        let all = nums.len();
        let (kept, groups) = held(text, &lexed, nums, lexed.groups.clone());
        // The two names' codes and banks on the `placed` line are left out,
        // and so is nothing else: `fit model 7 8 9`'s numbers stand alone.
        let gone = all - kept.len();
        assert!(gone >= 2, "{gone} of {all}");
        assert!(kept.iter().any(|n| n.value == 9));
        assert!(
            groups.iter().all(|&(s, e)| !text[s..e].contains("lines")),
            "{groups:?}"
        );
    }
}
