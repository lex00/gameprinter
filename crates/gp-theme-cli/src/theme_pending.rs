//! `gp theme pending GAME THEME`: everything of a theme that waits for the
//! owner's verdict, computed from the theme's run folder and its source
//! folder, with nothing written (GitHub issue 240, its first slice;
//! docs/theme-kit.md, "What waits for the owner"). The page at
//! `screen.html?page=pending&look=THEME` draws the same list from
//! `GET api/pending` (crate::mechanic::pending).
//!
//! An item is one picture the owner can judge, a candidate, of:
//!
//! - a pose not approved with candidates whose pictures were not pruned
//!   (`open`), or the same of a pose a character takes his look from
//!   (`look`);
//! - an approved pose with a candidate made after its approval
//!   (`remade`); a pose approved before the time was kept has none;
//! - an element whose record is a prompt's, with no approval (`open`) or
//!   with a candidate made after it (`remade`).
//!
//! Each item has its spoken label (`CELL Rn`, `ID Rn`: a round number is
//! one candidate of its pose or element), its full sha256, when it was
//! made, and its pose's character and colour bank. Items are grouped by
//! character, the elements in a group of their own, and the group with the
//! newest picture comes first.
//!
//! The owner's verdicts (crate::theme_verdicts, `RUN/verdicts.jsonl`) are
//! read with it: a picture sent back stays under its pose with the
//! owner's words until a round newer than the send-back is made; a pose
//! approved by a verdict leaves the waiting list and is listed among its
//! group's judged poses, with whether the approval is entered (the record
//! has it) and landed (the theme's source in the games checkout has it),
//! for a day after it is landed. A candidate the owner rejected
//! (`candidate_review`'s reject: a refuse verdict in the theme's source,
//! `THEME-src/verdicts.jsonl`, and no send-back; GitHub issue 276) is
//! shown the same way, marked `rejected`.
//!
//! A pose whose approval the owner took off (`gp theme pose unapprove`:
//! its record's `[unapproved]` and an `unapproved` verdict) waits as
//! `taken_off`: the picture that was approved is shown sent back with
//! the owner's why and no APPROVE, beside the rounds made after that
//! approval; the rounds the approval passed over do not come back. Its
//! group's judged strip lists the approval taken off, with whether the
//! source in the games checkout has it taken off too.
//!
//! An approved pose or element whose rounds made since the owner turned
//! down, keeping what is approved (`gp theme pending say --keep-approved`
//! or the page's KEEP APPROVED: the record's `[[turned_down]]`), lists
//! none of those rounds; a round made after that waits as usual. Its
//! group's judged strip says what was kept and what was turned down, for
//! a day. An element's candidate its record's steps could not build says
//! why (`not_built`, from its candidates line): it can't be approved as
//! it is.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use gp_mcp::{element, pose};
use serde::Serialize;
use serde_json::json;

use crate::Outcome;
use crate::theme_verdicts::{self, Kind, Verdict};

pub mod refits;

/// How long a judged pose stays listed once it is landed, in ms.
pub(crate) const LANDED_SHOWN_MS: u64 = 24 * 3600 * 1000;

/// A verdict as an item or a pose carries it: when, the owner's words and
/// where it was given.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Said {
    pub at_ms: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub by: String,
    /// The verdict took the picture's approval off: it is sent back, and
    /// the page offers no APPROVE on it.
    #[serde(skip_serializing_if = "is_false")]
    pub taken_off: bool,
    /// The owner rejected the picture: a refuse verdict in the theme's
    /// source given on its own (`candidate_review`'s reject; GitHub issue
    /// 276), not a send-back.
    #[serde(skip_serializing_if = "is_false")]
    pub rejected: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}

impl Said {
    fn of(v: &Verdict) -> Self {
        Said {
            at_ms: v.at_ms,
            words: v.words.clone(),
            by: v.by.clone(),
            taken_off: v.kind == Kind::Unapproved,
            rejected: v.kind == Kind::Rejected,
        }
    }
}

/// A verdict that sends its pictures back: a send-back, an approval
/// taken off, or a rejection.
fn sends_back(k: Kind) -> bool {
    matches!(k, Kind::SentBack | Kind::Unapproved | Kind::Rejected)
}

/// A pose or an element the owner approved by a verdict, entered or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Judged {
    /// The pose's cell, or the element's id.
    pub of: String,
    /// `pose` or `element`.
    pub what: &'static str,
    pub label: String,
    pub round: u32,
    pub sha256: String,
    pub at_ms: u64,
    pub by: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The record has the approval: the theme draws it in the home.
    pub entered: bool,
    /// The theme's source in the games checkout has it approved with the
    /// same picture; none for an element (its approval writes into the
    /// checkout itself) and when no checkout was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landed: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_written: Vec<serde_json::Value>,
    /// The games-repo patch the approval's card wrote, when it made one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub patch: String,
    /// The owner took this approval off (`gp theme pose unapprove`):
    /// `words` are why, `entered` says the record has it taken off and
    /// `landed` that the source's record has it taken off too.
    #[serde(skip_serializing_if = "is_false")]
    pub taken_off: bool,
    /// The owner kept what is approved (this picture, `label`) over the
    /// rounds `turned_down`: `entered` is always so (the record has it),
    /// and `landed` says the source's copy of a pose's record has it too.
    #[serde(skip_serializing_if = "is_false")]
    pub kept: bool,
    /// An approval entered again after the owner's approval was taken off,
    /// with no verdict line of its own (the pose editor's APPROVE and `gp
    /// theme pose approve` keep none): the taking off it undid, when, where
    /// and why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_off_before: Option<Said>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub turned_down: Vec<theme_verdicts::Picture>,
    /// An element's outputs its approval kept under the theme's source
    /// (`THEME-src/elements/unshipped/FILE`), not in the theme, since
    /// nothing draws or reads them (GitHub issues 241 and 244).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unshipped: Vec<String>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Why a pose or an element waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Not approved, with candidates.
    Open,
    /// The pose a character's other poses take their look from, kept and
    /// not approved.
    Look,
    /// Approved, with a candidate made after the approval.
    Remade,
    /// Its approval was taken off by the owner (`[unapproved]`).
    TakenOff,
}

impl Why {
    fn words(self) -> &'static str {
        match self {
            Why::Open => "not approved",
            Why::Look => "his look pose, kept and not approved",
            Why::Remade => "approved, and made again since",
            Why::TakenOff => "its approval was taken off",
        }
    }
}

/// One picture that waits: a candidate of a pose or of an element.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    /// What the owner says to name it: `CELL Rn` or `ID Rn`.
    pub label: String,
    pub round: u32,
    pub sha256: String,
    pub made_ms: u64,
    /// The pose's outline score, when it was measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<f64>,
    /// Its picture is in the folder it is read from.
    pub there: bool,
    /// The owner sent it back, with their words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_back: Option<Said>,
    /// The owner approved it (in chat) and the approval is not entered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_said: Option<Said>,
    /// An element's candidate only: why its record's steps could not
    /// build it (its candidates line's `not_built`), so it can't be
    /// approved as it is.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub not_built: String,
    /// The `not_built` above is from an older record of the element: its
    /// steps have changed since the line was built (gp_mcp::element::
    /// not_built_holds), so it may no longer hold, and the round can be
    /// approved; `gp theme element candidates --rebuild --write` builds
    /// it again (GitHub issue 244).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_built_old: bool,
    /// The agent's one line beside the picture (`gp theme pending say
    /// --note`): its claim, not the owner's word.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// An earlier round of its pose or element: the round of the newest
    /// waiting, which it is folded under on the list and the page (GitHub
    /// issue 247).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folded_under: Option<u32>,
    /// The theme's pictures fitted from this candidate, with what the
    /// fit's frame checks found, when the theme holds a fit of it
    /// ([`with_fits`]); empty when none does.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fit: Vec<Fitted>,
}

/// One picture of the theme a fit wrote from a pose's cell, and the
/// faults its frame checks found (`theme/frame-checks.txt`; GitHub issue
/// 247).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fitted {
    /// The game picture's name, as the checks and art.txt name it.
    pub name: String,
    /// Its file in the theme's art folder.
    pub file: String,
    /// Each failed check, `CHECK: what it saw`; empty when it passed.
    pub faults: Vec<String>,
    /// The file is no longer the one the checks measured.
    #[serde(skip_serializing_if = "is_false")]
    pub changed: bool,
}

/// The fits a theme's art folder holds, by the cell each was fitted from:
/// each picture `frame-checks.txt` names, its file by art.txt's `pic`
/// line, and whether that file is still the one measured.
pub fn fits_in(art: &Path) -> BTreeMap<String, Vec<Fitted>> {
    let mut out: BTreeMap<String, Vec<Fitted>> = BTreeMap::new();
    let Ok(checks) = crate::theme_build::side_text(art, crate::theme_frame_checks::CHECKS_FILE)
    else {
        return out;
    };
    let art_txt = crate::theme_build::side_text(art, "art.txt").unwrap_or_default();
    let file_of = |name: &str| -> Option<String> {
        art_txt.lines().find_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let k = w.iter().position(|t| *t == "pic")?;
            (w.get(k + 1) == Some(&name)).then(|| w.get(k + 2).map(|f| (*f).to_owned()))?
        })
    };
    for l in checks.lines().skip(1).filter(|l| !l.starts_with('#')) {
        let Some((name, cell, sha, faults)) = crate::theme_frame_checks::read_line(l) else {
            continue;
        };
        let Some(file) = file_of(&name) else {
            continue;
        };
        let now = std::fs::read(art.join(&file))
            .map(|b| crate::theme_frame_checks::hash(&b))
            .unwrap_or_default();
        out.entry(cell).or_default().push(Fitted {
            name,
            file,
            faults,
            changed: now != sha,
        });
    }
    out
}

/// Marks each candidate the theme in `art` holds a fit of with that fit:
/// the picture a pose's record has picked, beside the candidate on the
/// list or as its approved picture. A candidate with no fit gets none.
pub fn with_fits(p: &mut Pending, art: &Path) {
    let fits = fits_in(art);
    if fits.is_empty() {
        return;
    }
    for x in p.groups.iter_mut().flat_map(|g| g.poses.iter_mut()) {
        let Some(fit) = fits.get(&x.cell) else {
            continue;
        };
        let Some(r) = pose::read(&p.run, &x.cell).filter(|r| !r.picked.is_empty()) else {
            continue;
        };
        for i in x.items.iter_mut().filter(|i| i.sha256 == r.picked) {
            i.fit = fit.clone();
        }
        if let Some(a) = x
            .approved
            .as_mut()
            .filter(|a| a.sha256.as_deref() == Some(&r.picked))
        {
            a.fit = fit.clone();
        }
    }
}

/// Marks every round of `items` but the newest as folded under it.
fn fold(items: &mut [Item]) {
    let newest = items.iter().map(|i| i.round).max();
    for i in items.iter_mut() {
        i.folded_under = newest.filter(|n| *n != i.round);
    }
}

/// The approved picture of a pose or an element that waits again.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Approved {
    /// The approved candidate's sha256, when the record names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Its round, when it is still among the candidates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    pub at_ms: u64,
    /// The theme's pictures fitted from it and their faults ([`with_fits`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fit: Vec<Fitted>,
}

/// A pose that waits, with its pictures oldest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pose {
    pub cell: String,
    pub why: Why,
    pub character: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approved>,
    pub items: Vec<Item>,
    /// The owner's last send-back of it whose pictures a newer round
    /// replaced: what the newer round was made to answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_back_before: Option<Said>,
    /// The same pose in the board's other colour banks: the run's other
    /// cells of its sprite codes, each in its bank (GitHub issue 247).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub banks: Vec<BankVersion>,
    /// Every round made of it, the newest first, each with what it sent
    /// ([`with_rounds`]); empty until asked for.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rounds: Vec<Round>,
}

/// One round of a pose with what made it: the model, the cost, and the
/// prompt as sent, each line marked against the round before (GitHub
/// issue 409).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Round {
    pub label: String,
    pub round: u32,
    pub sha256: String,
    pub made_ms: u64,
    pub model: String,
    /// The call's cost in credits, where its line keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credits: Option<u32>,
    pub prompt: String,
    /// The prompt's lines and the lines the round before sent that this
    /// one dropped, in order.
    pub lines: Vec<Line>,
    pub there: bool,
    /// The pose is approved with this picture.
    #[serde(skip_serializing_if = "is_false")]
    pub approved: bool,
    /// The owner's last send-back of it, with their words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_back: Option<Said>,
}

/// A line of a round's prompt against the round before: `+` the round
/// before did not send it, `-` it sent it and this round does not, and a
/// space for a line both send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub mark: char,
    pub text: String,
}

/// `now` against `before`, line by line: the longest run of lines both
/// hold stays, the rest is added or removed.
pub fn line_diff(before: &str, now: &str) -> Vec<Line> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), now.lines().collect());
    // keep[i][j]: the most lines a[i..] and b[j..] share in order.
    let mut keep = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            keep[i][j] = if a[i] == b[j] {
                keep[i + 1][j + 1] + 1
            } else {
                keep[i + 1][j].max(keep[i][j + 1])
            };
        }
    }
    let line = |mark, t: &str| Line {
        mark,
        text: t.to_owned(),
    };
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(line(' ', b[j]));
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || keep[i + 1][j] >= keep[i][j + 1]) {
            out.push(line('-', a[i]));
            i += 1;
        } else {
            out.push(line('+', b[j]));
            j += 1;
        }
    }
    out
}

/// Gives each waiting pose its rounds ([`Pose::rounds`]): every picture
/// made of it, the newest first, with the owner's last send-back of each.
pub fn with_rounds(p: &mut Pending) {
    let verdicts = theme_verdicts::read_with_rejections(&p.run, p.src.as_deref());
    for x in p.groups.iter_mut().flat_map(|g| g.poses.iter_mut()) {
        let mut all: Vec<pose::Candidate> = pose::candidates(&p.run, &x.cell)
            .into_iter()
            .filter(pose::Candidate::is_made)
            .collect();
        all.sort_by_key(|c| c.round);
        let picked = pose::read(&p.run, &x.cell)
            .filter(|r| r.approved)
            .map(|r| r.picked);
        x.rounds = all
            .iter()
            .enumerate()
            .rev()
            .map(|(k, c)| Round {
                label: format!("{} R{}", x.cell, c.round),
                round: c.round,
                sha256: c.sha256.clone(),
                made_ms: c.made_ms,
                model: c.model.clone(),
                credits: Some(c.credits).filter(|n| *n > 0),
                lines: line_diff(
                    if k == 0 {
                        &c.prompt
                    } else {
                        &all[k - 1].prompt
                    },
                    &c.prompt,
                ),
                prompt: c.prompt.clone(),
                there: !c.pruned && pose::picture(&p.run, &x.cell, &c.sha256).is_file(),
                approved: picked.as_deref() == Some(&c.sha256),
                sent_back: verdicts
                    .iter()
                    .rev()
                    .find(|v| v.cell == x.cell && sends_back(v.kind) && v.covers(&c.sha256))
                    .map(Said::of),
            })
            .collect();
    }
}

