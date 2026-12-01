//! Gate cards whose patches change the same lines (issue 71,
//! cards-name-overlapping-patches): two workers' fixes of one fault reached
//! the person as two cards whose patches conflicted, and one was closed by
//! hand as a duplicate. The page's cards (`GET /api/asks`) each name the
//! rows whose open cards, or whose hand-ins waiting for the train, change
//! the same lines of the same file: `overlaps` (each `{row, card | hand_in,
//! files, same, this_first}`) and `overlap_says`, a sentence for each that
//! the card shows.
//!
//! Lines are read from the patches' hunks (`@@ -A,B +C,D @@`): the old
//! file's lines A to A+B-1, context included, as `git apply` needs them.
//! Two patches cut from near the same tip that share any such line of a
//! file conflict, or at best land the same change twice. A tool gate card
//! is compared with the other tool gate cards and the tools' hand-ins, a
//! model gate card with the other model gate cards of its game and its
//! game's hand-ins. A card of the same row as another is left out: it is
//! that row's newer try, not another row's work.
//!
//! Each overlap says whether it is the same fix twice or a clash
//! (overlap-note-says-same-fix-or-clash): where the two patches' hunks
//! over the shared lines remove and add the same lines, it is the same
//! fix (`same: true`), and one of the two is not needed; else they are two
//! different changes at one place, and the one that lands second has to be
//! made again on top of the first. The note says which card to answer
//! first: of two cards, the older; a card before a hand-in, since the
//! train sends a hand-in that no longer applies back to its row.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

/// One hunk of a patch: the old file's lines it covers (first and last,
/// both in; a new file's hunk is line 0) and its changed lines, each `-`
/// or `+` line in order, context left out.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hunk {
    pub first: u64,
    pub last: u64,
    pub change: Vec<String>,
}

impl Hunk {
    fn meets(&self, o: &Hunk) -> bool {
        self.first <= o.last && o.first <= self.last
    }
}

/// Each file a patch changes, with its hunks.
pub(crate) fn hunks(text: &str) -> BTreeMap<String, Vec<Hunk>> {
    let mut out: BTreeMap<String, Vec<Hunk>> = BTreeMap::new();
    let mut file: Option<String> = None;
    // Whether the lines read now are a hunk's body (after its @@ line).
    let mut in_hunk = false;
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("diff --git a/") {
            file = rest.split_once(" b/").map(|(a, _)| a.to_owned());
            in_hunk = false;
            continue;
        }
        let Some(f) = &file else { continue };
        let Some(rest) = l.strip_prefix("@@ -") else {
            if in_hunk
                && (l.starts_with('+') || l.starts_with('-'))
                && let Some(h) = out.get_mut(f).and_then(|v| v.last_mut())
            {
                h.change.push(l.to_owned());
            }
            continue;
        };
        in_hunk = false;
        let old = rest.split_whitespace().next().unwrap_or("");
        let (a, b) = match old.split_once(',') {
            Some((a, b)) => (a.parse::<u64>().ok(), b.parse::<u64>().ok()),
            None => (old.parse::<u64>().ok(), Some(1)),
        };
        let (Some(a), Some(b)) = (a, b) else { continue };
        // An insertion with no context (B = 0) goes after line A.
        let last = if b == 0 { a } else { a + b - 1 };
        out.entry(f.clone()).or_default().push(Hunk {
            first: a,
            last,
            change: Vec::new(),
        });
        in_hunk = true;
    }
    out
}

/// The files two patches' hunks share a line of.
pub(crate) fn shared_files(
    a: &BTreeMap<String, Vec<Hunk>>,
    b: &BTreeMap<String, Vec<Hunk>>,
) -> Vec<String> {
    a.iter()
        .filter(|(f, ha)| {
            b.get(*f)
                .is_some_and(|hb| ha.iter().any(|x| hb.iter().any(|y| x.meets(y))))
        })
        .map(|(f, _)| f.clone())
        .collect()
}

