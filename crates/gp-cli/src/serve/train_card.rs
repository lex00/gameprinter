//! The train's card (row runner-raises-the-train-card, GitHub issue 58;
//! docs/loop.md "The train"). The owner's rule for a batch: it closes when
//! the queue is built, with no train row left to build and no worker at
//! work on one, and the train needs the person's fresh yes each time.
//! Before this a session had to notice the queue was built, run `gp loop
//! train --dry-run`, read it and ask.
//!
//! Now, on each look of the runner: when hand-ins wait (crate::loop_train)
//! and no quest-log step marked for the train is open or held by a live
//! worker, the runner runs `gp loop train --dry-run` itself and puts one
//! card on the person's page: an ask for `gp loop train` (gp_mcp::asks)
//! saying what would land, the rows in the order they came and the gate
//! each goes to, and whether just check-web runs. Their YES runs the train
//! once through the runner's yeses (runner::run_yeses); a NO leaves the
//! hand-ins waiting, and no card comes back for those same hand-ins. One
//! card at a time: a new hand-in while the card is open replaces it with
//! the new dry run's, and the card is withdrawn (state `withdrawn`) when
//! the hand-ins are gone or a train row is being built again. The runner
//! never runs the train without that yes.
//!
//! A card's ask has `train: {hand_ins, lines}`: the hand-ins' ids it was
//! made for and the dry run's lines.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use gp_mcp::asks;

/// The command a train card asks for.
pub(crate) const COMMAND: &str = "loop train";

/// How long after a dry run that raised no card (it failed, or nothing
/// would land) the runner leaves the same hand-ins before trying again.
const RETRY_MS: u64 = 10 * 60 * 1000;

/// A dry run in flight: one at a time.
static DRYING: AtomicBool = AtomicBool::new(false);

/// The hand-ins of the last dry run that raised no card, and when.
static TRIED: Mutex<Option<(Vec<String>, u64)>> = Mutex::new(None);

/// What one look does about the train's card.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Move {
    Nothing,
    /// Run the dry run and raise a card for the hand-ins waiting, in place
    /// of the open card `replaces`.
    Raise {
        replaces: Option<String>,
    },
    /// Take open card `id` off the page, with why.
    Withdraw {
        id: String,
        why: String,
    },
}

/// The train cards on file, newest first.
pub(crate) fn cards(home: &Path) -> Vec<Value> {
    asks::all(home)
        .into_iter()
        .filter(|a| a["command"] == json!(COMMAND) && a["train"].is_object())
        .collect()
}

