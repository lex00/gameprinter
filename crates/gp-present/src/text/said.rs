//! The words of a presentation as text: after everything else, `said`, the
//! model's texts and then each screen's own.

use super::{R, W, cmp_code, cmp_of};
use crate::Present;
use crate::words::{Align, From, Part, ScreenWords, Text, Value};

/// The word they start with, which no list does.
pub(super) const SAID: &str = "said";

fn value(w: &mut W, v: Value) {
    match v {
        Value::Counter(k) => {
            w.tok("c");
            w.tok(k);
        }
        Value::Word(k) => {
            w.tok("w");
            w.tok(k);
        }
        Value::InputKind => w.tok("k"),
    }
}

pub(super) fn write(w: &mut W, p: &Present) {
    w.tok(SAID);
    w.list(&p.texts, |w, t| {
        w.s(&t.name);
        w.tok(t.at[0]);
        w.tok(t.at[1]);
        match t.from {
            From::Screen => w.tok("s"),
            From::Level => w.tok("l"),
            From::Body(k) => {
                w.tok(if t.alone { "a" } else { "b" });
                w.tok(k);
            }
        }
        w.tok(match t.align {
            Align::Left => 0,
            Align::Center => 1,
            Align::Right => 2,
        });
        w.list(&t.lines, |w, line| {
            w.list(line, |w, part| match part {
                Part::Words(s) => {
                    w.tok("t");
                    w.s(s);
                }
                Part::Value(v, digits) => {
                    value(w, *v);
                    w.tok(digits);
                }
            });
        });
        w.opt(&t.pick, |w, v| value(w, *v));
        w.list(&t.when, |w, g| {
            w.tok(g.counter);
            w.tok(cmp_code(g.cmp));
            w.tok(g.value);
        });
        w.nl();
    });
    w.list(&p.screens, |w, s| {
        w.list(&s.words, |w, t| {
            w.tok(t.at[0]);
            w.tok(t.at[1]);
            w.s(&t.text);
        });
    });
    w.nl();
}

/// A value by its first word.
fn value_of(r: &mut R, kind: &str) -> Result<Value, String> {
    match kind {
        "c" => Ok(Value::Counter(r.n()?)),
        "w" => Ok(Value::Word(r.n()?)),
        "k" => Ok(Value::InputKind),
        t => Err(format!("present text: `{t}` isn't a value")),
    }
}

/// The model's texts and each screen's words; none where the text ended.
#[allow(clippy::type_complexity)]
pub(super) fn read(r: &mut R) -> Result<(Vec<Text>, Vec<Vec<ScreenWords>>), String> {
    let mut rest = r.toks.clone();
    if rest.next() != Some(SAID) {
        return Ok((Vec::new(), Vec::new()));
    }
    r.toks = rest;
    let texts = r.list(|r| {
        let (name, at) = (r.s()?, [r.n()?, r.n()?]);
        let from = r.tok()?.to_owned();
        Ok(Text {
            name,
            at,
            alone: from == "a",
            from: match from.as_str() {
                "s" => From::Screen,
                "l" => From::Level,
                "a" | "b" => From::Body(r.n()?),
                t => return Err(format!("present text: `{t}` isn't a place")),
            },
            align: match r.n::<u8>()? {
                0 => Align::Left,
                1 => Align::Center,
                2 => Align::Right,
                n => return Err(format!("present text: `{n}` isn't an align")),
            },
            lines: r.list(|r| {
                r.list(|r| {
                    let kind = r.tok()?.to_owned();
                    if kind == "t" {
                        return Ok(Part::Words(r.s()?));
                    }
                    Ok(Part::Value(value_of(r, &kind)?, r.n()?))
                })
            })?,
            pick: r.opt(|r| {
                let kind = r.tok()?.to_owned();
                value_of(r, &kind)
            })?,
            when: r.list(|r| {
                Ok(gp_sim::spec::Guard {
                    counter: r.n()?,
                    cmp: cmp_of(r.n()?)?,
                    value: r.n()?,
                })
            })?,
        })
    })?;
    let screens = r.list(|r| {
        r.list(|r| {
            Ok(ScreenWords {
                at: [r.n()?, r.n()?],
                text: r.s()?,
            })
        })
    })?;
    Ok((texts, screens))
}
