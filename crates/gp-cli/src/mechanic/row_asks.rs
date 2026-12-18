//! A quest-log row's question as its one ask (gp_mcp::asks::question,
//! GitHub issues 210 and 125): what writes a row asking the person raises
//! it, an answer in the row's talk answers it, and a row that moved on
//! closes it. YOUR TURN and the pending page list the asks, not the rows'
//! talk, status lines or notes.
//!
//! The rows a status write doesn't reach (the scoreboard's confirm rows,
//! the runner's moves) are kept in step by [`sync`], which gp serve's
//! `GET /api/asks` runs over every game's quest log before it lists them.

use std::path::{Path, PathBuf};

use gp_mcp::asks::question::{self, Question};
use serde_json::{Value, json};

use super::session::read_queue;

/// A game's quest log, under `home`.
fn queue_of(home: &Path, game: &str) -> PathBuf {
    home.join("mechanics").join(game).join("queue.json")
}

/// Whether words speak of a card (press YES, the card is up): a row whose
/// question is its card's asks nothing of its own; the card does.
fn of_card(t: &str) -> bool {
    t.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "card" || w == "cards")
        || t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "YES")
}

/// What row `r` gives the person to look at: its clip, or Null.
pub(crate) fn look_of(r: &Value) -> Value {
    match r.get("clip").filter(|c| c.is_object()) {
        Some(c) => json!({"clip": c}),
        None => Value::Null,
    }
}

/// The question row `r` asks in words: its plain sentence, else its note
/// unless that speaks of a card, else, for a look to confirm, "Watch ROW
/// beside the original. ..." as the page said it before.
pub(crate) fn words_of(r: &Value) -> Option<String> {
    let s = |k: &str| {
        r[k].as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    if let Some(p) = s("plain") {
        return Some(p);
    }
    if let Some(n) = s("note").filter(|n| !of_card(n)) {
        return Some(n);
    }
    crate::approved::confirmable(r).then(|| {
        // The scoreboard line a confirm row came from, else its name.
        let line = r["from"]
            .as_str()
            .and_then(|f| f.strip_prefix("scoreboard line "))
            .and_then(|f| f.split_once(", measured"))
            .map(|(l, _)| l.to_owned());
        let part = line.unwrap_or_else(|| {
            r["mechanic"]
                .as_str()
                .unwrap_or("it")
                .trim_start_matches("confirm-")
                .replace('-', " ")
        });
        format!(
            "Watch {part} beside the original. If it looks right, press CONFIRM; if not, say what is wrong."
        )
    })
}

/// Whether row `r` asks the person with something to look at.
fn asks_with_look(r: &Value) -> bool {
    r["status"] == json!("asking you") && question::shows(&look_of(r))
}

/// Raises row `r`'s question with `says` (else its own words, [`words_of`]),
/// or gives the one it has. Err says why it can't be asked.
pub(crate) fn raise(
    home: &Path,
    game: &str,
    r: &Value,
    says: Option<&str>,
) -> Result<Value, String> {
    let row = r["mechanic"].as_str().unwrap_or("");
    let words = says
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| words_of(r))
        .unwrap_or_default();
    question::ask(
        home,
        &Question {
            game,
            row,
            says: &words,
            look: look_of(r),
            asset: Some(&crate::claims::row_asset(game, row)),
            ..Question::default()
        },
    )
}

/// After a turn in row `r`'s talk: the person's answers its question;
/// the agent's, with the row asking with a clip, is the question.
pub(crate) fn after_turn(home: &Path, game: &str, r: &Value, by_player: bool, words: &str) {
    let row = r["mechanic"].as_str().unwrap_or("");
    if by_player {
        if let Some(a) = question::of_row(home, game, row)
            && let Some(id) = a["id"].as_str()
            && let Err(e) = question::set_state(home, id, "answered", words)
        {
            eprintln!("{game}/{row}: its question wasn't marked answered: {e}");
        }
        return;
    }
    if asks_with_look(r) && question::invisible(words).is_none() {
        let _ = raise(home, game, r, Some(words));
    }
}

/// Keeps one row's question in step with the row: a row asking with a
/// clip and words has its question; a row no longer asking, or with
/// nothing left to look at, has none waiting; and a question about the
/// work (one raised before such questions were refused, GitHub issue 199:
/// how a clip starts, a gate, a lock) is closed, for the agent or a check
/// to decide. Returns the question waiting, if any.
pub(crate) fn sync_row(home: &Path, game: &str, r: &Value) -> Option<Value> {
    let row = r["mechanic"].as_str()?;
    if r["status"] != json!("asking you") {
        question::close_row(home, game, row, "the row is no longer asking you");
        return None;
    }
    if !asks_with_look(r) {
        question::close_row(home, game, row, "the row has nothing to look at");
        return None;
    }
    match question::of_row(home, game, row) {
        Some(a) if a["says"].as_str().and_then(question::invisible).is_some() => {
            question::close_row(
                home,
                game,
                row,
                "it asks about the work, which the person can't see: the agent or a check decides it",
            );
            None
        }
        Some(a) => Some(a),
        None => raise(home, game, r, None).ok().filter(question::waits),
    }
}

