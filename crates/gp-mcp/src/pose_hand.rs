//! A pose's candidates made by hand, with no call (GitHub issue 142), and
//! the marks a person leaves on a candidate for the next call.
//!
//! A hand candidate is a line of the pose's candidates file like a call's,
//! with an `origin` that says how it was made:
//!
//! - `nudge`: a candidate moved and scaled, `from` the candidate it was
//!   made from and one `nudge` step ([`HandStep`]), so it is made again
//!   from `from` with no call. Its call's fields are `from`'s.
//! - `uploaded`: a PNG a person gave, `file` its name as given.
//! - `edited`: a candidate brought back from a pixel editor, `from` the
//!   candidate it was opened from and `file` the editor.
//! - `snapped`: a candidate snapped again from its kept raw output (`gp
//!   theme picture snap`), `from` the candidate. Its call's fields are
//!   `from`'s.
//!
//! Marks: numbered points and boxes on a candidate, each with a note, kept
//! as a "request changes" note of the pose (`poses/CELL.marks.jsonl`, one
//! line a request, only ever added to). The open request's words go into
//! the pose's next call ([`open_words`]); a call made after it spends it.
//! A line has the shape of a line of the run's `verdicts.jsonl` (`at_ms`,
//! `kind`, `cell`, `pictures`, `words`, `by`) and adds `marks` and `size`,
//! so the one verdict type (GitHub issue 209) can take it in as it is.

use std::fs;
use std::path::{Path, PathBuf};

use gp_theme::record_format::{self, Kind};
use serde::{Deserialize, Serialize};

use crate::pose::{self, Candidate};

/// The origin of a candidate a nudge made.
pub const ORIGIN_NUDGE: &str = "nudge";
/// The origin of an uploaded picture.
pub const ORIGIN_UPLOADED: &str = "uploaded";
/// The origin of a picture brought back from a pixel editor.
pub const ORIGIN_EDITED: &str = "edited";
/// The origin of a candidate snapped again from its kept raw output.
pub const ORIGIN_SNAPPED: &str = "snapped";

/// Whether a candidate was made by hand, with no call.
pub fn by_hand(c: &Candidate) -> bool {
    matches!(
        c.origin.as_str(),
        ORIGIN_NUDGE | ORIGIN_UPLOADED | ORIGIN_EDITED | ORIGIN_SNAPPED
    )
}

/// One thing done to a candidate by hand, as its line keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum HandStep {
    /// The picture's solid pixels' box scaled `scale` percent about its
    /// middle, then the whole picture moved `by` pixels of the picture (x
    /// right, y down) on a canvas of the same size, what goes past an edge
    /// cut off: an element's nudge, on a pose's candidate.
    Nudge { by: [i32; 2], scale: u32 },
}

