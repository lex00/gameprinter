//! The format line of gp's records (GitHub issue 205): every record gp
//! reads and writes says what it is and which version of that, as
//! `format = "KIND N"` (a TOML record's first line) or `"format":"KIND N"`
//! (a JSON record's or a JSON line's first field).
//!
//! A reader takes a record through [`read_toml`], [`read_json`] or
//! [`take`]: a record with no format line is version 1 of its kind, so a
//! file written before the line still reads, and a record of another kind
//! or of a version this gp does not know is refused with its name, never
//! read as something it is not. A writer puts the line on with
//! [`toml_text`], [`json_line`] or [`stamp`], so an old record gets it the
//! next time it is written. `gp theme migrate` adds it to a theme's records
//! that have none ([`migrate_text`]), and [`kind_of`] names a record
//! file's kind.
//!
//! The kinds and their versions are here, in one place, so a later
//! version of one is one more number and one step of [`migrate_text`].

use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The kinds of record gp reads and writes with a format line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A pose's record, `pose-run/poses/CELL.toml`.
    Pose,
    /// A line of a pose's candidates, `pose-run/poses/CELL.candidates.jsonl`.
    PoseCandidate,
    /// An element's record, `THEME-src/elements/ID.toml`.
    Element,
    /// A line of an element's candidates, `elements/ID.candidates.jsonl`.
    ElementCandidate,
    /// A line of a run's ledger of paid calls, `ledger.jsonl` and its parts.
    Ledger,
    /// An actor's record.
    Actor,
    /// A behaviour's record, `THEME-src/behaviours/NAME.toml` (GitHub
    /// issue 169).
    Behaviour,
    /// A room's record.
    Room,
    /// A card: an ask the page shows with its buttons,
    /// `$GP_HOME/work/asks/ID.json`.
    Card,
    /// A row of a game's quest log, `$GP_HOME/mechanics/GAME/queue.json`.
    Row,
    /// A theme's own settings, `THEME-src/theme.toml`.
    Theme,
    /// A sound's record, `THEME-src/sounds/ID.toml` (GitHub issue 179).
    Sound,
    /// A line of the person's and the checks' verdicts,
    /// `THEME-src/verdicts.jsonl` (and a game's `verdicts.jsonl`, its
    /// locked looks'; GitHub issue 209).
    Verdict,
    /// A view's record, `THEME-src/views/NAME.toml`: how a place in the
    /// game's terms becomes a place on the screen (GitHub issue 296).
    View,
    /// A per-line layer's record, `THEME-src/line-layers/NAME.toml`: a
    /// picture drawn line by line, each with its own source row, scale and
    /// shift (GitHub issue 296).
    LineLayer,
    /// A game's data layer for one set of its ROMs, `GAME/data/SET.toml`:
    /// the board's names for each body and room, which no actor or room
    /// record holds (GitHub issue 296).
    Data,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 16] = [
        Kind::Pose,
        Kind::PoseCandidate,
        Kind::Element,
        Kind::ElementCandidate,
        Kind::Ledger,
        Kind::Actor,
        Kind::Behaviour,
        Kind::Room,
        Kind::Card,
        Kind::Row,
        Kind::Theme,
        Kind::Sound,
        Kind::Verdict,
        Kind::View,
        Kind::LineLayer,
        Kind::Data,
    ];

    /// The kind's name, the format line's first word.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Pose => "gp-pose",
            Kind::PoseCandidate => "gp-pose-candidate",
            Kind::Element => "gp-element",
            Kind::ElementCandidate => "gp-element-candidate",
            Kind::Ledger => "gp-ledger",
            Kind::Actor => "gp-actor",
            Kind::Behaviour => "gp-behaviour",
            Kind::Room => "gp-room",
            Kind::Card => "gp-card",
            Kind::Row => "gp-row",
            Kind::Theme => "gp-theme",
            Kind::Sound => "gp-sound",
            Kind::Verdict => "gp-verdict",
            Kind::View => "gp-view",
            Kind::LineLayer => "gp-line-layer",
            Kind::Data => "gp-data",
        }
    }

    /// The version this gp writes, the newest it reads. Version 2 of a
    /// pose's and an element's record is the one picture record
    /// (gp-theme-records' `picture`; GitHub issue 206), the same type for
    /// both; `gp theme migrate` rewrites a version 1 record to it.
    /// Version 2 of an actor's and a room's record is the one in the
    /// game's terms (GitHub issue 296): gp-theme-records writes a record
    /// at version 1 until it holds something only version 2 has. So are
    /// a view's and a data layer's, whose version 2 places what is drawn
    /// (GitHub issue 310), and a per-line layer's, whose version 2 is a
    /// plane (GitHub issue 329) and version 3 one that turns (GitHub issue
    /// 341). A view's version 3 is a camera that moves and turns (GitHub
    /// issue 326), and version 4 lanes at any angle (GitHub issue 342).
    pub fn current(self) -> u32 {
        match self {
            Kind::View => 4,
            Kind::LineLayer => 3,
            Kind::Pose | Kind::Element | Kind::Actor | Kind::Room | Kind::Data => 2,
            _ => 1,
        }
    }

    /// The kind a name is, when it is one.
    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// The format line's value this gp writes: `gp-pose 2`.
    pub fn line(self) -> String {
        self.line_of(self.current())
    }

    /// The format line's value of version `n`: `gp-pose 1`.
    pub fn line_of(self, n: u32) -> String {
        format!("{} {n}", self.name())
    }

    /// Whether a record of the kind with no format line is read as version
    /// 1 and counted apart, not missing (GitHub issue 289): a ledger is the
    /// account of the calls made, and its lines from before the format
    /// line are that history as it was written.
    pub fn old_reads_as_first(self) -> bool {
        self == Kind::Ledger
    }

    /// Whether a record of the kind is a file of lines, one record a line.
    pub fn is_lines(self) -> bool {
        matches!(
            self,
            Kind::PoseCandidate | Kind::ElementCandidate | Kind::Ledger | Kind::Verdict
        )
    }
}

