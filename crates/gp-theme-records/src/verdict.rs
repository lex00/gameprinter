//! The one verdict type (GitHub issue 209): every approval-like fact of a
//! theme, given by the person or by a check, as one line of
//! `THEME-src/verdicts.jsonl` (`gp-verdict 1`), only ever added to.
//!
//! A verdict says what it is on (an asset and its version, by hash), its
//! kind, why, who judged it and when:
//!
//! ```json
//! {"format":"gp-verdict 1","what":{"asset":"pose/FL01","sha256":"<64 hex>"},"kind":"approve","by":"owner","given":"page","at":"2026-12-05","at_ms":1796760100000,"round":2}
//! {"format":"gp-verdict 1","what":{"asset":"pose/FL01","sha256":"<64 hex>"},"kind":"request_changes","reason":"a weird target in his mouth","by":"owner","given":"page","at":"2026-12-05","at_ms":1796760200000,"round":1}
//! ```
//!
//! - `what.asset`: `pose/CELL`, `element/ID`, `look/ROW` (a game's locked
//!   look), `behaviour/ACTOR/NAME` (a behaviour, approved by the person
//!   after its clip; decision 7 of GitHub issue 170), `theme` (the theme as
//!   played, by its art.txt's hash), or a file of the theme by its path
//!   (`file/PATH`, a refusal held by a test before this type).
//! - `what.sha256`: the version judged. A verdict holds only while the
//!   asset is that version: an agent's change to the record gives the
//!   asset another hash, and the verdict on the old one ends with it
//!   ([`standing`]). Nothing is written for that; the hash says it.
//! - `kind`: [`Kind`].
//! - `by`: the judge. `owner` is the person (a decision recorded as theirs:
//!   approve, keep, send back, unlock); `agent` an agent; `check:NAME` one
//!   of gp's graded checks (GitHub issue 123).
//! - `given`: where it was said: `page`, `editor`, `chat`, `record` (read
//!   from a record's own table by the migration), `test` (a refusal a test
//!   held).
//!
//! The page's buttons are one a kind the person gives (APPROVE, KEEP,
//! SEND BACK, UNLOCK; [`Kind::button`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use gp_theme::record_format::{self, Kind as Format};

use crate::picture::{Picture, Source};

/// The file, in a theme's source folder (and a game's folder).
pub const FILE: &str = "verdicts.jsonl";

/// What a verdict says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// This version is the one the theme draws.
    Approve,
    /// What is approved stays as it is, over what was made since or what
    /// changed under it.
    Keep,
    /// This version is wrong, with why: never to be drawn.
    Refuse,
    /// This version is to be made again, with what to change (SEND BACK).
    RequestChanges,
    /// A look locked as the person said yes to it.
    Lock,
    /// An approval or a lock taken off.
    Unlock,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 6] = [
        Kind::Approve,
        Kind::Keep,
        Kind::Refuse,
        Kind::RequestChanges,
        Kind::Lock,
        Kind::Unlock,
    ];

    /// The kind's name, as a line writes it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Approve => "approve",
            Kind::Keep => "keep",
            Kind::Refuse => "refuse",
            Kind::RequestChanges => "request_changes",
            Kind::Lock => "lock",
            Kind::Unlock => "unlock",
        }
    }

    /// The kind a name is: its line's name, or its button's words.
    pub fn named(s: &str) -> Option<Kind> {
        let s = s.trim().to_lowercase().replace([' ', '-'], "_");
        match s.as_str() {
            "send_back" | "sent_back" => Some(Kind::RequestChanges),
            "approved" => Some(Kind::Approve),
            "refused" => Some(Kind::Refuse),
            "unapproved" | "unapprove" => Some(Kind::Unlock),
            _ => Kind::ALL.into_iter().find(|k| k.name() == s),
        }
    }

    /// The button that gives it on the page.
    pub fn button(self) -> &'static str {
        match self {
            Kind::Approve => "APPROVE",
            Kind::Keep => "KEEP",
            Kind::Refuse => "REFUSE",
            Kind::RequestChanges => "SEND BACK",
            Kind::Lock => "LOCK",
            Kind::Unlock => "UNLOCK",
        }
    }

    /// Whether the version it is on is drawn while it stands.
    pub fn approves(self) -> bool {
        matches!(self, Kind::Approve | Kind::Keep | Kind::Lock)
    }

    /// Whether it says the version is wrong.
    pub fn refuses(self) -> bool {
        matches!(self, Kind::Refuse | Kind::RequestChanges)
    }
}