/// `--prompts`: each waiting pose's rounds with what each sent.
pub(crate) fn prompts_text(p: &Pending, game: &str, theme: &str) -> String {
    let mut t = format!(
        "{theme} ({game}): the rounds of each pose that waits, the newest first, with the prompt each sent. `+` is a line the round before did not send, `-` one it sent and this round dropped.\n"
    );
    for x in p.groups.iter().flat_map(|g| &g.poses) {
        t.push_str(&format!("\n{}\n", x.cell));
        for r in &x.rounds {
            t.push_str(&format!(
                "  {}{}  {}{}  made {}\n",
                r.label,
                if r.approved { " (approved)" } else { "" },
                if r.model.is_empty() {
                    "no model kept"
                } else {
                    &r.model
                },
                r.credits
                    .map(|n| format!("  {n} credit{}", if n == 1 { "" } else { "s" }))
                    .unwrap_or_default(),
                when(r.made_ms),
            ));
            if let Some(b) = &r.sent_back {
                t.push_str(&format!(
                    "    {} {}{}\n",
                    if b.taken_off {
                        "approval taken off"
                    } else if b.rejected {
                        "rejected"
                    } else {
                        "sent back"
                    },
                    said(b),
                    quoted(&b.words)
                ));
            }
            t.push_str("    prompt:\n");
            for l in &r.lines {
                t.push_str(&format!("    {} {}\n", l.mark, l.text));
            }
        }
    }
    if p.groups.iter().all(|g| g.poses.is_empty()) {
        t.push_str("no pose waits\n");
    }
    t
}

/// One colour bank's version of a pose: its own cell of the run's sheets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BankVersion {
    pub cell: String,
    pub bank: u8,
    pub approved: bool,
    /// Its picked picture, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picked: Option<String>,
}

/// Each cell of the run's sheets drawn in a colour bank, with its pose
/// as the same pose in every bank (its slot and its pictures, each with
/// its place, with no bank in their names) and its bank.
fn banked_cells(run: &Path) -> BTreeMap<String, (crate::theme_pose_banks::Key, u8)> {
    use gp_look::board::split_banked;
    let v: serde_json::Value = gp_theme_records::sheets::read_text(&pose::real(
        &run.join("sheets").join(crate::theme_sheet::SHEETS_FILE),
    ))
    .ok()
    .and_then(|t| serde_json::from_str(&t).ok())
    .unwrap_or_default();
    let mut out = BTreeMap::new();
    let cells = v["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten());
    for c in cells {
        let Some(cell) = c["cell"].as_str() else {
            continue;
        };
        let pics = crate::theme_pose_banks::pictures_of(c);
        let Some(bank) = pics
            .iter()
            .find_map(|(n, _)| split_banked(n).map(|(_, b)| b))
        else {
            continue;
        };
        let mut key: Vec<(String, String)> = pics
            .into_iter()
            .map(|(n, at)| {
                (
                    split_banked(&n).map_or(n.clone(), |(b, _)| b.to_owned()),
                    at,
                )
            })
            .collect();
        key.sort();
        out.insert(
            cell.to_owned(),
            (
                (c["slot"].as_str().unwrap_or_default().to_owned(), key),
                bank,
            ),
        );
    }
    out
}

/// The other banks' versions of `cell`, by bank.
fn bank_versions(
    run: &Path,
    banked: &BTreeMap<String, (crate::theme_pose_banks::Key, u8)>,
    cell: &str,
) -> Vec<BankVersion> {
    let Some((key, own)) = banked.get(cell) else {
        return Vec::new();
    };
    let mut out: Vec<BankVersion> = banked
        .iter()
        .filter(|(c, (k, b))| c.as_str() != cell && k == key && b != own)
        .map(|(c, (_, bank))| {
            let r = pose::read(run, c);
            BankVersion {
                cell: c.clone(),
                bank: *bank,
                approved: r.as_ref().is_some_and(|r| r.approved),
                picked: r.map(|r| r.picked).filter(|p| !p.is_empty()),
            }
        })
        .collect();
    out.sort_by(|a, b| a.bank.cmp(&b.bank).then_with(|| a.cell.cmp(&b.cell)));
    out
}

/// An element that waits, with its pictures oldest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Element {
    pub id: String,
    pub why: Why,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved: Option<Approved>,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_back_before: Option<Said>,
}

/// One character's poses that wait, or the elements that do.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// `character` or `elements`.
    pub kind: &'static str,
    /// The character's name; empty for poses whose record names none, and
    /// for the elements.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<u8>,
    /// When its newest waiting picture was made; 0 when none waits.
    pub newest_ms: u64,
    /// When its last verdict in the JUDGED strip was given; 0 for none.
    /// Not a picture's time: after KEEP APPROVED the head's NEWEST showed
    /// the verdict's (GitHub issue 244).
    #[serde(skip_serializing_if = "is_zero")]
    pub last_verdict_ms: u64,
    pub poses: Vec<Pose>,
    pub elements: Vec<Element>,
    /// The character's approved poses, by cell: what the page shows beside
    /// the group for him.
    pub approved: Vec<String>,
    /// What the owner approved by a verdict, newest first: the page's
    /// folded strip at the group's foot.
    pub judged: Vec<Judged>,
    /// Its approved poses' pictures fitted again and waiting, old beside
    /// new ([`refits`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refits: Vec<Refit>,
}

/// A refit round as the list carries it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refit {
    pub id: String,
    pub cell: String,
    /// `CELL REFIT n`.
    pub label: String,
    pub round: u32,
    pub at_ms: u64,
    /// The agent's why.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    pub files: Vec<refits::Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_back: Option<Said>,
}

impl Refit {
    fn of(r: &refits::Round) -> Self {
        Refit {
            id: r.line.id.clone(),
            cell: r.line.cell.clone(),
            label: format!("{} REFIT {}", r.line.cell, r.number),
            round: r.number,
            at_ms: r.line.at_ms,
            words: r.line.words.clone(),
            files: r.line.files.clone(),
            sent_back: r
                .verdict
                .as_ref()
                .filter(|v| v.kind == "sent_back")
                .map(|v| Said {
                    at_ms: v.at_ms,
                    words: v.words.clone(),
                    by: v.by.clone(),
                    taken_off: false,
                    rejected: false,
                }),
        }
    }
}

impl Group {
    /// Whether anything of it waits, sent back or not.
    fn open(&self) -> bool {
        !self.poses.is_empty() || !self.elements.is_empty() || !self.refits.is_empty()
    }

    fn items(&self) -> impl Iterator<Item = &Item> {
        self.poses
            .iter()
            .flat_map(|p| &p.items)
            .chain(self.elements.iter().flat_map(|e| &e.items))
    }

    /// The group's head, as the text and the page say it.
    fn head(&self) -> String {
        match (self.kind, self.name.as_str()) {
            ("elements", _) => "elements".to_owned(),
            (_, "") => "poses of no character".to_owned(),
            (_, n) => match self.bank {
                Some(k) => format!("{n}, bank {k}"),
                None => n.to_owned(),
            },
        }
    }
}

/// What waits for the owner's verdict in one theme.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pending {
    pub run: PathBuf,
    /// The source folder the elements were read from; none when no games
    /// checkout was found.
    pub src: Option<PathBuf>,
    pub groups: Vec<Group>,
    /// An element record that can't be read, by its words.
    pub unread: Vec<String>,
}

/// The pictures of a pose or an element that wait for a verdict: those
/// not sent back.
fn unjudged(items: &[Item]) -> usize {
    items.iter().filter(|i| i.sent_back.is_none()).count()
}

impl Pending {
    /// The poses with a picture that waits for a verdict.
    pub fn poses(&self) -> usize {
        self.groups
            .iter()
            .flat_map(|g| &g.poses)
            .filter(|p| unjudged(&p.items) > 0)
            .count()
    }

    pub fn elements(&self) -> usize {
        self.groups
            .iter()
            .flat_map(|g| &g.elements)
            .filter(|e| unjudged(&e.items) > 0)
            .count()
    }

    pub fn pictures(&self, of_poses: bool) -> usize {
        self.groups
            .iter()
            .map(|g| {
                if of_poses {
                    g.poses.iter().map(|p| unjudged(&p.items)).sum::<usize>()
                } else {
                    g.elements.iter().map(|e| unjudged(&e.items)).sum()
                }
            })
            .sum()
    }

    /// The poses and elements whose every picture shown was sent back:
    /// they wait for the agent, not the owner.
    fn sent_back(&self) -> usize {
        let all = |items: &[Item]| !items.is_empty() && unjudged(items) == 0;
        self.groups
            .iter()
            .map(|g| {
                g.poses.iter().filter(|p| all(&p.items)).count()
                    + g.elements.iter().filter(|e| all(&e.items)).count()
            })
            .sum()
    }

    pub fn judged(&self) -> impl Iterator<Item = &Judged> {
        self.groups.iter().flat_map(|g| &g.judged)
    }

    /// The counts the text's first line and the page's head say.
    pub(crate) fn counts(&self) -> serde_json::Value {
        json!({
            "poses": self.poses(),
            "pose_pictures": self.pictures(true),
            "elements": self.elements(),
            "element_pictures": self.pictures(false),
            "sent_back": self.sent_back(),
            "refits": self.groups.iter().flat_map(|g| &g.refits).filter(|r| r.sent_back.is_none()).count(),
            "approved_not_landed": self.judged().filter(|j| !j.taken_off && !j.kept && j.entered && j.what == "pose" && j.landed != Some(true)).count(),
        })
    }

    /// What the agent acts on: each approval given on the page or in chat
    /// by whether it is entered and landed, and each send-back whose
    /// pictures no newer round has answered yet.
    pub(crate) fn verdicts(&self) -> serde_json::Value {
        let pick = |f: &dyn Fn(&Judged) -> bool| -> Vec<&Judged> {
            self.judged().filter(|j| f(j)).collect()
        };
        let approved = |f: &dyn Fn(&Judged) -> bool| -> Vec<&Judged> {
            self.judged()
                .filter(|j| !j.taken_off && !j.kept && f(j))
                .collect()
        };
        let mut back = Vec::new();
        for g in &self.groups {
            let kinds = g
                .poses
                .iter()
                .map(|p| ("pose", p.cell.as_str(), &p.items))
                .chain(
                    g.elements
                        .iter()
                        .map(|e| ("element", e.id.as_str(), &e.items)),
                );
            for (what, of, items) in kinds {
                let mut by_verdict: BTreeMap<u64, (Said, Vec<&Item>)> = BTreeMap::new();
                for i in items {
                    if let Some(s) = &i.sent_back {
                        by_verdict
                            .entry(s.at_ms)
                            .or_insert_with(|| (s.clone(), Vec::new()))
                            .1
                            .push(i);
                    }
                }
                for (said, items) in by_verdict.into_values() {
                    back.push(json!({
                        "what": what,
                        "of": of,
                        "labels": items.iter().map(|i| &i.label).collect::<Vec<_>>(),
                        "sha256s": items.iter().map(|i| &i.sha256).collect::<Vec<_>>(),
                        "words": said.words,
                        "at_ms": said.at_ms,
                        "by": said.by,
                        "taken_off": said.taken_off,
                        "rejected": said.rejected,
                    }));
                }
            }
        }
        for r in self.groups.iter().flat_map(|g| &g.refits) {
            if let Some(said) = &r.sent_back {
                back.push(json!({
                    "what": "refit",
                    "of": r.cell,
                    "labels": [r.label],
                    "sha256s": r.files.iter().map(|c| &c.new).collect::<Vec<_>>(),
                    "words": said.words,
                    "at_ms": said.at_ms,
                    "by": said.by,
                    "taken_off": false,
                }));
            }
        }
        json!({
            "approved_not_landed": approved(&|j| j.entered && j.what == "pose" && j.landed != Some(true)),
            "approved_landed": approved(&|j| j.entered && j.landed == Some(true)),
            "approved_elements": approved(&|j| j.entered && j.what == "element"),
            "approved_not_entered": approved(&|j| !j.entered),
            "taken_off": pick(&|j| j.taken_off),
            "kept_approved": pick(&|j| j.kept),
            "approved_refits": pick(&|j| j.what == "refit"),
            "sent_back": back,
        })
    }
}

/// The record's cells in the run's `poses` folder, by their files' names.
fn record_cells(run: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_owned))
        .collect();
    out.sort();
    out
}

/// The character a pose's record says it draws: its layers' name, else its
/// record's.
fn character_of(r: &pose::Record) -> String {
    match &r.layers {
        Some(l) if !l.character.is_empty() => l.character.clone(),
        _ => r.character.clone(),
    }
}

/// The verdicts on the pictures of one pose or element: each item's last
/// send-back, hidden once a round made after it waits; each item's
/// approval said and not entered; and the last send-back a newer round
/// answered.
fn mark(
    items: &mut Vec<Item>,
    verdicts: &[&Verdict],
    entered: impl Fn(&str) -> bool,
) -> Option<Said> {
    let last = |sha: &str, kind: &dyn Fn(Kind) -> bool| {
        verdicts
            .iter()
            .rev()
            .find(|v| kind(v.kind) && v.covers(sha))
            .copied()
    };
    for i in items.iter_mut() {
        i.sent_back = last(&i.sha256, &sends_back).map(Said::of);
        // An approval said and not entered, unless it was taken off since.
        i.approved_said = last(&i.sha256, &|k| {
            matches!(k, Kind::Approved | Kind::Unapproved)
        })
        .filter(|v| v.kind == Kind::Approved && !entered(&i.sha256))
        .map(Said::of);
    }
    let newer = |at: u64, items: &[Item]| {
        items
            .iter()
            .any(|j| j.made_ms > at && j.sent_back.is_none())
    };
    let before: Vec<Item> = items.clone();
    items.retain(|i| match &i.sent_back {
        Some(s) => !newer(s.at_ms, &before),
        None => true,
    });
    verdicts
        .iter()
        .rev()
        .find(|v| sends_back(v.kind) && newer(v.at_ms, items))
        .map(|v| Said::of(v))
}