/// What a hand candidate is: its origin, what it was made from and how.
#[derive(Debug, Clone, Default)]
pub struct Hand {
    pub origin: String,
    pub from: Option<Candidate>,
    pub steps: Vec<HandStep>,
    pub file: String,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn sha_of(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Keeps a picture made by hand as a candidate of the pose: its bytes as
/// `poses/CELL/SHA.png` and a line in its candidates with no call and no
/// cost. A nudge or an edit takes its call's fields from `hand.from`, so
/// an approval has the recipe of the call it came from; an upload has
/// none. The same picture kept again is the candidate it already is (a
/// nudge back to nothing gives `from` itself). Refused for an approved
/// pose: it is locked.
pub fn add(run: &Path, cell: &str, bytes: &[u8], hand: &Hand) -> Result<Candidate, String> {
    if pose::approved(run, cell) {
        return Err(format!(
            "{cell} is approved, so locked: UNLOCK it first (gp theme pose unapprove, or the page's UNLOCK)"
        ));
    }
    let sha = sha_of(bytes);
    let have = pose::candidates(run, cell);
    if let Some(c) = have.iter().find(|c| c.sha256 == sha && !c.pruned) {
        return Ok(c.clone());
    }
    let pic = pose::picture(run, cell, &sha);
    if let Some(d) = pic.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&pic, bytes).map_err(|e| format!("writing {}: {e}", pic.display()))?;
    let base = hand.from.clone();
    let mut c = match &base {
        Some(b) => Candidate {
            credits: 0,
            pruned: false,
            attempt: 0,
            code: String::new(),
            reason: String::new(),
            ..b.clone()
        },
        None => Candidate {
            sha256: String::new(),
            round: 0,
            model: String::new(),
            credits: 0,
            outline: None,
            prompt: String::new(),
            refs: Vec::new(),
            made_ms: 0,
            pruned: false,
            settings: std::collections::BTreeMap::new(),
            references: Vec::new(),
            layers: Vec::new(),
            own: None,
            call: String::new(),
            task: String::new(),
            figure_box: None,
            gp: String::new(),
            attempt: 0,
            origin: String::new(),
            outcome: String::new(),
            code: String::new(),
            reason: String::new(),
            from: String::new(),
            steps: Vec::new(),
            file: String::new(),
        },
    };
    c.sha256 = sha;
    c.round = have.iter().map(|c| c.round).max().unwrap_or(0) + 1;
    c.made_ms = now_ms();
    c.gp = pose::GP_VERSION.to_owned();
    hand.origin.clone_into(&mut c.origin);
    c.outcome = pose::OUTCOME_MADE.to_owned();
    c.from = base.map(|b| b.sha256).unwrap_or_default();
    c.steps.clone_from(&hand.steps);
    hand.file.clone_into(&mut c.file);
    let f = pose::candidates_path(run, cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let line = record_format::json_line(Kind::PoseCandidate, &c)? + "\n";
    gp_evidence::jsonl::append(&f, &line).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(c)
}

/// The candidate `want` names: its sha256 or the start of it, or `rN` for
/// its round. None names the pose's newest.
pub fn named(run: &Path, cell: &str, want: Option<&str>) -> Result<Candidate, String> {
    let all: Vec<Candidate> = pose::candidates(run, cell)
        .into_iter()
        .filter(|c| !c.pruned)
        .collect();
    let Some(want) = want.map(str::trim).filter(|w| !w.is_empty()) else {
        return all
            .last()
            .cloned()
            .ok_or_else(|| format!("{cell} has no candidate yet"));
    };
    if let Some(n) = want.strip_prefix('r').and_then(|n| n.parse::<u32>().ok()) {
        return all
            .iter()
            .find(|c| c.round == n)
            .cloned()
            .ok_or_else(|| format!("{cell} has no candidate of round {n}"));
    }
    let hits: Vec<&Candidate> = all.iter().filter(|c| c.sha256.starts_with(want)).collect();
    match hits.as_slice() {
        [c] => Ok((*c).clone()),
        [] => Err(format!("{cell} has no candidate {want}")),
        _ => Err(format!(
            "{want} is the start of {} candidates' sha256: give more of it",
            hits.len()
        )),
    }
}

/// The candidate a nudge starts from: a nudged candidate's own `from`, so
/// every nudge is one step from a picture a call or a person made, and a
/// nudge given is the whole of it.
pub fn nudge_root(run: &Path, cell: &str, c: &Candidate) -> Candidate {
    if c.origin == ORIGIN_NUDGE && !c.from.is_empty() {
        pose::candidates(run, cell)
            .into_iter()
            .find(|x| x.sha256 == c.from)
            .unwrap_or_else(|| c.clone())
    } else {
        c.clone()
    }
}

/// The suffix of a pose's marks file in `poses/`.
pub const MARKS_SUFFIX: &str = ".marks.jsonl";

/// `poses/CELL.marks.jsonl`: the pose's requests for changes.
pub fn marks_path(run: &Path, cell: &str) -> PathBuf {
    pose::real(
        &run.join("poses")
            .join(format!("{}{MARKS_SUFFIX}", pose::safe(cell))),
    )
}

/// One numbered mark on a candidate: a point or a box in the candidate's
/// own pixels, with a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    /// Its number, from 1, as the page draws it.
    pub n: u32,
    /// A point `[x, y]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[u32; 2]>,
    /// A box `[x, y, w, h]`.
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub area: Option<[u32; 4]>,
    pub note: String,
}

/// One picture a request covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub sha256: String,
    pub round: u32,
}

/// A request's kind: changes asked, or the open one taken back.
pub const REQUEST_CHANGES: &str = "request_changes";
pub const REQUEST_CLEARED: &str = "cleared";

/// One line of a pose's marks file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub at_ms: u64,
    /// [`REQUEST_CHANGES`] or [`REQUEST_CLEARED`].
    pub kind: String,
    pub cell: String,
    /// The candidate marked; none on a cleared line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Picture>,
    /// The candidate's size, `[w, h]`, the marks' pixels' frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// The person's words for the whole picture, if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// `page`, `cli` or `chat`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
}