fn hand_ins_of(card: &Value) -> Vec<String> {
    card["train"]["hand_ins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Why the queue isn't built, or None when it is: no open quest-log step
/// in `open` (crate::loop_cmd::steps_json's) is marked for the train, and
/// no step in `live` (those live workers hold) is.
pub(crate) fn building(open: &[Value], live: &[Value]) -> Option<String> {
    let name = |s: &Value| {
        super::runner::row_of(s).map_or_else(|| "?".to_owned(), |(g, r)| format!("{g}/{r}"))
    };
    if let Some(s) = live.iter().find(|s| crate::steps::for_the_train(s)) {
        return Some(format!("a worker is at work on train row {}", name(s)));
    }
    open.iter()
        .find(|s| {
            s["who"] == json!("agent")
                && s["journey"] == json!("quest log")
                && crate::steps::for_the_train(s)
        })
        .map(|s| format!("train row {} is still to build", name(s)))
}

/// What to do about the card, from the train cards on file (`cards`,
/// newest first), the hand-ins waiting (`ids`, in the order they came) and
/// why the queue isn't built (`building`, read only when needed).
pub(crate) fn decide(
    cards: &[Value],
    ids: &[String],
    building: impl FnOnce() -> Option<String>,
    now: u64,
) -> Move {
    // A yes on its way, or a train it runs: nothing until it ends.
    if cards
        .iter()
        .any(|c| asks::is_yes(c, now) || c["state"] == json!("running"))
    {
        return Move::Nothing;
    }
    let open = cards.iter().find(|c| asks::is_open(c, now));
    let open_id = open.and_then(|c| c["id"].as_str()).map(str::to_owned);
    if ids.is_empty() {
        return match open_id {
            Some(id) => Move::Withdraw {
                id,
                why: "no hand-in waits for the train any more".into(),
            },
            None => Move::Nothing,
        };
    }
    // The newest card the person has before them or answered: a NO leaves
    // its hand-ins waiting with no card, a yes its train ran.
    let last = cards
        .iter()
        .find(|c| asks::is_open(c, now) || matches!(c["state"].as_str(), Some("no" | "used")));
    let same = last.is_some_and(|c| hand_ins_of(c) == ids);
    if same && open.is_none() {
        return Move::Nothing;
    }
    if let Some(why) = building() {
        return match open_id {
            Some(id) => Move::Withdraw {
                id,
                why: format!("{why}; the card comes back once the queue is built"),
            },
            None => Move::Nothing,
        };
    }
    if same {
        return Move::Nothing;
    }
    Move::Raise { replaces: open_id }
}

/// What the card says, from the dry run's JSON (`gp --json loop train
/// --dry-run`: `rows` with `game`, `row`, `fate` and `words`): the rows
/// that would land in order, with the gate each goes to (runs of rows to
/// the same gate together), those that would go back or be held, and what
/// the answers do. None when no row would be gated.
pub(crate) fn says(dry: &Value) -> Option<String> {
    let rows: Vec<&Value> = dry["rows"].as_array().into_iter().flatten().collect();
    let name = |r: &Value| {
        format!(
            "{}/{}",
            r["game"].as_str().unwrap_or("?"),
            r["row"].as_str().unwrap_or("?")
        )
    };
    let words = |r: &Value| crate::next::cut(r["words"].as_str().unwrap_or("").trim(), 120);
    let gated: Vec<&Value> = rows
        .iter()
        .copied()
        .filter(|r| r["fate"] == json!("would gate"))
        .collect();
    if gated.is_empty() {
        return None;
    }
    // Runs of rows going to the same gate, in the order they came.
    let mut runs: Vec<(String, Vec<String>)> = Vec::new();
    for r in &gated {
        let w = words(r);
        match runs.last_mut() {
            Some((lw, names)) if *lw == w => names.push(name(r)),
            _ => runs.push((w, vec![name(r)])),
        }
    }
    let n = gated.len();
    let mut out = format!(
        "Run the train: {n} handed-in patch{} would land, in the order they came: {}.",
        if n == 1 { "" } else { "es" },
        runs.iter()
            .map(|(w, names)| format!("{} ({w})", names.join(", ")))
            .collect::<Vec<_>>()
            .join("; ")
    );
    let others = |fate: &str| -> Vec<String> {
        rows.iter()
            .filter(|r| r["fate"] == json!(fate))
            .map(|r| format!("{} ({})", name(r), words(r)))
            .collect()
    };
    let back = others("back");
    if !back.is_empty() {
        out.push_str(&format!(" Would go back to next: {}.", back.join("; ")));
    }
    let held = others("held");
    if !held.is_empty() {
        out.push_str(&format!(" Held in line: {}.", held.join("; ")));
    }
    out.push_str(" YES runs gp loop train once; NO leaves the hand-ins waiting.");
    Some(out)
}

/// The dry run's lines for the card's record: one a row, then what it said.
fn lines(dry: &Value) -> Vec<String> {
    let mut out: Vec<String> = dry["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            format!(
                "{}/{}  {}: {}",
                r["game"].as_str().unwrap_or("?"),
                r["row"].as_str().unwrap_or("?"),
                r["fate"].as_str().unwrap_or("?"),
                r["words"].as_str().unwrap_or("")
            )
        })
        .collect();
    out.extend(
        dry["said"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    out
}

/// Takes open card `id` off the page: state `withdrawn`, with why (and the
/// card in its place, when there is one).
pub(crate) fn withdraw(home: &Path, id: &str, why: &str, by: Option<&str>) -> Result<(), String> {
    asks::update(home, id, |v| {
        if !asks::is_open(v, asks::now_ms()) {
            return Ok(());
        }
        v["state"] = json!("withdrawn");
        v["withdrawn_ms"] = json!(asks::now_ms());
        v["withdrawn_why"] = json!(why);
        if let Some(b) = by {
            v["replaced_by"] = json!(b);
        }
        Ok(())
    })
}

/// Raises the train's card for hand-ins `ids` from dry run `dry`, the
/// train to run on gameprinter's checkout `tools`, in place of open card
/// `replaces`. The new card's id, or None when no row would land (the
/// open card is then withdrawn, since its hand-ins changed).
pub(crate) fn raise(
    home: &Path,
    tools: &Path,
    ids: &[String],
    dry: &Value,
    replaces: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(says) = says(dry) else {
        if let Some(old) = replaces {
            withdraw(home, old, "no handed-in patch would land now", None)?;
        }
        return Ok(None);
    };
    // The train the yes runs takes these hand-ins and no other: one that
    // comes after the card waits for the next train (GitHub issue 85).
    let mut argv = vec!["--repo".to_owned(), tools.to_string_lossy().into_owned()];
    for id in ids {
        argv.push("--only".to_owned());
        argv.push(id.clone());
    }
    // A card's id is the millisecond it was made in and its command's key,
    // and both cards have one key: the new card is made in a later
    // millisecond than the one it replaces, or the two would be one file
    // and withdrawing the old one would withdraw the new.
    if let Some(old) = replaces {
        while old.starts_with(&format!("{}-", asks::now_ms())) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    let made = asks::make(
        home,
        &asks::New {
            command: COMMAND,
            argv: &argv,
            values: &[],
            about: &says,
            needs: gp_mcp::policy::Ask::Publish,
            cost: None,
            plan: None,
            held: None,
            step: None,
        },
    )?;
    let id = made["id"].as_str().unwrap_or_default().to_owned();
    asks::update(home, &id, |v| {
        v["says"] = json!(asks::capped(&says));
        v["train"] = json!({"hand_ins": ids, "lines": lines(dry)});
        // Made by the runner, not a worker's call: no step, so no row.
        if let Some(o) = v.as_object_mut() {
            o.remove("step");
        }
        Ok(())
    })?;
    if let Some(old) = replaces {
        withdraw(
            home,
            old,
            "a new hand-in came: the card in its place has the new dry run's",
            Some(&id),
        )?;
    }
    Ok(Some(id))
}

/// The hand-ins waiting, by id, in the order they came.
fn waiting(home: &Path) -> Vec<String> {
    crate::loop_train::pending(home)
        .into_iter()
        .map(|h| h.id)
        .collect()
}

/// One look of the runner at the train's card: decides, withdraws, or runs
/// the dry run in a thread of its own and raises the card from it.
/// `building` says why the queue isn't built (see [`building`]).
pub(crate) fn look(
    home: &Path,
    games: &Path,
    tools: &Path,
    building: impl FnOnce() -> Option<String>,
) {
    let now = asks::now_ms();
    let ids = waiting(home);
    let cards = cards(home);
    if ids.is_empty() && !cards.iter().any(|c| asks::is_open(c, now)) {
        return;
    }
    match decide(&cards, &ids, building, now) {
        Move::Nothing => {}
        Move::Withdraw { id, why } => {
            let _ = withdraw(home, &id, &why, None);
        }
        Move::Raise { replaces } => {
            if let Some((tried, at)) = TRIED.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
                && *tried == ids
                && now.saturating_sub(*at) < RETRY_MS
            {
                return;
            }
            if DRYING.swap(true, Ordering::SeqCst) {
                return;
            }
            let (home, games, tools) =
                (home.to_path_buf(), games.to_path_buf(), tools.to_path_buf());
            std::thread::spawn(move || {
                let dry = dry_run(&home, &games, &tools);
                // Hand-ins that changed while it ran: the next look runs it
                // again on them. Else a dry run that raised no card isn't
                // run again on the same hand-ins for RETRY_MS.
                if waiting(&home) == ids {
                    let raised =
                        dry.and_then(|d| raise(&home, &tools, &ids, &d, replaces.as_deref()));
                    if !matches!(raised, Ok(Some(_))) {
                        *TRIED.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((ids, asks::now_ms()));
                    }
                }
                DRYING.store(false, Ordering::SeqCst);
            });
        }
    }
}

/// `gp --json loop train --dry-run --repo TOOLS` on the newest gp, as the
/// card's YES will run the train: its JSON.
fn dry_run(home: &Path, games: &Path, tools: &Path) -> Result<Value, String> {
    let gp = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gp"));
    let out = Command::new(&gp)
        .args(["--json", "loop", "train", "--dry-run", "--repo"])
        .arg(tools)
        .current_dir(games)
        .env("GP_HOME", home)
        .env("GP_GAMES_DIR", games)
        .env("GP_NO_HINTS", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("starting gp loop train --dry-run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "gp loop train --dry-run failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("reading the dry run's JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(row: &str, iterating: Value) -> Value {
        json!({"id": "s000000000001", "who": "agent", "journey": "quest log",
            "touches": [format!("row:rooftop/{row}")], "iterating": iterating})
    }

    fn card(id: &str, state: &str, hand_ins: &[&str], made_ms: u64) -> Value {
        json!({"id": id, "command": COMMAND, "state": state, "made_ms": made_ms,
            "answered_ms": made_ms + 1, "train": {"hand_ins": hand_ins}})
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn dry() -> Value {
        json!({"rows": [
            {"game": "rooftop", "row": "one", "repo": "tools", "fate": "would gate", "words": "the tool gate"},
            {"game": "rooftop", "row": "two", "repo": "tools", "fate": "would gate",
             "words": "the tool gate, then just check-web (it changes scripts/web/a.js)"},
            {"game": "rooftop", "row": "three", "repo": "games", "fate": "would gate", "words": "rooftop's model gate"},
            {"game": "rooftop", "row": "four", "repo": "tools", "fate": "back", "words": "it doesn't apply on the tip"},
        ], "said": [], "dry_run": true})
    }

    /// The row's measure: with hand-ins waiting and the queue built the
    /// runner raises one card from the dry run, saying the rows in order,
    /// their gates and the check-web run; a NO leaves them waiting with no
    /// new card; a new hand-in replaces an open card; a train row still
    /// to build or at work holds it back and takes an open one down; and
    /// the card's YES is a yes for `gp loop train` (the runner's yeses run
    /// it), never a train run without one.
    #[test]
    fn the_runner_raises_one_train_card_when_the_queue_is_built() {
        let now = 10_000_000;
        let built = || None;
        // The queue: a train row open, or at work, isn't built; an in-line
        // row's step isn't open, and a row not for the train holds nothing.
        let train = step("one", json!("for the train: build it all first"));
        let other = step("two", Value::Null);
        let other = std::slice::from_ref(&other);
        assert_eq!(building(other, other), None);
        let train = std::slice::from_ref(&train);
        assert!(
            building(train, &[])
                .unwrap()
                .contains("rooftop/one is still to build")
        );
        assert!(
            building(&[], train)
                .unwrap()
                .contains("at work on train row rooftop/one")
        );

        // Hand-ins wait, no card: raise one, once the queue is built.
        let a = ids(&["h1", "h2"]);
        assert_eq!(decide(&[], &a, built, now), Move::Raise { replaces: None });
        assert_eq!(decide(&[], &a, || Some("x".into()), now), Move::Nothing);
        assert_eq!(decide(&[], &[], built, now), Move::Nothing);

        // An open card for the same hand-ins stands; a new hand-in replaces it.
        let open = card("c1", "open", &["h1", "h2"], now - 1000);
        assert_eq!(
            decide(std::slice::from_ref(&open), &a, built, now),
            Move::Nothing
        );
        let b = ids(&["h1", "h2", "h3"]);
        assert_eq!(
            decide(std::slice::from_ref(&open), &b, built, now),
            Move::Raise {
                replaces: Some("c1".into())
            }
        );
        // A train row being built again takes the open card down.
        assert!(matches!(
            decide(std::slice::from_ref(&open), &a, || Some("train row rooftop/five is still to build".into()), now),
            Move::Withdraw { ref id, .. } if id == "c1"
        ));
        // So do hand-ins all gone.
        assert!(matches!(
            decide(std::slice::from_ref(&open), &[], built, now),
            Move::Withdraw { .. }
        ));

        // A NO leaves the hand-ins waiting, and no card comes back for them;
        // a new hand-in raises a new one.
        let no = card("c1", "no", &["h1", "h2"], now - 1000);
        assert_eq!(
            decide(std::slice::from_ref(&no), &a, built, now),
            Move::Nothing
        );
        assert_eq!(
            decide(std::slice::from_ref(&no), &b, built, now),
            Move::Raise { replaces: None }
        );
        // A withdrawn card is no answer: its hand-ins get a card again.
        let gone = card("c1", "withdrawn", &["h1", "h2"], now - 1000);
        assert_eq!(
            decide(std::slice::from_ref(&gone), &a, built, now),
            Move::Raise { replaces: None }
        );
        // A YES its train runs on: nothing else meanwhile.
        let yes = card("c1", "yes", &["h1", "h2"], now - 1000);
        let running = card("c1", "running", &["h1", "h2"], now - 1000);
        assert_eq!(
            decide(std::slice::from_ref(&yes), &b, built, now),
            Move::Nothing
        );
        assert_eq!(
            decide(std::slice::from_ref(&running), &b, built, now),
            Move::Nothing
        );

        // What the card says: the rows in order with their gates, the
        // check-web run, what would go back, and what YES and NO do.
        let s = says(&dry()).unwrap();
        assert!(s.starts_with("Run the train: 3 handed-in patches would land, in the order they came: rooftop/one (the tool gate); rooftop/two (the tool gate, then just check-web (it changes scripts/web/a.js)); rooftop/three (rooftop's model gate)."), "{s}");
        assert!(
            s.contains("Would go back to next: rooftop/four (it doesn't apply on the tip)."),
            "{s}"
        );
        assert!(
            s.ends_with("YES runs gp loop train once; NO leaves the hand-ins waiting."),
            "{s}"
        );
        assert_eq!(
            says(
                &json!({"rows": [{"game": "rooftop", "row": "four", "fate": "back", "words": "x"}]})
            ),
            None
        );

        // Raised on a made-up home: one open ask for gp loop train, which
        // a new raise replaces; nothing runs the train.
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let tools = Path::new("/made/up/gameprinter");
        let c1 = raise(home, tools, &a, &dry(), None).unwrap().unwrap();
        let v = asks::read(home, &c1).unwrap();
        assert_eq!(v["command"], json!("loop train"));
        assert_eq!(
            v["argv"],
            json!([
                "--repo",
                "/made/up/gameprinter",
                "--only",
                "h1",
                "--only",
                "h2"
            ])
        );
        assert_eq!(v["state"], json!("open"));
        assert_eq!(v["train"]["hand_ins"], json!(["h1", "h2"]));
        assert!(v["says"].as_str().unwrap().starts_with("Run the train: 3"));
        assert_eq!(
            decide(&cards(home), &a, built, asks::now_ms()),
            Move::Nothing
        );
        let c2 = raise(home, tools, &b, &dry(), Some(&c1)).unwrap().unwrap();
        let old = asks::read(home, &c1).unwrap();
        assert_eq!(old["state"], json!("withdrawn"));
        assert_eq!(old["replaced_by"], json!(c2));
        let shown: Vec<Value> = asks::shown(home);
        assert_eq!(shown.len(), 1, "one card at a time");
        assert_eq!(shown[0]["id"], json!(c2));
        // Its YES is the person's: the ask is a yes for the runner to run,
        // and no train ran before it.
        assert!(
            asks::claim_for_runner(home, &c2).is_none(),
            "no yes, no train"
        );
        asks::answer(home, &c2, asks::Answer::Yes).unwrap();
        assert!(asks::claim_for_runner(home, &c2).is_some());
        assert_eq!(
            decide(&cards(home), &ids(&["h4"]), built, asks::now_ms()),
            Move::Nothing
        );
    }
}
