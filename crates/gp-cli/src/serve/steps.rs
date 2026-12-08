//! The loop's steps on the page (docs/loop.md): the open steps of the
//! home, each with its id and words, and the person's WRONG on one, which
//! halts the loop (crate::wrong).
//!
//! | Endpoint | What |
//! |---|---|
//! | `GET /api/steps` | `{open, halted, workers, workers_kept, settings, runner}`: the open steps as `gp loop steps` gives them (a row that waits for a live worker with `waits`, "Waits for ROW, which holds the game"), the halt, the runner's workers that are live and its newest five (`workers_kept`: how many the home keeps; `gp loop steps --json` lists them all), the home's loop settings and the runner in words |
//! | `POST /api/steps/{id}/wrong` | `{why}`: marks open step `id` wrong; the loop halts until a landed change names the objection |
//! | `GET /api/scoreboard/{game}` | `{game, lines, held_out, error, done_ms}`: the game's scoreboard as kept (crate::scoreboard), each line with its owner's lock (`locked`) and its confirm row, or `lines: []` when the game has none; `done_ms`, when each row finished in the last day |

use serde_json::{Value, json};

use super::{Ctx, Fail, Params, Route, post_only};
use crate::mechanic::http::{Request, Response};

pub(super) fn routes() -> Vec<Route> {
    vec![
        Route {
            path: "/api/steps",
            about: "The loop's open steps, its halt and its settings",
            handler: list,
        },
        Route {
            path: "/api/steps/{id}/wrong",
            about: "POST {why}: the person marks an open step wrong, which halts the loop",
            handler: wrong,
        },
        Route {
            path: "/api/scoreboard/{game}",
            about: "The game's scoreboard: a line for each part worked on, with its state, background, sprites and approved looks, and how each moved",
            handler: scoreboard,
        },
    ]
}

fn scoreboard(ctx: &Ctx, _req: &Request, params: &Params) -> Result<Response, Fail> {
    let game = params.get("game").map(String::as_str).unwrap_or("");
    if !crate::next::games_in(&ctx.games).iter().any(|g| g == game) {
        return Err(Fail::not_found(format!(
            "no game {game} in the games checkout"
        )));
    }
    let mut v = crate::scoreboard::board(&ctx.paths.home, &ctx.games, game)
        .unwrap_or_else(|| json!({"game": game, "lines": [], "error": null}));
    let since = gp_mcp::asks::now_ms().saturating_sub(DAY_MS);
    v["done_ms"] = json!(done_since(&ctx.paths.home, game, since));
    Ok(Response::json(&v))
}

/// A day, in ms: the page counts the rows done since its own midnight
/// out of the last day's.
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// When each of the game's rows finished, newest first, since `since` (ms
/// since the epoch): the quest log's done rows by their last change, and
/// the archive's by when they closed.
fn done_since(home: &std::path::Path, game: &str, since: u64) -> Vec<u64> {
    let file = home.join("mechanics").join(game).join("queue.json");
    let q = crate::mechanic::session::read_queue(&file);
    let open = q
        .iter()
        .filter(|r| r["status"] == json!("done"))
        .filter_map(|r| r["changed_ms"].as_u64());
    let archived = crate::mechanic::archive::read_archive(home, game);
    let closed = archived.iter().filter_map(|r| r["closed_ms"].as_u64());
    let mut all: Vec<u64> = open.chain(closed).filter(|t| *t >= since).collect();
    all.sort_unstable();
    all.reverse();
    all
}

fn list(ctx: &Ctx, _req: &Request, _params: &Params) -> Result<Response, Fail> {
    let mut v = crate::loop_cmd::steps_json(&ctx.paths, Some(&ctx.games));
    // Each open row that waits for a live worker says for which, and what
    // that one holds (crate::steps::waits_for).
    let held: Vec<Value> = v["workers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| gp_mcp::steps::holds(w))
        .map(|w| w["step"].clone())
        .collect();
    if let Some(open) = v["open"].as_array_mut() {
        for s in open
            .iter_mut()
            .filter(|s| s["journey"] == json!("quest log"))
        {
            if let Some(w) = crate::steps::waits_for(s, &held) {
                s["waits"] = json!(w);
            }
        }
    }
    // The page draws the live workers and the newest few: only those are
    // sent, with how many the home keeps.
    if let Some(all) = v["workers"].as_array().cloned() {
        let (shown, kept) = shown_workers(all);
        v["workers"] = json!(shown);
        v["workers_kept"] = json!(kept);
    }
    v["settings"] = json!(gp_mcp::steps::settings(&ctx.paths.home));
    v["runner"] = super::runner::status(ctx);
    Ok(Response::json(&v))
}

/// How many of the newest workers the page lists whatever their state
/// (mechanic/screen.js, drawWorkers).
const NEWEST_SHOWN: usize = 5;

/// The workers `GET /api/steps` sends, of all the home keeps, newest
/// first: each one in a live state and the newest [`NEWEST_SHOWN`], in
/// their order, and how many there are in all. The home keeps every
/// worker's record, 1407 of them and 7 MB on 2026-12-07, and the page
/// asks every 3 s and draws these alone (GitHub issue 230).
fn shown_workers(all: Vec<Value>) -> (Vec<Value>, usize) {
    let kept = all.len();
    let shown = all
        .into_iter()
        .enumerate()
        .filter(|(i, w)| {
            *i < NEWEST_SHOWN || gp_mcp::steps::LIVE.contains(&w["state"].as_str().unwrap_or(""))
        })
        .map(|(_, w)| w)
        .collect();
    (shown, kept)
}

fn wrong(ctx: &Ctx, req: &Request, params: &Params) -> Result<Response, Fail> {
    post_only(req)?;
    let id = params.get("id").map(String::as_str).unwrap_or("");
    let v: Value = super::body(req)?;
    let why = v["why"].as_str().unwrap_or("");
    if why.trim().is_empty() {
        return Err(Fail::bad_request("why: say what is wrong with the step"));
    }
    let done = crate::wrong::mark(&ctx.paths, Some(&ctx.games), id, why)
        .map_err(|e| Fail::conflict(e.to_string()))?;
    Ok(Response::json(&done))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reply holds the live workers and the newest five, in their
    /// order, and the count of all: what the page's own filter keeps of
    /// the whole list it keeps of this one.
    #[test]
    fn the_reply_sends_the_live_workers_and_the_newest_five() {
        let state = |i: usize| match i {
            2 | 7 | 40 => "working",
            9 => "waiting for a yes",
            _ => "done",
        };
        let all: Vec<Value> = (0..50)
            .map(|i| json!({"id": i, "state": state(i)}))
            .collect();
        let (shown, kept) = shown_workers(all.clone());
        assert_eq!(kept, 50);
        let ids = |v: &[Value]| -> Vec<u64> { v.iter().filter_map(|w| w["id"].as_u64()).collect() };
        assert_eq!(ids(&shown), [0, 1, 2, 3, 4, 7, 9, 40]);
        // The page's filter (a live state, or one of the first five) on
        // the whole list and on what is sent gives the same workers.
        let page = |v: &[Value]| -> Vec<u64> {
            v.iter()
                .enumerate()
                .filter(|(i, w)| {
                    *i < 5 || gp_mcp::steps::LIVE.contains(&w["state"].as_str().unwrap())
                })
                .filter_map(|(_, w)| w["id"].as_u64())
                .collect()
        };
        assert_eq!(page(&shown), page(&all));
        assert_eq!(shown_workers(Vec::new()), (Vec::new(), 0));
    }
}
