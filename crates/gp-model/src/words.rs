//! Which entities' mechanic words a model's own parts use: a body has four
//! numbers of its own (`word0` to `word3`), kept by a hook, by a component
//! that counts in them, or by the model's rules with no hook at all. The
//! state by model path lists them (`ext[0]` to `ext[3]`) for each of these
//! (docs/interpreter.md, "State by model path"; GitHub issue 376).
//!
//! The model's tree is walked, so a part added later that names a body's
//! word the way these do is found with no change here:
//!
//! | In the model | Whose word it is |
//! |---|---|
//! | a field `wordN` or `wordN.bM` | The entity or the actor its table names (`entity`, `actor`), else the entity it is written under |
//! | `word`, `words` and `*_word`: a number, or tests with an `index` | The same: a clip's `when`, a transition's test, a board sprite's bytes |
//! | `after_from.field` with `of` | The entity `of` names; `by` is the body's own |
//! | `reach.same` | Both the body's and the reached entity's |

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

use crate::model::Model;

/// The entities whose bodies' words some part of the model reads or writes.
#[must_use]
pub fn used(model: &Model) -> BTreeSet<String> {
    let mut w = Walk {
        model,
        out: BTreeSet::new(),
    };
    let tree = model.to_tree();
    let table = |k: &str| tree.get(k).and_then(Value::as_table);
    for (name, e) in table("entities").into_iter().flatten() {
        let actors = BTreeMap::from([("caller".to_owned(), name.clone())]);
        w.value(e, Some(name), &actors);
    }
    for (_, s) in table("scenes").into_iter().flatten() {
        let actors: BTreeMap<String, String> = s
            .get("actors")
            .and_then(Value::as_table)
            .into_iter()
            .flatten()
            .filter_map(|(a, v)| Some((a.clone(), text(v.as_table()?, "entity")?.to_owned())))
            .collect();
        w.value(s, None, &actors);
    }
    for k in ["rules", "counters"] {
        for (_, v) in table(k).into_iter().flatten() {
            w.value(v, None, &BTreeMap::new());
        }
    }
    w.out
}

fn text<'a>(t: &'a Table, key: &str) -> Option<&'a str> {
    t.get(key).and_then(Value::as_str)
}

/// `word0` to `word3`, or a byte of one.
fn is_word(s: &str) -> bool {
    s.starts_with("word") && crate::scene::is_field(s)
}

struct Walk<'a> {
    model: &'a Model,
    out: BTreeSet<String>,
}

impl Walk<'_> {
    fn mark(&mut self, whose: Option<&str>) {
        if let Some(e) = whose.filter(|e| self.model.entities.contains_key(*e)) {
            self.out.insert(e.to_owned());
        }
    }

    /// `own` is the entity a word named here is of; `actors` the entity of
    /// each actor a value may name.
    fn value(&mut self, v: &Value, own: Option<&str>, actors: &BTreeMap<String, String>) {
        match v {
            Value::String(s) if is_word(s) => self.mark(own),
            Value::Array(a) => {
                for x in a {
                    self.value(x, own, actors);
                }
            }
            Value::Table(t) => self.table(t, own, actors),
            _ => {}
        }
    }

    fn table(&mut self, t: &Table, own: Option<&str>, actors: &BTreeMap<String, String>) {
        let own = match (text(t, "entity"), text(t, "actor")) {
            (Some(e), _) => Some(e),
            (None, Some(a)) => actors.get(a).map(String::as_str),
            (None, None) => own,
        };
        // A transition that reaches another body: its values may name it.
        let mut with_other = None;
        if let Some(r) = t.get("reach").and_then(Value::as_table)
            && let Some(other) = text(r, "other")
        {
            if r.get("same").is_some_and(names_word) {
                self.mark(Some(other));
            }
            let mut a = actors.clone();
            a.insert("other".into(), other.to_owned());
            with_other = Some(a);
        }
        let actors = with_other.as_ref().unwrap_or(actors);
        for (k, v) in t {
            match (k.as_str(), v) {
                ("field", v) if t.contains_key("of") && t.contains_key("by") => {
                    self.value(v, text(t, "of"), actors);
                }
                ("anchor_word", Value::Integer(_)) => self.mark(text(t, "anchor")),
                (k, Value::Integer(_)) if k == "word" || k.ends_with("_word") => self.mark(own),
                ("word" | "words", v) if tests_word(v) => self.mark(own),
                (_, v) => self.value(v, own, actors),
            }
        }
    }
}

/// Some value in `v` names a word.
fn names_word(v: &Value) -> bool {
    match v {
        Value::String(s) => is_word(s),
        Value::Array(a) => a.iter().any(names_word),
        Value::Table(t) => t.values().any(names_word),
        _ => false,
    }
}

/// `{ index, at_least, below }`, or a list of them.
fn tests_word(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.iter().any(tests_word),
        Value::Table(t) => t.contains_key("index"),
        _ => false,
    }
}