/// Whether two patches make the same change in `files` (those their hunks
/// share lines of): in each, the lines that the hunks over the shared lines
/// remove and add, in order, are the same in both, however much context
/// each patch carries.
pub(crate) fn same_change(
    a: &BTreeMap<String, Vec<Hunk>>,
    b: &BTreeMap<String, Vec<Hunk>>,
    files: &[String],
) -> bool {
    let over = |mine: &[Hunk], theirs: &[Hunk]| -> Vec<String> {
        mine.iter()
            .filter(|x| theirs.iter().any(|y| x.meets(y)))
            .flat_map(|x| x.change.iter().cloned())
            .collect()
    };
    files.iter().all(|f| match (a.get(f), b.get(f)) {
        (Some(ha), Some(hb)) => over(ha, hb) == over(hb, ha),
        _ => false,
    })
}

/// A patch to compare: the row it is for, what holds it, when its card
/// was made (0 for a hand-in), its hunks.
struct Other {
    row: Option<String>,
    what: Value,
    made: u64,
    hunks: BTreeMap<String, Vec<Hunk>>,
}

/// Which patches a card is compared with: "tools", or the game's name.
fn lane(a: &Value) -> Option<String> {
    match a["command"].as_str()? {
        "tool gate" => Some("tools".to_owned()),
        "model gate" => a["game"].as_str().map(str::to_owned),
        _ => None,
    }
}

/// Whether a card still waits to land: open, holding a yes, or running.
fn in_play(a: &Value, now: u64) -> bool {
    gp_mcp::asks::is_open(a, now)
        || gp_mcp::asks::is_yes(a, now)
        || (a["state"] == json!("running") && a["ran"]["done_ms"].is_null())
}

fn row_name(home: &Path, a: &Value) -> Option<String> {
    super::runner::ask_row(home, a).map(|(g, r)| format!("{g}/{r}"))
}

/// `cards` (the page's, newest first) with `overlaps` and `overlap_says` on
/// each card in play whose patch shares a line with another card in play
/// or a waiting hand-in of its lane.
pub(crate) fn mark(home: &Path, mut cards: Vec<Value>) -> Vec<Value> {
    let now = gp_mcp::asks::now_ms();
    let patch = |a: &Value| {
        let game = a["game"].as_str().unwrap_or("");
        super::runner::card_patch(home, game, a)
            .ok()
            .map(|p| hunks(&String::from_utf8_lossy(&p)))
    };
    // The cards in play by lane, with their hunks.
    let mut by_lane: BTreeMap<String, Vec<(String, Other)>> = BTreeMap::new();
    for a in gp_mcp::asks::all(home) {
        let (Some(l), Some(id)) = (lane(&a), a["id"].as_str()) else {
            continue;
        };
        if !in_play(&a, now) {
            continue;
        }
        let Some(h) = patch(&a).filter(|h| !h.is_empty()) else {
            continue;
        };
        by_lane.entry(l).or_default().push((
            id.to_owned(),
            Other {
                row: row_name(home, &a),
                what: json!({"card": id}),
                made: a["made_ms"].as_u64().unwrap_or(0),
                hunks: h,
            },
        ));
    }
    if by_lane.is_empty() {
        return cards;
    }
    for h in crate::loop_train::pending(home) {
        let l = if h.repo == "tools" {
            "tools".to_owned()
        } else {
            h.game.clone()
        };
        let Some(list) = by_lane.get_mut(&l) else {
            continue;
        };
        let Ok(text) = std::fs::read(&h.patch) else {
            continue;
        };
        list.push((
            String::new(),
            Other {
                row: Some(format!("{}/{}", h.game, h.row)),
                what: json!({"hand_in": h.id}),
                made: 0,
                hunks: hunks(&String::from_utf8_lossy(&text)),
            },
        ));
    }
    for c in &mut cards {
        let (Some(l), Some(id)) = (lane(c), c["id"].as_str()) else {
            continue;
        };
        let Some(list) = by_lane.get(&l) else {
            continue;
        };
        let Some((_, mine)) = list.iter().find(|(i, _)| i == id) else {
            continue;
        };
        let mut found = Vec::new();
        for (other_id, o) in list {
            if other_id == id || (mine.row.is_some() && o.row == mine.row) {
                continue;
            }
            let files = shared_files(&mine.hunks, &o.hunks);
            if files.is_empty() {
                continue;
            }
            let mut v = o.what.clone();
            v["row"] = json!(o.row);
            v["same"] = json!(same_change(&mine.hunks, &o.hunks, &files));
            // This card is answered first: before a hand-in, and before a
            // newer card (the older id first when both were made at once).
            v["this_first"] = json!(
                o.what.get("hand_in").is_some() || (mine.made, id) < (o.made, other_id.as_str())
            );
            v["files"] = json!(files);
            found.push(v);
        }
        if !found.is_empty() {
            c["overlap_says"] = json!(says(&found));
            c["overlaps"] = json!(found);
        }
    }
    cards
}

