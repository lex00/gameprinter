//! The person's yes on the page: the asks `gp_run` left when it refused a
//! command for want of a yes (gp_mcp::asks), and the page's YES and NO.
//! The page shows them from the status line's answer (`waits_for_yes`);
//! these routes list them and write the answer.
//!
//! | Endpoint | What |
//! |---|---|
//! | `GET /api/asks` | The asks still open, and the yeses not yet used, newest first, each with `short` (its short id, such as K7Q2: gp_mcp::asks::short_of, shown on the card and taken by `POST /api/asks/ID` and wherever else a card's id is), `kind` (POSE, GAME CHANGE, TOOLS CHANGE ...: gp_mcp::asks::kind_of) and `buttons` (`[{word, answer, title}]`, gp_mcp::asks::buttons: YES worded for the kind, NO, KEEP IT AND FIX THIS and NOT NEEDED ANY MORE); a gate card in play whose patch changes the same lines as another card's or a waiting hand-in's has `overlaps` and `overlap_says` naming their rows (super::overlap); open cards of one row and command that differ by one argument only have `group` {id, n, by, row} and `differs`, their own value of it (gp_mcp::asks::mark_groups), and a card whose command's words wouldn't tell it apart has `line`, its first line; a card whose yes nothing ran in the time a yes holds is open again with `came_back` {at_ms, said_ms, why} (gp_mcp::asks::reopen_unrun_yeses) |
//! | (in `GET /api/asks`) | After the cards, each row's question waiting for the person (gp_mcp::asks::question, `of` `question`, `kind` `QUESTION`): `{id, short, row, says, look, state}` with state `open` (YOUR TURN) or `later` (put off); the quest logs are brought in step first (crate::mechanic::row_asks::sync_all), so a row asking with a clip always has its question and one moved on has none |
//! | `POST /api/asks/{id}` on a question | `{answer: "later" \| "now" \| "answer", words?}`: LATER puts it off, `now` brings it back to YOUR TURN, `answer` writes the words to the row's talk as the person's turn, which answers it. The same as `gp mechanic queue GAME ROW --later` / `--ask-now` |
//! | `POST /api/asks/{id}` | `{answer: "yes" \| "no" \| "fix" \| "not_needed", words?, duplicate_of?}`: the person's answer to an open ask (`id` its id or its short id), with what they wrote beside it (the page sends a card's words only this way, with the button pressed: mechanic/card-answer.js): kept on the ask, written to its row's talk as their turn, and put in the row's note when the row is settled by the card. `yes` runs it. `no` does nothing of it; with words the runner sends the row to next with them, and with `duplicate_of` (another open card of the game, the card's DUPLICATE OF) parks the row in line waiting on that card's row instead. `fix` (KEEP IT AND FIX THIS) needs words and a card with a row, and is refused without: nothing lands, the change is kept, and the row goes to next at once with the words and `kept` naming the card, so its next worker starts from the kept change (runner::put_kept). `not_needed` (NOT NEEDED ANY MORE) closes the card and sets its row done at once with the words; nothing lands and no worker starts; a card with no row just closes. The reply has `row` and, for these two, `row_status`. `{answer: "no", keep_going: true}`, what the page sent for DON'T LAND IT YET, is read as `fix`. An answer to a gate card whose change is on main already (runner::on_main) closes it as landed whatever the answer, and the reply's `on_main` says why. A card answered once refuses a second answer (409) |

use serde_json::{Value, json};

use super::{Ctx, Fail, Params, Route, post_only};
use crate::mechanic::http::{Request, Response};
use gp_mcp::asks;

pub(super) fn routes() -> Vec<Route> {
    vec![
        Route {
            path: "/api/asks",
            about: "What the agent waits for the person's yes on: the asks still open",
            handler: list,
        },
        Route {
            path: "/api/asks/{id}",
            about: "POST {answer: yes|no|fix|not_needed, words?}: the person's answer to an ask (by its id or short id), and what they wrote beside it",
            handler: answer,
        },
    ]
}

