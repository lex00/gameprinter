//! A batch of quest-log rows for the train (row batch-rows-hand-in,
//! docs/loop.md "The train"). On 2026-11-28 five small rows each ran a gate
//! of their own, a full check each, while the others were still being
//! built: the owner's rule, that a batch's rows are built first and checked
//! together at the end, lived only in a session's notes. Now a row carries
//! its batch (`gp mechanic queue GAME ROW --batch NAME`, or `gp mechanic
//! propose ... --batch NAME` for a new row), which marks it for the train;
//! the tool gate refuses a run of a batch while a worker of that batch is
//! live, and the train holds a batch's hand-ins until none is.

use std::path::Path;

use serde_json::{Map, Value, json};

/// Whether `name` can be a batch's name: lower-case letters, digits and
/// dashes, as a row's.
pub(crate) fn name_ok(name: &str) -> bool {
    crate::mechanic::session::name_ok(name) && !name.contains('_')
}

/// The words a row's iterating mark gets from its batch: they name the
/// train, so crate::steps::for_the_train holds for it.
fn train_words(name: &str) -> String {
    format!("for the train: batch {name}, gated with the batch's other rows by gp loop train")
}

/// Puts row `o` in batch `name` and marks it for the train. A row marked
/// iterating for another reason keeps those words, with the train's after
/// them.
pub(crate) fn mark(o: &mut Map<String, Value>, name: &str) {
    o.insert("batch".into(), json!(name));
    let had = o
        .get("iterating")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_owned);
    let words = match had {
        Some(w) if w.to_lowercase().contains("train") && w.contains(name) => w,
        Some(w) if w.to_lowercase().contains("train") => {
            format!("{}; batch {name}", w.trim_end_matches('.'))
        }
        Some(w) => format!("{}; {}", w.trim_end_matches('.'), train_words(name)),
        None => train_words(name),
    };
    o.insert("iterating".into(), json!(words));
}

/// The batch row `r` is in, if any.
pub(crate) fn of(r: &Value) -> Option<&str> {
    r["batch"].as_str().map(str::trim).filter(|b| !b.is_empty())
}

/// A live worker on a row of a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AtWork {
    pub batch: String,
    pub game: String,
    pub row: String,
    /// The worker's step id.
    pub step: String,
}

