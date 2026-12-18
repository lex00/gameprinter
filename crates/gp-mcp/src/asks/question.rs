//! A row's question to the person, as an ask (GitHub issue 210): the one
//! record of it, whatever shows it. Before, a row "asking you" and a card
//! were two records for one question, and the page built a row's question
//! from its talk, its status line or its note, so a row asking with no
//! turn in its talk never showed under YOUR TURN (issue 125).
//!
//! A question is kept beside the yes cards, `$GP_HOME/work/asks/ID.json`
//! with the cards' format line (`gp-card 1`), as
//! `{id, of: "question", game, row, says, look, asset?, version?, from?,
//! made_ms, state, short, asked_ms?, answered_ms?, words?, later_ms?,
//! closed_ms?, why?}`:
//!
//! | Field | What |
//! |---|---|
//! | `row` | `GAME/ROW`, the quest-log row it asks for; one question a row is open or later at a time |
//! | `says` | The question, in the person's words |
//! | `look` | What the person looks at to answer: `{clip}`, the row's clip (`{n}` or `{id}`, `from`, `to`, `look`), or `{picture}` |
//! | `asset`, `version` | The asset it is about and the version of it asked about, when it is one |
//! | `from` | Where it was raised: `{ladder, stage, asset}` (the ladder kind, the stage key and the asset id) |
//! | `state` | `open` (in YOUR TURN), `later` (the person's LATER: it waits, folded, until they bring it back or the row moves on), `answered` (their words went to the row's talk) or `closed` (the row moved on, or the question was asked again in other words) |
//!
//! A question asks only what the person can see (issue 199): it names the
//! clip or picture that shows it, and words about the work itself (a gate,
//! a lock, a worktree, a patch, how a clip starts) are refused: the agent
//! or a check decides those ([`invisible`]).

use std::path::Path;

use serde_json::{Value, json};

use super::{every, free_short, in_play, now_ms, read, short_of, update, write};

/// The `of` of a question.
pub const QUESTION: &str = "question";

/// Whether ask `a` is a row's question.
pub fn is_question(a: &Value) -> bool {
    a["of"] == json!(QUESTION)
}

/// Whether question `a` still waits for the person: in YOUR TURN (open)
/// or put off (later).
pub fn waits(a: &Value) -> bool {
    is_question(a) && matches!(a["state"].as_str(), Some("open" | "later"))
}

/// A question to raise.
#[derive(Debug, Clone, Default)]
pub struct Question<'a> {
    pub game: &'a str,
    pub row: &'a str,
    pub says: &'a str,
    /// What the person looks at: `{clip}` or `{picture}`.
    pub look: Value,
    pub asset: Option<&'a str>,
    pub version: Option<&'a str>,
    /// `{ladder, stage, asset}`, where it was raised.
    pub from: Option<Value>,
}

/// Words that ask about the work and not about what the person sees: the
/// tools' own steps and the state a clip starts in. A question with one of
/// these is the agent's or a check's to decide (issue 199: of 227 turns on
/// one game's cards, many were "i don't understand the question", and most
/// of those cards asked how a clip starts).
const WORK_WORDS: &[&str] = &[
    "gate",
    "lock",
    "locked",
    "unlock",
    "worktree",
    "patch",
    "commit",
    "merge",
    "rebase",
    "branch",
    "clip start",
    "clip starts",
    "clip's start",
    "start point",
    "start state",
    "state hash",
    "save state",
    "ram",
    "address",
    "frame count",
    "runner",
    "worker",
    "quest log",
];

/// The first word about the work in `says` ([`WORK_WORDS`], whole words,
/// any case), or None when it asks only about what the person sees.
pub fn invisible(says: &str) -> Option<&'static str> {
    let t: String = says
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = t.split_whitespace().collect();
    WORK_WORDS.iter().copied().find(|w| {
        let want: Vec<&str> = w.split(' ').collect();
        words.windows(want.len()).any(|win| win == want.as_slice())
    })
}

/// Whether `look` names something the person can see: a clip (by number or
/// id) or a picture.
pub fn shows(look: &Value) -> bool {
    let c = &look["clip"];
    c["n"].is_u64()
        || c["id"].as_str().is_some_and(|s| !s.is_empty())
        || look["picture"].as_str().is_some_and(|s| !s.is_empty())
}