fn list(ctx: &Ctx, _req: &Request, _params: &Params) -> Result<Response, Fail> {
    let home = &ctx.paths.home;
    // The rows' questions in step with the quest logs first: a row asking
    // with a clip has its one ask, one moved on has none (GitHub issues
    // 210 and 125).
    crate::mechanic::row_asks::sync_all(home);
    // Each card with the quest-log row it is for (`GAME/ROW`), from its
    // step's worker record, so the page shows a row's card beside the row
    // after its step has closed.
    let shown: Vec<Value> = asks::shown(home)
        .into_iter()
        .map(|mut a| {
            if let Some((g, r)) = super::runner::ask_row(home, &a) {
                a["row"] = json!(format!("{g}/{r}"));
            }
            // Its buttons, from the one list gp's words about a card name
            // (gate-card-words-name-its-buttons).
            a["buttons"] = asks::buttons_json(&a);
            // What its top line calls it (POSE, GAME CHANGE, TOOLS CHANGE).
            a["kind"] = json!(asks::kind_of(&a));
            a
        })
        .collect();
    // Each card's short id, no two alike on the page.
    let shown = asks::with_shorts(shown);
    // Each gate card in play names the rows whose cards or hand-ins change
    // the same lines (cards-name-overlapping-patches).
    let shown = super::overlap::mark(home, shown);
    // The open cards of one row that differ by one argument go together
    // (card-first-lines-say-what-differs).
    let shown = asks::mark_groups(shown);
    // Each row's question, open or put off, after the cards: the same
    // record YOUR TURN and the pending page list (`of` "question").
    let questions: Vec<Value> = asks::question::waiting(home)
        .into_iter()
        .map(|mut a| {
            a["kind"] = json!("QUESTION");
            a["short"] = json!(asks::short_of(&a));
            a
        })
        .collect();
    let mut all = shown;
    all.extend(questions);
    Ok(Response::json(&json!({"asks": all})))
}

/// The person's answer to a row's question `a`: `later` (LATER), `now`
/// (back to YOUR TURN), or `answer` with words, which go to the row's talk
/// as their turn and so answer it (mechanic::row_asks::after_turn).
fn answer_question(ctx: &Ctx, a: &Value, v: &Value) -> Result<Response, Fail> {
    let home = &ctx.paths.home;
    let (game, row) = a["row"]
        .as_str()
        .and_then(|r| r.split_once('/'))
        .ok_or_else(|| Fail::conflict("the question names no row".to_owned()))?;
    match v["answer"].as_str() {
        Some(w @ ("later" | "now")) => {
            let out = crate::mechanic::row_asks::put_off(home, game, row, w == "later")
                .map_err(Fail::conflict)?;
            Ok(Response::json(&out))
        }
        Some("answer") => {
            let words = v["words"].as_str().unwrap_or("").trim();
            if words.is_empty() {
                return Err(Fail::bad_request("an answer to a question has words"));
            }
            let s = crate::mechanic::session::Session::open_or_make(&ctx.paths, game, row)
                .map_err(|e| Fail::conflict(format!("{e:#}")))?;
            let none: &[u64] = &[];
            s.turn_once(json!({"by": "player", "text": words, "clips": none}))
                .map_err(|e| Fail::conflict(format!("{e:#}")))?;
            let id = a["id"].as_str().unwrap_or_default();
            Ok(Response::json(&asks::read(home, id).unwrap_or(Value::Null)))
        }
        _ => Err(Fail::bad_request(
            "a row's question takes answer later, now or answer (with words)",
        )),
    }
}

/// What the person pressed on a card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Yes,
    No,
    /// KEEP IT AND FIX THIS.
    Fix,
    /// NOT NEEDED ANY MORE.
    NotNeeded,
}

impl Pressed {
    /// The answer as the card's buttons name it (gp_mcp::asks::buttons).
    fn answer(self) -> &'static str {
        match self {
            Pressed::Yes => "yes",
            Pressed::No => "no",
            Pressed::Fix => "fix",
            Pressed::NotNeeded => "not_needed",
        }
    }
}