/// What a verdict is on: an asset and its version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct What {
    pub asset: String,
    pub sha256: String,
}

/// One verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub what: What,
    pub kind: Kind,
    /// Why, in the judge's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The judge: `owner`, `agent` or `check:NAME`.
    pub by: String,
    /// Where it was said.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub given: String,
    /// The day, `YYYY-MM-DD` (UTC).
    pub at: String,
    /// When, in ms since the epoch.
    pub at_ms: u64,
    /// The candidate's round, for a candidate of a pose or an element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    /// Fields a gp that does not know them keeps and writes back, and
    /// does not refuse (GitHub issue 298): `shown`, what the judge was
    /// shown, is one.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub optional: serde_json::Map<String, Value>,
}

/// The person, as a verdict's judge.
pub const OWNER: &str = "owner";

/// A pose's asset name.
pub fn pose(cell: &str) -> String {
    format!("pose/{cell}")
}

/// An element's asset name.
pub fn element(id: &str) -> String {
    format!("element/{id}")
}

/// A game's locked look's asset name.
pub fn look(row: &str) -> String {
    format!("look/{row}")
}

/// A behaviour's asset name.
pub fn behaviour(actor: &str, name: &str) -> String {
    format!("behaviour/{actor}/{name}")
}

/// The theme's asset name, as played.
pub const THEME: &str = "theme";

/// The sha256 of bytes, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// The day of a time in ms since the epoch, `YYYY-MM-DD` (UTC).
pub fn day_of_ms(ms: u64) -> String {
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = (ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl Verdict {
    /// A verdict of `by` on `asset` at version `sha`, now (`at_ms`).
    pub fn new(asset: &str, sha: &str, kind: Kind, reason: &str, by: &str, at_ms: u64) -> Self {
        Verdict {
            what: What {
                asset: asset.to_owned(),
                sha256: sha.to_owned(),
            },
            kind,
            reason: reason.trim().to_owned(),
            by: by.to_owned(),
            given: String::new(),
            at: day_of_ms(at_ms),
            at_ms,
            round: None,
            optional: serde_json::Map::new(),
        }
    }

    /// The same, said at `given`.
    pub fn given(mut self, given: &str) -> Self {
        self.given = given.to_owned();
        self
    }

    /// The same, of a candidate's round.
    pub fn round(mut self, round: u32) -> Self {
        self.round = Some(round);
        self
    }

    /// Whether the person gave it.
    pub fn by_person(&self) -> bool {
        self.by == OWNER
    }

    /// The verdict in a line for a person.
    pub fn words(&self) -> String {
        let short = &self.what.sha256[..self.what.sha256.len().min(12)];
        let round = self.round.map_or(String::new(), |r| format!(" R{r}"));
        let why = if self.reason.is_empty() {
            String::new()
        } else {
            format!(": \"{}\"", self.reason)
        };
        format!(
            "{} {}{round} ({short}) {} by {} on {}{why}",
            self.kind.button(),
            self.what.asset,
            if self.given.is_empty() {
                String::new()
            } else {
                format!("[{}]", self.given)
            },
            self.by,
            self.at
        )
    }
}

/// The file of a folder.
pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// A verdict as one line of the file (no line end), its format first.
pub fn line(v: &Verdict) -> Result<String, String> {
    record_format::json_line(Format::Verdict, v)
}

/// Every verdict of the text of a file, oldest first. A line that does
/// not parse or is of another format is an error naming the line.
pub fn parse(text: &str) -> Result<Vec<Verdict>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            record_format::read_json(Format::Verdict, l).map_err(|e| format!("line {}: {e}", i + 1))
        })
        .collect()
}