/// The key the format is kept under.
pub const KEY: &str = "format";

/// The version of a record of `kind` whose format value is `found` (None:
/// it has none, which is version 1), or why it is refused: a value that is
/// not `KIND N`, another kind, or a version this gp does not read. The
/// error names what was found.
pub fn version(kind: Kind, found: Option<&str>) -> Result<u32, String> {
    let Some(f) = found else {
        return Ok(1);
    };
    let (name, n) = f.trim().rsplit_once(' ').ok_or_else(|| {
        format!(
            "its format is {f:?}, not `KIND N`; this gp reads {}",
            kind.line()
        )
    })?;
    let n: u32 = n.parse().map_err(|_| {
        format!(
            "its format is {f:?}, not `KIND N`; this gp reads {}",
            kind.line()
        )
    })?;
    if name != kind.name() {
        return Err(format!(
            "its format is {f:?}, a {name} record, not a {} one",
            kind.name()
        ));
    }
    if n == 0 || n > kind.current() {
        return Err(format!(
            "its format is {f:?}, a version this gp does not read (it reads {} 1 to {}): a newer gp wrote it",
            kind.name(),
            kind.current()
        ));
    }
    Ok(n)
}

/// The version of a JSON record with its `format` field taken out, so the
/// rest reads as it did before the field was there.
pub fn take(kind: Kind, v: &mut Value) -> Result<u32, String> {
    let Some(o) = v.as_object_mut() else {
        return version(kind, None);
    };
    match o.remove(KEY) {
        None => version(kind, None),
        Some(Value::String(f)) => version(kind, Some(&f)),
        Some(other) => Err(format!(
            "its format is {other}, not a string `KIND N`; this gp reads {}",
            kind.line()
        )),
    }
}