/// Why `q` may not be raised to the person, or None.
pub fn refused(q: &Question) -> Option<String> {
    if q.says.trim().is_empty() {
        return Some(format!(
            "{} has no question in words: give the row its sentence (--plain WORDS)",
            q.row
        ));
    }
    if !shows(&q.look) {
        return Some(format!(
            "{} asks with nothing to look at: a question names the clip (and its frames) or the picture that shows what it asks about",
            q.row
        ));
    }
    if let Some(w) = invisible(q.says) {
        return Some(format!(
            "{} asks about the work (\"{w}\"), which the person can't see: decide it yourself or with a check, and ask them only about what a clip or a picture shows",
            q.row
        ));
    }
    None
}

/// Every question, newest first.
pub fn all(home: &Path) -> Vec<Value> {
    every(home).into_iter().filter(is_question).collect()
}

/// The questions that wait for the person ([`waits`]), newest first.
pub fn waiting(home: &Path) -> Vec<Value> {
    all(home).into_iter().filter(waits).collect()
}

/// The question row `row` of `game` has waiting, if any.
pub fn of_row(home: &Path, game: &str, row: &str) -> Option<Value> {
    let key = format!("{game}/{row}");
    waiting(home).into_iter().find(|a| a["row"] == json!(key))
}

/// Raises `q`, or gives the question its row has waiting: the same words
/// give it back as it is (a later stays later); other words or another
/// look ask again on the same record, open. The row's newest question,
/// answered in the same words on the same look, is given back as it is
/// and not asked again. A refused question
/// ([`refused`]) writes nothing.
pub fn ask(home: &Path, q: &Question) -> Result<Value, String> {
    if let Some(why) = refused(q) {
        return Err(why);
    }
    let says = super::capped(q.says.trim());
    if let Some(a) = of_row(home, q.game, q.row) {
        let id = a["id"].as_str().unwrap_or_default().to_owned();
        return update(home, &id, |v| {
            if v["says"] != json!(says) || v["look"] != q.look {
                v["says"] = json!(says);
                v["look"] = q.look.clone();
                v["state"] = json!("open");
                v["asked_ms"] = json!(now_ms());
                if let Some(o) = v.as_object_mut() {
                    o.remove("later_ms");
                }
            }
            set_asset(v, q);
            Ok(v.clone())
        });
    }
    // The same question the person answered last is not asked again: their
    // words are in the row's talk for its agent.
    let key = format!("{}/{}", q.game, q.row);
    if let Some(a) = all(home).into_iter().find(|a| a["row"] == json!(key))
        && a["state"] == json!("answered")
        && a["says"] == json!(says)
        && a["look"] == q.look
    {
        return Ok(a);
    }
    let made = now_ms();
    let id = format!(
        "{made}-q-{}",
        super::short_code(&format!("{}/{}", q.game, q.row), 8).to_lowercase()
    );
    let taken: Vec<String> = every(home)
        .iter()
        .filter(|c| in_play(c, made) || waits(c))
        .map(short_of)
        .collect();
    let mut v = json!({
        "id": id,
        "of": QUESTION,
        "game": q.game,
        "row": format!("{}/{}", q.game, q.row),
        "says": says,
        "look": q.look,
        "made_ms": made,
        "state": "open",
        "short": free_short(&id, |s| taken.iter().any(|t| t == s)),
    });
    set_asset(&mut v, q);
    write(home, &v)?;
    Ok(v)
}

fn set_asset(v: &mut Value, q: &Question) {
    if let Some(a) = q.asset {
        v["asset"] = json!(a);
    }
    if let Some(ver) = q.version {
        v["version"] = json!(ver);
    }
    if let Some(f) = &q.from {
        v["from"] = f.clone();
    }
}