/// Every verdict of a folder's file; none when there is no file.
pub fn read(dir: &Path) -> Result<Vec<Verdict>, String> {
    match std::fs::read_to_string(path(dir)) {
        Ok(t) => parse(&t).map_err(|e| format!("{}: {e}", path(dir).display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path(dir).display())),
    }
}

/// Adds verdicts at the end of a folder's file, made when it is not there.
pub fn append(dir: &Path, vs: &[Verdict]) -> Result<(), String> {
    for v in vs {
        let l = line(v)?;
        gp_evidence::jsonl::append(&path(dir), &l)
            .map_err(|e| format!("writing {}: {e}", path(dir).display()))?;
    }
    Ok(())
}

/// The verdict that stands on `asset` at version `sha`: the newest on that
/// asset and version. A verdict on another version of the asset does not
/// stand on this one: an agent's change ended it.
pub fn standing<'a>(vs: &'a [Verdict], asset: &str, sha: &str) -> Option<&'a Verdict> {
    vs.iter()
        .filter(|v| v.what.asset == asset && v.what.sha256 == sha)
        .max_by_key(|v| v.at_ms)
}

/// Whether the version `sha` of `asset` is approved (approved, kept or
/// locked) by a verdict that stands.
pub fn approved(vs: &[Verdict], asset: &str, sha: &str) -> bool {
    standing(vs, asset, sha).is_some_and(|v| v.kind.approves())
}

/// The person's rejections of candidates (GitHub issue 276):
/// `candidate_review`'s reject, a refuse verdict given on its own with
/// `gp theme verdict give`. Each refuse verdict of the person on a pose or
/// an element that is not the copy of a line of the run's old verdict
/// file (such a copy has its line's time, one of `run_at`) and not read
/// from a record. The pending list and `candidate_show` read them to show
/// the candidate as rejected.
pub fn rejections<'a>(vs: &'a [Verdict], run_at: &BTreeSet<u64>) -> Vec<&'a Verdict> {
    vs.iter()
        .filter(|v| v.kind == Kind::Refuse && v.by_person())
        .filter(|v| v.what.asset.starts_with("pose/") || v.what.asset.starts_with("element/"))
        .filter(|v| v.given != "record" && v.given != "test")
        .filter(|v| !run_at.contains(&v.at_ms))
        .collect()
}

/// The verdicts on `asset` that ended: those on a version other than
/// `sha`, the one it is now.
pub fn ended<'a>(vs: &'a [Verdict], asset: &str, sha: &str) -> Vec<&'a Verdict> {
    vs.iter()
        .filter(|v| v.what.asset == asset && v.what.sha256 != sha)
        .collect()
}

/// The version of a picture record that an approval of it names: a pose's
/// approved picture, an element's prompt result, else the hash of its
/// approved outputs (each `FILE SHA` line, sorted). None when it is not
/// approved.
pub fn approved_version(p: &Picture) -> Option<String> {
    let a = p.approved.as_ref()?;
    if !a.picture.is_empty() {
        return Some(a.picture.clone());
    }
    if let Some(Source::Prompt(pr)) = &p.source
        && !pr.result.is_empty()
    {
        return Some(pr.result.clone());
    }
    outputs_version(
        a.outputs
            .iter()
            .map(|o| (o.file.as_str(), o.sha256.as_str())),
    )
}

/// The hash a set of files makes as one version: each `FILE SHA` line,
/// sorted. None for no file.
pub fn outputs_version<'a>(files: impl Iterator<Item = (&'a str, &'a str)>) -> Option<String> {
    let mut lines: Vec<String> = files.map(|(f, s)| format!("{f} {s}\n")).collect();
    if lines.is_empty() {
        return None;
    }
    lines.sort();
    Some(sha256_hex(lines.concat().as_bytes()))
}