fn answer(ctx: &Ctx, req: &Request, params: &Params) -> Result<Response, Fail> {
    post_only(req)?;
    let home = &ctx.paths.home;
    // The card by its id or its short id (K7Q2).
    let named = params.get("id").map(String::as_str).unwrap_or("");
    let id = asks::resolve(home, named).map_err(Fail::conflict)?;
    let id = id.as_str();
    let v: Value = super::body(req)?;
    if let Some(q) = asks::read(home, id).filter(asks::question::is_question) {
        return answer_question(ctx, &q, &v);
    }
    let pressed = match v["answer"].as_str() {
        Some("yes") => Pressed::Yes,
        // What the page sent for DON'T LAND IT YET: the kept NO.
        Some("no") if v["keep_going"].as_bool() == Some(true) => Pressed::Fix,
        Some("no") => Pressed::No,
        Some("fix") => Pressed::Fix,
        Some("not_needed") => Pressed::NotNeeded,
        _ => return Err(Fail::bad_request("answer is yes, no, fix or not_needed")),
    };
    if v["keep_going"].as_bool() == Some(true) && pressed != Pressed::Fix {
        return Err(Fail::bad_request("keep_going goes with a NO"));
    }
    let a = match pressed {
        Pressed::Yes => asks::Answer::Yes,
        _ => asks::Answer::No,
    };
    let words = v["words"].as_str().unwrap_or("").trim();
    let dup = duplicate_of(home, id, pressed == Pressed::No, &v)?;
    let card = asks::read(home, id).filter(|c| asks::is_open(c, asks::now_ms()));
    // KEEP IT AND FIX THIS says what to fix, and has a row for a worker to
    // fix it on: refused before anything is written, so the card stays
    // open with the person's words still in its box.
    if pressed == Pressed::Fix
        && let Some(c) = &card
    {
        if words.is_empty() {
            return Err(Fail::bad_request(
                "KEEP IT AND FIX THIS needs your words: write what to fix, then send it. Nothing was answered",
            ));
        }
        if super::runner::ask_row(home, c).is_none() {
            return Err(Fail::bad_request(
                "this card has no quest-log row, so no worker can take up what you wrote: answer NO with your words, or NOT NEEDED ANY MORE. Nothing was answered",
            ));
        }
    }
    // A gate card whose change is on main already (landed by hand) has
    // nothing to land: whatever the answer, it closes as landed and the
    // reply says why (`on_main`), where before a YES to it ran a gate that
    // could only fail (card-stays-after-its-change-landed).
    let on_main = card.as_ref().and_then(|c| {
        let tools = super::runner::tools_checkout(&ctx.repo);
        let repo = super::runner::card_repo(c, &ctx.games, &tools)?;
        super::runner::on_main(home, &repo, c)
    });
    // What kind of NO it is goes on the ask in the same write as the NO:
    // the runner settles a row by its card as soon as it sees the answer.
    let mut marks: Vec<(&str, Value)> = Vec::new();
    match pressed {
        Pressed::Fix => marks.push((asks::KEEP_GOING, json!(true))),
        Pressed::NotNeeded => marks.push((asks::NOT_NEEDED, json!(true))),
        _ => {}
    }
    if let Some(d) = &dup {
        marks.push(("duplicate_of", json!(d)));
    }
    let done = match &on_main {
        Some((why, commit)) => {
            asks::settle_on_main(home, id, why, commit.as_deref(), words).map_err(Fail::conflict)?
        }
        None => asks::answer_marked(home, id, a, words, &marks).map_err(Fail::conflict)?,
    };
    let mut out = done.clone();
    if let Some((why, _)) = &on_main {
        out["on_main"] = json!(why);
    }
    let row = super::runner::ask_row(home, &done);
    // These two move the row here, before the person's words reach its
    // talk (runner::settle_card_now says why); a YES or a NO is the
    // runner's to settle (runner::settle_card_rows).
    if matches!(pressed, Pressed::Fix | Pressed::NotNeeded)
        && on_main.is_none()
        && let Some(st) = super::runner::settle_card_now(home, id)
    {
        out["row_status"] = json!(st);
    }
    // The words go to the card's row as the person's turn, so its worker
    // reads them with the row. KEEP IT AND FIX THIS and NOT NEEDED ANY
    // MORE are said there with no words too, as is a card closed on main.
    let said_words = done["words"].as_str().map(str::to_owned).or_else(|| {
        (matches!(pressed, Pressed::Fix | Pressed::NotNeeded) || on_main.is_some())
            .then(String::new)
    });
    if let Some(w) = said_words
        && let Some((game, row)) = row
    {
        // The word on the button the person pressed.
        let said = asks::buttons(done["command"].as_str().unwrap_or(""))
            .into_iter()
            .find(|b| b.answer == pressed.answer())
            .map_or_else(|| pressed.answer().to_uppercase(), |b| b.word);
        let w = match &on_main {
            Some((why, _)) if w.is_empty() => {
                format!("{why}; the card closed with nothing to land")
            }
            Some((why, _)) => format!("{w} ({why}; the card closed with nothing to land)"),
            None if w.is_empty() => format!(
                "{}; nothing lands and no worker starts",
                super::runner::NOT_NEEDED_NOTE
            ),
            None if pressed == Pressed::NotNeeded => {
                format!("{w} ({})", super::runner::NOT_NEEDED_NOTE)
            }
            None => w,
        };
        let short = asks::short_of(&done);
        let text = match dup.as_ref().filter(|_| on_main.is_none()) {
            Some(d) => format!(
                "NO to card {short} ({}), a duplicate of card {d}: {w}",
                super::runner::card_what(&done)
            ),
            None => format!(
                "{said} to card {short} ({}): {w}",
                super::runner::card_what(&done)
            ),
        };
        let turn = crate::mechanic::session::Session::open_or_make(&ctx.paths, &game, &row)
            .and_then(|s| s.turn_keeping_status(json!({"by": "player", "text": text, "card": id})));
        out["row"] = json!(format!("{game}/{row}"));
        if let Err(e) = turn {
            out["talk_error"] = json!(format!("{e:#}"));
        }
    }
    Ok(Response::json(&out))
}

