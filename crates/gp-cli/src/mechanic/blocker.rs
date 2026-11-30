//! What a park waits on, as a kind the loop can check (no-row-parked-on-owner).
//! On 2026-11-27 rows parked in line with free words ("waits for the owner
//! to look", "the person decides") had piled up to 54, and nothing on the
//! person's page asked them anything: the words said the row waited on them,
//! and only reading the words could tell. Now `gp mechanic queue GAME ROW
//! --status "in line" --parked WHY` names `--blocker KIND`, kept as
//! `blocker` on the row:
//!
//! - `card`: a card of the row waits on the person's page for their YES or
//!   NO. Refused unless the row's newest card is in play.
//! - `iterating`: the person is still trying it, and it waits for their LAND
//!   IT. Refused unless the row is marked iterating.
//! - `later`: it blocks nothing now and waits on no one.
//!
//! The runner's own park of a row whose worker the person stopped is
//! `stopped`. A park on the person is only ever one of these, each
//! something the page shows them or they did, and once a card or the
//! iterating mark is gone (the card answered, run out or
//! settled; the iterating mark off) gp serve's runner ([`wake`]) sends the
//! row back to next. A row waiting on another row says so with `--waits-on`,
//! the loop's own wait (crate::mechanic::waits). A row proposed parked waits
//! on nothing yet: it is `later`.

use std::path::Path;

use anyhow::{Result, bail};
use serde_json::{Value, json};

use super::session::{name_ok, read_queue, update_queue};
use super::waits::{Cards, Wait};

/// The kinds a park names (`--blocker`).
pub(crate) const KINDS: [&str; 3] = ["card", "iterating", "later"];

/// The kind a row parked by `gp mechanic propose --parked` has.
pub(crate) const LATER: &str = "later";

/// The kind of a row whose worker the person stopped (serve::runner,
/// park_stopped_row): their own act, which they end by setting it next or
/// writing on it. Not a worker's to give.
pub(crate) const STOPPED: &str = "stopped";

/// Why a row can't be parked on `kind` now, or None when it can: `card`
/// is how the row's newest card stands (serve::runner::card_stands), None
/// with no card; `iterating` whether the row is marked iterating (or this
/// call marks it).
pub(crate) fn refused(kind: &str, card: Option<&str>, iterating: bool) -> Option<String> {
    match kind {
        "card" if card != Some("in play") => Some(format!(
            "--blocker card parks the row on its card, and {}: nothing on the person's page waits for them. Raise the card first (its gate without dry_run), or park it --blocker later, or set it next",
            match card {
                None => "the row has no card".to_owned(),
                Some(s) => format!("its newest card is no longer in play ({s})"),
            }
        )),
        "iterating" if !iterating => Some(
            "--blocker iterating parks the row for the person's LAND IT, and the row isn't marked iterating: nothing on the person's page waits for them. Park it --blocker later, or set it next".to_owned(),
        ),
        "card" | "iterating" | "later" => None,
        k => Some(format!("--blocker is card, iterating or later: {k}")),
    }
}

/// Why row `r`'s park on the person is over, or None while it holds (or
/// it isn't one): its card no longer busy on the page (`busy`, from the
/// runner's Cards), or its iterating mark gone.
fn over(r: &Value, busy: bool) -> Option<&'static str> {
    if r["status"] != json!("in line") {
        return None;
    }
    match r["blocker"].as_str()? {
        "card" if !busy => Some("its card is no longer on your page"),
        "iterating" if r.get("iterating").is_none() => Some("it is no longer marked iterating"),
        _ => None,
    }
}

/// Sends every game's rows parked on the person back to next once what
/// they waited on is gone from the page ([`over`]), the park's words and
/// kind taken off and why in front of the note. Returns the rows it moved.
pub(crate) fn wake(home: &Path, cards: &Cards) -> Vec<Wait> {
    let mut moved = Vec::new();
    let Ok(dir) = std::fs::read_dir(home.join("mechanics")) else {
        return moved;
    };
    let mut names: Vec<String> = dir
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|g| name_ok(g))
        .collect();
    names.sort();
    for game in &names {
        let f = home.join("mechanics").join(game).join("queue.json");
        let busy = |r: &Value| {
            let me = r["mechanic"].as_str().unwrap_or("").to_owned();
            cards.busy.contains(&(game.clone(), me))
        };
        // Read first, so a log with nothing to wake isn't written.
        if !read_queue(&f).iter().any(|r| over(r, busy(r)).is_some()) {
            continue;
        }
        let here = update_queue(&f, |q| {
            let mut here = Vec::new();
            for r in q.iter_mut() {
                let Some(why) = over(r, busy(r)) else {
                    continue;
                };
                let was = super::unparked_note(r);
                let note =
                    format!("Its park on you is over: {why}. The loop takes it up again. {was}");
                let Some(o) = r.as_object_mut() else { continue };
                o.insert("status".into(), json!("next"));
                o.insert("note".into(), json!(crate::next::cut(note.trim(), 600)));
                o.remove("parked");
                o.remove("blocker");
                o.remove("worker");
                here.push((
                    game.clone(),
                    r["mechanic"].as_str().unwrap_or("").to_owned(),
                ));
            }
            Ok(here)
        });
        moved.extend(here.unwrap_or_default());
    }
    moved
}