/// Moves question `id` to `state` (`later`, `open`, `answered`,
/// `closed`) with what goes with it: the time, and the person's words on
/// an answer or why on a close. Only a waiting question moves; Err says
/// why not.
pub fn set_state(home: &Path, id: &str, state: &str, words: &str) -> Result<Value, String> {
    let a = read(home, id).ok_or_else(|| format!("there's no question {id}"))?;
    if !is_question(&a) {
        return Err(format!("{id} is a card, not a row's question"));
    }
    update(home, id, |v| {
        if !waits(v) {
            return Err(format!(
                "question {id} is {} already",
                v["state"].as_str().unwrap_or("gone")
            ));
        }
        let now = now_ms();
        v["state"] = json!(state);
        match state {
            "later" => v["later_ms"] = json!(now),
            "open" => {
                if let Some(o) = v.as_object_mut() {
                    o.remove("later_ms");
                }
            }
            "answered" => {
                v["answered_ms"] = json!(now);
                if !words.trim().is_empty() {
                    v["words"] = json!(super::capped(words.trim()));
                }
            }
            "closed" => {
                v["closed_ms"] = json!(now);
                if !words.trim().is_empty() {
                    v["why"] = json!(words.trim());
                }
            }
            s => return Err(format!("a question can't be {s}")),
        }
        Ok(v.clone())
    })
}

/// Closes the question row `row` of `game` has waiting, saying `why`;
/// None when it has none.
pub fn close_row(home: &Path, game: &str, row: &str, why: &str) -> Option<Value> {
    let a = of_row(home, game, row)?;
    set_state(home, a["id"].as_str()?, "closed", why).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip() -> Value {
        json!({"clip": {"n": 2, "from": 10, "to": 90, "look": "game"}})
    }

    /// A row's question is one record: asked twice in the same words it is
    /// the same ask, asked in other words it is that ask again, and it is
    /// listed apart from the yes cards.
    #[test]
    fn a_rows_question_is_one_ask_wherever_it_is_asked() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let q = Question {
            game: "moss-hop",
            row: "hop",
            says: "Does the hop land on the ledge?",
            look: clip(),
            ..Question::default()
        };
        let a = ask(home, &q).unwrap();
        assert_eq!(a["state"], "open");
        assert_eq!(a["row"], "moss-hop/hop");
        let b = ask(home, &q).unwrap();
        assert_eq!(a["id"], b["id"]);
        let c = ask(
            home,
            &Question {
                says: "Does the hop clear the gap?",
                ..q.clone()
            },
        )
        .unwrap();
        assert_eq!(a["id"], c["id"]);
        assert_eq!(c["says"], "Does the hop clear the gap?");
        assert_eq!(all(home).len(), 1);
        assert!(super::super::all(home).is_empty(), "no yes card");
        assert_eq!(of_row(home, "moss-hop", "hop").unwrap()["id"], a["id"]);
    }

    /// LATER puts it off and it still waits for the row; the same words
    /// again keep it later, an answer or a close ends it.
    #[test]
    fn later_is_a_state_of_the_ask() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let q = Question {
            game: "moss-hop",
            row: "hop",
            says: "Does the hop land on the ledge?",
            look: clip(),
            ..Question::default()
        };
        let id = ask(home, &q).unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(set_state(home, &id, "later", "").unwrap()["state"], "later");
        assert_eq!(ask(home, &q).unwrap()["state"], "later");
        assert!(of_row(home, "moss-hop", "hop").is_some());
        assert_eq!(set_state(home, &id, "open", "").unwrap()["state"], "open");
        let done = set_state(home, &id, "answered", "it lands short").unwrap();
        assert_eq!(done["words"], "it lands short");
        assert!(of_row(home, "moss-hop", "hop").is_none());
        assert!(set_state(home, &id, "later", "").is_err());
    }

    /// A question names what the person looks at, and doesn't ask about
    /// the work: a gate, a lock, a worktree, a patch or how a clip starts.
    #[test]
    fn a_question_asks_only_what_the_person_can_see() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let base = Question {
            game: "moss-hop",
            row: "hop",
            says: "Does the hop land on the ledge?",
            look: clip(),
            ..Question::default()
        };
        assert!(
            ask(
                home,
                &Question {
                    look: Value::Null,
                    ..base.clone()
                }
            )
            .is_err()
        );
        for says in [
            "Should I run the gate now?",
            "Is it fine to lock this look?",
            "Which worktree holds the change?",
            "Does the patch look right?",
            "Should the clip start at frame 40?",
        ] {
            let e = ask(
                home,
                &Question {
                    says,
                    ..base.clone()
                },
            )
            .unwrap_err();
            assert!(e.contains("can't see"), "{says}: {e}");
        }
        assert!(all(home).is_empty());
        assert_eq!(invisible("Does the gateway look right?"), None);
        assert_eq!(invisible("Is the clock right?"), None);
        assert!(ask(home, &base).is_ok());
    }
}