/// The card a NO names as the one ask `id` duplicates (`duplicate_of`):
/// another ask on file, of the same game, still open or holding a yes.
/// Refused with any answer but a plain NO, or when it names no such card.
fn duplicate_of(
    home: &std::path::Path,
    id: &str,
    plain_no: bool,
    v: &Value,
) -> Result<Option<String>, Fail> {
    let Some(other) = v["duplicate_of"]
        .as_str()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    else {
        return Ok(None);
    };
    if !plain_no {
        return Err(Fail::bad_request("duplicate_of goes with a NO"));
    }
    // The other card by its id or its short id.
    let other = asks::resolve_or(home, other);
    let other = other.as_str();
    if other == id {
        return Err(Fail::bad_request("a card isn't a duplicate of itself"));
    }
    let Some(mine) = asks::read(home, id) else {
        let why = format!("there's no ask {id}");
        return Err(Fail::conflict(why));
    };
    let Some(b) = asks::read(home, other) else {
        let why = format!("duplicate_of: there's no card {other}");
        return Err(Fail::bad_request(why));
    };
    let now = asks::now_ms();
    let state = b["state"].as_str().unwrap_or("?");
    if !(asks::is_open(&b, now) || asks::is_yes(&b, now) || state == "running") {
        let why = format!("duplicate_of: card {other} isn't open any more ({state})");
        return Err(Fail::bad_request(why));
    }
    if b["game"] != mine["game"] {
        let why = format!("duplicate_of: card {other} is for another game");
        return Err(Fail::bad_request(why));
    }
    Ok(Some(other.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gp serve for a temp home, with row `row` of rooftop in line and
    /// its card `ask-1` open (short id K7Q2).
    fn rig(t: &std::path::Path, row: &str) -> Ctx {
        let paths = gp_evidence::Paths {
            home: t.join("home"),
            store: t.join("home/store"),
            roms: t.join("home/roms"),
        };
        let f = paths.home.join("mechanics/rooftop/queue.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(
            &f,
            json!([{"mechanic": row, "status": "in line", "note": "Its card waits for your YES"}])
                .to_string(),
        )
        .unwrap();
        super::super::runner::test_card(
            &paths.home,
            1,
            asks::now_ms() - 1000,
            "rooftop",
            row,
            json!({"state": "open", "short": "K7Q2"}),
        );
        Ctx {
            paths,
            repo: t.join("tools"),
            editor: None,
            games: t.join("games"),
            modules: Default::default(),
            routes: Vec::new(),
            port: 0,
        }
    }

    /// POST /api/asks/ID with `body`: the status and the reply (or the
    /// refusal's words as `error`).
    fn post(ctx: &Ctx, id: &str, body: Value) -> (u16, Value) {
        let req = Request {
            method: "POST".into(),
            path: format!("/api/asks/{id}"),
            query: Default::default(),
            headers: Default::default(),
            body: body.to_string().into_bytes(),
        };
        let mut params = Params::new();
        params.insert("id", id.to_owned());
        match answer(ctx, &req, &params) {
            Ok(r) => (r.status, serde_json::from_slice(&r.body).unwrap()),
            Err(f) => (f.status, json!({"error": f.message})),
        }
    }

    fn row(ctx: &Ctx, m: &str) -> Value {
        let f = ctx.paths.home.join("mechanics/rooftop/queue.json");
        crate::mechanic::session::read_queue(&f)
            .into_iter()
            .find(|r| r["mechanic"] == json!(m))
            .unwrap()
    }

    fn talk(ctx: &Ctx, m: &str) -> Vec<Value> {
        let s = crate::mechanic::session::Session::open_or_make(&ctx.paths, "rooftop", m).unwrap();
        s.turns().unwrap()
    }

    /// KEEP IT AND FIX THIS needs a this: sent with no words it is refused
    /// with why and the card stays open, so nothing was answered. With
    /// words (and by the card's short id) the card closes as a kept NO,
    /// its row is next at once carrying the words and the card whose
    /// change it kept, and the words are in the row's talk. A second
    /// answer to the card is refused: it was answered.
    #[test]
    fn keep_it_and_fix_this_needs_words_and_sends_the_row_back_with_them() {
        let t = tempfile::tempdir().unwrap();
        let ctx = rig(t.path(), "chimney");
        for body in [
            json!({"answer": "fix"}),
            json!({"answer": "fix", "words": "   "}),
            json!({"answer": "no", "keep_going": true}),
        ] {
            let (status, out) = post(&ctx, "ask-1", body);
            assert_eq!(status, 400, "{out}");
            assert!(
                out["error"].as_str().unwrap().contains("needs your words"),
                "{out}"
            );
        }
        assert_eq!(
            asks::read(&ctx.paths.home, "ask-1").unwrap()["state"],
            "open"
        );
        assert_eq!(row(&ctx, "chimney")["status"], "in line");

        let said = "the smoke should drift left";
        let (status, out) = post(&ctx, "k7q2", json!({"answer": "fix", "words": said}));
        assert_eq!(status, 200, "{out}");
        assert_eq!(out["id"], "ask-1", "found by its short id");
        assert_eq!(
            (out["state"].as_str(), out["keep_going"].as_bool()),
            (Some("no"), Some(true))
        );
        assert_eq!(out["row"], "rooftop/chimney");
        assert_eq!(out["row_status"], "next");
        let r = row(&ctx, "chimney");
        assert_eq!(r["status"], "next");
        assert!(r["note"].as_str().unwrap().contains(said), "{r}");
        assert_eq!(r["kept"]["card"], "ask-1");
        let turns = talk(&ctx, "chimney");
        let text = turns.last().unwrap()["text"].as_str().unwrap();
        assert!(
            text.starts_with("KEEP IT AND FIX THIS to card K7Q2") && text.ends_with(said),
            "{text}"
        );
        // A second press, or another answer after it: refused, nothing moves.
        for body in [
            json!({"answer": "fix", "words": "again"}),
            json!({"answer": "yes"}),
        ] {
            let (status, out) = post(&ctx, "ask-1", body);
            assert_eq!(status, 409, "{out}");
        }
        assert_eq!(talk(&ctx, "chimney").len(), turns.len());
        assert_eq!(row(&ctx, "chimney"), r);
    }

    /// NOT NEEDED ANY MORE is an answer of its own: the card closes, its
    /// row is done at once with the words, and the person's turn in the
    /// row's talk (written after) wakes no worker. With no words it closes
    /// all the same. An unknown answer is refused.
    #[test]
    fn not_needed_any_more_closes_the_card_and_its_row_from_the_page() {
        let t = tempfile::tempdir().unwrap();
        let ctx = rig(t.path(), "gutter");
        let (status, out) = post(&ctx, "ask-1", json!({"answer": "later"}));
        assert_eq!(status, 400, "{out}");
        let (status, out) = post(
            &ctx,
            "K7Q2",
            json!({"answer": "not_needed", "words": "I fixed it by hand"}),
        );
        assert_eq!(status, 200, "{out}");
        assert_eq!(
            (out["state"].as_str(), out["not_needed"].as_bool()),
            (Some("no"), Some(true))
        );
        assert_eq!(out["row_status"], "done");
        let r = row(&ctx, "gutter");
        assert_eq!(r["status"], "done");
        let note = r["note"].as_str().unwrap();
        assert!(
            note.contains("I fixed it by hand")
                && note.contains(super::super::runner::NOT_NEEDED_NOTE),
            "{note}"
        );
        let turns = talk(&ctx, "gutter");
        let text = turns.last().unwrap()["text"].as_str().unwrap();
        assert!(
            text.starts_with("NOT NEEDED ANY MORE to card K7Q2"),
            "{text}"
        );
        // The row with those words last in its talk is no step.
        let settings = gp_mcp::steps::settings(&ctx.paths.home);
        let last = turns.last().cloned();
        assert!(crate::steps::row_open(&settings, "rooftop", &r, || last, || false).is_err());
        let (status, _) = post(&ctx, "ask-1", json!({"answer": "not_needed"}));
        assert_eq!(status, 409);

        // No words: closed, and the talk says what was pressed.
        let t2 = tempfile::tempdir().unwrap();
        let ctx = rig(t2.path(), "attic");
        let (status, out) = post(&ctx, "ask-1", json!({"answer": "not_needed"}));
        assert_eq!(status, 200, "{out}");
        assert_eq!(row(&ctx, "attic")["status"], "done");
        assert_eq!(talk(&ctx, "attic").len(), 1);
    }
}