/// The row's blocker in words, for gp mechanic queue's listing, or None.
pub(crate) fn words(r: &Value) -> Option<String> {
    if r["status"] != json!("in line") {
        return None;
    }
    Some(match r["blocker"].as_str()? {
        "card" => "parked on: its card (waits for the person's YES or NO on their page)".to_owned(),
        "iterating" => "parked on: the person's LAND IT (it is marked iterating)".to_owned(),
        "later" => "parked on: nothing now (waits on no one)".to_owned(),
        STOPPED => {
            "parked on: the person stopped its worker (set it next to take it up)".to_owned()
        }
        k => format!("parked on: {k}"),
    })
}

/// Checks `--blocker` against the rest of a park: given only with
/// `--parked`, and a park names one unless it waits on another row
/// (`waits_on`, which says what it waits on itself).
pub(crate) fn check_given(
    parked: Option<&str>,
    blocker: Option<&str>,
    waits_on: bool,
) -> Result<()> {
    if waits_on && blocker.is_some() {
        bail!("--blocker and --waits-on both say what a park waits on: give one");
    }
    match (parked, blocker) {
        (Some(_), None) if waits_on => Ok(()),
        (Some(_), None) => bail!(
            "a park names what it waits on: --blocker card (a card of the row on the person's page), iterating (the person's LAND IT) or later (nothing now). A row waiting on another row takes --waits-on ROW"
        ),
        (None, Some(_)) => bail!("--blocker names what a park waits on: give it with --parked WHY"),
        (_, Some(k)) if !KINDS.contains(&k) => bail!("--blocker is card, iterating or later: {k}"),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A park on the person is refused when nothing on their page waits
    /// for them, and once what it waited on is gone the row goes back to
    /// next; a park on no one stays (no-row-parked-on-owner).
    #[test]
    fn a_park_on_the_person_names_what_waits_on_their_page() {
        // What a park needs.
        assert!(check_given(Some("why"), None, false).is_err());
        assert!(check_given(None, Some("later"), false).is_err());
        assert!(check_given(Some("why"), Some("owner"), false).is_err());
        assert!(check_given(Some("why"), Some("later"), false).is_ok());
        assert!(check_given(None, None, false).is_ok());
        assert!(check_given(Some("why"), None, true).is_ok());
        assert!(check_given(Some("why"), Some("later"), true).is_err());
        assert!(refused("card", None, false).is_some());
        assert!(refused("card", Some("no"), false).is_some());
        assert!(refused("card", Some("in play"), false).is_none());
        assert!(refused("iterating", None, false).is_some());
        assert!(refused("iterating", None, true).is_none());
        assert!(refused("later", None, false).is_none());
        // The runner's sweep.
        let h = tempfile::tempdir().unwrap();
        let d = h.path().join("mechanics").join("rooftop");
        fs::create_dir_all(&d).unwrap();
        let rows = json!([
            {"mechanic": "up", "status": "in line", "parked": "its card", "blocker": "card", "note": "Parked: its card. x"},
            {"mechanic": "gone", "status": "in line", "parked": "its card", "blocker": "card", "note": "Parked: its card. the lamp"},
            {"mechanic": "trying", "status": "in line", "parked": "iterating", "blocker": "iterating", "iterating": "w"},
            {"mechanic": "landed-it", "status": "in line", "parked": "iterating", "blocker": "iterating", "note": "Parked: iterating. y"},
            {"mechanic": "someday", "status": "in line", "parked": "later", "blocker": "later"},
            {"mechanic": "old", "status": "in line", "parked": "free words"},
        ]);
        fs::write(d.join("queue.json"), rows.to_string()).unwrap();
        let mut cards = Cards::default();
        cards.busy.insert(("rooftop".into(), "up".into()));
        let moved = wake(h.path(), &cards);
        let at = |r: &str| ("rooftop".to_owned(), r.to_owned());
        assert_eq!(moved, vec![at("gone"), at("landed-it")]);
        let q = read_queue(&d.join("queue.json"));
        let row = |n: &str| {
            q.iter()
                .find(|r| r["mechanic"] == json!(n))
                .unwrap()
                .clone()
        };
        let g = row("gone");
        assert_eq!(g["status"], "next");
        assert!(
            g.get("blocker").is_none() && g.get("parked").is_none(),
            "{g}"
        );
        let n = g["note"].as_str().unwrap();
        assert!(
            n.starts_with("Its park on you is over: its card is no longer"),
            "{n}"
        );
        assert!(n.ends_with("the lamp") && !n.contains("Parked:"), "{n}");
        for still in ["up", "trying", "someday", "old"] {
            assert_eq!(row(still)["status"], "in line", "{still}");
        }
        assert!(words(&row("up")).unwrap().contains("YES or NO"));
        assert!(words(&row("old")).is_none());
        assert!(wake(h.path(), &cards).is_empty());
    }
}