/// The sentences a card shows for its overlaps, one for each other row
/// (or card, when it has no row): whether its change is a card or a
/// hand-in, the files they share lines of, whether it is the same fix
/// twice or a clash, and what the person does about it.
fn says(found: &[Value]) -> String {
    let each: Vec<String> = found
        .iter()
        .map(|o| {
            let who = match (o["row"].as_str(), o["card"].as_str()) {
                (Some(r), _) => format!("row {r}"),
                (None, Some(c)) => format!("card {c}"),
                (None, None) => "a hand-in".to_owned(),
            };
            let hand_in = o.get("hand_in").is_some();
            let kind = if hand_in {
                "hand-in waiting for the train"
            } else {
                "card"
            };
            let files: Vec<&str> = o["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|f| f.rsplit('/').next().unwrap_or(f))
                .collect();
            let other = format!("{who}'s {kind} ({})", files.join(", "));
            let first = o["this_first"] == json!(true);
            if o["same"] == json!(true) {
                let todo = match (hand_in, first) {
                    (true, _) => "the train lands it, so answer this one NO".to_owned(),
                    (false, true) => format!("land this one and answer {who}'s card NO"),
                    (false, false) => format!("land {who}'s card and answer this one NO"),
                };
                format!("Makes the same change as {other}: it is the same fix twice; {todo}.")
            } else {
                let todo = match (hand_in, first) {
                    (true, _) => format!(
                        "this one can land first; the train then sends {who}'s hand-in back to be remade"
                    ),
                    (false, true) => {
                        format!("answer this one first; {who}'s card is remade after it lands")
                    }
                    (false, false) => {
                        format!("answer {who}'s card first; this one is remade after it lands")
                    }
                };
                format!(
                    "Changes the same lines as {other} in another way, so both can't land as they are: {todo}."
                )
            }
        })
        .collect();
    each.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(file: &str, at: u64, len: u64) -> String {
        format!(
            "diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -{at},{len} +{at},{} @@\n context\n-old\n+new\n+more\n",
            len + 1
        )
    }

    #[test]
    fn hunks_are_read_as_the_old_files_lines() {
        let mut p = patch("src/a.rs", 10, 7);
        p.push_str("@@ -40 +41,2 @@\n-x\n+y\n+z\n");
        p.push_str(
            "diff --git a/new.rs b/new.rs\nnew file mode 100644\n--- /dev/null\n+++ b/new.rs\n@@ -0,0 +1,2 @@\n+a\n+b\n",
        );
        let h = hunks(&p);
        let at = |f: &str| -> Vec<(u64, u64)> { h[f].iter().map(|x| (x.first, x.last)).collect() };
        assert_eq!(at("src/a.rs"), vec![(10, 16), (40, 40)]);
        assert_eq!(at("new.rs"), vec![(0, 0)]);
        assert_eq!(h["src/a.rs"][0].change, ["-old", "+new", "+more"]);
        assert_eq!(h["src/a.rs"][1].change, ["-x", "+y", "+z"]);
        assert_eq!(h["new.rs"][0].change, ["+a", "+b"]);
        assert_eq!(
            shared_files(&hunks(&patch("src/a.rs", 16, 3)), &h),
            ["src/a.rs"]
        );
        assert!(shared_files(&hunks(&patch("src/a.rs", 17, 3)), &h).is_empty());
        assert!(shared_files(&hunks(&patch("src/b.rs", 10, 7)), &h).is_empty());
    }

    #[test]
    fn two_patches_over_one_hunk_make_cards_that_name_both_rows() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let now = gp_mcp::asks::now_ms();
        let write = |name: &str, text: &str| {
            let p = home.join(name);
            std::fs::write(&p, text).unwrap();
            p.display().to_string()
        };
        let card = |n: u64, row: &str, file: &str| {
            super::super::runner::test_card(
                home,
                n,
                now - 1000 + n,
                "rooftop",
                row,
                json!({"state": "open", "argv": ["--patch", file, "-m", "a fix. Expect: x"]}),
            );
        };
        // Two rows' fixes of the same lines of one file, and a third row's
        // change further down the same file.
        card(
            1,
            "gate-fmt-a",
            &write("a.patch", &patch("src/gate.rs", 100, 7)),
        );
        card(
            2,
            "gate-fmt-b",
            &write("b.patch", &patch("src/gate.rs", 103, 7)),
        );
        card(
            3,
            "far-away",
            &write("c.patch", &patch("src/gate.rs", 400, 7)),
        );
        // A hand-in waiting for the train over the same lines.
        let train = crate::loop_train::train_dir(home);
        std::fs::create_dir_all(&train).unwrap();
        let hid = "1-rooftop-gate-fmt-c";
        std::fs::write(
            train.join(format!("{hid}.patch")),
            patch("src/gate.rs", 98, 4),
        )
        .unwrap();
        std::fs::write(
            train.join(format!("{hid}.json")),
            json!({"id": hid, "game": "rooftop", "row": "gate-fmt-c", "repo": "tools", "at_ms": 1})
                .to_string(),
        )
        .unwrap();
        let cards = mark(home, gp_mcp::asks::shown(home));
        let of = |id: &str| cards.iter().find(|c| c["id"] == json!(id)).unwrap().clone();
        let says = |id: &str| of(id)["overlap_says"].as_str().unwrap_or("").to_owned();
        assert!(
            says("ask-2").contains("row rooftop/gate-fmt-a's card (gate.rs)"),
            "{}",
            says("ask-2")
        );
        assert!(
            says("ask-1").contains("row rooftop/gate-fmt-b's card"),
            "{}",
            says("ask-1")
        );
        assert!(says("ask-1").contains("row rooftop/gate-fmt-c's hand-in waiting for the train"));
        assert_eq!(of("ask-2")["overlaps"][0]["card"], json!("ask-1"));
        assert_eq!(of("ask-2")["overlaps"][0]["files"], json!(["src/gate.rs"]));
        assert!(of("ask-3").get("overlaps").is_none());
        // A card answered NO is out of play, and no longer named.
        gp_mcp::asks::answer(home, "ask-1", gp_mcp::asks::Answer::No).unwrap();
        let cards = mark(home, gp_mcp::asks::shown(home));
        let two = cards.iter().find(|c| c["id"] == json!("ask-2")).unwrap();
        assert!(two.get("overlaps").is_none(), "{two}");
    }

    /// A patch adding `line` after line 49 of src/gate.rs, with `before`
    /// lines of context ahead of it and as many after.
    fn add_at_49(line: &str, before: u64) -> String {
        let first = 50 - before;
        let ctx: Vec<String> = (first..50 + before).map(|n| format!(" line {n}")).collect();
        let (ahead, after) = ctx.split_at(before as usize);
        format!(
            "diff --git a/src/gate.rs b/src/gate.rs\n--- a/src/gate.rs\n+++ b/src/gate.rs\n@@ -{first},{} +{first},{} @@\n{}\n+{line}\n{}\n",
            2 * before,
            2 * before + 1,
            ahead.join("\n"),
            after.join("\n"),
        )
    }

    #[test]
    fn the_note_tells_the_same_fix_from_a_clash() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let now = gp_mcp::asks::now_ms();
        let card = |n: u64, row: &str, text: &str| {
            let p = home.join(format!("{row}.patch"));
            std::fs::write(&p, text).unwrap();
            super::super::runner::test_card(
                home,
                n,
                now - 1000 + n,
                "rooftop",
                row,
                json!({"state": "open", "argv": ["--patch", p.display().to_string(), "-m", "a fix. Expect: x"]}),
            );
        };
        // Two rows adding different lines at one place: a clash. A third
        // adding the first one's line again, with more context: the same fix.
        card(1, "add-a", &add_at_49("let a = 1;", 2));
        card(2, "add-b", &add_at_49("let b = 2;", 2));
        card(3, "add-a-again", &add_at_49("let a = 1;", 4));
        // A hand-in adding yet another line there.
        let train = crate::loop_train::train_dir(home);
        std::fs::create_dir_all(&train).unwrap();
        let hid = "1-rooftop-add-c";
        std::fs::write(
            train.join(format!("{hid}.patch")),
            add_at_49("let c = 3;", 3),
        )
        .unwrap();
        std::fs::write(
            train.join(format!("{hid}.json")),
            json!({"id": hid, "game": "rooftop", "row": "add-c", "repo": "tools", "at_ms": 1})
                .to_string(),
        )
        .unwrap();
        let cards = mark(home, gp_mcp::asks::shown(home));
        let of = |id: &str| cards.iter().find(|c| c["id"] == json!(id)).unwrap().clone();
        let says = |id: &str| of(id)["overlap_says"].as_str().unwrap_or("").to_owned();
        let with = |id: &str, row: &str| {
            of(id)["overlaps"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["row"] == json!(format!("rooftop/{row}")))
                .unwrap()
                .clone()
        };
        assert_eq!(with("ask-1", "add-b")["same"], json!(false));
        assert_eq!(with("ask-1", "add-a-again")["same"], json!(true));
        assert_eq!(with("ask-3", "add-b")["same"], json!(false));
        assert_eq!(with("ask-1", "add-c")["same"], json!(false));
        let one = says("ask-1");
        assert!(
            one.contains("Changes the same lines as row rooftop/add-b's card (gate.rs) in another way, so both can't land as they are: answer this one first; row rooftop/add-b's card is remade after it lands."),
            "{one}"
        );
        assert!(
            one.contains("Makes the same change as row rooftop/add-a-again's card (gate.rs): it is the same fix twice; land this one and answer row rooftop/add-a-again's card NO."),
            "{one}"
        );
        assert!(
            one.contains("this one can land first; the train then sends row rooftop/add-c's hand-in back to be remade."),
            "{one}"
        );
        assert!(!one.contains("or is the same fix twice"), "{one}");
        let two = says("ask-2");
        assert!(
            two.contains(
                "answer row rooftop/add-a's card first; this one is remade after it lands."
            ),
            "{two}"
        );
        let three = says("ask-3");
        assert!(
            three.contains("Makes the same change as row rooftop/add-a's card (gate.rs): it is the same fix twice; land row rooftop/add-a's card and answer this one NO."),
            "{three}"
        );
        // A hand-in making the same change as a card: the train lands it.
        std::fs::write(
            train.join(format!("{hid}.patch")),
            add_at_49("let b = 2;", 3),
        )
        .unwrap();
        let cards = mark(home, gp_mcp::asks::shown(home));
        let two = cards.iter().find(|c| c["id"] == json!("ask-2")).unwrap();
        assert!(
            two["overlap_says"].as_str().unwrap().contains(
                "Makes the same change as row rooftop/add-c's hand-in waiting for the train (gate.rs): it is the same fix twice; the train lands it, so answer this one NO."
            ),
            "{two}"
        );
    }
}