/// [`sync_row`] for every row of `game`'s quest log, and a close for each
/// question whose row is gone from it. Returns the questions it raised or
/// closed, as `GAME/ROW`.
pub(crate) fn sync(home: &Path, game: &str) -> Vec<String> {
    let rows = read_queue(&queue_of(home, game));
    let before: Vec<String> = question::waiting(home)
        .iter()
        .filter(|a| a["game"] == json!(game))
        .filter_map(|a| a["row"].as_str().map(str::to_owned))
        .collect();
    for r in &rows {
        sync_row(home, game, r);
    }
    for key in &before {
        let row = key.split_once('/').map_or("", |(_, r)| r);
        if !rows.iter().any(|r| r["mechanic"] == json!(row)) {
            question::close_row(home, game, row, "the row is gone from the quest log");
        }
    }
    let after: Vec<String> = question::waiting(home)
        .iter()
        .filter(|a| a["game"] == json!(game))
        .filter_map(|a| a["row"].as_str().map(str::to_owned))
        .collect();
    let mut moved: Vec<String> = before
        .iter()
        .filter(|k| !after.contains(k))
        .chain(after.iter().filter(|k| !before.contains(k)))
        .cloned()
        .collect();
    moved.sort();
    moved
}

/// [`sync`] for every game with a quest log in the home.
pub(crate) fn sync_all(home: &Path) {
    let Ok(dirs) = std::fs::read_dir(home.join("mechanics")) else {
        return;
    };
    for d in dirs.flatten() {
        if d.path().join("queue.json").is_file()
            && let Some(g) = d.file_name().to_str()
            && gp_mcp::asks::game_ok(g)
        {
            sync(home, g);
        }
    }
}

/// The person's LATER on row `row`'s question (`later` true), or bringing
/// it back to YOUR TURN: the one thing `gp mechanic queue --later` and
/// `--ask-now` and the page's buttons do.
pub(crate) fn put_off(home: &Path, game: &str, row: &str, later: bool) -> Result<Value, String> {
    let a = question::all(home)
        .into_iter()
        .find(|a| a["row"] == json!(format!("{game}/{row}")) && question::waits(a))
        .ok_or_else(|| format!("{game}/{row} has no question waiting for the person"))?;
    let id = a["id"].as_str().unwrap_or_default();
    question::set_state(home, id, if later { "later" } else { "open" }, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_rows(home: &Path, game: &str, rows: Value) {
        let f = queue_of(home, game);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, rows.to_string()).unwrap();
    }

    /// GitHub issue 125's case: a row asking with a clip and a plain
    /// sentence, and no turn in its talk (it was set so by another path
    /// than gp mechanic queue), has its question, and YOUR TURN lists it;
    /// once the row moves on the question is closed.
    #[test]
    fn a_row_asking_with_a_clip_and_no_talk_has_its_question() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        write_rows(
            home,
            "moss-hop",
            json!([
                {"mechanic": "hop", "status": "asking you", "plain": "Does the hop land on the ledge?",
                 "clip": {"n": 1, "from": 0, "to": 40, "look": "game"}},
                {"mechanic": "fall", "status": "asking you", "note": "Its card is on your page: press YES"},
                {"mechanic": "swim", "status": "next", "plain": "Swims"},
            ]),
        );
        sync(home, "moss-hop");
        let waiting = question::waiting(home);
        assert_eq!(waiting.len(), 1, "{waiting:?}");
        assert_eq!(waiting[0]["row"], "moss-hop/hop");
        assert_eq!(waiting[0]["says"], "Does the hop land on the ledge?");
        assert_eq!(waiting[0]["look"]["clip"]["n"], 1);
        write_rows(
            home,
            "moss-hop",
            json!([{"mechanic": "hop", "status": "next", "clip": {"n": 1}}]),
        );
        sync(home, "moss-hop");
        assert!(question::waiting(home).is_empty());
    }

    /// LATER keeps the question for its row, out of YOUR TURN's open list;
    /// the row's answer ends it.
    #[test]
    fn later_and_an_answer_on_a_rows_question() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let r = json!({"mechanic": "hop", "status": "asking you", "plain": "Does the hop land?",
            "clip": {"n": 1}});
        write_rows(home, "moss-hop", json!([r.clone()]));
        sync(home, "moss-hop");
        assert_eq!(
            put_off(home, "moss-hop", "hop", true).unwrap()["state"],
            "later"
        );
        sync(home, "moss-hop");
        assert_eq!(question::waiting(home)[0]["state"], "later");
        after_turn(home, "moss-hop", &r, true, "it lands short");
        assert!(question::waiting(home).is_empty());
        assert_eq!(question::all(home)[0]["words"], "it lands short");
    }

    /// GitHub issue 199: a question about the work already on file (how a
    /// clip starts) is closed and not raised again, and a row whose clip
    /// was taken off has no question waiting.
    #[test]
    fn questions_about_the_work_are_gone() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        // As a gp before the check wrote it.
        let dir = gp_mcp::asks::dir(home);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("1-q-old.json"),
            json!({"format": "gp-card 1", "id": "1-q-old", "of": "question", "game": "moss-hop",
                "row": "moss-hop/hop", "says": "Should the clip start at frame 40?",
                "look": {"clip": {"n": 1}}, "made_ms": 1, "state": "open"})
            .to_string(),
        )
        .unwrap();
        write_rows(
            home,
            "moss-hop",
            json!([{"mechanic": "hop", "status": "asking you",
                "plain": "Should the clip start at frame 40?", "clip": {"n": 1}},
                {"mechanic": "fall", "status": "asking you", "plain": "Does it fall?"}]),
        );
        sync(home, "moss-hop");
        assert!(question::waiting(home).is_empty());
        assert_eq!(question::all(home)[0]["state"], "closed");
    }
}