/// The approval-like facts a picture record holds, as verdicts: its
/// `[approved]` (approve), `[kept]` (keep), each `[[turned_down]]` (keep
/// on the picture kept, refuse on each turned down) and `[unapproved]`
/// (unlock). `asset` names it (`pose/CELL` or `element/ID`). Each is the
/// person's, given in the record.
pub fn of_record(asset: &str, p: &Picture) -> Vec<Verdict> {
    let mut out = Vec::new();
    let approved_ms = p.approved.as_ref().map_or(0, |a| a.at_ms);
    if let (Some(sha), Some(_)) = (approved_version(p), &p.approved) {
        out.push(Verdict::new(asset, &sha, Kind::Approve, "", OWNER, approved_ms).given("record"));
    }
    if let Some(k) = &p.kept {
        let sha = if k.picture.is_empty() {
            approved_version(p)
        } else {
            Some(k.picture.clone())
        };
        if let Some(sha) = sha {
            let mut v = Verdict::new(asset, &sha, Kind::Keep, &k.why, by_of(&k.by), approved_ms)
                .given("record");
            // The decision's own day, when it is one.
            if k.at.len() == 10 {
                v.at = k.at.clone();
            }
            out.push(v);
        }
    }
    for t in &p.turned_down {
        out.push(
            Verdict::new(asset, &t.kept, Kind::Keep, &t.words, by_of(&t.by), t.at_ms).given(
                if t.given.is_empty() {
                    "record"
                } else {
                    &t.given
                },
            ),
        );
        for sha in &t.pictures {
            out.push(
                Verdict::new(asset, sha, Kind::Refuse, &t.words, by_of(&t.by), t.at_ms).given(
                    if t.given.is_empty() {
                        "record"
                    } else {
                        &t.given
                    },
                ),
            );
        }
    }
    if let Some(u) = &p.unapproved {
        out.push(
            Verdict::new(
                asset,
                &u.picture,
                Kind::Unlock,
                &u.why,
                by_of(&u.by),
                u.at_ms,
            )
            .given(if u.given.is_empty() {
                "record"
            } else {
                &u.given
            }),
        );
    }
    out
}

/// A record's `by` as a judge: the person's words for themself are
/// `owner`.
fn by_of(by: &str) -> &str {
    match by.trim() {
        "" | "owner" | "the owner" | "person" => OWNER,
        "agent" => "agent",
        _ => OWNER,
    }
}

/// A line of a run's old verdict file (`RUN/verdicts.jsonl`, written by
/// the pending page and `gp theme pending say` before this type) as
/// verdicts: `approved` an approve, `sent_back` a request for changes on
/// each picture, `unapproved` an unlock, `kept_approved` a keep on the
/// picture kept and a refusal of each round turned down. None for a line
/// that is not one.
pub fn of_run_line(v: &Value) -> Vec<Verdict> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let asset = match (s("cell"), s("element")) {
        (c, _) if !c.is_empty() => pose(c),
        (_, e) if !e.is_empty() => element(e),
        _ => return Vec::new(),
    };
    let at_ms = v.get("at_ms").and_then(Value::as_u64).unwrap_or(0);
    let (words, given) = (s("words"), s("by"));
    let pics: Vec<(String, Option<u32>)> = v
        .get("pictures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let sha = p.get("sha256")?.as_str()?.to_owned();
            let round = p
                .get("round")
                .and_then(Value::as_u64)
                .and_then(|r| u32::try_from(r).ok());
            Some((sha, round))
        })
        .collect();
    let one = |sha: &str, round: Option<u32>, kind: Kind| {
        let v = Verdict::new(&asset, sha, kind, words, OWNER, at_ms).given(given);
        match round {
            Some(r) => v.round(r),
            None => v,
        }
    };
    let mut out = Vec::new();
    match s("kind") {
        "approved" => out.extend(pics.iter().map(|(s, r)| one(s, *r, Kind::Approve))),
        "sent_back" => out.extend(pics.iter().map(|(s, r)| one(s, *r, Kind::RequestChanges))),
        "unapproved" => out.extend(pics.iter().map(|(s, r)| one(s, *r, Kind::Unlock))),
        "kept_approved" => {
            if let Some(k) = v.get("kept") {
                let sha = k.get("sha256").and_then(Value::as_str).unwrap_or("");
                let round = k
                    .get("round")
                    .and_then(Value::as_u64)
                    .and_then(|r| u32::try_from(r).ok());
                if !sha.is_empty() {
                    out.push(one(sha, round, Kind::Keep));
                }
            }
            out.extend(pics.iter().map(|(s, r)| one(s, *r, Kind::Refuse)));
        }
        _ => {}
    }
    out
}