/// Puts this gp's format line on a JSON record, first among its fields
/// where the map keeps an order, over any it had.
pub fn stamp(kind: Kind, v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        o.insert(KEY.to_owned(), Value::String(kind.line()));
    }
}

/// A TOML record's text read as `T`, its format line checked and taken out
/// first (so a type that refuses unknown fields reads it too).
pub fn read_toml<T: DeserializeOwned>(kind: Kind, text: &str) -> Result<T, String> {
    let mut t: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    match t.remove(KEY) {
        None => version(kind, None)?,
        Some(toml::Value::String(f)) => version(kind, Some(&f))?,
        Some(other) => {
            return Err(format!(
                "its format is {other}, not a string `KIND N`; this gp reads {}",
                kind.line()
            ));
        }
    };
    t.try_into::<T>()
        .map_err(|e| e.to_string().trim_end().to_owned())
}

/// A record's text as TOML: the format line, then the record.
pub fn toml_text<T: Serialize>(kind: Kind, r: &T) -> Result<String, String> {
    toml_text_of(kind, kind.current(), r)
}

/// A record's text as TOML at version `n` of its kind: the format line,
/// then the record. For a writer that keeps an older version of a record
/// it can't yet write as the current one.
pub fn toml_text_of<T: Serialize>(kind: Kind, n: u32, r: &T) -> Result<String, String> {
    let body = toml::to_string(r).map_err(|e| e.to_string())?;
    Ok(format!("{KEY} = \"{}\"\n{body}", kind.line_of(n)))
}

/// A TOML record's text as its version and its table with the format line
/// taken out: for a reader that reads each version as its own type.
pub fn toml_table(kind: Kind, text: &str) -> Result<(u32, toml::Table), String> {
    let mut t: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
    let n = match t.remove(KEY) {
        None => version(kind, None)?,
        Some(toml::Value::String(f)) => version(kind, Some(&f))?,
        Some(other) => {
            return Err(format!(
                "its format is {other}, not a string `KIND N`; this gp reads {}",
                kind.line()
            ));
        }
    };
    Ok((n, t))
}

/// A JSON record (or one line of a file of them) read as `T`, its format
/// field checked and taken out first.
pub fn read_json<T: DeserializeOwned>(kind: Kind, text: &str) -> Result<T, String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    take(kind, &mut v)?;
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// A record as one line of JSON (no line end), its format field first.
pub fn json_line<T: Serialize>(kind: Kind, r: &T) -> Result<String, String> {
    let body = serde_json::to_string(r).map_err(|e| e.to_string())?;
    Ok(with_json_format(kind, &body))
}

/// One line of JSON text with `"format":"KIND N"` put first, every other
/// byte as it was. A line that is not an object is given back as it is.
fn with_json_format(kind: Kind, line: &str) -> String {
    let Some(rest) = line.strip_prefix('{') else {
        return line.to_owned();
    };
    let field = format!("\"{KEY}\":\"{}\"", kind.line());
    if rest.trim_start().starts_with('}') {
        format!("{{{field}{rest}")
    } else {
        format!("{{{field},{rest}")
    }
}

/// The kind of a record file by where it is in a game's or a theme's
/// folder (`path` relative to it, or whole): a pose's record or
/// candidates in a `poses` folder, an element's record or candidates in an
/// `elements` folder, an actor's record in an `actors` folder, a room's
/// in a `rooms` folder, a theme's
/// settings (`theme.toml` in a `-src` folder), a theme's verdicts
/// (`verdicts.jsonl` in a `-src` folder), and a ledger
/// (`ledger.jsonl`, `ledger-*.jsonl`).
/// None for any other file.
pub fn kind_of(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|p| p.to_str())
        .unwrap_or("");
    if name == "ledger.jsonl" || (name.starts_with("ledger-") && name.ends_with(".jsonl")) {
        return Some(Kind::Ledger);
    }
    let cand = name.ends_with(".candidates.jsonl");
    let record = name.ends_with(".toml");
    match parent {
        "poses" if cand => Some(Kind::PoseCandidate),
        "poses" if record => Some(Kind::Pose),
        "elements" if cand => Some(Kind::ElementCandidate),
        "elements" if record => Some(Kind::Element),
        "actors" if record => Some(Kind::Actor),
        "behaviours" if record => Some(Kind::Behaviour),
        "rooms" if record => Some(Kind::Room),
        "sounds" if record => Some(Kind::Sound),
        "views" if record => Some(Kind::View),
        "line-layers" if record => Some(Kind::LineLayer),
        "data" if record => Some(Kind::Data),
        p if name == "theme.toml" && p.ends_with("-src") => Some(Kind::Theme),
        p if name == "verdicts.jsonl" && p.ends_with("-src") => Some(Kind::Verdict),
        _ => None,
    }
}