impl Request {
    /// What is wrong with it, if anything.
    pub fn problem(&self) -> Option<String> {
        if self.kind != REQUEST_CHANGES {
            return None;
        }
        if self.marks.is_empty() && self.words.trim().is_empty() {
            return Some("a request for changes needs a mark or words".to_owned());
        }
        for (i, m) in self.marks.iter().enumerate() {
            if m.n != i as u32 + 1 {
                return Some(format!("mark {} is numbered {}", i + 1, m.n));
            }
            if m.at.is_some() == m.area.is_some() {
                return Some(format!("mark {} is a point or a box, one of the two", m.n));
            }
            if m.note.trim().is_empty() {
                return Some(format!("mark {} has no note", m.n));
            }
            if let (Some([w, h]), Some(p)) = (self.size, m.at)
                && (p[0] >= w || p[1] >= h)
            {
                return Some(format!(
                    "mark {} at {},{} is outside the picture, {w} by {h}",
                    m.n, p[0], p[1]
                ));
            }
            if let Some([_, _, bw, bh]) = m.area
                && (bw == 0 || bh == 0)
            {
                return Some(format!("mark {}'s box is empty", m.n));
            }
        }
        None
    }
}

/// Every line of the pose's marks file, oldest first.
pub fn requests(run: &Path, cell: &str) -> Vec<Request> {
    fs::read_to_string(marks_path(run, cell))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds a line to the pose's marks file, after checking it.
pub fn add_request(run: &Path, r: &Request) -> Result<(), String> {
    if let Some(why) = r.problem() {
        return Err(why);
    }
    let f = marks_path(run, &r.cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let line = serde_json::to_string(r).map_err(|e| e.to_string())? + "\n";
    gp_evidence::jsonl::append(&f, &line).map_err(|e| format!("writing {}: {e}", f.display()))
}

/// A request for changes made now.
pub fn request(
    cell: &str,
    c: &Candidate,
    size: Option<[u32; 2]>,
    marks: Vec<Mark>,
    words: &str,
    by: &str,
) -> Request {
    Request {
        at_ms: now_ms(),
        kind: REQUEST_CHANGES.to_owned(),
        cell: cell.to_owned(),
        pictures: vec![Picture {
            sha256: c.sha256.clone(),
            round: c.round,
        }],
        size,
        marks,
        words: words.trim().to_owned(),
        by: by.to_owned(),
    }
}

/// The pose's open request: its newest line when that asks for changes
/// and no call has made a candidate since (a hand candidate does not
/// spend it).
pub fn open(run: &Path, cell: &str) -> Option<Request> {
    let last = requests(run, cell).pop()?;
    if last.kind != REQUEST_CHANGES {
        return None;
    }
    let spent = pose::candidates(run, cell)
        .iter()
        .any(|c| !by_hand(c) && c.made_ms > last.at_ms);
    (!spent).then_some(last)
}

/// Where a point is on a picture, in a few words: "the top left", "the
/// middle".
pub fn place_words(x: u32, y: u32, size: [u32; 2]) -> String {
    let third = |v: u32, of: u32| (u64::from(v) * 3 / u64::from(of.max(1))).min(2);
    let row = ["top", "middle", "bottom"][third(y, size[1]) as usize];
    let col = ["left", "middle", "right"][third(x, size[0]) as usize];
    match (row, col) {
        ("middle", "middle") => "the middle".to_owned(),
        ("middle", c) => format!("the middle {c}"),
        (r, "middle") => format!("the {r}"),
        (r, c) => format!("the {r} {c}"),
    }
}

/// The words a request adds to the pose's next call.
pub fn words_of(r: &Request) -> String {
    let mut t =
        String::from("\nChange these on the last picture of this figure, keeping the rest:");
    let size = r.size.unwrap_or([0, 0]);
    for m in &r.marks {
        let at = match (m.at, m.area) {
            (Some([x, y]), _) if size != [0, 0] => format!(" at {}", place_words(x, y, size)),
            (_, Some([x, y, w, h])) if size != [0, 0] => {
                let share = (u64::from(w) * u64::from(h) * 100)
                    / (u64::from(size[0]) * u64::from(size[1])).max(1);
                format!(
                    " in {} (about {share}% of the picture)",
                    place_words(x + w / 2, y + h / 2, size)
                )
            }
            _ => String::new(),
        };
        let note = m.note.trim().trim_end_matches('.');
        t.push_str(&format!("\n{}.{at}: {note}.", m.n));
    }
    if !r.words.is_empty() {
        t.push_str(&format!("\n{}", r.words));
    }
    t.push('\n');
    t
}

/// The words the pose's open request adds to its next call, if any.
pub fn open_words(run: &Path, cell: &str) -> Option<String> {
    open(run, cell).map(|r| words_of(&r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn made(run: &Path, cell: &str, bytes: &[u8]) -> Candidate {
        let d = run.join("in");
        fs::create_dir_all(&d).unwrap();
        let f = d.join("made.png");
        fs::write(&f, bytes).unwrap();
        pose::add_candidate_sent(
            run,
            cell,
            &f,
            &pose::Made {
                model: "seedream5.5",
                credits: 2,
                outline: None,
                prompt: "A frog.",
                refs: vec!["orig".into()],
            },
            Some(&pose::Sent {
                call: format!("enhance:{cell}@aa11"),
                task: "task-1".into(),
                ..pose::Sent::default()
            }),
        )
        .unwrap()
    }

    #[test]
    fn a_nudge_is_a_new_candidate_with_its_source_and_step() {
        let d = run();
        let base = made(d.path(), "R01", b"one");
        let hand = Hand {
            origin: ORIGIN_NUDGE.into(),
            from: Some(base.clone()),
            steps: vec![HandStep::Nudge {
                by: [4, 0],
                scale: 100,
            }],
            file: String::new(),
        };
        let c = add(d.path(), "R01", b"two", &hand).unwrap();
        assert_eq!(c.origin, "nudge");
        assert_eq!(c.from, base.sha256);
        assert_eq!(c.round, 2);
        assert_eq!(c.credits, 0);
        // Its call's fields are its source's.
        assert_eq!(c.call, base.call);
        assert_eq!(c.prompt, base.prompt);
        // It is read back as written, with its step.
        let all = pose::candidates(d.path(), "R01");
        assert_eq!(all.len(), 2);
        assert_eq!(all[1], c);
        assert_eq!(nudge_root(d.path(), "R01", &c).sha256, base.sha256);
        // The same picture again is the same candidate.
        assert_eq!(add(d.path(), "R01", b"two", &hand).unwrap(), c);
        assert_eq!(pose::candidates(d.path(), "R01").len(), 2);
    }

    #[test]
    fn an_upload_has_no_call_and_its_file_name() {
        let d = run();
        let c = add(
            d.path(),
            "R02",
            b"mine",
            &Hand {
                origin: ORIGIN_UPLOADED.into(),
                file: "frog.png".into(),
                ..Hand::default()
            },
        )
        .unwrap();
        assert_eq!(
            (c.origin.as_str(), c.file.as_str()),
            ("uploaded", "frog.png")
        );
        assert!(c.call.is_empty() && c.from.is_empty() && c.model.is_empty());
        assert_eq!(named(d.path(), "R02", Some("r1")).unwrap(), c);
        assert_eq!(named(d.path(), "R02", None).unwrap(), c);
    }

    #[test]
    fn marks_go_into_the_next_call_until_a_call_spends_them() {
        let d = run();
        let c = made(d.path(), "R03", b"one");
        assert!(open_words(d.path(), "R03").is_none());
        let r = request(
            "R03",
            &c,
            Some([90, 90]),
            vec![
                Mark {
                    n: 1,
                    at: Some([10, 10]),
                    area: None,
                    note: "The hat is too tall".into(),
                },
                Mark {
                    n: 2,
                    at: None,
                    area: Some([30, 60, 30, 30]),
                    note: "Boots, not shoes.".into(),
                },
            ],
            "",
            "cli",
        );
        add_request(d.path(), &r).unwrap();
        let w = open_words(d.path(), "R03").unwrap();
        assert!(
            w.contains("1. at the top left: The hat is too tall."),
            "{w}"
        );
        assert!(
            w.contains("2. in the bottom (about 11% of the picture): Boots, not shoes."),
            "{w}"
        );
        // A nudge does not spend it.
        add(
            d.path(),
            "R03",
            b"nudged",
            &Hand {
                origin: ORIGIN_NUDGE.into(),
                from: Some(c.clone()),
                ..Hand::default()
            },
        )
        .unwrap();
        assert!(open_words(d.path(), "R03").is_some());
        // A call made after it does.
        std::thread::sleep(std::time::Duration::from_millis(5));
        made(d.path(), "R03", b"next");
        assert!(open(d.path(), "R03").is_none());
    }

    #[test]
    fn a_cleared_request_and_bad_marks() {
        let d = run();
        let c = made(d.path(), "R04", b"one");
        let mut r = request("R04", &c, Some([8, 8]), Vec::new(), "Smile.", "page");
        add_request(d.path(), &r).unwrap();
        assert!(open(d.path(), "R04").is_some());
        add_request(
            d.path(),
            &Request {
                kind: REQUEST_CLEARED.into(),
                pictures: Vec::new(),
                words: String::new(),
                ..r.clone()
            },
        )
        .unwrap();
        assert!(open(d.path(), "R04").is_none());
        r.words.clear();
        assert!(add_request(d.path(), &r).is_err());
        r.marks = vec![Mark {
            n: 1,
            at: Some([9, 1]),
            area: None,
            note: "x".into(),
        }];
        assert!(r.problem().unwrap().contains("outside"));
    }

    #[test]
    fn the_marks_file_is_committed_with_the_run() {
        assert!(pose::committed("poses/R01.marks.jsonl"));
    }
}