/// The key a verdict is the same fact by: what, kind, judge and time. A
/// migration adds a verdict only when no verdict with its key is there.
pub fn key(v: &Verdict) -> (What, Kind, String, u64) {
    (v.what.clone(), v.kind, v.by.clone(), v.at_ms)
}

/// The verdicts of `new` that are not in `have` (by [`key`], and an
/// approval from a record is the same fact as a line's approval of the
/// same version, whatever its time), in order, each once.
pub fn missing(have: &[Verdict], new: Vec<Verdict>) -> Vec<Verdict> {
    let mut seen: BTreeSet<_> = have.iter().map(key).collect();
    let mut facts: BTreeSet<(What, Kind)> = have.iter().map(|v| (v.what.clone(), v.kind)).collect();
    let mut out = Vec::new();
    for v in new {
        if v.given == "record" && facts.contains(&(v.what.clone(), v.kind)) {
            continue;
        }
        if seen.insert(key(&v)) {
            facts.insert((v.what.clone(), v.kind));
            out.push(v);
        }
    }
    out
}

/// Every picture record of a theme's source folder by its asset name:
/// the poses of its pose run (`pose-run/poses/CELL.toml`) and its
/// elements (`elements/ID.toml`), and a line for each file that can't be
/// read.
pub fn theme_records(src: &Path) -> (Vec<(String, Picture)>, Vec<String>) {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    let poses = src.join("pose-run").join("poses");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&poses)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|x| x == "toml")
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    files.sort();
    for f in files {
        let cell = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| crate::picture::read_pose_text(&t))
        {
            Ok(p) => out.push((pose(&cell), p)),
            Err(e) => unread.push(format!("{}: {e}", f.display())),
        }
    }
    let (elements, bad) = crate::element::read_all(src);
    unread.extend(bad);
    for r in &elements {
        out.push((element(&r.id), Picture::from_element(r)));
    }
    (out, unread)
}