/// A keep of what is approved, as its group's judged strip lists it.
fn kept_judged(
    of: &str,
    what: &'static str,
    t: &pose::TurnedDown,
    round_of: &dyn Fn(&str) -> u32,
    landed: Option<bool>,
) -> Judged {
    let round = round_of(&t.kept);
    Judged {
        of: of.to_owned(),
        what,
        label: format!("{of} R{round}"),
        round,
        sha256: t.kept.clone(),
        at_ms: t.at_ms,
        by: if t.given.is_empty() {
            t.by.clone()
        } else {
            t.given.clone()
        },
        words: t.words.clone(),
        entered: true,
        landed,
        not_written: Vec::new(),
        patch: String::new(),
        taken_off: false,
        kept: true,
        turned_down: t
            .pictures
            .iter()
            .map(|s| theme_verdicts::Picture {
                sha256: s.clone(),
                round: round_of(s),
            })
            .collect(),
        taken_off_before: None,
        unshipped: Vec::new(),
    }
}

/// The approval taken off just before approval verdict `v` of the same
/// pose, when the verdict before it was one: an approval given again in
/// the pose editor, which keeps a verdict line `by` "editor" since GitHub
/// issue 244, still shows the taking off it undid and why.
fn off_before(said: &[&Verdict], v: &Verdict) -> Option<Said> {
    let at = said.iter().position(|x| std::ptr::eq(*x, v))?;
    let prev = said[..at]
        .iter()
        .rev()
        .find(|x| matches!(x.kind, Kind::Approved | Kind::Unapproved))?;
    (prev.kind == Kind::Unapproved).then(|| Said {
        at_ms: prev.at_ms,
        words: prev.words.clone(),
        by: prev.by.clone(),
        taken_off: true,
        rejected: false,
    })
}

/// Element record `r`'s outputs kept under the theme's source
/// (`SRC/elements/unshipped/FILE`) and not in the theme folder beside the
/// source (`THEME/theme/FILE` for `THEME-src`).
fn unshipped_of(src: &Path, r: &element::Record) -> Vec<String> {
    let theme = src
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix("-src"))
        .and_then(|n| Some(src.parent()?.join(n).join("theme")));
    let f = theme.map(|theme| crate::theme_element::Folders {
        theme,
        src: src.to_owned(),
    });
    let Some(f) = f else {
        return Vec::new();
    };
    r.outputs
        .iter()
        .filter(|o| {
            !f.theme.join(&o.file).is_file()
                && crate::theme_element::unshipped_path(&f, &o.file).is_file()
        })
        .map(|o| o.file.clone())
        .collect()
}

/// The agent's notes beside the pictures, in the run folder: one line a
/// note, only ever added to; a picture's last line is its note, and an
/// empty note takes it off (GitHub issue 247).
pub const NOTES_FILE: &str = "notes.jsonl";

/// One line of [`NOTES_FILE`]: the agent's one line on a candidate of a
/// pose (`cell`) or of an element (`element`), its claim and not the
/// owner's word.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Note {
    pub at_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cell: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub element: String,
    pub sha256: String,
    pub round: u32,
    pub note: String,
    pub by: String,
}

/// The run folder's notes file.
pub fn notes_path(run: &Path) -> PathBuf {
    run.join(NOTES_FILE)
}

/// Each picture's note, by the pose or element and the sha256: the last
/// line of each, those taken off left out.
pub fn notes(run: &Path) -> BTreeMap<(String, String), String> {
    let mut out = BTreeMap::new();
    for l in std::fs::read_to_string(notes_path(run))
        .unwrap_or_default()
        .lines()
    {
        let Ok(n) = serde_json::from_str::<Note>(l) else {
            continue;
        };
        let of = if n.cell.is_empty() { n.element } else { n.cell };
        if n.note.trim().is_empty() {
            out.remove(&(of, n.sha256));
        } else {
            out.insert((of, n.sha256), n.note);
        }
    }
    out
}

/// A note's target, `CELL`, `CELL=SHAPREFIX` or `ID=SHAPREFIX`, as one
/// candidate: a pose's as gp theme pose approve resolves it, else an
/// element's in the source (`src`) by its prefix, or its newest.
fn note_target(run: &Path, src: Option<&Path>, t: &str) -> Result<Note, String> {
    let (name, prefix) = t.split_once('=').unwrap_or((t, ""));
    if !pose::candidates(run, name).is_empty() {
        let p = crate::theme_pose_approve::picks(run, &[t.to_owned()])
            .map_err(|e| e.join("; "))?
            .remove(0);
        return Ok(Note {
            at_ms: 0,
            cell: p.cell,
            element: String::new(),
            sha256: p.sha256,
            round: p.round,
            note: String::new(),
            by: String::new(),
        });
    }
    let cands = src
        .map(|s| element::candidates(s, name))
        .unwrap_or_default();
    let prefix = prefix.to_ascii_lowercase();
    let hits: Vec<&element::Candidate> = cands
        .iter()
        .filter(|c| c.sha256.starts_with(&prefix))
        .collect();
    let c = match (hits.as_slice(), prefix.is_empty()) {
        ([], _) if cands.is_empty() => {
            return Err(format!("{name} is no pose or element with a candidate"));
        }
        (_, true) => cands.last(),
        ([one], false) => Some(*one),
        ([], false) => None,
        (_, false) => {
            return Err(format!(
                "{t}: {prefix} names {} candidates; give more of the sha256",
                hits.len()
            ));
        }
    };
    let Some(c) = c else {
        return Err(format!(
            "{name} has no candidate whose sha256 starts with {prefix}"
        ));
    };
    Ok(Note {
        at_ms: 0,
        cell: String::new(),
        element: name.to_owned(),
        sha256: c.sha256.clone(),
        round: c.round,
        note: String::new(),
        by: String::new(),
    })
}