/// What a record file says of its format: each record in it with no line,
/// and each it refuses with why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The records with no format line: 1 for a whole-file record, and
    /// for a file of lines the lines' numbers, from 1.
    pub missing: Vec<usize>,
    /// The records with no format line of a kind whose old records read
    /// as version 1 ([`Kind::old_reads_as_first`]), by number as above:
    /// read, and listed apart, not missing.
    pub first: Vec<usize>,
    /// The records refused, by number as above, with why.
    pub refused: Vec<(usize, String)>,
    /// The records with a line this gp reads.
    pub lined: usize,
    /// In a file of lines, the lines that do not parse as JSON (two lines
    /// run together by a run cut off while it wrote), with why: no record
    /// a reader takes, so neither missing nor refused, and left as they
    /// are.
    pub unreadable: Vec<(usize, String)>,
}

impl Found {
    /// Whether every record in the file has a format line this gp reads.
    pub fn ok(&self) -> bool {
        self.missing.is_empty() && self.refused.is_empty()
    }
}

/// The format of each record in a file of `kind`, from its text. A file
/// that does not parse is refused with why; in a file of lines, a line
/// that does not parse is unreadable and an empty line is skipped.
pub fn survey(kind: Kind, text: &str) -> Found {
    let mut f = Found::default();
    let mut one = |n: usize, found: Result<Option<String>, String>| match found {
        Ok(None) if kind.old_reads_as_first() => f.first.push(n),
        Ok(None) => f.missing.push(n),
        Ok(Some(line)) => match version(kind, Some(&line)) {
            Ok(_) => f.lined += 1,
            Err(e) => f.refused.push((n, e)),
        },
        Err(e) if e.starts_with(NO_PARSE) && kind.is_lines() => f.unreadable.push((n, e)),
        Err(e) => f.refused.push((n, e)),
    };
    if kind.is_lines() {
        for (i, l) in text.lines().enumerate() {
            if !l.trim().is_empty() {
                one(i + 1, json_format(l));
            }
        }
    } else if text.trim_start().starts_with('{') {
        one(1, json_format(text));
    } else {
        one(1, toml_format(text));
    }
    f
}

/// How a reason for a text that does not parse starts.
const NO_PARSE: &str = "it does not parse: ";

fn json_format(text: &str) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{NO_PARSE}{e}"))?;
    match v.get(KEY) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(other) => Err(format!("its format is {other}, not a string `KIND N`")),
    }
}

fn toml_format(text: &str) -> Result<Option<String>, String> {
    let t: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| format!("{NO_PARSE}{}", e.to_string().trim_end()))?;
    match t.get(KEY) {
        None => Ok(None),
        Some(toml::Value::String(s)) => Ok(Some(s.clone())),
        Some(other) => Err(format!("its format is {other}, not a string `KIND N`")),
    }
}