/// What the check finds: each approval-like fact of the records with no
/// verdict, in a line.
pub fn unrecorded(records: &[(String, Picture)], vs: &[Verdict]) -> Vec<String> {
    let mut out = Vec::new();
    for (asset, p) in records {
        for v in of_record(asset, p) {
            let has = vs
                .iter()
                .any(|x| x.what == v.what && x.kind == v.kind && x.by == v.by);
            if !has {
                out.push(format!(
                    "{asset}: its record's {} of {} has no verdict",
                    v.kind.name(),
                    &v.what.sha256[..v.what.sha256.len().min(12)]
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Approval;
    use crate::pose::{TakenOff, TurnedDown};
    use serde_json::json;

    fn h(c: char) -> String {
        c.to_string().repeat(64)
    }

    #[test]
    fn a_verdict_is_one_line_with_its_format_first_and_reads_back() {
        let v = Verdict::new(
            &pose("FL01"),
            &h('a'),
            Kind::Approve,
            "",
            OWNER,
            1_796_760_100_000,
        )
        .given("page")
        .round(2);
        let l = line(&v).unwrap();
        assert!(
            l.starts_with(r#"{"format":"gp-verdict 1","what":{"asset":"pose/FL01""#),
            "{l}"
        );
        assert!(!l.contains("reason"), "{l}");
        assert_eq!(v.at, "2026-12-08");
        assert_eq!(parse(&format!("{l}\n\n")).unwrap(), vec![v]);
        let e =
            parse(r#"{"format":"gp-verdict 9","what":{"asset":"x","sha256":"y"}}"#).unwrap_err();
        assert!(
            e.starts_with("line 1:") && e.contains("gp-verdict 9"),
            "{e}"
        );
    }

    #[test]
    fn a_change_of_version_ends_the_verdict_on_the_old_one() {
        let a = pose("Y01");
        let vs = vec![
            Verdict::new(&a, &h('1'), Kind::Approve, "", OWNER, 10),
            Verdict::new(&a, &h('2'), Kind::RequestChanges, "his hat", OWNER, 20),
        ];
        assert!(approved(&vs, &a, &h('1')));
        assert!(!approved(&vs, &a, &h('2')));
        // An agent's change makes version 3: nothing stands on it.
        assert!(standing(&vs, &a, &h('3')).is_none());
        assert_eq!(ended(&vs, &a, &h('3')).len(), 2);
        // An unlock after the approval takes it off.
        let mut vs = vs;
        vs.push(Verdict::new(
            &a,
            &h('1'),
            Kind::Unlock,
            "the earlier reads better",
            OWNER,
            30,
        ));
        assert!(!approved(&vs, &a, &h('1')));
    }

    #[test]
    fn the_old_run_lines_become_verdicts() {
        let s = |c| h(c);
        let lines = [
            json!({"at_ms": 1, "kind": "approved", "cell": "FL01", "pictures": [{"sha256": s('a'), "round": 2}], "by": "page"}),
            json!({"at_ms": 2, "kind": "sent_back", "cell": "FL01", "pictures": [{"sha256": s('b'), "round": 1}, {"sha256": s('c'), "round": 3}], "words": "a weird target", "by": "page"}),
            json!({"at_ms": 3, "kind": "unapproved", "cell": "W02", "pictures": [{"sha256": s('d'), "round": 15}], "words": "the earlier", "by": "chat"}),
            json!({"at_ms": 4, "kind": "kept_approved", "element": "keg", "pictures": [{"sha256": s('e'), "round": 2}], "kept": {"sha256": s('f'), "round": 1}, "by": "page"}),
        ];
        let vs: Vec<Verdict> = lines.iter().flat_map(of_run_line).collect();
        let kinds: Vec<_> = vs.iter().map(|v| (v.what.asset.as_str(), v.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("pose/FL01", Kind::Approve),
                ("pose/FL01", Kind::RequestChanges),
                ("pose/FL01", Kind::RequestChanges),
                ("pose/W02", Kind::Unlock),
                ("element/keg", Kind::Keep),
                ("element/keg", Kind::Refuse),
            ]
        );
        assert!(vs.iter().all(Verdict::by_person));
        assert_eq!(vs[1].reason, "a weird target");
        assert_eq!((vs[0].given.as_str(), vs[0].round), ("page", Some(2)));
        assert!(of_run_line(&json!({"kind": "approved"})).is_empty());
    }

    /// GitHub issue 276: a refusal given on its own is a rejection; the
    /// copy of a run line's turned-down round, a record's and an agent's
    /// refusal are not.
    #[test]
    fn a_refusal_given_on_its_own_is_a_rejection() {
        let kept = json!({"at_ms": 4, "kind": "kept_approved", "element": "keg", "pictures": [{"sha256": h('e'), "round": 2}], "kept": {"sha256": h('f'), "round": 1}, "by": "chat"});
        let mut vs = of_run_line(&kept);
        let reject = Verdict::new(
            &pose("R01"),
            &h('a'),
            Kind::Refuse,
            "rejected: not him",
            OWNER,
            9,
        )
        .given("chat");
        vs.push(reject.clone());
        vs.push(Verdict::new(
            &pose("R01"),
            &h('b'),
            Kind::Refuse,
            "x",
            "agent",
            10,
        ));
        vs.push(Verdict::new(&pose("R01"), &h('c'), Kind::Refuse, "x", OWNER, 11).given("record"));
        vs.push(Verdict::new(
            &pose("R01"),
            &h('d'),
            Kind::RequestChanges,
            "x",
            OWNER,
            12,
        ));
        let run_at = BTreeSet::from([4]);
        assert_eq!(rejections(&vs, &run_at), vec![&reject]);
    }

    #[test]
    fn a_records_decisions_are_verdicts_and_the_check_names_any_without_one() {
        let p = Picture {
            id: "Y02".into(),
            approved: Some(Approval {
                at_ms: 5,
                picture: h('a'),
                outputs: Vec::new(),
                gp: String::new(),
            }),
            turned_down: vec![TurnedDown {
                by: "owner".into(),
                given: "page".into(),
                at: "2026-12-02".into(),
                at_ms: 9,
                words: "keep them".into(),
                kept: h('a'),
                pictures: vec![h('b')],
            }],
            unapproved: Some(TakenOff {
                by: "owner".into(),
                given: String::new(),
                at: "2026-12-03".into(),
                at_ms: 12,
                why: "reads worse".into(),
                picture: h('c'),
                approved_ms: 1,
            }),
            ..Picture::default()
        };
        let vs = of_record(&pose("Y02"), &p);
        let kinds: Vec<_> = vs.iter().map(|v| v.kind).collect();
        assert_eq!(
            kinds,
            [Kind::Approve, Kind::Keep, Kind::Refuse, Kind::Unlock]
        );
        let records = vec![(pose("Y02"), p)];
        assert_eq!(unrecorded(&records, &vs), Vec::<String>::new());
        let missing_one = unrecorded(&records, &vs[1..]);
        assert_eq!(missing_one.len(), 1);
        assert!(
            missing_one[0].contains("approve of aaaaaaaaaaaa"),
            "{missing_one:?}"
        );
    }

    #[test]
    fn a_migration_adds_each_fact_once() {
        let a = pose("Y01");
        let have = vec![Verdict::new(&a, &h('a'), Kind::Approve, "", OWNER, 7).given("page")];
        let new = vec![
            // The record's own approval of the same version: the same fact.
            Verdict::new(&a, &h('a'), Kind::Approve, "", OWNER, 5).given("record"),
            Verdict::new(&a, &h('b'), Kind::Refuse, "x", OWNER, 9),
            Verdict::new(&a, &h('b'), Kind::Refuse, "x", OWNER, 9),
        ];
        let m = missing(&have, new);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].kind, Kind::Refuse);
    }

    #[test]
    fn an_elements_version_is_its_outputs_when_it_has_no_picture() {
        let a = outputs_version([("b.png", "2"), ("a.png", "1")].into_iter()).unwrap();
        let b = outputs_version([("a.png", "1"), ("b.png", "2")].into_iter()).unwrap();
        assert_eq!(a, b);
        assert!(outputs_version(std::iter::empty()).is_none());
    }

    #[test]
    fn kinds_have_one_button_each_and_read_their_old_names() {
        let buttons: BTreeSet<_> = Kind::ALL.iter().map(|k| k.button()).collect();
        assert_eq!(buttons.len(), Kind::ALL.len());
        assert_eq!(Kind::named("SEND BACK"), Some(Kind::RequestChanges));
        assert_eq!(Kind::named("kept"), None);
        assert_eq!(Kind::named("keep"), Some(Kind::Keep));
        assert_eq!(Kind::named("unapproved"), Some(Kind::Unlock));
    }

    #[test]
    fn days_are_utc_dates() {
        assert_eq!(day_of_ms(0), "1970-01-01");
        assert_eq!(day_of_ms(951_782_400_000), "2000-02-29");
    }

    /// GitHub issue 298: a verdict keeps fields it does not know under
    /// `optional`, and still refuses one outside it.
    #[test]
    fn a_verdict_keeps_optional_fields_and_refuses_others() {
        let mut v = Verdict::new("pose/A01", &"a".repeat(64), Kind::Approve, "", OWNER, 5);
        let plain = line(&v).unwrap();
        assert!(!plain.contains("optional"), "{plain}");
        v.optional.insert(
            "shown".into(),
            serde_json::json!({"with": ["hall"], "scale": 4}),
        );
        let l = line(&v).unwrap();
        let back = parse(&l).unwrap();
        assert_eq!(back, [v.clone()]);
        assert_eq!(back[0].optional["shown"]["scale"], 4);
        assert_eq!(line(&back[0]).unwrap(), l);
        let bad = plain.replacen('{', "{\"shown\":1,", 1);
        assert!(parse(&bad).unwrap_err().contains("shown"), "{bad}");
    }
}
