//! The words of `present.text` (feature `present.text`; GitHub issue 335):
//! a line's parts, and what a text may say.

use crate::Model;
use crate::model::PresentText;

/// A part of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Words(String),
    /// `{NAME}` or `{NAME:DIGITS}`.
    Value(Name, u32),
}

/// What a number is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    Counter(String),
    /// `word.N`: a body's mechanic word, 0 to 3.
    Word(u8),
    /// `input.kind`: what made the newest press, 0 the keys, 1 a gamepad,
    /// 2 a finger (`gp_sim::input::Kind`). No counter has a dot in its
    /// name.
    InputKind,
}

/// The most digits a number is padded to.
const DIGITS: u32 = 20;

/// Reads a value's name.
pub fn name(n: &str) -> Result<Name, String> {
    match n.strip_prefix("word.") {
        Some(k) => k
            .parse()
            .ok()
            .filter(|k| *k < 4)
            .map(Name::Word)
            .ok_or_else(|| format!("`{n}`: a body's words are word.0 to word.3")),
        None if n == "input.kind" => Ok(Name::InputKind),
        None if n.is_empty() => Err("`{}` names no counter".into()),
        None => Ok(Name::Counter(n.to_owned())),
    }
}

/// Reads a line of words into its parts.
pub fn parts(line: &str) -> Result<Vec<Part>, String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(k) = rest.find(['{', '}']) {
        if rest[k..].starts_with('}') {
            return Err(format!("`{line}` closes a `}}` it did not open"));
        }
        if k > 0 {
            out.push(Part::Words(rest[..k].to_owned()));
        }
        let (inside, after) = rest[k + 1..]
            .split_once('}')
            .ok_or_else(|| format!("`{line}` opens a `{{` it does not close"))?;
        let (n, digits) = match inside.split_once(':') {
            Some((n, d)) => (
                n,
                d.parse()
                    .ok()
                    .filter(|d| (1..=DIGITS).contains(d))
                    .ok_or_else(|| format!("`{inside}`: the digits are 1 to {DIGITS}"))?,
            ),
            None => (inside, 0),
        };
        out.push(Part::Value(name(n)?, digits));
        rest = after;
    }
    if !rest.is_empty() {
        out.push(Part::Words(rest.to_owned()));
    }
    Ok(out)
}

/// What is wrong with a model's texts, each by its path.
pub(crate) fn validate(model: &Model, texts: &[PresentText], add: &mut dyn FnMut(String, String)) {
    for (i, t) in texts.iter().enumerate() {
        let at = format!("present.text[{i}]");
        let plain = !t.name.is_empty()
            && t.name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !plain {
            add(
                format!("{at}.name"),
                "a text's name is letters, digits, - and _".into(),
            );
        }
        if texts[..i].iter().any(|o| o.name == t.name) {
            add(
                format!("{at}.name"),
                format!("another text is named `{}`", t.name),
            );
        }
        if t.words.is_empty() {
            add(format!("{at}.words"), "give at least one line".into());
        }
        if t.on.is_some() && t.level {
            add(
                format!("{at}.level"),
                "give `on` or `level`, not both".into(),
            );
        }
        if let Some(e) = &t.on
            && !model.entities.contains_key(e)
        {
            add(format!("{at}.on"), format!("no entity type `{e}`"));
        }
        let mut known = |path: String, n: &Name| match n {
            Name::Counter(c) if !model.counters.contains_key(c) => {
                add(path, format!("no counter named `{c}`"));
            }
            Name::Word(_) if t.on.is_none() => add(
                path,
                "only a text `on` an entity type reads a body's words".into(),
            ),
            _ => {}
        };
        let mut wrong = Vec::new();
        for (k, line) in t.words.iter().enumerate() {
            let path = format!("{at}.words[{k}]");
            match parts(line) {
                Ok(ps) => {
                    for p in &ps {
                        if let Part::Value(n, _) = p {
                            known(path.clone(), n);
                        }
                    }
                }
                Err(e) => wrong.push((path, e)),
            }
        }
        if let Some(p) = &t.pick {
            match name(p) {
                Ok(n) => known(format!("{at}.pick"), &n),
                Err(e) => wrong.push((format!("{at}.pick"), e)),
            }
        }
        for g in &t.when {
            known(format!("{at}.when"), &Name::Counter(g.counter.clone()));
        }
        for (path, e) in wrong {
            add(path, e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_words_and_numbers() {
        assert_eq!(
            parts("PERFECT +{word.1} x{combo:2}"),
            Ok(vec![
                Part::Words("PERFECT +".into()),
                Part::Value(Name::Word(1), 0),
                Part::Words(" x".into()),
                Part::Value(Name::Counter("combo".into()), 2),
            ])
        );
        assert_eq!(name("input.kind"), Ok(Name::InputKind));
        assert_eq!(parts(""), Ok(vec![]));
        for bad in ["{", "}", "{}", "{word.4}", "{a:0}", "{a:x}"] {
            assert!(parts(bad).is_err(), "{bad}");
        }
    }
}