/// The agent's notes, each `(TARGET, NOTE)`, checked and not written:
/// every target names one candidate, and a note is one line.
pub(crate) fn check_notes(
    run: &Path,
    src: Option<&Path>,
    pairs: &[(String, String)],
) -> Result<Vec<Note>, String> {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for (t, words) in pairs {
        if words.contains('\n') {
            problems.push(format!("{t}: a note is one line"));
            continue;
        }
        match note_target(run, src, t) {
            Ok(mut n) => {
                n.at_ms = gp_mcp::asks::now_ms();
                n.note = words.trim().to_owned();
                n.by = "agent".to_owned();
                out.push(n);
            }
            Err(e) => problems.push(e),
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n  "));
    }
    Ok(out)
}

/// Writes notes [`check_notes`] gave.
pub(crate) fn write_notes(run: &Path, out: &[Note]) -> Result<(), String> {
    for n in out {
        gp_evidence::jsonl::append_value(&notes_path(run), n)
            .map_err(|e| format!("writing {}: {e}", notes_path(run).display()))?;
    }
    Ok(())
}

/// The list, from the run folder and, for the elements, the theme's source
/// folder, with the owner's verdicts. Reads only.
pub fn list(run: &Path, src: Option<&Path>) -> Pending {
    list_at(run, src, gp_mcp::asks::now_ms())
}

/// The list as it is at `now` (ms since the epoch): a judged pose landed
/// longer than [`LANDED_SHOWN_MS`] before is no longer listed.
pub(crate) fn list_at(run: &Path, src: Option<&Path>, now: u64) -> Pending {
    // With the rejections the theme's source keeps (GitHub issue 276).
    let verdicts = theme_verdicts::read_with_rejections(run, src);
    let notes = notes(run);
    let note_of = |of: &str, sha: &str| {
        notes
            .get(&(of.to_owned(), sha.to_owned()))
            .cloned()
            .unwrap_or_default()
    };
    let of = |what: &str| -> Vec<&Verdict> { verdicts.iter().filter(|v| v.of() == what).collect() };
    let source = src.map(pose::source_run);
    let shown = |landed: Option<bool>, at: u64| {
        landed != Some(true) || now.saturating_sub(at) < LANDED_SHOWN_MS
    };
    let mut judged: Vec<(String, Judged)> = Vec::new();
    let layers = gp_mcp::layers::read(run);
    let bank_of = |name: &str| {
        layers
            .as_ref()
            .and_then(|l| l.characters.get(name))
            .and_then(|c| c.bank)
    };
    // The poses a character takes his look from: the layers' word.
    let looks: BTreeSet<String> = layers
        .iter()
        .flat_map(|l| l.characters.values())
        .map(|c| c.look.clone())
        .filter(|l| !l.is_empty())
        .collect();

    let banked = banked_cells(run);
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut approved_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut waiting: Vec<Pose> = Vec::new();
    for file_cell in record_cells(run) {
        let Some(r) = pose::read(run, &file_cell) else {
            continue;
        };
        let cell = if r.cell.is_empty() {
            file_cell
        } else {
            r.cell.clone()
        };
        let character = character_of(&r);
        let all = pose::candidates(run, &cell);
        let live: Vec<&pose::Candidate> = all.iter().filter(|c| !c.pruned).collect();
        let said = of(&cell);
        let entered = |sha: &str| r.approved && r.picked == sha;
        // The owner's last approval of it by a verdict, or the last taking
        // off of one. An approval: entered, or still a live candidate to
        // enter; one replaced by another approval is passed over. An
        // approval taken off: while the pose is not approved since; it is
        // entered when the record says so, and landed when the source's
        // record is not approved with that picture.
        let taken_off_now =
            |sha: &str| !r.approved && r.unapproved.as_ref().is_some_and(|u| u.picture == sha);
        if let Some(v) = said
            .iter()
            .rev()
            .find(|v| matches!(v.kind, Kind::Approved | Kind::Unapproved))
            && let Some(p) = v.pictures.first()
            && match v.kind {
                Kind::Unapproved => !r.approved,
                _ => {
                    entered(&p.sha256) || (!r.approved && live.iter().any(|c| c.sha256 == p.sha256))
                }
            }
        {
            let off = v.kind == Kind::Unapproved;
            let landed = source.as_ref().map(|s| {
                let approved_there =
                    pose::read(s, &cell).is_some_and(|x| x.approved && x.picked == p.sha256);
                approved_there != off
            });
            if shown(landed, v.at_ms) {
                judged.push((
                    character.clone(),
                    Judged {
                        of: cell.clone(),
                        what: "pose",
                        label: format!("{cell} R{}", p.round),
                        round: p.round,
                        sha256: p.sha256.clone(),
                        at_ms: v.at_ms,
                        by: v.by.clone(),
                        words: v.words.clone(),
                        entered: if off {
                            taken_off_now(&p.sha256)
                        } else {
                            entered(&p.sha256)
                        },
                        landed,
                        not_written: v.not_written.clone(),
                        patch: v.patch.clone(),
                        taken_off: off,
                        kept: false,
                        turned_down: Vec::new(),
                        taken_off_before: (!off).then(|| off_before(&said, v)).flatten(),
                        unshipped: Vec::new(),
                    },
                ));
            }
        }
        // An approval taken off, then entered again with no verdict line
        // (the pose editor's APPROVE, or gp theme pose approve): the strip
        // says it was approved again and keeps the taking off it undid, its
        // why with it. A ported game theme's W02 and W03 on 2026-12-08 were taken off
        // at 18:41, approved again in the pose editor at 18:42, and listed
        // nowhere, so the owner's why was lost from the page.
        if r.approved
            && let Some(v) = said
                .iter()
                .rev()
                .find(|v| matches!(v.kind, Kind::Approved | Kind::Unapproved))
            && v.kind == Kind::Unapproved
            && r.approved_ms > v.at_ms
        {
            let landed = source
                .as_ref()
                .map(|s| pose::read(s, &cell).is_some_and(|x| x.approved && x.picked == r.picked));
            if shown(landed, r.approved_ms) {
                let round = all
                    .iter()
                    .find(|c| c.sha256 == r.picked)
                    .map_or(0, |c| c.round);
                judged.push((
                    character.clone(),
                    Judged {
                        of: cell.clone(),
                        what: "pose",
                        label: format!("{cell} R{round}"),
                        round,
                        sha256: r.picked.clone(),
                        at_ms: r.approved_ms,
                        by: String::new(),
                        words: String::new(),
                        entered: true,
                        landed,
                        not_written: Vec::new(),
                        patch: String::new(),
                        taken_off: false,
                        kept: false,
                        turned_down: Vec::new(),
                        taken_off_before: Some(Said {
                            at_ms: v.at_ms,
                            words: v.words.clone(),
                            by: v.by.clone(),
                            taken_off: true,
                            rejected: false,
                        }),
                        unshipped: Vec::new(),
                    },
                ));
            }
        }
        // The owner kept what is approved over rounds made since, while
        // that approval stands, for a day.
        if r.approved {
            let round_of = |sha: &str| all.iter().find(|c| c.sha256 == sha).map_or(0, |c| c.round);
            for t in r
                .turned_down
                .iter()
                .filter(|t| t.kept == r.picked && now.saturating_sub(t.at_ms) < LANDED_SHOWN_MS)
            {
                let landed = source.as_ref().map(|s| {
                    pose::read(s, &cell).is_some_and(|x| {
                        x.turned_down
                            .iter()
                            .any(|y| y.at_ms == t.at_ms && y.pictures == t.pictures)
                    })
                });
                judged.push((
                    character.clone(),
                    kept_judged(&cell, "pose", t, &round_of, landed),
                ));
            }
        }
        let item = |c: &pose::Candidate| Item {
            label: format!("{cell} R{}", c.round),
            round: c.round,
            sha256: c.sha256.clone(),
            made_ms: c.made_ms,
            outline: c.outline,
            there: pose::picture(run, &cell, &c.sha256).is_file(),
            sent_back: None,
            approved_said: None,
            not_built: String::new(),
            not_built_old: false,
            note: note_of(&cell, &c.sha256),
            folded_under: None,
            fit: Vec::new(),
        };
        let (why, mut items, approved) = if r.approved {
            approved_of
                .entry(character.clone())
                .or_default()
                .push(cell.clone());
            // When it was approved; a pose approved before that was kept
            // has nothing newer.
            let at = match r.approved_ms {
                0 => r.approved_recipe.as_ref().map_or(0, |a| a.approved_ms),
                n => n,
            };
            if at == 0 {
                continue;
            }
            // The rounds the owner turned down, keeping what is approved,
            // wait no more.
            let newer: Vec<Item> = live
                .iter()
                .filter(|c| c.made_ms > at && c.sha256 != r.picked)
                .filter(|c| !pose::is_turned_down(&r.turned_down, &c.sha256))
                .map(|c| item(c))
                .collect();
            let picked = (!r.picked.is_empty()).then(|| r.picked.clone());
            let round = all.iter().find(|c| c.sha256 == r.picked).map(|c| c.round);
            (
                Why::Remade,
                newer,
                Some(Approved {
                    sha256: picked,
                    round,
                    at_ms: at,
                    fit: Vec::new(),
                }),
            )
        } else if let Some(u) = &r.unapproved {
            // Its approval taken off: the picture that was approved, and
            // the rounds made after that approval. The rounds the
            // approval passed over stay passed over.
            let items = live
                .iter()
                .filter(|c| {
                    c.sha256 == u.picture || (u.approved_ms > 0 && c.made_ms > u.approved_ms)
                })
                .map(|c| item(c))
                .collect();
            (Why::TakenOff, items, None)
        } else {
            let why = if looks.contains(&cell) {
                Why::Look
            } else {
                Why::Open
            };
            (why, live.iter().map(|c| item(c)).collect(), None)
        };
        let mut sent_back_before = mark(&mut items, &said, entered);
        // A picture whose approval the record says was taken off is sent
        // back with the record's why when no verdict line says it (a
        // record carried from elsewhere), and goes once a round made after
        // that waits, as a send-back does.
        if let Some(u) = r.unapproved.as_ref().filter(|_| !r.approved)
            && !said
                .iter()
                .any(|v| v.kind == Kind::Unapproved && v.covers(&u.picture))
        {
            let back = Said {
                at_ms: u.at_ms,
                words: u.why.clone(),
                by: if u.given.is_empty() {
                    u.by.clone()
                } else {
                    u.given.clone()
                },
                taken_off: true,
                rejected: false,
            };
            let answered = items
                .iter()
                .any(|j| j.made_ms > u.at_ms && j.sent_back.is_none() && j.sha256 != u.picture);
            if answered {
                items.retain(|i| i.sha256 != u.picture);
                if sent_back_before.is_none() {
                    sent_back_before = Some(back);
                }
            } else {
                for i in items.iter_mut().filter(|i| i.sha256 == u.picture) {
                    i.sent_back = Some(back.clone());
                }
            }
        }
        if items.is_empty() {
            continue;
        }
        waiting.push(Pose {
            banks: bank_versions(run, &banked, &cell),
            bank: bank_of(&character),
            cell,
            why,
            character,
            approved,
            items,
            sent_back_before,
            rounds: Vec::new(),
        });
    }
    for p in waiting {
        let g = groups.entry(p.character.clone()).or_insert_with(|| Group {
            kind: "character",
            name: p.character.clone(),
            bank: bank_of(&p.character),
            newest_ms: 0,
            last_verdict_ms: 0,
            poses: Vec::new(),
            elements: Vec::new(),
            approved: Vec::new(),
            judged: Vec::new(),
            refits: Vec::new(),
        });
        g.poses.push(p);
    }
    for (who, j) in judged {
        let g = groups.entry(who.clone()).or_insert_with(|| Group {
            kind: "character",
            bank: bank_of(&who),
            name: who,
            newest_ms: 0,
            last_verdict_ms: 0,
            poses: Vec::new(),
            elements: Vec::new(),
            approved: Vec::new(),
            judged: Vec::new(),
            refits: Vec::new(),
        });
        g.judged.push(j);
    }
    // The refit rounds that wait, under their pose's character, and those
    // approved in the last day in its judged strip.
    for r in refits::rounds(run) {
        let who = pose::read(run, &r.line.cell)
            .map(|x| character_of(&x))
            .unwrap_or_default();
        let g = groups.entry(who.clone()).or_insert_with(|| Group {
            kind: "character",
            bank: bank_of(&who),
            name: who,
            newest_ms: 0,
            last_verdict_ms: 0,
            poses: Vec::new(),
            elements: Vec::new(),
            approved: Vec::new(),
            judged: Vec::new(),
            refits: Vec::new(),
        });
        match &r.verdict {
            Some(v) if v.kind == "approved" && now.saturating_sub(v.at_ms) < LANDED_SHOWN_MS => {
                g.judged.push(Judged {
                    of: r.line.cell.clone(),
                    what: "refit",
                    label: format!("{} REFIT {}", r.line.cell, r.number),
                    round: r.number,
                    sha256: r
                        .line
                        .files
                        .first()
                        .map(|c| c.new.clone())
                        .unwrap_or_default(),
                    at_ms: v.at_ms,
                    by: v.by.clone(),
                    words: v.words.clone(),
                    entered: true,
                    landed: None,
                    not_written: Vec::new(),
                    patch: String::new(),
                    taken_off: false,
                    kept: false,
                    turned_down: Vec::new(),
                    taken_off_before: None,
                    unshipped: Vec::new(),
                });
            }
            _ => {}
        }
    }
    for r in refits::waiting(run) {
        let who = pose::read(run, &r.line.cell)
            .map(|x| character_of(&x))
            .unwrap_or_default();
        if let Some(g) = groups.get_mut(&who) {
            g.refits.push(Refit::of(&r));
        }
    }
    for g in groups.values_mut() {
        g.approved = approved_of.remove(&g.name).unwrap_or_default();
        g.approved.sort();
    }

    // The elements, each a prompt's record with candidates.
    let mut unread = Vec::new();
    let mut elements = Vec::new();
    let mut elements_judged = Vec::new();
    if let Some(src) = src.filter(|s| element::dir(s).is_dir()) {
        let (records, bad) = element::read_all(src);
        unread = bad;
        for r in records {
            let element::Source::Prompt(p) = &r.source else {
                continue;
            };
            let cands = element::candidates(src, &r.id);
            let said = of(&r.id);
            let entered = |sha: &str| r.approved.is_some() && p.result == sha;
            if let Some(v) = said.iter().rev().find(|v| v.kind == Kind::Approved)
                && let Some(x) = v.pictures.first()
                && (entered(&x.sha256)
                    || (r.approved.is_none() && cands.iter().any(|c| c.sha256 == x.sha256)))
                && now.saturating_sub(v.at_ms) < LANDED_SHOWN_MS
            {
                elements_judged.push(Judged {
                    of: r.id.clone(),
                    what: "element",
                    label: format!("{} R{}", r.id, x.round),
                    round: x.round,
                    sha256: x.sha256.clone(),
                    at_ms: v.at_ms,
                    by: v.by.clone(),
                    words: v.words.clone(),
                    entered: entered(&x.sha256),
                    landed: None,
                    not_written: Vec::new(),
                    patch: String::new(),
                    taken_off: false,
                    kept: false,
                    turned_down: Vec::new(),
                    taken_off_before: None,
                    unshipped: if entered(&x.sha256) {
                        unshipped_of(src, &r)
                    } else {
                        Vec::new()
                    },
                });
            }
            if r.approved.is_some() {
                let round_of = |sha: &str| {
                    cands
                        .iter()
                        .find(|c| c.sha256 == sha)
                        .map_or(0, |c| c.round)
                };
                for t in r
                    .turned_down
                    .iter()
                    .filter(|t| t.kept == p.result && now.saturating_sub(t.at_ms) < LANDED_SHOWN_MS)
                {
                    elements_judged.push(kept_judged(&r.id, "element", t, &round_of, None));
                }
            }
            let item = |c: &element::Candidate| Item {
                label: format!("{} R{}", r.id, c.round),
                round: c.round,
                sha256: c.sha256.clone(),
                made_ms: c.made_ms,
                outline: None,
                there: element::kept_path(src, &c.sha256).is_file(),
                sent_back: None,
                approved_said: None,
                not_built: c.not_built.clone(),
                not_built_old: !c.not_built.is_empty() && !element::not_built_holds(src, &r, c),
                note: note_of(&r.id, &c.sha256),
                folded_under: None,
                fit: Vec::new(),
            };
            let (why, mut items, approved) = match &r.approved {
                None => (Why::Open, cands.iter().map(item).collect::<Vec<_>>(), None),
                Some(a) => {
                    let sha = (p.result.len() == 64
                        && p.result.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| p.result.clone());
                    let newer = cands
                        .iter()
                        .filter(|c| a.at_ms > 0 && c.made_ms > a.at_ms)
                        .filter(|c| Some(&c.sha256) != sha.as_ref())
                        .filter(|c| !pose::is_turned_down(&r.turned_down, &c.sha256))
                        .map(item)
                        .collect();
                    let round = cands
                        .iter()
                        .find(|c| Some(&c.sha256) == sha.as_ref())
                        .map(|c| c.round);
                    (
                        Why::Remade,
                        newer,
                        Some(Approved {
                            sha256: sha,
                            round,
                            at_ms: a.at_ms,
                            fit: Vec::new(),
                        }),
                    )
                }
            };
            let sent_back_before = mark(&mut items, &said, entered);
            if !items.is_empty() {
                elements.push(Element {
                    id: r.id.clone(),
                    why,
                    approved,
                    items,
                    sent_back_before,
                });
            }
        }
    }

    let mut out: Vec<Group> = groups
        .into_values()
        .filter(|g| !g.poses.is_empty() || !g.judged.is_empty() || !g.refits.is_empty())
        .collect();
    if !elements.is_empty() || !elements_judged.is_empty() {
        out.push(Group {
            kind: "elements",
            name: String::new(),
            bank: None,
            newest_ms: 0,
            last_verdict_ms: 0,
            poses: Vec::new(),
            elements,
            approved: Vec::new(),
            judged: elements_judged,
            refits: Vec::new(),
        });
    }
    for g in &mut out {
        for p in &mut g.poses {
            p.items.sort_by_key(|i| i.round);
            fold(&mut p.items);
        }
        for e in &mut g.elements {
            e.items.sort_by_key(|i| i.round);
            fold(&mut e.items);
        }
        g.poses.sort_by(|a, b| a.cell.cmp(&b.cell));
        g.elements.sort_by(|a, b| a.id.cmp(&b.id));
        g.judged
            .sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then_with(|| a.of.cmp(&b.of)));
        g.newest_ms = g
            .items()
            .map(|i| i.made_ms)
            .chain(g.refits.iter().map(|r| r.at_ms))
            .max()
            .unwrap_or(0);
        g.last_verdict_ms = g.judged.iter().map(|j| j.at_ms).max().unwrap_or(0);
    }
    // The groups with something waiting first, then those only judged; the
    // newest first; groups made at the same time by their names.
    out.sort_by(|a, b| {
        b.open()
            .cmp(&a.open())
            .then_with(|| {
                (b.newest_ms.max(b.last_verdict_ms)).cmp(&a.newest_ms.max(a.last_verdict_ms))
            })
            .then_with(|| a.kind.cmp(b.kind))
            .then_with(|| a.name.cmp(&b.name))
    });
    Pending {
        run: run.to_owned(),
        src: src.map(Path::to_owned),
        groups: out,
        unread,
    }
}

/// `ms` since the epoch as UTC to the minute (2026-12-08 19:24 UTC); 0 is
/// a time no one kept.
pub(crate) fn when(ms: u64) -> String {
    if ms == 0 {
        return "at a time not kept".to_owned();
    }
    let secs = ms / 1000;
    let day = secs % 86_400;
    format!(
        "{} {:02}:{:02} UTC",
        gp_cli_kit::dates::date_of_days((secs / 86_400) as i64),
        day / 3600,
        day / 60 % 60,
    )
}