/// The row a worker's step is for (`row:GAME/ROW` of its touches).
fn row_of_step(step: &Value) -> Option<(String, String)> {
    let (g, r) = step["touches"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find_map(|t| t.strip_prefix("row:"))?
        .split_once('/')?;
    Some((g.to_owned(), r.to_owned()))
}

/// Game `game`'s quest log in `home`.
fn rows(home: &Path, game: &str) -> Vec<Value> {
    if !crate::mechanic::session::name_ok(game) {
        return Vec::new();
    }
    crate::mechanic::session::read_queue(&home.join("mechanics").join(game).join("queue.json"))
}

/// The batch of the row step `step` is for, read from its worker's record.
pub(crate) fn of_step(home: &Path, step: &str) -> Option<String> {
    gp_mcp::steps::workers(home)
        .into_iter()
        .find(|w| w["step"]["id"].as_str() == Some(step))
        .and_then(|w| row_of_step(&w["step"]))
        .and_then(|(g, r)| {
            rows(home, &g)
                .into_iter()
                .find(|x| x["mechanic"].as_str() == Some(&r))
                .and_then(|x| of(&x).map(str::to_owned))
        })
}

/// Which of `workers` (the runner's records) are live on a row of one of
/// `batches`, but for step `except` (the caller's own).
pub(crate) fn at_work_among(
    home: &Path,
    workers: &[Value],
    batches: &[String],
    except: Option<&str>,
) -> Vec<AtWork> {
    if batches.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<AtWork> = Vec::new();
    for w in workers.iter().filter(|w| gp_mcp::steps::holds(w)) {
        let step = w["step"]["id"].as_str().unwrap_or("").to_owned();
        if except.is_some_and(|e| e == step) {
            continue;
        }
        let Some((g, r)) = row_of_step(&w["step"]) else {
            continue;
        };
        let Some(b) = rows(home, &g)
            .iter()
            .find(|x| x["mechanic"].as_str() == Some(&r))
            .and_then(of)
            .map(str::to_owned)
        else {
            continue;
        };
        let a = AtWork {
            batch: b,
            game: g,
            row: r,
            step,
        };
        if batches.contains(&a.batch) && !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// [`at_work_among`] the runner's workers in `home`.
pub(crate) fn at_work(home: &Path, batches: &[String], except: Option<&str>) -> Vec<AtWork> {
    at_work_among(home, &gp_mcp::steps::workers(home), batches, except)
}

/// "batch b1 is still being built: a worker (loop-s...) is at work on
/// rooftop/tip-money".
pub(crate) fn words(at: &[AtWork]) -> String {
    let mut batches: Vec<&str> = at.iter().map(|a| a.batch.as_str()).collect();
    batches.sort_unstable();
    batches.dedup();
    let on: Vec<String> = at
        .iter()
        .map(|a| format!("{}/{} (loop-{})", a.game, a.row, a.step))
        .collect();
    format!(
        "batch {} is still being built: a worker is at work on {}",
        batches.join(", "),
        on.join(", ")
    )
}

/// The batches `rows` (GAME/ROW) are in, from their quest logs.
pub(crate) fn of_rows(home: &Path, rows_named: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (g, r) in rows_named {
        if let Some(b) = rows(home, g)
            .iter()
            .find(|x| x["mechanic"].as_str() == Some(r))
            .and_then(of)
            && !out.iter().any(|o| o == b)
        {
            out.push(b.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(step: &str, row: &str, state: &str) -> Value {
        json!({
            "state": state,
            "pid": std::process::id(),
            "step": {"id": step, "touches": [format!("row:rooftop/{row}")]},
        })
    }

    /// A batch's mark puts the row for the train, keeping a person's own
    /// iterating words; the check finds the batch's live workers but the
    /// caller's own and those of other batches or none.
    #[test]
    fn a_batch_is_at_work_while_a_worker_of_it_is_live() {
        let mut o = Map::new();
        mark(&mut o, "night-run");
        let r = Value::Object(o.clone());
        assert_eq!(of(&r), Some("night-run"));
        assert!(crate::steps::for_the_train(&r));
        mark(&mut o, "night-run");
        assert_eq!(
            o["iterating"]
                .as_str()
                .unwrap()
                .matches("batch night-run")
                .count(),
            1
        );
        let mut tried = Map::new();
        tried.insert("iterating".into(), json!("the owner tries it by hand."));
        mark(&mut tried, "night-run");
        let w = tried["iterating"].as_str().unwrap();
        assert!(
            w.starts_with("the owner tries it by hand; for the train"),
            "{w}"
        );
        assert!(!name_ok("Night run") && !name_ok("a_b") && name_ok("night-run"));

        let t = tempfile::tempdir().unwrap();
        let h = t.path();
        let q = h.join("mechanics").join("rooftop");
        std::fs::create_dir_all(&q).unwrap();
        std::fs::write(
            q.join("queue.json"),
            json!([
                {"mechanic": "tip-money", "status": "agent working", "batch": "night-run"},
                {"mechanic": "awning", "status": "agent working", "batch": "night-run"},
                {"mechanic": "chimney", "status": "agent working", "batch": "day-run"},
                {"mechanic": "gutter", "status": "agent working"},
            ])
            .to_string(),
        )
        .unwrap();
        let ws = vec![
            worker("s000000000001", "tip-money", "working"),
            worker("s000000000002", "awning", "working"),
            worker("s000000000003", "chimney", "working"),
            worker("s000000000004", "gutter", "working"),
            worker("s000000000005", "awning", "done"),
        ];
        let b = vec!["night-run".to_owned()];
        let at = at_work_among(h, &ws, &b, Some("s000000000001"));
        assert_eq!(
            at,
            vec![AtWork {
                batch: "night-run".into(),
                game: "rooftop".into(),
                row: "awning".into(),
                step: "s000000000002".into(),
            }]
        );
        let said = words(&at);
        assert!(
            said.contains("batch night-run is still being built"),
            "{said}"
        );
        assert!(
            said.contains("rooftop/awning (loop-s000000000002)"),
            "{said}"
        );
        // With both night-run workers ended, or no batch asked, none.
        assert!(at_work_among(h, &ws[2..], &b, None).is_empty());
        assert!(at_work_among(h, &ws, &[], None).is_empty());
        assert_eq!(
            of_rows(
                h,
                &[
                    ("rooftop".into(), "chimney".into()),
                    ("rooftop".into(), "gutter".into()),
                    ("rooftop".into(), "tip-money".into()),
                ]
            ),
            vec!["day-run".to_owned(), "night-run".to_owned()]
        );
    }
}