/// A record file's text given its format line: from version 1 with no
/// line to version 1 with it (a later version's rewrite, such as a pose's
/// or an element's record to the picture record, is gp-theme-records'). Every record with no format line gets
/// this gp's, as the first line of a TOML record and the first field of a
/// JSON one, and no other byte changes. None when nothing changes. A
/// record this gp refuses is an error naming it, and nothing is changed.
/// A line that does not parse ([`Found::unreadable`]) stays as it is.
pub fn migrate_text(kind: Kind, text: &str) -> Result<Option<String>, String> {
    let found = survey(kind, text);
    if let Some((n, why)) = found.refused.first() {
        return Err(if kind.is_lines() {
            format!("line {n}: {why}")
        } else {
            why.clone()
        });
    }
    let missing: Vec<usize> = found.missing.iter().chain(&found.first).copied().collect();
    if missing.is_empty() {
        return Ok(None);
    }
    if !kind.is_lines() {
        if text.trim_start().starts_with('{') {
            let at = text.len() - text.trim_start().len();
            let (lead, body) = text.split_at(at);
            let rest = &body[1..];
            let field = format!("\"{KEY}\": \"{}\"", kind.line_of(1));
            let sep = if rest.trim_start().starts_with('}') {
                ""
            } else {
                ","
            };
            // A pretty record keeps its first field's indent.
            let indent = rest
                .strip_prefix('\n')
                .map(|r| &r[..r.len() - r.trim_start_matches([' ', '\t']).len()]);
            return Ok(Some(match indent {
                Some(ind) if !ind.is_empty() => format!("{lead}{{\n{ind}{field}{sep}{rest}"),
                _ => format!("{lead}{{{field}{sep}{rest}"),
            }));
        }
        return Ok(Some(format!("{KEY} = \"{}\"\n{text}", kind.line_of(1))));
    }
    let mut out = String::with_capacity(text.len() + missing.len() * 32);
    for (i, l) in text.split_inclusive('\n').enumerate() {
        if missing.contains(&(i + 1)) {
            out.push_str(&with_json_format(kind, l));
        } else {
            out.push_str(l);
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Made {
        cell: String,
        #[serde(default)]
        round: u32,
    }

    #[test]
    fn a_record_with_no_line_is_version_one() {
        let r: Made = read_toml(Kind::Pose, "cell = \"A01\"\n").unwrap();
        assert_eq!(r.cell, "A01");
        let r: Made = read_json(Kind::PoseCandidate, r#"{"cell":"A01","round":2}"#).unwrap();
        assert_eq!(r.round, 2);
    }

    #[test]
    fn a_record_with_its_line_reads_with_a_type_that_refuses_unknown_fields() {
        let r: Made = read_toml(Kind::Pose, "format = \"gp-pose 1\"\ncell = \"A01\"\n").unwrap();
        assert_eq!(r.cell, "A01");
        let r: Made = read_json(
            Kind::PoseCandidate,
            r#"{"format":"gp-pose-candidate 1","cell":"A01"}"#,
        )
        .unwrap();
        assert_eq!(r.cell, "A01");
    }

    #[test]
    fn an_unknown_version_is_refused_with_its_name() {
        let e =
            read_toml::<Made>(Kind::Pose, "format = \"gp-pose 7\"\ncell = \"A01\"\n").unwrap_err();
        assert!(e.contains("\"gp-pose 7\""), "{e}");
        assert!(e.contains("does not read"), "{e}");
        let e =
            read_json::<Made>(Kind::Ledger, r#"{"format":"gp-ledger 2","cell":"x"}"#).unwrap_err();
        assert!(e.contains("\"gp-ledger 2\""), "{e}");
        let e = version(Kind::Row, Some("gp-row 0")).unwrap_err();
        assert!(e.contains("\"gp-row 0\""), "{e}");
    }

    #[test]
    fn another_kind_or_a_line_not_kind_n_is_refused_with_its_name() {
        let e = read_toml::<Made>(Kind::Pose, "format = \"gp-element 1\"\ncell = \"A01\"\n")
            .unwrap_err();
        assert!(
            e.contains("\"gp-element 1\"") && e.contains("gp-element record"),
            "{e}"
        );
        let e = version(Kind::Card, Some("card")).unwrap_err();
        assert!(e.contains("\"card\""), "{e}");
        let mut v: Value = serde_json::from_str(r#"{"format":3}"#).unwrap();
        assert!(take(Kind::Card, &mut v).unwrap_err().contains('3'));
    }

    #[test]
    fn a_written_record_carries_its_line_first_and_reads_back() {
        let m = Made {
            cell: "A01".into(),
            round: 3,
        };
        let t = toml_text(Kind::Pose, &m).unwrap();
        assert!(t.starts_with("format = \"gp-pose 2\"\n"), "{t}");
        let one = toml_text_of(Kind::Pose, 1, &m).unwrap();
        assert!(one.starts_with("format = \"gp-pose 1\"\n"), "{one}");
        assert_eq!(toml_table(Kind::Pose, &one).unwrap().0, 1);
        assert_eq!(read_toml::<Made>(Kind::Pose, &t).unwrap(), m);
        let j = json_line(Kind::PoseCandidate, &m).unwrap();
        assert!(j.starts_with(r#"{"format":"gp-pose-candidate 1","#), "{j}");
        assert_eq!(read_json::<Made>(Kind::PoseCandidate, &j).unwrap(), m);
        let mut v = serde_json::json!({"id": "a-1"});
        stamp(Kind::Card, &mut v);
        assert_eq!(v["format"], "gp-card 1");
        assert_eq!(take(Kind::Card, &mut v), Ok(1));
        assert_eq!(v, serde_json::json!({"id": "a-1"}));
    }

    #[test]
    fn migrate_adds_the_line_and_changes_no_other_byte() {
        let toml = "cell = \"A01\"\n\n[recipe]\nedge = \"model\"\n";
        let out = migrate_text(Kind::Pose, toml).unwrap().unwrap();
        assert_eq!(out, format!("format = \"gp-pose 1\"\n{toml}"));
        assert_eq!(migrate_text(Kind::Pose, &out).unwrap(), None);

        let lines = "{\"a\":1}\n{\"format\":\"gp-ledger 1\",\"a\":2}\n\n{}\n";
        let out = migrate_text(Kind::Ledger, lines).unwrap().unwrap();
        assert_eq!(
            out,
            "{\"format\":\"gp-ledger 1\",\"a\":1}\n{\"format\":\"gp-ledger 1\",\"a\":2}\n\n{\"format\":\"gp-ledger 1\"}\n"
        );
        assert_eq!(migrate_text(Kind::Ledger, &out).unwrap(), None);
        // A last line with no line end keeps having none.
        let out = migrate_text(Kind::Ledger, "{\"a\":1}").unwrap().unwrap();
        assert_eq!(out, "{\"format\":\"gp-ledger 1\",\"a\":1}");

        let pretty = "{\n  \"id\": \"a-1\"\n}";
        let out = migrate_text(Kind::Card, pretty).unwrap().unwrap();
        assert_eq!(out, "{\n  \"format\": \"gp-card 1\",\n  \"id\": \"a-1\"\n}");
        assert_eq!(migrate_text(Kind::Card, &out).unwrap(), None);
    }

    #[test]
    fn migrate_refuses_a_file_with_an_unknown_version_and_changes_nothing() {
        let lines = "{\"a\":1}\n{\"format\":\"gp-ledger 9\",\"a\":2}\n";
        let e = migrate_text(Kind::Ledger, lines).unwrap_err();
        assert!(
            e.starts_with("line 2:") && e.contains("\"gp-ledger 9\""),
            "{e}"
        );
        let e = migrate_text(Kind::Element, "format = \"gp-element 3\"\nid = \"x\"\n").unwrap_err();
        assert!(e.contains("\"gp-element 3\""), "{e}");
    }

    #[test]
    fn record_files_are_known_by_where_they_are() {
        let k = |p: &str| kind_of(Path::new(p));
        assert_eq!(k("x-src/pose-run/poses/A01.toml"), Some(Kind::Pose));
        assert_eq!(
            k("x-src/pose-run/poses/A01.candidates.jsonl"),
            Some(Kind::PoseCandidate)
        );
        assert_eq!(k("x-src/elements/tap.toml"), Some(Kind::Element));
        assert_eq!(
            k("x-src/elements/tap.candidates.jsonl"),
            Some(Kind::ElementCandidate)
        );
        assert_eq!(k("x-src/pose-run/ledger.jsonl"), Some(Kind::Ledger));
        assert_eq!(
            k("x-src/pose-run/ledger-2026-11-b.jsonl"),
            Some(Kind::Ledger)
        );
        assert_eq!(k("x-src/pose-run/poses/A01.refs.json"), None);
        assert_eq!(k("x-src/elements/proved/tap.jsonl"), None);
        assert_eq!(k("x/package.toml"), None);
        assert_eq!(k("x-src/verdicts.jsonl"), Some(Kind::Verdict));
        assert_eq!(k("x-src/pose-run/verdicts.jsonl"), None);
    }

    #[test]
    fn survey_names_each_record_with_no_line_and_each_refused() {
        let f = survey(
            Kind::Ledger,
            "{\"a\":1}\n{\"format\":\"gp-ledger 1\"}\nnot json\n{\"format\":\"gp-ledger 4\"}\n",
        );
        assert_eq!((&f.missing, &f.first), (&vec![], &vec![1]));
        assert_eq!(f.lined, 1);
        assert_eq!(f.unreadable.len(), 1);
        assert_eq!(f.unreadable[0].0, 3);
        assert_eq!(f.refused.len(), 1);
        assert_eq!(f.refused[0].0, 4);
        assert!(f.refused[0].1.contains("\"gp-ledger 4\""));
        assert!(!f.ok());
        // Two lines run together are left as they are; the rest get the line.
        let out = migrate_text(Kind::Ledger, "{\"a\":1}{\"a\":2}\n{\"a\":3}\n")
            .unwrap()
            .unwrap();
        assert_eq!(
            out,
            "{\"a\":1}{\"a\":2}\n{\"format\":\"gp-ledger 1\",\"a\":3}\n"
        );
        assert!(!survey(Kind::Pose, "cell = ").ok());
        assert!(survey(Kind::Pose, "format = \"gp-pose 1\"\ncell = \"A\"\n").ok());
    }

    /// GitHub issue 289: a ledger's lines from before the format line read
    /// as its first format and are listed apart, so the file is no
    /// failure; a line of a newer format still is. Another kind's record
    /// with no line is still missing.
    #[test]
    fn a_ledger_line_with_no_format_reads_as_the_first_and_a_newer_one_fails() {
        let old = "{\"cell\":\"A01\"}\n{\"format\":\"gp-ledger 1\",\"cell\":\"A02\"}\n{\"cell\":\"A03\"}\n";
        let f = survey(Kind::Ledger, old);
        assert_eq!(
            (f.first.clone(), f.missing.clone(), f.lined),
            (vec![1, 3], vec![], 1)
        );
        assert!(f.ok(), "{f:?}");
        // Each reads as version 1, as a reader takes it.
        for l in old.lines() {
            let mut v: Value = serde_json::from_str(l).unwrap();
            assert_eq!(take(Kind::Ledger, &mut v), Ok(1));
        }
        let newer = format!("{old}{{\"format\":\"gp-ledger 2\",\"cell\":\"A04\"}}\n");
        let f = survey(Kind::Ledger, &newer);
        assert_eq!(f.refused.len(), 1, "{f:?}");
        assert!(
            f.refused[0].1.contains("a version this gp does not read"),
            "{f:?}"
        );
        assert!(!f.ok());
        let f = survey(Kind::PoseCandidate, "{\"sha256\":\"a\"}\n");
        assert_eq!((f.missing, f.first), (vec![1], vec![]));
    }
}