/// The list in words: a line of counts, then each group, newest first,
/// with each pose or element and each of its pictures.
pub(crate) fn text(p: &Pending, game: &str, theme: &str) -> String {
    let (poses, elements) = (p.poses(), p.elements());
    if p.groups.is_empty() {
        let mut t = format!("nothing of {theme} ({game}) waits for the owner's verdict\n");
        if p.src.is_none() {
            t.push_str("no games checkout was found, so no element was read\n");
        }
        return t;
    }
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let (pp, ep) = (p.pictures(true), p.pictures(false));
    let mut t = format!(
        "{theme} ({game}): {poses} pose{} ({pp} picture{}) and {elements} element{} ({ep} picture{}) wait for the owner's verdict, in {} group{}, the newest first. The page: screen.html?page=pending&look={theme}\n",
        s(poses),
        s(pp),
        s(elements),
        s(ep),
        p.groups.len(),
        s(p.groups.len()),
    );
    let line = |t: &mut String, i: &Item, pad: &str| {
        t.push_str(&format!(
            "{pad}    {}  made {}{}  {}{}\n",
            i.label,
            when(i.made_ms),
            i.outline
                .map(|o| format!("  outline {o:.2}"))
                .unwrap_or_default(),
            i.sha256,
            if i.there {
                ""
            } else {
                "  (its picture is not here)"
            },
        ));
        if let Some(b) = &i.sent_back {
            t.push_str(&format!(
                "{pad}      {} {}{}\n",
                if b.taken_off {
                    "approval taken off"
                } else if b.rejected {
                    "rejected"
                } else {
                    "sent back"
                },
                said(b),
                quoted(&b.words)
            ));
        }
        if let Some(a) = &i.approved_said {
            t.push_str(&format!(
                "{pad}      approved {}{}, not entered yet\n",
                said(a),
                quoted(&a.words)
            ));
        }
        for f in &i.fit {
            t.push_str(&format!(
                "{pad}      fitted as {} ({}){}: {}\n",
                f.name,
                f.file,
                if f.changed { ", changed since" } else { "" },
                if f.faults.is_empty() {
                    "no fault".to_owned()
                } else {
                    f.faults.join("; ")
                }
            ));
        }
        if !i.note.is_empty() {
            t.push_str(&format!("{pad}      the agent's note: \"{}\"\n", i.note));
        }
        if i.not_built_old {
            t.push_str(&format!(
                "{pad}      said it couldn't be built when its record's steps were others ({}); they have changed since, so that may no longer hold: `gp theme element candidates {game} {theme} {} --rebuild --write` builds it again, and an approval builds it from the steps as they are\n",
                i.not_built,
                i.label.split(' ').next().unwrap_or_default()
            ));
        } else if !i.not_built.is_empty() {
            t.push_str(&format!(
                "{pad}      can't be built: {}; it can't be approved as it is\n",
                i.not_built
            ));
        }
    };
    // The newest round, then the earlier ones folded under it.
    let rounds = |t: &mut String, items: &[Item]| {
        for i in items.iter().filter(|i| i.folded_under.is_none()) {
            line(t, i, "");
        }
        let earlier: Vec<&Item> = items
            .iter()
            .filter(|i| i.folded_under.is_some())
            .rev()
            .collect();
        if let Some(n) = earlier.first().and_then(|i| i.folded_under) {
            t.push_str(&format!(
                "      {} earlier round{}, folded under R{n}:\n",
                earlier.len(),
                if earlier.len() == 1 { "" } else { "s" }
            ));
            for i in earlier {
                line(t, i, "    ");
            }
        }
    };
    let before = |b: &Option<Said>| match b {
        Some(b) => format!(
            " (made again since {} {}{})",
            if b.taken_off {
                "its approval was taken off"
            } else if b.rejected {
                "it was rejected"
            } else {
                "it was sent back"
            },
            said(b),
            quoted(&b.words)
        ),
        None => String::new(),
    };
    let approved = |a: &Option<Approved>| match a {
        Some(Approved {
            round: Some(r),
            at_ms,
            ..
        }) => format!(" (approved R{r}, {})", when(*at_ms)),
        Some(Approved { at_ms, .. }) => format!(" (approved {})", when(*at_ms)),
        None => String::new(),
    };
    for g in &p.groups {
        if g.newest_ms > 0 {
            t.push_str(&format!("\n{}, newest {}\n", g.head(), when(g.newest_ms)));
        } else {
            t.push_str(&format!(
                "\n{}, nothing waits; last verdict {}\n",
                g.head(),
                when(g.last_verdict_ms)
            ));
        }
        for x in &g.poses {
            t.push_str(&format!(
                "  {}: {}{}{}\n",
                x.cell,
                x.why.words(),
                approved(&x.approved),
                before(&x.sent_back_before)
            ));
            if !x.banks.is_empty() {
                let b: Vec<String> = x
                    .banks
                    .iter()
                    .map(|b| {
                        format!(
                            "{} (bank {}{})",
                            b.cell,
                            b.bank,
                            if b.approved { ", approved" } else { "" }
                        )
                    })
                    .collect();
                t.push_str(&format!("    in the other banks: {}\n", b.join(", ")));
            }
            for f in x.approved.iter().flat_map(|a| &a.fit) {
                t.push_str(&format!(
                    "    its approved picture fitted as {} ({}){}: {}\n",
                    f.name,
                    f.file,
                    if f.changed { ", changed since" } else { "" },
                    if f.faults.is_empty() {
                        "no fault".to_owned()
                    } else {
                        f.faults.join("; ")
                    }
                ));
            }
            rounds(&mut t, &x.items);
        }
        for x in &g.elements {
            t.push_str(&format!(
                "  {}: {}{}{}\n",
                x.id,
                x.why.words(),
                approved(&x.approved),
                before(&x.sent_back_before)
            ));
            rounds(&mut t, &x.items);
        }
        for r in &g.refits {
            t.push_str(&format!(
                "  {}: its approved picture fitted again, old beside new, {}{}\n",
                r.label,
                when(r.at_ms),
                if r.words.is_empty() {
                    String::new()
                } else {
                    format!(" (the agent: \"{}\")", r.words)
                }
            ));
            for c in &r.files {
                t.push_str(&format!(
                    "    {}  old {}  new {}\n",
                    c.file,
                    pose::sha12(&c.old),
                    pose::sha12(&c.new)
                ));
            }
            if let Some(b) = &r.sent_back {
                t.push_str(&format!(
                    "      sent back {}{}\n",
                    said(b),
                    quoted(&b.words)
                ));
            }
        }
        if !g.judged.is_empty() {
            t.push_str("  judged:\n");
            for j in &g.judged {
                t.push_str(&format!("    {}\n", judged_line(j)));
            }
        }
    }
    if p.src.is_none() {
        t.push_str("\nno games checkout was found, so no element was read\n");
    }
    for u in &p.unread {
        t.push_str(&format!("an element record that can't be read: {u}\n"));
    }
    t
}

/// Where and when a verdict was given: `on the page 2026-12-08 19:24 UTC`;
/// just when, for a place nobody said.
fn said(s: &Said) -> String {
    let at = when(s.at_ms);
    match s.by.as_str() {
        "page" => format!("on the page {at}"),
        "chat" => format!("in chat {at}"),
        "editor" => format!("in the editor {at}"),
        "" => at,
        by => format!("by {by} {at}"),
    }
}

/// The owner's words in quotes after a colon, or nothing.
fn quoted(w: &str) -> String {
    if w.is_empty() {
        String::new()
    } else {
        format!(": \"{w}\"")
    }
}

/// A judged pose or element in one line: its label, where and when it was
/// approved, whether it is entered and landed, and what the fit left.
fn judged_line(j: &Judged) -> String {
    let when = said(&Said {
        at_ms: j.at_ms,
        words: String::new(),
        by: j.by.clone(),
        taken_off: false,
        rejected: false,
    });
    if j.kept {
        let down = j
            .turned_down
            .iter()
            .map(|p| format!("R{} ({})", p.round, pose::sha12(&p.sha256)))
            .collect::<Vec<_>>()
            .join(", ");
        let state = match (j.what, j.landed) {
            ("element", _) => "written into the games checkout's record",
            (_, Some(true)) => "the games checkout's source has it too",
            (_, Some(false)) => {
                "in the home alone (the source's record is not approved with that picture)"
            }
            (_, None) => "in the home (no games checkout was found to say about its source)",
        };
        return format!(
            "{} kept approved {when}{}; turned down {down}; {state}  {}",
            j.label,
            quoted(&j.words),
            j.sha256
        );
    }
    if j.what == "refit" {
        return format!(
            "{} approved {when}{}, its new pictures written into the theme here; the games checkout's copy is the agent's to land  {}",
            j.label,
            quoted(&j.words),
            j.sha256
        );
    }
    if j.taken_off {
        let state = match (j.entered, j.landed) {
            (false, _) => "its record is not changed yet",
            (true, Some(true)) => "taken off in the games checkout's source too",
            (true, Some(false)) => {
                "taken off in the home, the games checkout's source still has it approved"
            }
            (true, None) => {
                "taken off in the home (no games checkout was found to say about its source)"
            }
        };
        return format!(
            "{} approval taken off {when}{}, {state}  {}",
            j.label,
            quoted(&j.words),
            j.sha256
        );
    }
    let state = match (j.entered, j.landed, j.what) {
        (false, _, _) => "not entered yet".to_owned(),
        (true, _, "element") if !j.unshipped.is_empty() => format!(
            "its record written into the games checkout's source; {} kept under the source's elements/unshipped, not in the theme, since nothing draws or reads {}",
            j.unshipped.join(", "),
            if j.unshipped.len() == 1 { "it" } else { "them" }
        ),
        (true, _, "element") => "written into the games checkout's theme".to_owned(),
        (true, Some(true), _) => "entered and landed in the games checkout".to_owned(),
        (true, Some(false), _) => "entered, not landed in the games checkout yet".to_owned(),
        (true, None, _) => {
            "entered (no games checkout was found to say if it is landed)".to_owned()
        }
    };
    // When it was approved again is said first, then the taking off it
    // undid (GitHub issue 244: "...; 18:42" did not say what 18:42 was).
    let again = j.taken_off_before.as_ref().map_or(String::new(), |off| {
        format!(
            " (its approval was taken off before, {}{})",
            said(off),
            quoted(&off.words)
        )
    });
    let mut t = format!(
        "{} approved{} {when}{}{again}, {state}  {}",
        j.label,
        if j.taken_off_before.is_some() {
            " again"
        } else {
            ""
        },
        quoted(&j.words),
        j.sha256
    );
    if !j.patch.is_empty() && j.entered && j.landed != Some(true) {
        t.push_str(&format!(
            "\n      its card's patch for the games repo: {}",
            j.patch
        ));
    }
    for n in &j.not_written {
        t.push_str(&format!(
            "\n      the fit left {}: {}",
            n["picture"].as_str().unwrap_or("a picture"),
            n["why"].as_str().unwrap_or("no reason given")
        ));
    }
    t
}

/// `--verdicts`: what the agent acts on, from the owner's verdicts.
pub(crate) fn verdicts_text(p: &Pending, game: &str, theme: &str) -> String {
    let v = p.verdicts();
    let judged: Vec<&Judged> = p.judged().collect();
    let mut t = format!(
        "the owner's verdicts on {theme} ({game}), from {}\n",
        theme_verdicts::path(&p.run).display()
    );
    let mut section = |head: &str, f: &dyn Fn(&Judged) -> bool, then: &str| {
        let hits: Vec<&&Judged> = judged.iter().filter(|j| f(j)).collect();
        if hits.is_empty() {
            return;
        }
        t.push_str(&format!("\n{head} ({}):\n", hits.len()));
        for j in hits {
            t.push_str(&format!("  {}\n", judged_line(j)));
        }
        if !then.is_empty() {
            t.push_str(&format!("  {then}\n"));
        }
    };
    section(
        "refits approved, written into the theme in the home",
        &|j| j.what == "refit",
        "Land them: copy each file the round names from the home's theme into the games checkout's theme, then commit.",
    );
    section(
        "approved, not landed yet",
        &|j| !j.taken_off && !j.kept && j.entered && j.what == "pose" && j.landed != Some(true),
        &format!(
            "Land and commit them in the games checkout: git apply --index the newest card patch listed (a card holds the theme's earlier cards not run yet; the loop's runner lands a card it holds by itself), then commit; with no patch and the record not there, the run is not linked to the theme's source: gp theme pose move {game} {theme} --write copies it there, and a commit lands it. The message names whose word it was and where it was given (on the pending page)."
        ),
    );
    section(
        "approved in chat, not entered yet",
        &|j| !j.taken_off && !j.kept && !j.entered,
        &format!("Enter: gp theme pose approve {game} {theme} CELL=SHA --land --commit MESSAGE."),
    );
    section(
        "elements approved, written into the games checkout",
        &|j| !j.taken_off && !j.kept && j.entered && j.what == "element",
        "Commit them in the games checkout.",
    );
    section(
        "approved and landed",
        &|j| !j.taken_off && !j.kept && j.entered && j.landed == Some(true),
        "Landed says the games checkout's source has the record. An approval of a theme staged as shipped writes it and the fitted pictures there with no commit: git status in the checkout says whether one is owed.",
    );
    section(
        "approval taken off, not landed yet",
        &|j| j.taken_off && j.landed != Some(true),
        &format!(
            "Land it: gp theme pose unapprove {game} {theme} CELL --why WORDS --land --commit MESSAGE carries the record into the games checkout's source. The theme's pictures are not changed by it: its output names the art.txt lines that still draw the picture."
        ),
    );
    section(
        "approval taken off and landed",
        &|j| j.taken_off && j.landed == Some(true),
        "",
    );
    section(
        "kept approved, the rounds made since turned down",
        &|j| j.kept,
        "Nothing waits on the agent for them but a commit: the records named by gp theme pending say or the page (THEME-src/elements/ID.toml, THEME-src/pose-run/poses/CELL.toml) are written in the games checkout. A pose written in the home alone lands once gp theme pose move copies the run into the source.",
    );
    let back = v["sent_back"].as_array().cloned().unwrap_or_default();
    if !back.is_empty() {
        t.push_str(&format!(
            "\nsent back, no newer round yet ({}):\n",
            back.len()
        ));
        for b in &back {
            let labels: Vec<&str> = b["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str())
                .collect();
            t.push_str(&format!(
                "  {} {} {}: \"{}\"\n",
                labels.join(", "),
                if b["taken_off"] == true {
                    "approval taken off"
                } else {
                    "sent back"
                },
                said(&Said {
                    at_ms: b["at_ms"].as_u64().unwrap_or(0),
                    words: String::new(),
                    by: b["by"].as_str().unwrap_or_default().to_owned(),
                    taken_off: false,
                    rejected: false,
                }),
                b["words"].as_str().unwrap_or_default()
            ));
        }
        t.push_str("  A remake is the agent's: its words go to the model as it reads them (the character-poses skill), and its new round comes to the page by itself.\n");
    }
    if judged.is_empty() && back.is_empty() {
        t.push_str("no verdict waits for the agent\n");
    }
    t
}

/// The list as JSON: the counts and the groups.
pub fn to_json(p: &Pending, game: &str, theme: &str) -> serde_json::Value {
    let mut v = serde_json::to_value(p).unwrap_or_default();
    v["game"] = json!(game);
    v["theme"] = json!(theme);
    v["counts"] = p.counts();
    v["verdicts"] = p.verdicts();
    v
}

/// `gp theme pending GAME THEME`.
pub(crate) fn run(
    paths: &gp_evidence::Paths,
    game: &str,
    theme: &str,
    run: Option<&PathBuf>,
    src: Option<&PathBuf>,
    verdicts: bool,
    prompts: bool,
) -> Result<Outcome> {
    let run = run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        anyhow::bail!("{} is not there: no run of that theme", run.display());
    }
    let src = crate::theme_pose::src_of(game, theme, src);
    let mut p = list(&run, src.as_deref());
    if let Some(into) = crate::theme_pose_editor::approve_target(paths, game, theme).0 {
        with_fits(&mut p, &crate::theme_pose_editor::art_dir(&into));
    }
    let t = if prompts {
        with_rounds(&mut p);
        prompts_text(&p, game, theme)
    } else if verdicts {
        verdicts_text(&p, game, theme)
    } else {
        text(&p, game, theme)
    };
    Ok(Outcome::ok(to_json(&p, game, theme), t))
}

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use super::*;
    use gp_theme::pix::Rgba;

    /// A candidate of `cell` made at `ms`, its picture a flat square.
    pub fn made(run: &Path, cell: &str, ms: u64) -> String {
        let d = run.join("made");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join(format!("{cell}-{ms}.png"));
        let mut img = Rgba::new(8, 8);
        img.pixels.fill([(ms % 251) as u8, 40, 90, 255]);
        std::fs::write(&f, img.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.9),
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let sha = pose::add_candidate(run, cell, &f, &made).unwrap().sha256;
        set_made_ms(
            &run.join("poses").join(format!("{cell}.candidates.jsonl")),
            &sha,
            ms,
        );
        sha
    }

    /// Sets the `made_ms` of the line of `sha` in a candidates file.
    pub(crate) fn set_made_ms(file: &Path, sha: &str, ms: u64) {
        let text = std::fs::read_to_string(file).unwrap();
        let lines: Vec<String> = text
            .lines()
            .map(|l| {
                let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
                if v["sha256"] == sha {
                    v["made_ms"] = json!(ms);
                }
                v.to_string()
            })
            .collect();
        std::fs::write(file, lines.join("\n") + "\n").unwrap();
    }

    pub fn record(run: &Path, cell: &str, who: &str, approved: Option<(&str, u64)>) {
        pose::write(
            run,
            &pose::Record {
                cell: cell.to_owned(),
                picked: approved.map(|a| a.0.to_owned()).unwrap_or_default(),
                approved: approved.is_some(),
                approved_ms: approved.map_or(0, |a| a.1),
                layers: Some(gp_mcp::layers::PoseLayers {
                    character: who.to_owned(),
                    ..Default::default()
                }),
                ..pose::Record::default()
            },
        )
        .unwrap();
    }

    /// A made-up run: a guest with an open pose and an approved one made
    /// again since, a host whose look pose is kept and not approved, an
    /// approved pose with nothing newer, a pose whose only candidate was
    /// pruned, and a source with two prompt elements, one never approved
    /// and one approved and made again, and one approved with nothing
    /// newer.
    pub fn made_up(d: &Path) -> (PathBuf, PathBuf) {
        let run = pose::run_dir(d, "agame", "alook");
        std::fs::create_dir_all(run.join("prompts/characters")).unwrap();
        std::fs::write(run.join("prompts/theme.toml"), "global = \"\"\n").unwrap();
        std::fs::write(
            run.join("prompts/characters/guest.toml"),
            "name = \"guest\"\nbank = 2\n",
        )
        .unwrap();
        std::fs::write(
            run.join("prompts/characters/host.toml"),
            "name = \"host\"\nlook = \"H01\"\n",
        )
        .unwrap();
        // The guest: Y01 open with two rounds; Y02 approved at 2000 and
        // made again at 3000; Y03 approved with nothing newer; Y04's one
        // candidate pruned.
        record(&run, "Y01", "guest", None);
        made(&run, "Y01", 1500);
        made(&run, "Y01", 2500);
        let y02 = made(&run, "Y02", 1000);
        record(&run, "Y02", "guest", Some((&y02, 2000)));
        made(&run, "Y02", 3000);
        let y03 = made(&run, "Y03", 1000);
        record(&run, "Y03", "guest", Some((&y03, 2000)));
        record(&run, "Y04", "guest", None);
        let y04 = made(&run, "Y04", 1200);
        let f = run.join("poses/Y04.candidates.jsonl");
        let t = std::fs::read_to_string(&f).unwrap().replace(
            &format!("\"sha256\":\"{y04}\""),
            &format!("\"sha256\":\"{y04}\",\"pruned\":true"),
        );
        std::fs::write(&f, t).unwrap();
        // The host: his look pose H01, one round at 4000.
        record(&run, "H01", "host", None);
        made(&run, "H01", 4000);

        let src = d.join("games/agame/themes/alook-src");
        let el = element::dir(&src);
        std::fs::create_dir_all(element::kept(&src)).unwrap();
        let rec = |id: &str, approved: &str| {
            std::fs::write(
                el.join(format!("{id}.toml")),
                format!(
                    "format = \"gp-element 1\"\nid = \"{id}\"\n\n[source]\nkind = \"prompt\"\nmodel = \"gpt_image_2\"\nratio = \"1:1\"\nquality = \"high\"\nprompt = \"A keg.\"\ncall = \"unknown\"\nresult = \"{}\"\n{approved}",
                    "a".repeat(64)
                ),
            )
            .unwrap();
        };
        let line = |id: &str, round: u32, sha: &str, ms: u64| {
            gp_evidence::jsonl::append_value(
                &element::candidates_path(&src, id),
                &json!({"sha256": sha, "round": round, "model": "gpt_image_2", "credits": 5,
                    "prompt": "A keg.", "made_ms": ms, "call": "k", "task": "t", "gp": "0"}),
            )
            .unwrap();
        };
        rec("sign", "");
        line("sign", 1, &"1".repeat(64), 500);
        rec("keg", "\n[approved]\nat_ms = 2000\n");
        line("keg", 1, &"a".repeat(64), 1000);
        line("keg", 2, &"2".repeat(64), 5000);
        rec("crate", "\n[approved]\nat_ms = 2000\n");
        line("crate", 1, &"a".repeat(64), 1000);
        std::fs::write(element::kept_path(&src, &"2".repeat(64)), b"png").unwrap();
        (run, src)
    }

    fn walk(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut todo = vec![d.to_owned()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push((p.clone(), std::fs::read(&p).unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    /// Each kind of item is listed with its label, sha256, time, character
    /// and bank; the groups are a character each and the elements, the
    /// newest first; an approved pose or element with nothing newer, and a
    /// pose whose candidates were pruned, are left out; nothing is written.
    #[test]
    fn the_list_has_each_kind_of_item_grouped_newest_first() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let before = (walk(&run), walk(&src));
        let p = list(&run, Some(&src));
        assert_eq!((walk(&run), walk(&src)), before, "the list only reads");

        let heads: Vec<(&str, &str, u64)> = p
            .groups
            .iter()
            .map(|g| (g.kind, g.name.as_str(), g.newest_ms))
            .collect();
        assert_eq!(
            heads,
            [
                ("elements", "", 5000),
                ("character", "host", 4000),
                ("character", "guest", 3000),
            ]
        );
        let guest = &p.groups[2];
        assert_eq!(guest.bank, Some(2));
        assert_eq!(guest.approved, ["Y02", "Y03"]);
        let poses: Vec<(&str, Why, Vec<&str>)> = guest
            .poses
            .iter()
            .map(|x| {
                (
                    x.cell.as_str(),
                    x.why,
                    x.items.iter().map(|i| i.label.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            poses,
            [
                ("Y01", Why::Open, vec!["Y01 R1", "Y01 R2"]),
                ("Y02", Why::Remade, vec!["Y02 R2"]),
            ]
        );
        let y02 = &guest.poses[1];
        assert_eq!(y02.approved.as_ref().unwrap().round, Some(1));
        assert_eq!(y02.approved.as_ref().unwrap().at_ms, 2000);
        assert_eq!((y02.bank, y02.character.as_str()), (Some(2), "guest"));
        let i = &guest.poses[0].items[1];
        assert_eq!((i.made_ms, i.sha256.len(), i.there), (2500, 64, true));
        let host = &p.groups[1];
        assert_eq!(
            (host.poses[0].cell.as_str(), host.poses[0].why, host.bank),
            ("H01", Why::Look, None)
        );
        let el = &p.groups[0].elements;
        let els: Vec<(&str, Why, Vec<&str>, bool)> = el
            .iter()
            .map(|e| {
                (
                    e.id.as_str(),
                    e.why,
                    e.items.iter().map(|i| i.label.as_str()).collect(),
                    e.items[0].there,
                )
            })
            .collect();
        assert_eq!(
            els,
            [
                ("keg", Why::Remade, vec!["keg R2"], true),
                ("sign", Why::Open, vec!["sign R1"], false),
            ]
        );
        assert_eq!(el[0].approved.as_ref().unwrap().round, Some(1));

        let v = to_json(&p, "agame", "alook");
        assert_eq!(
            v["counts"],
            json!({"poses": 3, "pose_pictures": 4, "elements": 2, "element_pictures": 2, "sent_back": 0, "approved_not_landed": 0, "refits": 0})
        );
        assert_eq!(v["groups"][2]["poses"][0]["why"], "open");
        assert_eq!(v["groups"][1]["poses"][0]["why"], "look");
        let t = text(&p, "agame", "alook");
        assert!(
            t.starts_with("alook (agame): 3 poses (4 pictures) and 2 elements (2 pictures) wait for the owner's verdict, in 3 groups, the newest first."),
            "{t}"
        );
        assert!(
            t.contains("\nguest, bank 2, newest 1970-01-01 00:00 UTC\n"),
            "{t}"
        );
        assert!(
            t.contains(
                "  Y02: approved, and made again since (approved R1, 1970-01-01 00:00 UTC)\n"
            ),
            "{t}"
        );
        assert!(
            t.contains(&format!(
                "    Y01 R2  made 1970-01-01 00:00 UTC  outline 0.90  {}\n",
                i.sha256
            )),
            "{t}"
        );
        assert!(t.contains("    sign R1  made"), "{t}");
        assert!(t.contains("(its picture is not here)"), "{t}");
        assert!(!t.contains("Y03") && !t.contains("Y04"), "{t}");
        assert!(!t.contains("crate"), "{t}");
    }

    /// The agent's note on a candidate of a pose or an element is kept in
    /// RUN/notes.jsonl, not among the verdicts; the list carries it on its
    /// picture and the text prints it under its line; an empty note takes
    /// it off; a target that names no candidate refuses every note with
    /// nothing written (GitHub issue 247).
    #[test]
    fn the_agents_note_is_kept_beside_its_picture() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let p = list(&run, Some(&src));
        let r2 = p.groups[2].poses[0].items[1].sha256.clone();
        let pair = |t: &str, n: &str| (t.to_owned(), n.to_owned());

        let bad = check_notes(
            &run,
            Some(&src),
            &[pair("Y01", "fine"), pair("Z09", "no such pose")],
        )
        .unwrap_err();
        assert!(bad.contains("Z09 is no pose or element"), "{bad}");
        assert!(check_notes(&run, Some(&src), &[pair("Y01", "two\nlines")]).is_err());
        assert!(!notes_path(&run).exists());

        let n = check_notes(
            &run,
            Some(&src),
            &[
                pair(&format!("Y01={}", &r2[..8]), "the left half is cut again"),
                pair("keg=2222", "made from the approved keg"),
            ],
        )
        .unwrap();
        write_notes(&run, &n).unwrap();
        assert_eq!((n[0].cell.as_str(), n[0].round), ("Y01", 2));
        assert_eq!((n[1].element.as_str(), n[1].round), ("keg", 2));
        assert!(
            theme_verdicts::read(&run).is_empty(),
            "a note is no verdict"
        );

        let p = list(&run, Some(&src));
        let y01 = &p.groups[2].poses[0];
        assert_eq!(y01.items[0].note, "");
        assert_eq!(y01.items[1].note, "the left half is cut again");
        assert_eq!(
            p.groups[0].elements[0].items[0].note,
            "made from the approved keg"
        );
        let v = to_json(&p, "agame", "alook");
        assert_eq!(
            v["groups"][2]["poses"][0]["items"][1]["note"],
            "the left half is cut again"
        );
        assert!(v["groups"][2]["poses"][0]["items"][0].get("note").is_none());
        let t = text(&p, "agame", "alook");
        assert!(
            t.contains(&format!(
                "    Y01 R2  made 1970-01-01 00:00 UTC  outline 0.90  {r2}\n      the agent's note: \"the left half is cut again\"\n"
            )),
            "{t}"
        );

        let off = check_notes(&run, Some(&src), &[pair("Y01", "")]).unwrap();
        write_notes(&run, &off).unwrap();
        assert_eq!(list(&run, Some(&src)).groups[2].poses[0].items[1].note, "");
    }

    /// GitHub issue 276: candidate_review's reject is a refuse verdict in
    /// the theme's source and no send-back; the list shows its picture
    /// rejected, with the owner's words, and the other round still waits.
    #[test]
    fn a_reject_in_the_source_shows_its_picture_rejected() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let r2 = list(&run, Some(&src)).groups[2].poses[0].items[1]
            .sha256
            .clone();
        crate::theme_verdict::give(
            &src,
            "refuse",
            "pose/Y01",
            Some(&r2),
            "rejected: not him",
            "owner",
            "chat",
            None,
        )
        .unwrap();
        assert!(theme_verdicts::read(&run).is_empty(), "no send-back");
        let p = list(&run, Some(&src));
        let y01 = &p.groups[2].poses[0];
        let b = y01.items[1].sent_back.as_ref().expect("R2 rejected");
        assert!(b.rejected && !b.taken_off);
        assert_eq!(
            (b.words.as_str(), b.by.as_str()),
            ("rejected: not him", "chat")
        );
        assert!(y01.items[0].sent_back.is_none());
        let v = to_json(&p, "agame", "alook");
        assert_eq!(
            v["groups"][2]["poses"][0]["items"][1]["sent_back"]["rejected"],
            true
        );
        assert!(
            text(&p, "agame", "alook").contains("      rejected "),
            "{}",
            text(&p, "agame", "alook")
        );
        // Without the source the list knows nothing of it.
        assert!(
            list(&run, None)
                .groups
                .iter()
                .flat_map(|g| &g.poses)
                .flat_map(|p| &p.items)
                .all(|i| i.sent_back.is_none())
        );
    }

    /// The earlier rounds of one pose fold under its newest: each is
    /// marked with the newest's round, and the text says the newest first
    /// with the earlier ones under it, newest of them first; a pose with
    /// one round folds nothing (GitHub issue 247).
    #[test]
    fn earlier_rounds_fold_under_the_newest() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        made(&run, "Y01", 2700);
        let p = list(&run, Some(&src));
        let y01 = &p.groups[2].poses[0];
        let folded: Vec<(u32, Option<u32>)> = y01
            .items
            .iter()
            .map(|i| (i.round, i.folded_under))
            .collect();
        assert_eq!(folded, [(1, Some(3)), (2, Some(3)), (3, None)]);
        assert_eq!(
            p.groups[2].poses[1].items[0].folded_under, None,
            "one round folds nothing"
        );
        assert_eq!(p.groups[0].elements[0].items[0].folded_under, None);
        let v = to_json(&p, "agame", "alook");
        assert_eq!(v["groups"][2]["poses"][0]["items"][0]["folded_under"], 3);
        assert!(
            v["groups"][2]["poses"][0]["items"][2]
                .get("folded_under")
                .is_none()
        );
        let t = text(&p, "agame", "alook");
        let at = t.find("  Y01: not approved\n").unwrap();
        let shown: Vec<&str> = t[at..].lines().skip(1).take(4).collect();
        let sha = |k: usize| y01.items[k].sha256.as_str();
        assert_eq!(
            shown,
            [
                format!(
                    "    Y01 R3  made 1970-01-01 00:00 UTC  outline 0.90  {}",
                    sha(2)
                ),
                "      2 earlier rounds, folded under R3:".to_owned(),
                format!(
                    "        Y01 R2  made 1970-01-01 00:00 UTC  outline 0.90  {}",
                    sha(1)
                ),
                format!(
                    "        Y01 R1  made 1970-01-01 00:00 UTC  outline 0.90  {}",
                    sha(0)
                ),
            ],
            "{t}"
        );
    }

    /// A pose the board draws in two colour banks is two cells of the
    /// run's sheets with the same pictures but their banks; a waiting pose
    /// lists the other bank's cell, approved or not, with its picked
    /// picture, and a pose of one bank lists none (GitHub issue 247).
    #[test]
    fn a_pose_lists_its_other_banks_versions() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        std::fs::create_dir_all(run.join("sheets")).unwrap();
        let cell = |c: &str, bank: u8| {
            json!({"cell": c, "slot": "guest", "pose": "guest: waiting",
                "parts": [{"picture": format!("sprite-guest-a@{bank}"), "at": [0, 0]},
                          {"picture": format!("sprite-guest-b@{bank}"), "at": [0, 16]}]})
        };
        std::fs::write(
            run.join("sheets/sheets.json"),
            json!({"sheets": [
                {"cells": [cell("Y01", 2), cell("Y02", 2)]},
                {"cells": [cell("Z01", 1), {"cell": "Z02", "slot": "other", "pictures": [["sprite-other@1"]]}]},
            ]})
            .to_string(),
        )
        .unwrap();
        let z = made(&run, "Z01", 900);
        record(&run, "Z01", "guest", Some((&z, 950)));
        let p = list(&run, Some(&src));
        let guest = p.groups.iter().find(|g| g.name == "guest").unwrap();
        // Y02 has Y01's pictures in the same bank: no other bank's
        // version of it.
        let y01 = &guest.poses[0];
        assert_eq!(y01.cell, "Y01");
        assert_eq!(
            y01.banks,
            [BankVersion {
                cell: "Z01".into(),
                bank: 1,
                approved: true,
                picked: Some(z.clone()),
            },]
        );
        let host = p.groups.iter().find(|g| g.name == "host").unwrap();
        assert!(
            host.poses[0].banks.is_empty(),
            "H01 has no cell in the sheets"
        );
        let v = to_json(&p, "agame", "alook");
        let g = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        assert_eq!(g["poses"][0]["banks"][0]["cell"], "Z01");
        assert!(host.poses[0].banks.is_empty());
        let t = text(&p, "agame", "alook");
        assert!(
            t.contains("  Y01: not approved\n    in the other banks: Z01 (bank 1, approved)\n"),
            "{t}"
        );
    }

    /// A candidate the theme holds a fit of (the picture its pose's record
    /// picked) carries the theme's pictures fitted from it and the faults
    /// the fit's frame checks found, on the list and as its pose's approved
    /// picture; a file changed since it was checked is marked so; a
    /// candidate with no fit, and a theme with no checks, carry none
    /// (GitHub issue 247).
    #[test]
    fn a_fitted_candidate_carries_its_fit_and_faults() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let art = d.path().join("theme");
        std::fs::create_dir_all(art.join("sprites")).unwrap();
        // Nothing fitted yet: nothing is carried.
        let mut p = list(&run, Some(&src));
        with_fits(&mut p, &art);
        assert!(p.groups[2].poses.iter().all(|x| {
            x.items.iter().all(|i| i.fit.is_empty())
                && x.approved.as_ref().is_none_or(|a| a.fit.is_empty())
        }));
        std::fs::write(art.join("sprites/guest-a.png"), b"a").unwrap();
        std::fs::write(art.join("sprites/guest-b.png"), b"b").unwrap();
        std::fs::write(
            art.join("art.txt"),
            "pic sprite-guest-a@2 sprites/guest-a.png\npic sprite-guest-b@2 sprites/guest-b.png\n",
        )
        .unwrap();
        let h = |b: &[u8]| crate::theme_frame_checks::hash(b);
        std::fs::write(
            art.join(crate::theme_frame_checks::CHECKS_FILE),
            format!(
                "gp-frame-checks 1\n# made up\nsprite-guest-a@2 Y02 {} outline: 0.61 of the outline, under 0.70 | rim: a light rim at 3,4-5,6\nsprite-guest-b@2 Y02 {} ok\n",
                h(b"a"),
                h(b"was b")
            ),
        )
        .unwrap();
        let mut p = list(&run, Some(&src));
        with_fits(&mut p, &art);
        let y02 = &p.groups[2].poses[1];
        assert_eq!(y02.cell, "Y02");
        let fit = &y02.approved.as_ref().unwrap().fit;
        assert_eq!(
            fit,
            &[
                Fitted {
                    name: "sprite-guest-a@2".into(),
                    file: "sprites/guest-a.png".into(),
                    faults: vec![
                        "outline: 0.61 of the outline, under 0.70".into(),
                        "rim: a light rim at 3,4-5,6".into()
                    ],
                    changed: false,
                },
                Fitted {
                    name: "sprite-guest-b@2".into(),
                    file: "sprites/guest-b.png".into(),
                    faults: Vec::new(),
                    changed: true,
                },
            ]
        );
        // Y02's waiting round R2 is not what the theme was fitted from.
        assert!(y02.items[0].fit.is_empty());
        assert!(p.groups[2].poses[0].items.iter().all(|i| i.fit.is_empty()));
        let v = to_json(&p, "agame", "alook");
        assert_eq!(
            v["groups"][2]["poses"][1]["approved"]["fit"][0]["file"],
            "sprites/guest-a.png"
        );
        assert!(v["groups"][2]["poses"][0]["items"][0].get("fit").is_none());
        let t = text(&p, "agame", "alook");
        assert!(
            t.contains("    its approved picture fitted as sprite-guest-a@2 (sprites/guest-a.png): outline: 0.61 of the outline, under 0.70; rim: a light rim at 3,4-5,6\n"),
            "{t}"
        );
        assert!(
            t.contains("(sprites/guest-b.png), changed since: no fault"),
            "{t}"
        );

        // A pose whose approval was taken off keeps its fit on the picture
        // that waits sent back.
        let mut r = pose::read(&run, "Y02").unwrap();
        r.approved = false;
        r.unapproved = Some(pose::TakenOff {
            by: "owner".into(),
            given: "chat".into(),
            at: "1970-01-01".into(),
            at_ms: 3500,
            why: "the hat".into(),
            picture: r.picked.clone(),
            approved_ms: 2000,
        });
        pose::write(&run, &r).unwrap();
        let mut p = list(&run, Some(&src));
        with_fits(&mut p, &art);
        let y02 = p.groups[2].poses.iter().find(|x| x.cell == "Y02").unwrap();
        let picked = y02.items.iter().find(|i| i.sha256 == r.picked).unwrap();
        assert_eq!(picked.fit.len(), 2);
    }

    /// With every pose approved and nothing newer, and no source folder,
    /// the list is empty and says so; a pose approved before the time was
    /// kept is not taken as made again.
    #[test]
    fn nothing_waits_when_all_is_approved() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        let sha = made(&run, "Y01", 1000);
        record(&run, "Y01", "guest", Some((&sha, 0)));
        made(&run, "Y01", 9000);
        let p = list(&run, None);
        assert!(p.groups.is_empty());
        assert_eq!(
            text(&p, "agame", "alook"),
            "nothing of alook (agame) waits for the owner's verdict\nno games checkout was found, so no element was read\n"
        );
    }

    /// The verdicts read with the list: a pose approved on the page leaves
    /// the waiting list for its group's judged strip, not landed until the
    /// source's copy of the run has the same pick, and gone a day after it
    /// is landed; a newer round after an approval waits again as a remake;
    /// a picture sent back stays with the owner's words until a round made
    /// after the send-back, which carries them; a chat approval not entered
    /// marks its picture.
    #[test]
    fn the_list_reads_the_verdicts() {
        use crate::theme_verdicts::{Picture, Verdict, append, approved};
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        let src = d.path().join("src");
        let at = |ms: u64, mut v: Verdict| {
            v.at_ms = ms;
            append(&run, &v).unwrap();
        };
        // A1 approved on the page at 2000 with R1.
        let a1 = made(&run, "A1", 1000);
        record(&run, "A1", "guest", Some((&a1, 2000)));
        at(
            2000,
            approved(
                "A1",
                "",
                &a1,
                1,
                "",
                "page",
                vec![json!({"cell": "A1", "picture": "sprite-a", "why": "another pose owns it"})],
            ),
        );
        // B1 sent back at 2000 (R1 and R2), then R3 made at 3000.
        record(&run, "B1", "guest", None);
        let b1 = made(&run, "B1", 1000);
        let b2 = made(&run, "B1", 1500);
        let back = Verdict {
            at_ms: 0,
            kind: Kind::SentBack,
            cell: "B1".into(),
            element: String::new(),
            pictures: vec![
                Picture {
                    sha256: b1.clone(),
                    round: 1,
                },
                Picture {
                    sha256: b2.clone(),
                    round: 2,
                },
            ],
            words: "his hat is wrong".into(),
            by: "page".into(),
            not_written: Vec::new(),
            patch: String::new(),
            kept: None,
        };
        at(2000, back.clone());
        // C1 sent back at 2000, nothing newer.
        record(&run, "C1", "guest", None);
        let c1 = made(&run, "C1", 1000);
        at(
            2000,
            Verdict {
                cell: "C1".into(),
                pictures: vec![Picture {
                    sha256: c1.clone(),
                    round: 1,
                }],
                words: "too dark".into(),
                ..back.clone()
            },
        );
        // D1 approved in chat, not entered.
        record(&run, "D1", "guest", None);
        let d1 = made(&run, "D1", 1000);
        at(
            2100,
            approved("D1", "", &d1, 1, "D1 is good", "chat", Vec::new()),
        );

        let p = list_at(&run, Some(&src), 2500);
        let g = &p.groups[0];
        let cells: Vec<&str> = g.poses.iter().map(|x| x.cell.as_str()).collect();
        assert_eq!(cells, ["B1", "C1", "D1"], "A1 left the waiting list");
        assert!(
            g.poses[0]
                .items
                .iter()
                .all(|i| i.sent_back.as_ref().unwrap().words == "his hat is wrong")
        );
        assert_eq!(
            g.poses[2].items[0].approved_said.as_ref().unwrap().by,
            "chat"
        );
        let j: Vec<(&str, bool, Option<bool>)> = g
            .judged
            .iter()
            .map(|j| (j.label.as_str(), j.entered, j.landed))
            .collect();
        assert_eq!(
            j,
            [("D1 R1", false, Some(false)), ("A1 R1", true, Some(false))]
        );
        assert_eq!(g.judged[1].not_written.len(), 1);
        let c = p.counts();
        assert_eq!(
            (
                c["poses"].clone(),
                c["sent_back"].clone(),
                c["approved_not_landed"].clone()
            ),
            (json!(1), json!(2), json!(1))
        );
        let v = p.verdicts();
        assert_eq!(v["approved_not_landed"][0]["label"], "A1 R1");
        assert_eq!(v["approved_not_entered"][0]["label"], "D1 R1");
        assert_eq!(v["sent_back"][0]["labels"], json!(["B1 R1", "B1 R2"]));
        assert_eq!(v["sent_back"][0]["words"], "his hat is wrong");
        let t = verdicts_text(&p, "agame", "alook");
        assert!(
            t.contains("approved, not landed yet (1):\n  A1 R1 approved on the page"),
            "{t}"
        );
        assert!(
            t.contains("the fit left sprite-a: another pose owns it"),
            "{t}"
        );
        assert!(
            t.contains(
                "B1 R1, B1 R2 sent back on the page 1970-01-01 00:00 UTC: \"his hat is wrong\""
            ),
            "{t}"
        );
        assert!(
            text(&p, "agame", "alook")
                .contains("      sent back on the page 1970-01-01 00:00 UTC: \"too dark\"\n")
        );

        // B1 R3 made after the send-back: R1 and R2 go, R3 waits with the
        // words it answers. A1 made again: waits as a remake, and its
        // approval stays judged.
        let b3 = made(&run, "B1", 3000);
        made(&run, "A1", 3000);
        let p = list_at(&run, Some(&src), 3500);
        let g = &p.groups[0];
        let b = g.poses.iter().find(|x| x.cell == "B1").unwrap();
        assert_eq!(
            b.items
                .iter()
                .map(|i| i.sha256.as_str())
                .collect::<Vec<_>>(),
            [b3.as_str()]
        );
        assert_eq!(
            b.sent_back_before.as_ref().unwrap().words,
            "his hat is wrong"
        );
        let a = g.poses.iter().find(|x| x.cell == "A1").unwrap();
        assert_eq!((a.why, a.items.len()), (Why::Remade, 1));
        assert!(
            p.verdicts()["sent_back"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["of"] != "B1")
        );

        // A1 landed: the source's copy of the run has the same pick. Listed
        // a day, then gone.
        let source = pose::source_run(&src);
        record(&source, "A1", "guest", Some((&a1, 2000)));
        let p = list_at(&run, Some(&src), 3500);
        let a = p.groups[0].judged.iter().find(|j| j.of == "A1").unwrap();
        assert_eq!(a.landed, Some(true));
        assert!(verdicts_text(&p, "agame", "alook").contains("approved and landed (1)"));
        let p = list_at(&run, Some(&src), 2000 + LANDED_SHOWN_MS + 1);
        assert!(p.groups[0].judged.iter().all(|j| j.of != "A1"));
        // An approval replaced by another picture is passed over.
        record(&run, "A1", "guest", Some((&b3, 4000)));
        let p = list_at(&run, Some(&src), 3500);
        assert!(p.groups[0].judged.iter().all(|j| j.of != "A1"));
    }

    /// An approval the owner took off (`gp theme pose unapprove`): the pose
    /// waits as taken off, its picture sent back with the why (so the page
    /// offers no APPROVE on it) beside the rounds made after the approval,
    /// and the rounds the approval passed over do not come back. An
    /// approval given on the page before is not listed as approved: the
    /// judged strip says the approval was taken off, entered, and landed
    /// once the source's record is not approved with that picture. A
    /// record taken off with no verdict line says the record's why. A
    /// round made after the taking off answers it, as after a send-back.
    #[test]
    fn an_approval_taken_off_is_sent_back_with_no_approve() {
        use crate::theme_verdicts::{Picture, Verdict, append, approved};
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        let src = d.path().join("src");
        let source = pose::source_run(&src);
        let off = |cell: &str, sha: &str, round: u32, words: &str, line: bool| {
            pose::unapprove(
                &run,
                cell,
                pose::TakenOff {
                    by: "owner".into(),
                    given: "chat".into(),
                    at: "2026-12-08".into(),
                    at_ms: 3000,
                    why: words.into(),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
            if line {
                append(
                    &run,
                    &Verdict {
                        at_ms: 3000,
                        kind: Kind::Unapproved,
                        cell: cell.into(),
                        element: String::new(),
                        pictures: vec![Picture {
                            sha256: sha.into(),
                            round,
                        }],
                        words: words.into(),
                        by: "chat".into(),
                        not_written: Vec::new(),
                        patch: String::new(),
                        kept: None,
                    },
                )
                .unwrap();
            }
        };
        // A1: R1, R2 approved on the page at 2000, R3 made at 2500, the
        // approval taken off at 3000.
        made(&run, "A1", 1000);
        let a2 = made(&run, "A1", 1500);
        record(&run, "A1", "guest", Some((&a2, 2000)));
        let mut v = approved("A1", "", &a2, 2, "", "page", Vec::new());
        v.at_ms = 2000;
        append(&run, &v).unwrap();
        let a3 = made(&run, "A1", 2500);
        off("A1", &a2, 2, "the earlier one reads better", true);
        // B1: R1 approved at 2000, taken off at 3000, nothing newer.
        let b1 = made(&run, "B1", 1000);
        record(&run, "B1", "guest", Some((&b1, 2000)));
        off("B1", &b1, 1, "too dark", true);
        // C1: taken off in its record alone, no verdict line.
        let c1 = made(&run, "C1", 1000);
        record(&run, "C1", "guest", Some((&c1, 2000)));
        off("C1", &c1, 1, "from the record", false);
        // The source still has A1 approved, and B1 taken off.
        record(&source, "A1", "guest", Some((&a2, 2000)));
        record(&source, "B1", "guest", None);

        let p = list_at(&run, Some(&src), 3500);
        let g = &p.groups[0];
        let pose_of = |c: &str| g.poses.iter().find(|x| x.cell == c).unwrap();
        let a = pose_of("A1");
        assert_eq!(a.why, Why::TakenOff);
        assert!(a.approved.is_none());
        assert_eq!(
            a.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
            ["A1 R2", "A1 R3"],
            "R1, passed over by the approval, does not come back"
        );
        let back = a.items[0].sent_back.as_ref().unwrap();
        assert!(back.taken_off);
        assert_eq!(back.words, "the earlier one reads better");
        assert!(a.items[0].approved_said.is_none());
        assert!(a.items[1].sent_back.is_none() && a.items[1].sha256 == a3);
        let b = pose_of("B1");
        assert_eq!(b.items.len(), 1);
        assert!(b.items[0].sent_back.as_ref().unwrap().taken_off);
        let c = pose_of("C1");
        let cb = c.items[0].sent_back.as_ref().unwrap();
        assert_eq!((cb.words.as_str(), cb.taken_off), ("from the record", true));
        let j: Vec<(&str, bool, bool, Option<bool>)> = g
            .judged
            .iter()
            .map(|j| (j.label.as_str(), j.taken_off, j.entered, j.landed))
            .collect();
        assert_eq!(
            j,
            [
                ("A1 R2", true, true, Some(false)),
                ("B1 R1", true, true, Some(true))
            ]
        );
        let counts = p.counts();
        assert_eq!(
            (
                counts["poses"].clone(),
                counts["sent_back"].clone(),
                counts["approved_not_landed"].clone()
            ),
            (json!(1), json!(2), json!(0))
        );
        let v = p.verdicts();
        assert_eq!(v["approved_not_entered"], json!([]));
        assert_eq!(v["taken_off"].as_array().unwrap().len(), 2);
        assert!(
            v["sent_back"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["taken_off"] == true)
        );
        let t = text(&p, "agame", "alook");
        assert!(t.contains("  A1: its approval was taken off\n"), "{t}");
        assert!(
            t.contains("      approval taken off in chat 1970-01-01 00:00 UTC: \"too dark\"\n"),
            "{t}"
        );
        assert!(
            t.contains("    A1 R2 approval taken off in chat 1970-01-01 00:00 UTC: \"the earlier one reads better\", taken off in the home, the games checkout's source still has it approved"),
            "{t}"
        );
        let vt = verdicts_text(&p, "agame", "alook");
        assert!(
            vt.contains("approval taken off, not landed yet (1):\n  A1 R2")
                && vt.contains("approval taken off and landed (1):\n  B1 R1"),
            "{vt}"
        );
        assert!(!vt.contains("approved in chat, not entered yet"), "{vt}");
        assert!(vt.contains("B1 R1 approval taken off in chat"), "{vt}");

        // B1 made again after: R1 goes, R2 waits with the words it answers.
        let b2 = made(&run, "B1", 4000);
        let p = list_at(&run, Some(&src), 4500);
        let b = p.groups[0].poses.iter().find(|x| x.cell == "B1").unwrap();
        assert_eq!(
            b.items
                .iter()
                .map(|i| i.sha256.as_str())
                .collect::<Vec<_>>(),
            [b2.as_str()]
        );
        assert!(b.sent_back_before.as_ref().unwrap().taken_off);
        // Approved again in the pose editor (no verdict line): the table is
        // cleared and the pose leaves the waiting rounds, and the strip
        // lists it approved again with the taking off and its why, as Last
        // Call's W02 and W03 were on 2026-12-08 and listed nowhere.
        pose::approve(&run, "B1", Some(&b2)).unwrap();
        let at = pose::read(&run, "B1").unwrap().approved_ms;
        let p = list_at(&run, Some(&src), at + 500);
        assert!(p.groups[0].poses.iter().all(|x| x.cell != "B1"));
        let again: Vec<&Judged> = p.groups[0].judged.iter().filter(|j| j.of == "B1").collect();
        assert_eq!(again.len(), 1, "{again:?}");
        let j = again[0];
        assert_eq!(
            (j.label.as_str(), j.taken_off, j.entered, j.landed, j.at_ms),
            ("B1 R2", false, true, Some(false), at)
        );
        let off = j.taken_off_before.as_ref().unwrap();
        assert_eq!(
            (off.words.as_str(), off.by.as_str(), off.at_ms),
            ("too dark", "chat", 3000)
        );
        let vt = verdicts_text(&p, "agame", "alook");
        assert!(
            vt.contains("approved, not landed yet (1):\n  B1 R2 approved again ")
                && vt.contains(" (its approval was taken off before, in chat 1970-01-01 00:00 UTC: \"too dark\"), entered"),
            "{vt}"
        );
        assert_eq!(p.counts()["approved_not_landed"], json!(1));
        // Landed in the source with that picture: shown a day, then gone.
        record(&source, "B1", "guest", Some((&b2, at)));
        let p = list_at(&run, Some(&src), at + 500);
        let j = p.groups[0].judged.iter().find(|j| j.of == "B1").unwrap();
        assert_eq!(j.landed, Some(true));
        let p = list_at(&run, Some(&src), at + LANDED_SHOWN_MS + 1);
        assert!(p.groups[0].judged.iter().all(|j| j.of != "B1"));
        // Taken off again: the newer taking off is what the strip says.
        pose::unapprove(
            &run,
            "B1",
            pose::TakenOff {
                by: "owner".into(),
                given: "chat".into(),
                at: "2026-12-08".into(),
                at_ms: at + 1000,
                why: "no after all".into(),
                ..Default::default()
            },
            true,
        )
        .unwrap();
        append(
            &run,
            &Verdict {
                at_ms: at + 1000,
                kind: Kind::Unapproved,
                cell: "B1".into(),
                element: String::new(),
                pictures: vec![Picture {
                    sha256: b2.clone(),
                    round: 2,
                }],
                words: "no after all".into(),
                by: "chat".into(),
                not_written: Vec::new(),
                patch: String::new(),
                kept: None,
            },
        )
        .unwrap();
        let p = list_at(&run, Some(&src), at + 1500);
        let b = p.groups[0].poses.iter().find(|x| x.cell == "B1").unwrap();
        assert_eq!(b.why, Why::TakenOff);
        let j = p.groups[0].judged.iter().find(|j| j.of == "B1").unwrap();
        assert!(j.taken_off && j.taken_off_before.is_none() && j.words == "no after all");
    }

    /// GitHub issue 244: a can't-be-built reason saved with other steps
    /// than the record has now, or with no stamp from before a change to
    /// the record, is the older record's: marked so, said so with the
    /// command that builds it again, and no refusal of an approval.
    #[test]
    fn a_not_built_reason_from_an_older_record_is_marked_so() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        let r = element::read(&src, "keg").unwrap();
        let why = "step 20 (cut): object 19 is asked for and the picture has 18";
        let add = |round: u32, sha: &str, ms: u64, stamp: &str| {
            gp_evidence::jsonl::append_value(
                &element::candidates_path(&src, "keg"),
                &json!({"sha256": sha, "round": round, "model": "gpt_image_2", "credits": 5,
                    "prompt": "A keg.", "made_ms": ms, "call": "k", "task": "t", "gp": "0",
                    "not_built": why, "steps_sha": stamp}),
            )
            .unwrap();
        };
        // R3 built with other steps; R4 with no stamp, made before the
        // record was last written (its file's time); R5 with these steps.
        add(3, &"3".repeat(64), 6000, &"0".repeat(64));
        add(4, &"4".repeat(64), 6000, "");
        add(5, &"5".repeat(64), 6000, &element::steps_sha(&r));
        let p = list_at(&run, Some(&src), 7000);
        let keg = &p.groups[0].elements[0];
        let old: Vec<(&str, bool)> = keg
            .items
            .iter()
            .filter(|i| !i.not_built.is_empty())
            .map(|i| (i.label.as_str(), i.not_built_old))
            .collect();
        assert_eq!(old, [("keg R3", true), ("keg R4", true), ("keg R5", false)]);
        let t = text(&p, "agame", "alook");
        assert!(
            t.contains(&format!("      said it couldn't be built when its record's steps were others ({why}); they have changed since, so that may no longer hold: `gp theme element candidates agame alook keg --rebuild --write` builds it again")),
            "{t}"
        );
        assert!(
            t.contains(&format!(
                "      can't be built: {why}; it can't be approved as it is\n"
            )),
            "{t}"
        );
        assert_eq!(
            to_json(&p, "agame", "alook")["groups"][0]["elements"][0]["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| i["not_built_old"] == true)
                .count(),
            2
        );
        // The approve route refuses on the reason that holds only.
        let refused = |sha: &str| {
            crate::theme_verdicts::may_approve_element(&src, "keg", sha, Some(&"a".repeat(64)))
                .err()
                .unwrap_or_default()
        };
        assert!(refused(&"5".repeat(64)).contains("its record's steps can't build it"));
        assert!(!refused(&"3".repeat(64)).contains("can't build it"));
    }

    /// An element's candidate its steps could not build says why, in the
    /// list and its text; a record's `[[turned_down]]` (as another
    /// machine's checkout has it, with no verdict line here) keeps those
    /// rounds off the list, its strip entry goes a day after, and a
    /// candidate made after it waits.
    #[test]
    fn a_round_not_built_says_why_and_a_turned_down_round_waits_no_more() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = made_up(d.path());
        // Built with the record's steps as they are: the reason holds.
        let steps = element::steps_sha(&element::read(&src, "keg").unwrap());
        let add = |round: u32, sha: &str, ms: u64, not_built: &str| {
            gp_evidence::jsonl::append_value(
                &element::candidates_path(&src, "keg"),
                &json!({"sha256": sha, "round": round, "model": "gpt_image_2", "credits": 5,
                    "prompt": "A keg.", "made_ms": ms, "call": "k", "task": "t", "gp": "0",
                    "not_built": not_built, "steps_sha": steps}),
            )
            .unwrap();
        };
        add(
            3,
            &"3".repeat(64),
            6000,
            "step 20 (cut): object 19 is asked for and the picture has 18",
        );
        let p = list_at(&run, Some(&src), 7000);
        let keg = &p.groups[0].elements[0];
        assert_eq!(keg.items[1].label, "keg R3");
        assert_eq!(keg.items[0].not_built, "");
        assert_eq!(
            keg.items[1].not_built,
            "step 20 (cut): object 19 is asked for and the picture has 18"
        );
        let t = text(&p, "agame", "alook");
        assert!(
            t.contains("      can't be built: step 20 (cut): object 19 is asked for and the picture has 18; it can't be approved as it is\n"),
            "{t}"
        );
        assert_eq!(
            to_json(&p, "agame", "alook")["groups"][0]["elements"][0]["items"][1]["not_built"],
            "step 20 (cut): object 19 is asked for and the picture has 18"
        );

        // The record turned R2 and R3 down at 8000.
        let f = element::record_path(&src, "keg");
        let was = std::fs::read_to_string(&f).unwrap();
        let t = pose::TurnedDown {
            by: "owner".into(),
            given: "page".into(),
            at: "1970-01-01".into(),
            at_ms: 8000,
            words: String::new(),
            kept: "a".repeat(64),
            pictures: vec!["2".repeat(64), "3".repeat(64)],
        };
        std::fs::write(&f, element::turn_down_text(&was, &t).unwrap()).unwrap();
        let p = list_at(&run, Some(&src), 9000);
        let els = &p.groups.iter().find(|g| g.kind == "elements").unwrap();
        assert!(els.elements.iter().all(|e| e.id != "keg"));
        let j = els.judged.iter().find(|j| j.of == "keg").unwrap();
        assert!(j.kept && j.entered && j.landed.is_none());
        assert_eq!((j.label.as_str(), j.by.as_str()), ("keg R1", "page"));
        assert_eq!(
            j.turned_down.iter().map(|x| x.round).collect::<Vec<_>>(),
            [2, 3]
        );
        let v = to_json(&p, "agame", "alook");
        assert_eq!(v["verdicts"]["kept_approved"][0]["of"], "keg");
        assert_eq!(v["counts"]["elements"], 1, "sign still waits");
        assert!(text(&p, "agame", "alook").contains(&format!(
            "keg R1 kept approved on the page 1970-01-01 00:00 UTC; turned down R2 (222222222222), R3 (333333333333); written into the games checkout's record  {}",
            "a".repeat(64)
        )));
        assert!(
            verdicts_text(&p, "agame", "alook")
                .contains("kept approved, the rounds made since turned down (1):")
        );
        // A day on, the strip has it no more; a round made after waits.
        add(4, &"4".repeat(64), 10_000, "");
        let p = list_at(&run, Some(&src), 8000 + LANDED_SHOWN_MS);
        let els = &p.groups.iter().find(|g| g.kind == "elements").unwrap();
        assert!(els.judged.iter().all(|j| j.of != "keg"));
        let keg = els.elements.iter().find(|e| e.id == "keg").unwrap();
        assert_eq!(
            keg.items
                .iter()
                .map(|i| i.label.as_str())
                .collect::<Vec<_>>(),
            ["keg R4"]
        );
        assert_eq!(keg.why, Why::Remade);
    }
}
