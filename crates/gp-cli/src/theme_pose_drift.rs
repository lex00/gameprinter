//! `gp theme pose drift`: what differs between a theme's run folder in
//! the home and the copy of it in the theme's source folder in the games
//! repo (`GAME/themes/THEME-src/pose-run`; GitHub issue 129).
//!
//! The source is the truth for approved poses and the home is working
//! space, so the two come apart, and this command says where: each pose's
//! record field by field, the records one place has and the other lacks,
//! the kept pictures one place has and the other lacks, and the run's
//! whole files (`ledger.jsonl`, `plan.json`, `sheets/sheets.json` and the
//! prompt layers). It reads both folders and writes nothing.
//!
//! The rules for pictures. The home has a picture when it keeps it as
//! `kept/SHA.png` or as a candidate's picture, `poses/CELL/SHA.png`: the
//! source keeps a pose's picked picture under `kept/` and the home under
//! the pose. A picture of the original's shape, a reference tagged `orig`
//! or `outline`, belongs in the home only: there it is expected and
//! counted apart, and in the source it is a difference of its own kind.
//!
//! A kept picture one place has and the other lacks is a difference when
//! a pose's record in that place names it. One that no record there names
//! is no part of the truth and no difference: the home keeps references
//! of its own and leftovers of work, and the source keeps the pictures of
//! calls its candidates' lines and ledger still name. Those are counted
//! apart, for each place, with how many something else still names. Each
//! kept picture of either place that no record there names is listed too
//! with what else names it, for a person who clears the folder.
//!
//! A record is read by [`gp_mcp::pose::read`], the reader every pose
//! command uses, and compared as the fields that type writes. A key the
//! type does not know is not compared.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_pose_carry::Carried;

/// How many kept pictures that no record names the text lists for each
/// place, and how many fields of a whole file. The JSON lists all.
const SHOWN: usize = 10;

/// How many characters of a value a line shows.
const WIDTH: usize = 48;

/// What the home's run is called in a line, and the repo's copy.
const HOME: &str = "the home's run";
const REPO: &str = "the theme's source";

/// One field of a record that differs, with both values shortened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Field {
    /// The field by its path in the record: `prompt`, `kept.why`,
    /// `approved_recipe.references[1].sha256`.
    pub(crate) field: String,
    pub(crate) home: String,
    pub(crate) repo: String,
}

/// A pose whose two records differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Differs {
    pub(crate) cell: String,
    pub(crate) fields: Vec<Field>,
}

/// The pose records of both places, compared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Records {
    /// How many poses have a record in either place.
    pub(crate) cells: usize,
    /// How many have the same record in both.
    pub(crate) same: usize,
    pub(crate) differ: Vec<Differs>,
    /// The poses approved in the home whose record the source lacks.
    pub(crate) home_only: Vec<String>,
    pub(crate) repo_only: Vec<String>,
    /// The poses with a record in the home only that are not approved
    /// there: work in progress, which the source is not meant to have, so
    /// no difference.
    pub(crate) home_working: Vec<String>,
}

impl Records {
    /// How many poses' records are not the same in both places.
    pub(crate) fn count(&self) -> usize {
        self.differ.len() + self.home_only.len() + self.repo_only.len()
    }
}

/// A kept picture one place has and the other lacks, with the poses whose
/// records in that place name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Named {
    pub(crate) sha256: String,
    pub(crate) by: Vec<String>,
}

/// The kept pictures one place has and the other lacks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Pictures {
    /// Those a record in that place names: each is a difference.
    pub(crate) named: Vec<Named>,
    /// Those no record in that place names, by sha256: no difference.
    pub(crate) unnamed: Vec<String>,
}

impl Pictures {
    /// How many are a difference: those a record in that place names.
    fn count(&self) -> usize {
        self.named.len()
    }
}

/// A picture of the original's shape that the theme's source keeps: a
/// reference some record or candidate's line tags `orig` or `outline`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Shape {
    pub(crate) sha256: String,
    /// `orig` or `outline`.
    pub(crate) kind: String,
    /// The poses whose records name it, in either place.
    pub(crate) by: Vec<String>,
}

/// A kept picture of the theme's source that no record there names, with
/// what else there still names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Unnamed {
    pub(crate) sha256: String,
    /// Whether the home has the picture too.
    pub(crate) in_home: bool,
    /// What else in the theme's source names it: a pose's candidates'
    /// lines, the ledger, a pose's `refs.json`, a file of `refs/` with
    /// the same bytes, an element record's input. Empty when nothing gp
    /// reads does.
    pub(crate) named_else: Vec<String>,
}

/// A kept picture of the home's run that no record there names, with
/// what else still names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct HomeUnnamed {
    pub(crate) sha256: String,
    /// Whether the theme's source keeps the picture too.
    pub(crate) in_source: bool,
    /// What else names it: in the home's run a pose's candidates' lines,
    /// the ledger, a pose's `refs.json` or a file of `refs/` with the
    /// same bytes, and an element record's input in the theme's source.
    /// Empty when nothing gp reads does.
    pub(crate) named_else: Vec<String>,
}

/// One whole file of both places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Whole {
    pub(crate) file: String,
    /// `same`, `differ`, `home_missing`, `repo_missing` or `both_missing`.
    pub(crate) state: String,
    /// The file's lines in the home's run and in the theme's source, when
    /// it is there.
    pub(crate) home_lines: Option<usize>,
    pub(crate) repo_lines: Option<usize>,
    /// For a JSON file that reads in both places and differs: each value
    /// that differs, by its path.
    pub(crate) fields: Vec<Field>,
}

impl Whole {
    fn drifted(&self) -> bool {
        !matches!(self.state.as_str(), "same" | "both_missing")
    }
}

/// All that differs between the two places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Drift {
    pub(crate) home: PathBuf,
    pub(crate) repo: PathBuf,
    pub(crate) records: Records,
    /// How many kept pictures both places have. The home has a picture as
    /// `kept/SHA.png` or as a candidate's picture, `poses/CELL/SHA.png`.
    pub(crate) kept_both: usize,
    pub(crate) kept_home_only: Pictures,
    pub(crate) kept_repo_only: Pictures,
    /// Kept pictures of the original's shape that the home has and the
    /// source lacks, each a reference some record or candidate's line
    /// tags `orig`. No such picture is kept in the source, so these are
    /// expected and are no difference: `gp theme pose refs` makes them
    /// again from the ROM.
    pub(crate) originals_home_only: Vec<Named>,
    /// The same for references tagged `outline`.
    pub(crate) outlines_home_only: Vec<Named>,
    /// Pictures of the original's shape that the source keeps: each is a
    /// difference of its own kind.
    pub(crate) shapes_in_source: Vec<Shape>,
    /// The kept pictures of the source that no record there names,
    /// whether the home has them or not, each with what else names it.
    /// A list for a person who clears the source, and no difference.
    pub(crate) source_unnamed: Vec<Unnamed>,
    /// The same for the home's run: its kept pictures (`kept/SHA.png`)
    /// that no record there names, whether the source has them or not.
    /// No difference.
    pub(crate) home_unnamed: Vec<HomeUnnamed>,
    pub(crate) files: Vec<Whole>,
    /// Kept pictures that are Git LFS pointers on disk and not their
    /// pictures, in the home's run and in the theme's source, by file
    /// name: each is a difference, since its bytes are not the picture.
    pub(crate) pointers_home: Vec<String>,
    pub(crate) pointers_repo: Vec<String>,
    /// What `gp theme pose land` would carry of this
    /// (crate::theme_pose_carry).
    pub(crate) carryable: Carried,
}

impl Drift {
    /// How many kept pictures differ: those a record of one place names
    /// that the other lacks, the source's pictures of the original's
    /// shape, and the Git LFS pointers. A kept picture no record of its
    /// place names is not among them.
    fn pictures(&self) -> usize {
        self.kept_home_only.count()
            + self.kept_repo_only.count()
            + self.shapes_in_source.len()
            + self.pointers_home.len()
            + self.pointers_repo.len()
    }

    fn whole_files(&self) -> usize {
        self.files.iter().filter(|f| f.drifted()).count()
    }

    /// How many things differ. The expected originals and outlines are
    /// not counted, and no kept picture that no record of its place
    /// names is.
    pub(crate) fn count(&self) -> usize {
        self.records.count() + self.pictures() + self.whole_files()
    }
}

/// The names of the records in a run folder: each `poses/CELL.toml`.
fn cells(run: &Path) -> BTreeSet<String> {
    fs::read_dir(run.join("poses"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .collect()
}

/// The sha256 of each kept picture in a run folder: each `kept/SHA.png`.
fn kept(run: &Path) -> BTreeSet<String> {
    fs::read_dir(run.join("kept"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "png"))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
        .collect()
}

/// The kept pictures of a run folder that are Git LFS pointers on disk
/// and not their pictures, by file name: three lines of text where the
/// picture should be. `git lfs pull` writes the picture.
fn pointers(run: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(run.join("kept"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.metadata().is_ok_and(|m| m.is_file() && m.len() < 1024)
                && fs::read(e.path()).is_ok_and(|b| b.starts_with(b"version https://git-lfs"))
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort();
    out
}

/// A record as the fields its type writes, or None when it does not read.
fn fields_of(run: &Path, cell: &str) -> Option<Value> {
    serde_json::to_value(pose::read(run, cell)?).ok()
}

/// Every value of `v` that is no table and no list, by its path.
fn leaves(path: &str, v: &Value, out: &mut BTreeMap<String, Value>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                leaves(&p, x, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                leaves(&format!("{path}[{i}]"), x, out);
            }
        }
        other => {
            out.insert(path.to_owned(), other.clone());
        }
    }
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A value in a line, shortened. A long text is shown from a little
/// before the place where it first differs from `other`, so the two
/// excerpts are not the same words.
fn short(v: Option<&Value>, other: Option<&Value>) -> String {
    let Some(v) = v else {
        return "absent".to_owned();
    };
    let Some(s) = v.as_str() else {
        return v.to_string();
    };
    if is_sha(s) {
        return s[..12].to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = |from: usize| -> String {
        let to = (from + WIDTH).min(chars.len());
        let body: String = chars[from..to]
            .iter()
            .map(|c| if c.is_whitespace() { ' ' } else { *c })
            .collect();
        format!(
            "\"{}{body}{}\"",
            if from > 0 { "..." } else { "" },
            if to < chars.len() { "..." } else { "" }
        )
    };
    if chars.len() <= WIDTH {
        return cut(0);
    }
    let at = other.and_then(Value::as_str).map_or(0, |o| {
        chars
            .iter()
            .zip(o.chars())
            .take_while(|(a, b)| **a == *b)
            .count()
    });
    cut(at.saturating_sub(12).min(chars.len() - 1))
}

/// The fields of two records that differ.
fn differing(home: &Value, repo: &Value) -> Vec<Field> {
    let (mut h, mut r) = (BTreeMap::new(), BTreeMap::new());
    leaves("", home, &mut h);
    leaves("", repo, &mut r);
    let names: BTreeSet<&String> = h.keys().chain(r.keys()).collect();
    names
        .into_iter()
        .filter(|k| h.get(*k) != r.get(*k))
        .map(|k| Field {
            field: k.clone(),
            home: short(h.get(k), r.get(k)),
            repo: short(r.get(k), h.get(k)),
        })
        .collect()
}

/// The pose records of the home's run `home` and of the repo's copy
/// `repo`, compared. Reads only.
pub(crate) fn records(home: &Path, repo: &Path) -> Records {
    let (hc, rc) = (cells(home), cells(repo));
    let mut out = Records {
        cells: hc.union(&rc).count(),
        ..Records::default()
    };
    for cell in hc.union(&rc) {
        match (hc.contains(cell), rc.contains(cell)) {
            (true, false) if pose::approved(home, cell) => out.home_only.push(cell.clone()),
            (true, false) => out.home_working.push(cell.clone()),
            (false, true) => out.repo_only.push(cell.clone()),
            _ => {
                let fields = match (fields_of(home, cell), fields_of(repo, cell)) {
                    (Some(h), Some(r)) => differing(&h, &r),
                    // A file that does not read as a record has no fields
                    // to compare: the same bytes are the same record.
                    (h, r) => {
                        let bytes = |run: &Path| fs::read(pose::record_path(run, cell)).ok();
                        if bytes(home) == bytes(repo) {
                            Vec::new()
                        } else {
                            let word = |v: &Option<Value>| {
                                if v.is_some() {
                                    "reads".to_owned()
                                } else {
                                    "does not read as a pose's record".to_owned()
                                }
                            };
                            vec![Field {
                                field: "(the record)".to_owned(),
                                home: word(&h),
                                repo: word(&r),
                            }]
                        }
                    }
                };
                if fields.is_empty() {
                    out.same += 1;
                } else {
                    out.differ.push(Differs {
                        cell: cell.clone(),
                        fields,
                    });
                }
            }
        }
    }
    out
}

/// The sha256 of each candidate's picture a run folder has: each
/// `poses/CELL/SHA.png`. The home keeps a pose's picked picture there,
/// where the source keeps it as `kept/SHA.png`.
fn candidate_pictures(run: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for d in fs::read_dir(run.join("poses"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if !d.path().is_dir() {
            continue;
        }
        for e in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "png")
                && let Some(s) = p.file_stem().and_then(|s| s.to_str())
                && is_sha(s)
            {
                out.insert(s.to_owned());
            }
        }
    }
    out
}

/// The sha256 of each picture of the original's shape a run names.
#[derive(Default)]
struct Shapes {
    /// References tagged `orig`, and another pose's original.
    orig: BTreeSet<String>,
    /// References tagged `outline`.
    outline: BTreeSet<String>,
}

impl Shapes {
    fn kind(&self, sha: &str) -> Option<&'static str> {
        if self.orig.contains(sha) {
            Some("orig")
        } else if self.outline.contains(sha) {
            Some("outline")
        } else {
            None
        }
    }
}

/// Every sha256 a record holds anywhere, into `all`, and each that a
/// reference of the original's shape holds, into `shapes`.
fn named(v: &Value, all: &mut BTreeSet<String>, shapes: &mut Shapes) {
    match v {
        Value::String(s) if is_sha(s) => {
            all.insert(s.clone());
        }
        Value::Object(m) => {
            let word = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
            if let Some(s) = m.get("sha256").and_then(Value::as_str) {
                // The test an approval uses for what never goes into a
                // repo (gp_mcp::pose::SentRef::of_the_original), by kind.
                if word("tag") == "orig"
                    || matches!(word("from"), "orig" | "pose")
                    || (word("from") == "file" && !word("file").starts_with("refs/"))
                {
                    shapes.orig.insert(s.to_owned());
                } else if word("tag") == "outline" || word("from") == "outline" {
                    shapes.outline.insert(s.to_owned());
                }
            }
            m.values().for_each(|x| named(x, all, shapes));
        }
        Value::Array(a) => a.iter().for_each(|x| named(x, all, shapes)),
        _ => {}
    }
}

/// What the records of one run folder name: each sha256 with the poses
/// whose records hold it. The pictures of the original's shape that its
/// records and its candidates' lines name go into `shapes`.
fn names(run: &Path, shapes: &mut Shapes) -> BTreeMap<String, Vec<String>> {
    let mut by = BTreeMap::<String, Vec<String>>::new();
    for cell in cells(run) {
        let Some(v) = fields_of(run, &cell) else {
            continue;
        };
        let mut all = BTreeSet::new();
        named(&v, &mut all, shapes);
        for sha in all {
            by.entry(sha).or_default().push(cell.clone());
        }
    }
    // A candidate's line names the references its call sent too.
    for (_, text) in candidate_files(run) {
        for l in text.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(l) {
                named(&v, &mut BTreeSet::new(), shapes);
            }
        }
    }
    by
}

/// Each `poses/CELL.candidates.jsonl` of a run folder, as (CELL, its text).
fn candidate_files(run: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = fs::read_dir(run.join("poses"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let cell = name.strip_suffix(".candidates.jsonl")?.to_owned();
            Some((cell, fs::read_to_string(e.path()).ok()?))
        })
        .collect();
    out.sort();
    out
}

/// Every sha256 a text holds: each run of exactly 64 hex digits.
fn shas_in(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_hexdigit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < b.len() && b[i].is_ascii_hexdigit() {
            i += 1;
        }
        if i - from == 64 {
            out.insert(text[from..i].to_owned());
        }
    }
    out
}

/// What names a kept picture of the run folder `repo` besides a pose's
/// record: for each sha256, the things that hold it. The element records
/// are read from the theme's source folder `src`.
fn named_else(repo: &Path, src: Option<&Path>) -> BTreeMap<String, Vec<String>> {
    let mut by = BTreeMap::<String, Vec<String>>::new();
    let mut say = |sha: String, what: String| {
        let v = by.entry(sha).or_default();
        if !v.contains(&what) {
            v.push(what);
        }
    };
    for (cell, text) in candidate_files(repo) {
        for sha in shas_in(&text) {
            say(sha, format!("{cell}'s candidates' lines"));
        }
    }
    for sha in shas_in(&pose::ledger_text(repo)) {
        say(sha, "the ledger".to_owned());
    }
    // A file of refs/ is the same picture when it has the same bytes, and
    // a pose's refs.json names it by its file's name.
    let mut ref_files: Vec<(String, String)> = Vec::new();
    for e in fs::read_dir(repo.join("refs"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Ok(name) = e.file_name().into_string()
            && let Ok(bytes) = fs::read(e.path())
        {
            ref_files.push((name, crate::theme_pose_refs::sha_of(&bytes)));
        }
    }
    ref_files.sort();
    for (name, sha) in &ref_files {
        say(sha.clone(), format!("refs/{name}, the same bytes"));
    }
    let mut refs_json: Vec<(String, String)> = fs::read_dir(repo.join("poses"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let cell = name.strip_suffix(".refs.json")?.to_owned();
            Some((cell, fs::read_to_string(e.path()).ok()?))
        })
        .collect();
    refs_json.sort();
    for (cell, text) in &refs_json {
        for sha in shas_in(text) {
            say(sha, format!("{cell}'s refs.json"));
        }
        for (name, sha) in &ref_files {
            if text.contains(name.as_str()) {
                say(sha.clone(), format!("{cell}'s refs.json, as refs/{name}"));
            }
        }
    }
    if let Some(src) = src {
        for r in gp_mcp::element::read_all(src).0 {
            for (what, from, sha) in crate::theme_catalogue::takes(&r) {
                for s in shas_in(from).into_iter().chain(shas_in(sha)) {
                    say(s, format!("element record {}'s {what}", r.id));
                }
            }
        }
    }
    by
}

/// One whole file of both places.
fn whole(home: &Path, repo: &Path, file: &str) -> Whole {
    let (h, r) = (
        fs::read(home.join(file)).ok(),
        fs::read(repo.join(file)).ok(),
    );
    let lines = |b: &Option<Vec<u8>>| {
        b.as_ref()
            .map(|b| String::from_utf8_lossy(b).lines().count())
    };
    let json = |b: &Option<Vec<u8>>| -> Option<Value> {
        file.ends_with(".json")
            .then(|| serde_json::from_slice(b.as_ref()?).ok())
            .flatten()
    };
    let fields = match (&h, &r, json(&h), json(&r)) {
        (Some(a), Some(b), Some(x), Some(y)) if a != b => differing(&x, &y),
        _ => Vec::new(),
    };
    Whole {
        file: file.to_owned(),
        state: match (&h, &r) {
            (None, None) => "both_missing",
            (None, Some(_)) => "home_missing",
            (Some(_), None) => "repo_missing",
            (Some(a), Some(b)) if a == b => "same",
            _ => "differ",
        }
        .to_owned(),
        home_lines: lines(&h),
        repo_lines: lines(&r),
        fields,
    }
}

/// What differs between the home's run `home` and the repo's copy `repo`
/// as the two folders' own files say, without what else names a picture
/// and what a landing would carry ([`drift`] adds both). Reads only.
pub(crate) fn drift_of(home: &Path, repo: &Path) -> Drift {
    let (hk, rk) = (kept(home), kept(repo));
    // The home has a picture as a kept one or as a candidate's.
    let cand = candidate_pictures(home);
    let mut shapes = Shapes::default();
    let hn = names(home, &mut shapes);
    let rn = names(repo, &mut shapes);
    let by_any = |sha: &String| hn.get(sha).or_else(|| rn.get(sha)).cloned();
    let split = |only: Vec<&String>, by: &BTreeMap<String, Vec<String>>| {
        let mut p = Pictures::default();
        for sha in only {
            match by.get(sha) {
                Some(cells) => p.named.push(Named {
                    sha256: sha.clone(),
                    by: cells.clone(),
                }),
                None => p.unnamed.push(sha.clone()),
            }
        }
        p
    };
    let expected = |kind: &str| -> Vec<Named> {
        hk.difference(&rk)
            .filter(|s| shapes.kind(s) == Some(kind))
            .map(|sha| Named {
                sha256: sha.clone(),
                by: by_any(sha).unwrap_or_default(),
            })
            .collect()
    };
    // In the home only: a kept picture, or a candidate's picture that a
    // record there names, that the source does not keep.
    let home_only: Vec<&String> = hk
        .iter()
        .chain(
            cand.iter()
                .filter(|s| !hk.contains(*s) && hn.contains_key(*s)),
        )
        .filter(|s| !rk.contains(*s) && shapes.kind(s).is_none())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let has = |s: &String| hk.contains(s) || cand.contains(s);
    Drift {
        home: home.to_path_buf(),
        repo: repo.to_path_buf(),
        records: records(home, repo),
        kept_both: rk
            .iter()
            .filter(|s| has(s) && shapes.kind(s).is_none())
            .count(),
        kept_home_only: split(home_only, &hn),
        kept_repo_only: split(
            rk.iter()
                .filter(|s| !has(s) && shapes.kind(s).is_none())
                .collect(),
            &rn,
        ),
        originals_home_only: expected("orig"),
        outlines_home_only: expected("outline"),
        shapes_in_source: rk
            .iter()
            .filter_map(|sha| {
                Some(Shape {
                    sha256: sha.clone(),
                    kind: shapes.kind(sha)?.to_owned(),
                    by: by_any(sha).unwrap_or_default(),
                })
            })
            .collect(),
        source_unnamed: rk
            .iter()
            .filter(|s| shapes.kind(s).is_none() && !rn.contains_key(*s))
            .map(|sha| Unnamed {
                sha256: sha.clone(),
                in_home: has(sha),
                named_else: Vec::new(),
            })
            .collect(),
        home_unnamed: hk
            .iter()
            .filter(|s| shapes.kind(s).is_none() && !hn.contains_key(*s))
            .map(|sha| HomeUnnamed {
                sha256: sha.clone(),
                in_source: rk.contains(sha),
                named_else: Vec::new(),
            })
            .collect(),
        files: crate::theme_pose_carry::whole_files(home, repo)
            .iter()
            .map(|f| whole(home, repo, f))
            .collect(),
        pointers_home: pointers(home),
        pointers_repo: pointers(repo),
        carryable: Carried::default(),
    }
}

/// All that differs between the home's run `home` and the repo's copy
/// `repo`, with what else names each kept picture no record of its place
/// names, and what a landing would carry. Reads only.
pub(crate) fn drift(home: &Path, repo: &Path) -> Drift {
    let mut d = drift_of(home, repo);
    let src = repo.parent();
    let other = named_else(repo, src);
    for u in &mut d.source_unnamed {
        u.named_else = other.get(&u.sha256).cloned().unwrap_or_default();
    }
    let other = named_else(home, src);
    for u in &mut d.home_unnamed {
        u.named_else = other.get(&u.sha256).cloned().unwrap_or_default();
    }
    d.carryable = crate::theme_pose_carry::carry(home, repo, None, true, false).unwrap_or_default();
    d
}

fn n_of(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn short_sha(s: &str) -> String {
    gp_mcp::pose::sha12(s).to_owned()
}

/// The lines of the kept pictures one place has and the other lacks
/// that a record there names.
fn picture_lines(p: &Pictures, place: &str, t: &mut String) {
    for n in &p.named {
        t.push_str(&format!(
            "kept/{}.png: in {place} only, named by {}\n",
            short_sha(&n.sha256),
            n.by.join(", ")
        ));
    }
}

/// What else can name a kept picture, as the lines say it.
const ELSE: &str =
    "a candidate's line, the ledger, a refs.json, a file of refs/, an element record's input";

/// The line of the kept pictures one place alone has that no record there
/// names: how many, and how many of them something else still names.
/// `named` has one flag for each, whether something else names it.
fn only_line(named: &[bool], place: &str, lists: &str, t: &mut String) {
    if named.is_empty() {
        return;
    }
    let n = named.len();
    let still = named.iter().filter(|x| **x).count();
    t.push_str(&format!(
        "{} in {place} only {} named by no pose's record there, so no difference: {still} still named by something else and {} by nothing gp reads (--json lists them, as {lists})\n",
        n_of(n, "kept picture", "kept pictures"),
        if n == 1 { "is" } else { "are" },
        n - still,
    ));
}

/// The report of one place's kept pictures that no record there names,
/// whether the other place has them or not: the count and the first few,
/// each as (its sha256, whether the other place has it, what else names
/// it). `other` is the other place in a word and `list` the JSON's name.
fn unnamed_lines(
    all: &[(&str, bool, &[String])],
    place: &str,
    other: &str,
    list: &str,
    t: &mut String,
) {
    if all.is_empty() {
        return;
    }
    let free = all.iter().filter(|x| x.2.is_empty()).count();
    t.push_str(&format!(
        "{} in {place} {} named by no pose's record there: {} still named by something else there ({ELSE}) and {free} by nothing gp reads\n",
        n_of(all.len(), "kept picture", "kept pictures"),
        if all.len() == 1 { "is" } else { "are" },
        all.len() - free,
    ));
    for (sha, both, by) in all.iter().take(SHOWN) {
        t.push_str(&format!(
            "  kept/{}.png: the {other} {}; {}\n",
            short_sha(sha),
            if *both { "has it too" } else { "lacks it" },
            if by.is_empty() {
                "named by nothing else".to_owned()
            } else {
                format!("still named by {}", by.join(", "))
            }
        ));
    }
    if all.len() > SHOWN {
        t.push_str(&format!(
            "  and {} more (--json lists each, as {list})\n",
            all.len() - SHOWN
        ));
    }
}

/// The lines that are no difference: the kept pictures one place alone
/// has that no record there names, the pictures of the original's shape
/// the home alone keeps, the work in progress, each place's kept pictures
/// no record names, and what a landing would carry.
fn beside(d: &Drift) -> String {
    let mut t = String::new();
    let home_only: Vec<bool> = d
        .home_unnamed
        .iter()
        .filter(|x| !x.in_source)
        .map(|x| !x.named_else.is_empty())
        .collect();
    only_line(
        &home_only,
        HOME,
        "kept_home_only.unnamed and home_unnamed",
        &mut t,
    );
    let repo_only: Vec<bool> = d
        .source_unnamed
        .iter()
        .filter(|x| !x.in_home)
        .map(|x| !x.named_else.is_empty())
        .collect();
    only_line(
        &repo_only,
        REPO,
        "kept_repo_only.unnamed and source_unnamed",
        &mut t,
    );
    let (o, l) = (d.originals_home_only.len(), d.outlines_home_only.len());
    if o + l > 0 {
        t.push_str(&format!(
            "{} of the original's shape {} in {HOME} only, as expected ({o} tagged orig, {l} tagged outline): none is kept in {REPO}, and gp theme pose refs makes both kinds again from your ROM\n",
            n_of(o + l, "picture", "pictures"),
            if o + l == 1 { "is" } else { "are" }
        ));
    }
    if !d.records.home_working.is_empty() {
        t.push_str(&format!(
            "{} a record in {HOME} only and {} not approved there, so no difference: {}\n",
            if d.records.home_working.len() == 1 {
                "1 pose has"
            } else {
                "some poses have"
            },
            if d.records.home_working.len() == 1 {
                "is"
            } else {
                "are"
            },
            d.records.home_working.join(", ")
        ));
    }
    let all: Vec<(&str, bool, &[String])> = d
        .source_unnamed
        .iter()
        .map(|x| (x.sha256.as_str(), x.in_home, &x.named_else[..]))
        .collect();
    unnamed_lines(&all, REPO, "home", "source_unnamed", &mut t);
    let all: Vec<(&str, bool, &[String])> = d
        .home_unnamed
        .iter()
        .map(|x| (x.sha256.as_str(), x.in_source, &x.named_else[..]))
        .collect();
    unnamed_lines(&all, HOME, "source", "home_unnamed", &mut t);
    if !d.carryable.is_empty() {
        t.push_str(&format!(
            "gp theme pose land would carry {} into {REPO}\n",
            d.carryable.words()
        ));
    }
    for l in &d.carryable.left {
        t.push_str(&format!("not carried: {l}\n"));
    }
    t
}

/// What `gp theme pose drift` says.
pub(crate) fn text(d: &Drift) -> String {
    if d.count() == 0 {
        return format!(
            "no difference between {HOME} and {REPO}: {}, {} and the whole files are the same\n{}",
            n_of(d.records.cells, "pose record", "pose records"),
            n_of(d.kept_both, "kept picture", "kept pictures"),
            beside(d)
        );
    }
    let mut t = String::new();
    for r in &d.records.differ {
        for f in &r.fields {
            t.push_str(&format!(
                "{}: {}: home {} | repo {}\n",
                r.cell, f.field, f.home, f.repo
            ));
        }
    }
    for c in &d.records.home_only {
        t.push_str(&format!("{c}: its record is in {HOME} only\n"));
    }
    for c in &d.records.repo_only {
        t.push_str(&format!("{c}: its record is in {REPO} only\n"));
    }
    picture_lines(&d.kept_home_only, HOME, &mut t);
    picture_lines(&d.kept_repo_only, REPO, &mut t);
    for s in &d.shapes_in_source {
        t.push_str(&format!(
            "kept/{}.png: a picture of the original's shape is kept in {REPO} (tagged {}{})\n",
            short_sha(&s.sha256),
            s.kind,
            if s.by.is_empty() {
                String::new()
            } else {
                format!(", named by {}", s.by.join(", "))
            }
        ));
    }
    for (place, names) in [(HOME, &d.pointers_home), (REPO, &d.pointers_repo)] {
        for n in names {
            t.push_str(&format!(
                "kept/{n}: in {place} it is a Git LFS pointer and not its picture (git lfs pull writes the picture)\n"
            ));
        }
    }
    for f in d.files.iter().filter(|f| f.drifted()) {
        let lines = |n: Option<usize>| n.map_or(String::new(), |n| n_of(n, "line", "lines"));
        t.push_str(&match f.state.as_str() {
            "home_missing" => format!("{}: missing from {HOME}\n", f.file),
            "repo_missing" => format!("{}: missing from {REPO}\n", f.file),
            _ => format!(
                "{}: differs ({} in {HOME}, {} in {REPO})\n",
                f.file,
                lines(f.home_lines),
                lines(f.repo_lines)
            ),
        });
        for x in f.fields.iter().take(SHOWN) {
            t.push_str(&format!(
                "  {}: {}: home {} | repo {}\n",
                f.file, x.field, x.home, x.repo
            ));
        }
        if f.fields.len() > SHOWN {
            t.push_str(&format!(
                "  and {} more values of {} (--json lists all)\n",
                f.fields.len() - SHOWN,
                f.file
            ));
        }
    }
    let (h, r) = (&d.kept_home_only, &d.kept_repo_only);
    t.push_str(&format!(
        "{} between {HOME} and {REPO}: of {}, {} differ, {} in {HOME} only and {} in {REPO} only; kept pictures a record names, {} in {HOME} only and {} in {REPO} only; {} of the original's shape kept in {REPO}; {} of {} differ or are missing\n",
        n_of(d.count(), "difference", "differences"),
        n_of(d.records.cells, "pose record", "pose records"),
        d.records.differ.len(),
        d.records.home_only.len(),
        d.records.repo_only.len(),
        h.named.len(),
        r.named.len(),
        n_of(d.shapes_in_source.len(), "picture", "pictures"),
        d.whole_files(),
        n_of(d.files.len(), "whole file", "whole files"),
    ));
    t.push_str(&beside(d));
    t
}

/// The note the theme's ladder carries: how many pose records differ
/// between the home's run and the theme's source, and in a second clause
/// how many kept pictures and whole files do. A kept picture that no
/// record of its place names is not counted. None when one of the two
/// folders is not there, and when nothing differs.
pub(crate) fn ladder_note(home: &Path, repo: &Path) -> Option<String> {
    if !home.is_dir() || !repo.is_dir() {
        return None;
    }
    let d = drift_of(home, repo);
    let n = d.records.count();
    let (p, f) = (d.pictures(), d.whole_files());
    if n + p + f == 0 {
        return None;
    }
    let records = match n {
        0 => "none differs".to_owned(),
        1 => "1 differs".to_owned(),
        n => format!("{n} differ"),
    };
    let rest = if p + f == 0 {
        String::new()
    } else {
        format!(
            "; besides them {} and {} differ",
            n_of(p, "kept picture", "kept pictures"),
            n_of(f, "whole file", "whole files")
        )
    };
    Some(format!(
        "pose records: {records} between {HOME} and {REPO}{rest} (gp theme pose drift)"
    ))
}

/// `gp theme pose drift GAME THEME`: `run` names a copy of the home's run
/// folder and `src` the theme's source folder, in place of the ones found.
pub(crate) fn run(
    paths: &Paths,
    game: &str,
    theme: &str,
    run: Option<&PathBuf>,
    src: Option<&PathBuf>,
) -> Result<Outcome> {
    let home = run
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    let src = crate::theme_pose::src_of(game, theme, src).ok_or_else(|| {
        anyhow!("no games checkout found: run it there, set GP_GAMES_DIR, or give --src")
    })?;
    let repo = pose::source_run(&src);
    if !home.is_dir() {
        bail!("{} is not there: no run of that theme", home.display());
    }
    let whole = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if whole(&home) == whole(&repo) {
        bail!(
            "{} is both the run folder and the theme's source's copy of it: a folder is not compared with itself. Name two folders with --run and --src",
            home.display()
        );
    }
    if !repo.is_dir() {
        bail!(
            "{} is not there: the theme's source keeps no copy of its run",
            repo.display()
        );
    }
    let d = drift(&home, &repo);
    let mut v = serde_json::to_value(&d)?;
    v["differences"] = json!(d.count());
    v["originals_expected"] = json!(d.originals_home_only.len());
    v["outlines_expected"] = json!(d.outlines_home_only.len());
    let mut o = Outcome::ok(v, text(&d));
    o.exit = u8::from(d.count() > 0);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_pose::PoseCmd;

    const G: &str = "agame";
    const T: &str = "alook";

    fn sha(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    /// A made-up home and a made-up theme's source, each with the run of
    /// two approved poses: P01, whose recipe names a look (sha a) and the
    /// original's frame (sha b), and P02. Both keep the look's picture,
    /// and the home alone keeps the original's.
    struct Made {
        _d: tempfile::TempDir,
        paths: Paths,
        home: PathBuf,
        src: PathBuf,
        repo: PathBuf,
    }

    fn record(cell: &str) -> pose::Record {
        pose::Record {
            cell: cell.to_owned(),
            prompt: format!("Draw the pose {cell} as the original has it, in the new look."),
            model: "amodel".to_owned(),
            refs: vec!["orig".to_owned(), "look".to_owned()],
            picked: sha('c'),
            approved: true,
            ..pose::Record::default()
        }
    }

    fn sent(tag: &str, sha256: &str) -> pose::SentRef {
        pose::SentRef {
            tag: tag.to_owned(),
            sha256: sha256.to_owned(),
            from: tag.to_owned(),
            ..pose::SentRef::default()
        }
    }

    fn keep_picture(run: &Path, sha256: &str) {
        fs::create_dir_all(run.join("kept")).unwrap();
        fs::write(run.join("kept").join(format!("{sha256}.png")), sha256).unwrap();
    }

    fn made() -> Made {
        let d = tempfile::tempdir().unwrap();
        let paths = crate::theme_catalogue::tests::paths(d.path());
        let home = pose::run_dir(&paths.home, G, T);
        let src = d
            .path()
            .join("games")
            .join(G)
            .join("themes")
            .join("alook-src");
        let repo = pose::source_run(&src);
        let mut p01 = record("P01");
        p01.approved_recipe = Some(pose::ApprovedRecipe {
            candidate: sha('c'),
            references: pose::Kept::Is(vec![sent("look", &sha('a')), sent("orig", &sha('b'))]),
            ..pose::ApprovedRecipe::default()
        });
        for run in [&home, &repo] {
            pose::write(run, &p01).unwrap();
            pose::write(run, &record("P02")).unwrap();
            keep_picture(run, &sha('a'));
            fs::write(run.join("ledger.jsonl"), "{\"call\":1}\n").unwrap();
            fs::write(run.join("plan.json"), "{}\n").unwrap();
        }
        keep_picture(&home, &sha('b'));
        Made {
            _d: d,
            paths,
            home,
            src,
            repo,
        }
    }

    impl Made {
        fn drift(&self) -> Drift {
            drift(&self.home, &self.repo)
        }

        /// The command, with the theme's source named.
        fn cmd(&self) -> Outcome {
            crate::theme_pose::run(
                &PoseCmd::Drift {
                    game: G.to_owned(),
                    theme: T.to_owned(),
                    run: None,
                    src: Some(self.src.clone()),
                },
                &self.paths,
            )
            .unwrap()
        }

        fn change(&self, run: &Path, cell: &str, f: impl FnOnce(&mut pose::Record)) {
            let mut r = pose::read(run, cell).unwrap();
            f(&mut r);
            pose::write(run, &r).unwrap();
        }
    }

    fn decision(why: &str) -> pose::Decision {
        pose::Decision {
            by: "owner".to_owned(),
            at: "2026-12-02".to_owned(),
            why: why.to_owned(),
            picture: sha('c'),
            ..pose::Decision::default()
        }
    }

    /// GitHub issue 129: two places with the same records, kept pictures
    /// and whole files have no difference, and the command exits 0 and
    /// says so. The original's picture the home alone keeps is expected:
    /// it has its own count and is no difference.
    #[test]
    fn the_same_run_in_both_places_is_no_difference_and_an_original_only_in_the_home_is_expected() {
        let m = made();
        let d = m.drift();
        assert_eq!(d.count(), 0);
        assert_eq!((d.records.cells, d.records.same), (2, 2));
        assert_eq!(d.kept_both, 1);
        assert_eq!(
            d.originals_home_only,
            [Named {
                sha256: sha('b'),
                by: vec!["P01".to_owned()]
            }]
        );
        assert_eq!(d.kept_home_only, Pictures::default());
        let o = m.cmd();
        assert_eq!(o.exit, 0);
        assert_eq!(
            o.text,
            "no difference between the home's run and the theme's source: 2 pose records, 1 kept picture and the whole files are the same\n1 picture of the original's shape is in the home's run only, as expected (1 tagged orig, 0 tagged outline): none is kept in the theme's source, and gp theme pose refs makes both kinds again from your ROM\n"
        );
        assert_eq!(o.json["differences"], 0);
        assert_eq!(o.json["originals_expected"], 1);
        assert_eq!(ladder_note(&m.home, &m.repo), None);
        // The same original named by the repo's record alone is expected
        // too: the home's record no longer names it.
        m.change(&m.home, "P01", |r| r.approved_recipe = None);
        let d = m.drift();
        assert_eq!(d.originals_home_only.len(), 1);
        assert_eq!(d.kept_home_only, Pictures::default());
    }

    /// A field that differs is named with both values, a long text from
    /// where the two part, and the command exits 1.
    #[test]
    fn a_field_that_differs_is_named_with_both_values() {
        let m = made();
        m.change(&m.home, "P02", |r| {
            r.model = "another".to_owned();
            r.prompt.push_str(" With a hat.");
            r.figure_box = Some([1, 2, 3, 4]);
        });
        let d = m.drift();
        assert_eq!(d.count(), 1);
        assert_eq!(d.records.same, 1);
        let [p] = &d.records.differ[..] else {
            panic!("{:?}", d.records)
        };
        assert_eq!(p.cell, "P02");
        let got: Vec<(&str, &str, &str)> = p
            .fields
            .iter()
            .map(|f| (f.field.as_str(), f.home.as_str(), f.repo.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("figure_box[0]", "1", "absent"),
                ("figure_box[1]", "2", "absent"),
                ("figure_box[2]", "3", "absent"),
                ("figure_box[3]", "4", "absent"),
                ("model", "\"another\"", "\"amodel\""),
                (
                    "prompt",
                    "\"...he new look. With a hat.\"",
                    "\"...he new look.\""
                ),
            ]
        );
        let o = m.cmd();
        assert_eq!(o.exit, 1);
        assert!(
            o.text
                .contains("P02: model: home \"another\" | repo \"amodel\"\n"),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("1 difference between the home's run and the theme's source: of 2 pose records, 1 differ, 0 in the home's run only"),
            "{}",
            o.text
        );
        assert_eq!(
            ladder_note(&m.home, &m.repo).as_deref(),
            Some(
                "pose records: 1 differs between the home's run and the theme's source (gp theme pose drift)"
            )
        );
    }

    /// A record one place has and the other lacks is listed by its place.
    #[test]
    fn a_record_in_one_place_only_is_listed_by_its_place() {
        let m = made();
        pose::write(&m.home, &record("P03")).unwrap();
        pose::write(&m.repo, &record("P04")).unwrap();
        let d = m.drift();
        assert_eq!(d.records.home_only, ["P03"]);
        assert_eq!(d.records.repo_only, ["P04"]);
        assert_eq!((d.records.cells, d.records.same, d.count()), (4, 2, 2));
        let t = text(&d);
        assert!(
            t.contains("P03: its record is in the home's run only\n"),
            "{t}"
        );
        assert!(
            t.contains("P04: its record is in the theme's source only\n"),
            "{t}"
        );
        assert!(
            ladder_note(&m.home, &m.repo)
                .unwrap()
                .starts_with("pose records: 2 differ between")
        );
    }

    /// A kept picture one place has and the other lacks is a difference
    /// when a record there names it, listed with the poses that do. One
    /// no record there names is counted apart and is no difference.
    #[test]
    fn a_kept_picture_missing_either_way_is_listed_as_named_or_not() {
        let m = made();
        // The repo lacks the look P01's record names, and a picture
        // nothing names.
        fs::remove_file(m.repo.join("kept").join(format!("{}.png", sha('a')))).unwrap();
        keep_picture(&m.home, &sha('d'));
        // The home lacks P02's picked picture and one nothing names.
        keep_picture(&m.repo, &sha('c'));
        keep_picture(&m.repo, &sha('e'));
        let d = m.drift();
        assert_eq!(d.records.count(), 0);
        assert_eq!(
            d.kept_home_only,
            Pictures {
                named: vec![Named {
                    sha256: sha('a'),
                    by: vec!["P01".to_owned()]
                }],
                unnamed: vec![sha('d')],
            }
        );
        assert_eq!(
            d.kept_repo_only,
            Pictures {
                named: vec![Named {
                    sha256: sha('c'),
                    by: vec!["P01".to_owned(), "P02".to_owned()]
                }],
                unnamed: vec![sha('e')],
            }
        );
        assert_eq!(d.kept_both, 0);
        assert_eq!(d.originals_home_only.len(), 1);
        assert_eq!(d.count(), 2);
        let o = m.cmd();
        assert_eq!(o.exit, 1);
        assert_eq!(o.json["differences"], 2);
        for line in [
            "kept/aaaaaaaaaaaa.png: in the home's run only, named by P01\n",
            "kept/cccccccccccc.png: in the theme's source only, named by P01, P02\n",
            "2 differences between the home's run and the theme's source: of 2 pose records, 0 differ, 0 in the home's run only and 0 in the theme's source only; kept pictures a record names, 1 in the home's run only and 1 in the theme's source only; 0 pictures of the original's shape kept in the theme's source; 0 of ",
            "1 kept picture in the home's run only is named by no pose's record there, so no difference: 0 still named by something else and 1 by nothing gp reads (--json lists them, as kept_home_only.unnamed and home_unnamed)\n",
            "1 kept picture in the theme's source only is named by no pose's record there, so no difference: 0 still named by something else and 1 by nothing gp reads (--json lists them, as kept_repo_only.unnamed and source_unnamed)\n",
            "  kept/dddddddddddd.png: the source lacks it; named by nothing else\n",
            "  kept/eeeeeeeeeeee.png: the home lacks it; named by nothing else\n",
        ] {
            assert!(o.text.contains(line), "{line}\n{}", o.text);
        }
        assert!(!o.text.contains("named by no record there"), "{}", o.text);
        // An original the repo has and the home lacks is a difference.
        fs::rename(
            m.home.join("kept").join(format!("{}.png", sha('b'))),
            m.repo.join("kept").join(format!("{}.png", sha('b'))),
        )
        .unwrap();
        let d = m.drift();
        assert!(d.originals_home_only.is_empty());
        assert_eq!(
            d.shapes_in_source,
            [Shape {
                sha256: sha('b'),
                kind: "orig".to_owned(),
                by: vec!["P01".to_owned()]
            }]
        );
        assert!(!d.kept_repo_only.named.iter().any(|n| n.sha256 == sha('b')));
    }

    /// GitHub issue 129: a kept picture that no pose's record of its
    /// place names is no difference, in the home alone or in the source
    /// alone. The command exits 0, says no difference and counts those
    /// pictures in a line for each place, the ladder has no note, and a
    /// landing carries none of them. A picture a record names that the
    /// other place lacks is still a difference.
    #[test]
    fn kept_pictures_no_record_names_are_no_difference_in_either_place_alone() {
        let m = made();
        // The home alone: one nothing names, and one its ledger names.
        keep_picture(&m.home, &sha('d'));
        keep_picture(&m.home, &sha('7'));
        for run in [&m.home, &m.repo] {
            fs::write(
                run.join("ledger.jsonl"),
                format!("{{\"call\":1,\"sha256\":\"{}\"}}\n", sha('7')),
            )
            .unwrap();
        }
        let o = m.cmd();
        assert_eq!((o.exit, &o.json["differences"]), (0, &json!(0)));
        assert_eq!(
            o.text,
            "no difference between the home's run and the theme's source: 2 pose records, 1 kept picture and the whole files are the same\n\
             2 kept pictures in the home's run only are named by no pose's record there, so no difference: 1 still named by something else and 1 by nothing gp reads (--json lists them, as kept_home_only.unnamed and home_unnamed)\n\
             1 picture of the original's shape is in the home's run only, as expected (1 tagged orig, 0 tagged outline): none is kept in the theme's source, and gp theme pose refs makes both kinds again from your ROM\n\
             2 kept pictures in the home's run are named by no pose's record there: 1 still named by something else there (a candidate's line, the ledger, a refs.json, a file of refs/, an element record's input) and 1 by nothing gp reads\n  \
             kept/777777777777.png: the source lacks it; still named by the ledger\n  \
             kept/dddddddddddd.png: the source lacks it; named by nothing else\n"
        );
        assert_eq!(
            o.json["home_unnamed"],
            json!([
                {"sha256": sha('7'), "in_source": false, "named_else": ["the ledger"]},
                {"sha256": sha('d'), "in_source": false, "named_else": []},
            ])
        );
        assert_eq!(
            o.json["kept_home_only"],
            json!({"named": [], "unnamed": [sha('7'), sha('d')]})
        );
        assert_eq!(ladder_note(&m.home, &m.repo), None);
        // The source alone: one a candidate's line there names.
        let m = made();
        keep_picture(&m.repo, &sha('e'));
        fs::write(
            m.repo.join("poses/P01.candidates.jsonl"),
            format!("{{\"sha256\":\"{}\",\"round\":1}}\n", sha('e')),
        )
        .unwrap();
        let o = m.cmd();
        assert_eq!((o.exit, &o.json["differences"]), (0, &json!(0)));
        assert!(
            o.text.starts_with("no difference between the home's run and the theme's source: 2 pose records, 1 kept picture and the whole files are the same\n1 kept picture in the theme's source only is named by no pose's record there, so no difference: 1 still named by something else and 0 by nothing gp reads (--json lists them, as kept_repo_only.unnamed and source_unnamed)\n1 picture of the original's shape is in the home's run only, as expected "),
            "{}",
            o.text
        );
        assert_eq!(o.json["kept_repo_only"]["unnamed"], json!([sha('e')]));
        assert_eq!(ladder_note(&m.home, &m.repo), None);
        // Both at once, with a picture both places keep that no record
        // names: still no difference, and a landing carries nothing.
        keep_picture(&m.home, &sha('d'));
        for run in [&m.home, &m.repo] {
            keep_picture(run, &sha('1'));
        }
        let d = m.drift();
        assert_eq!(d.count(), 0, "{d:?}");
        assert_eq!(
            (d.home_unnamed.len(), d.source_unnamed.len()),
            (2, 2),
            "{d:?}"
        );
        assert!(d.home_unnamed.iter().any(|u| u.in_source));
        assert!(d.carryable.is_empty(), "{:?}", d.carryable);
        assert!(!text(&d).contains("gp theme pose land would carry"));
        assert_eq!(m.cmd().exit, 0);
        assert_eq!(ladder_note(&m.home, &m.repo), None);
        // The source loses the look P01's record names: a difference, and
        // the ladder's note counts that picture alone.
        fs::remove_file(m.repo.join("kept").join(format!("{}.png", sha('a')))).unwrap();
        let o = m.cmd();
        assert_eq!((o.exit, &o.json["differences"]), (1, &json!(1)));
        assert!(
            o.text.starts_with(
                "kept/aaaaaaaaaaaa.png: in the home's run only, named by P01\n1 difference between "
            ),
            "{}",
            o.text
        );
        assert_eq!(
            ladder_note(&m.home, &m.repo).as_deref(),
            Some(
                "pose records: none differs between the home's run and the theme's source; besides them 1 kept picture and 0 whole files differ (gp theme pose drift)"
            )
        );
    }

    /// The `[kept]` table is compared as fields: a decision one place
    /// has, and one whose words differ.
    #[test]
    fn a_kept_decision_that_differs_is_named_by_its_fields() {
        let m = made();
        m.change(&m.home, "P01", |r| {
            r.kept = Some(decision("It reads better."));
        });
        let d = m.drift();
        let fields: Vec<&str> = d.records.differ[0]
            .fields
            .iter()
            .map(|f| f.field.as_str())
            .collect();
        assert_eq!(fields, ["kept.at", "kept.by", "kept.picture", "kept.why"]);
        assert_eq!(d.records.differ[0].fields[2].home, "cccccccccccc");
        assert_eq!(d.records.differ[0].fields[2].repo, "absent");
        m.change(&m.repo, "P01", |r| {
            r.kept = Some(decision("It reads worse."));
        });
        let d = m.drift();
        assert_eq!(
            d.records.differ[0].fields,
            [Field {
                field: "kept.why".to_owned(),
                home: "\"It reads better.\"".to_owned(),
                repo: "\"It reads worse.\"".to_owned(),
            }]
        );
        assert_eq!(m.cmd().exit, 1);
    }

    /// The ledger and the plan are compared whole: the same, differing,
    /// or missing from one place. A file neither place has is no
    /// difference.
    #[test]
    fn the_ledger_and_the_plan_are_compared_as_whole_files() {
        let m = made();
        fs::write(m.home.join("ledger.jsonl"), "{\"call\":1}\n{\"call\":2}\n").unwrap();
        fs::remove_file(m.repo.join("plan.json")).unwrap();
        let d = m.drift();
        let states: Vec<(&str, &str)> = d
            .files
            .iter()
            .map(|f| (f.file.as_str(), f.state.as_str()))
            .collect();
        assert_eq!(
            states[..3],
            [
                ("ledger.jsonl", "differ"),
                ("plan.json", "repo_missing"),
                ("sheets/sheets.json", "both_missing")
            ]
        );
        assert!(
            states[3..]
                .iter()
                .all(|(f, s)| f.starts_with("prompts/") && *s == "both_missing")
        );
        assert_eq!(d.count(), 2);
        let t = text(&d);
        assert!(
            t.contains(
                "ledger.jsonl: differs (2 lines in the home's run, 1 line in the theme's source)\n"
            ),
            "{t}"
        );
        assert!(
            t.contains("plan.json: missing from the theme's source\n"),
            "{t}"
        );
        fs::remove_file(m.home.join("plan.json")).unwrap();
        fs::remove_file(m.home.join("ledger.jsonl")).unwrap();
        let d = m.drift();
        assert_eq!(d.files[0].state, "home_missing");
        assert_eq!(d.files[1].state, "both_missing");
        assert_eq!(d.count(), 1);
    }

    /// A ledger kept in parts is compared file by file and carried as
    /// one: the home turned its `ledger.jsonl` out into a part and wrote
    /// on, so the part is new to the source and the file itself no longer
    /// starts with the source's, and a landing brings both. A source
    /// whose ledger has a line the home's lacks is left as it is.
    #[test]
    fn a_ledger_in_parts_is_compared_file_by_file_and_carried_as_one() {
        use crate::theme_pose_carry as carry;
        let m = made();
        fs::write(
            m.home.join("ledger-2026-01.jsonl"),
            "{\"call\":1}\n{\"call\":2}\n",
        )
        .unwrap();
        fs::write(m.home.join("ledger-2026-01-b.jsonl"), "").unwrap();
        fs::write(m.home.join("ledger.jsonl"), "{\"call\":3}\n").unwrap();
        // The parts are listed in the order they were written.
        assert_eq!(
            carry::whole_files(&m.home, &m.repo)[..3],
            [
                "ledger-2026-01.jsonl",
                "ledger-2026-01-b.jsonl",
                "ledger.jsonl"
            ]
        );
        fs::remove_file(m.home.join("ledger-2026-01-b.jsonl")).unwrap();
        let d = m.drift();
        let states: Vec<(&str, &str)> = d
            .files
            .iter()
            .map(|f| (f.file.as_str(), f.state.as_str()))
            .collect();
        assert_eq!(
            states[..3],
            [
                ("ledger-2026-01.jsonl", "repo_missing"),
                ("ledger.jsonl", "differ"),
                ("plan.json", "same")
            ]
        );
        assert_eq!(d.whole_files(), 2);
        assert_eq!(d.carryable.files, ["ledger-2026-01.jsonl", "ledger.jsonl"]);
        assert_eq!(d.carryable.left, Vec::<String>::new());
        // The sha256 a part's line names is read as the ledger's.
        assert_eq!(pose::ledger_text(&m.home).lines().count(), 3);
        let c = carry::carry(&m.home, &m.repo, None, false, true).unwrap();
        assert_eq!(c.files, ["ledger-2026-01.jsonl", "ledger.jsonl"]);
        for f in ["ledger-2026-01.jsonl", "ledger.jsonl"] {
            assert_eq!(
                fs::read(m.repo.join(f)).unwrap(),
                fs::read(m.home.join(f)).unwrap()
            );
        }
        assert_eq!(m.drift().whole_files(), 0);
        // The source's ledger went another way: nothing of it is written
        // over.
        fs::write(m.repo.join("ledger.jsonl"), "{\"call\":9}\n").unwrap();
        fs::write(m.home.join("ledger.jsonl"), "{\"call\":3}\n{\"call\":4}\n").unwrap();
        let c = carry::carry(&m.home, &m.repo, None, false, true).unwrap();
        assert_eq!(c.files, Vec::<String>::new());
        assert_eq!(c.left.len(), 1, "{:?}", c.left);
        assert_eq!(
            fs::read_to_string(m.repo.join("ledger.jsonl")).unwrap(),
            "{\"call\":9}\n"
        );
    }

    /// The theme's ladder (gp progress GAME/THEME) says how many pose
    /// records differ, as a note of its Recipes stage, when both places
    /// are there and some differ. The note changes no stage's count and
    /// not which stage is first.
    #[test]
    fn the_themes_ladder_notes_how_many_pose_records_differ_and_no_stage_changes() {
        use crate::theme_catalogue::tests as cat;
        let d = tempfile::tempdir().unwrap();
        let (theme0, src0, run0) = cat::made_up(d.path());
        let paths = cat::paths(d.path());
        let games = d.path().join("games");
        let themes = games.join(G).join("themes");
        let (theme, src) = (themes.join(T).join("theme"), themes.join("alook-src"));
        let home = pose::run_dir(&paths.home, G, T);
        fs::create_dir_all(themes.join(T)).unwrap();
        fs::create_dir_all(home.parent().unwrap()).unwrap();
        fs::write(games.join(G).join("package.toml"), "").unwrap();
        fs::rename(theme0, &theme).unwrap();
        fs::rename(src0, &src).unwrap();
        fs::rename(run0, &home).unwrap();
        let ladder = || crate::theme_ladder::derive(&paths, &games, G, T, None).unwrap();
        let stages = |l: &crate::ladder::Ladder| {
            let mut v = serde_json::to_value(l).unwrap();
            for s in v["stages"].as_array_mut().unwrap() {
                s.as_object_mut().unwrap().remove("notes");
            }
            v
        };
        let notes = |l: &crate::ladder::Ladder| -> Vec<String> {
            l.stages
                .iter()
                .flat_map(|s| s.notes.clone())
                .filter(|n| n.starts_with("pose records:"))
                .collect()
        };
        // No copy in the theme's source: no note.
        let before = ladder();
        assert!(notes(&before).is_empty());
        // The same records in both places: no note.
        let repo = pose::source_run(&src);
        fs::create_dir_all(repo.join("poses")).unwrap();
        let cells: Vec<String> = cells(&home).into_iter().collect();
        assert!(cells.len() >= 2, "{cells:?}");
        for c in &cells {
            fs::copy(pose::record_path(&home, c), pose::record_path(&repo, c)).unwrap();
        }
        // The ladder reads the source's copy from here on (GitHub issue
        // 129), so this is the ladder the note must leave as it is. The
        // copy has the records and nothing else of the run, which the
        // note's second clause counts.
        let before = ladder();
        let [note] = &notes(&before)[..] else {
            panic!("{:?}", notes(&before))
        };
        assert!(
            note.starts_with(
                "pose records: none differs between the home's run and the theme's source; besides them "
            ) && note.ends_with(" differ (gp theme pose drift)"),
            "{note}"
        );
        let d = drift_of(&home, &repo);
        assert_eq!(
            *note,
            format!(
                "pose records: none differs between the home's run and the theme's source; besides them {} and {} differ (gp theme pose drift)",
                n_of(d.pictures(), "kept picture", "kept pictures"),
                n_of(d.whole_files(), "whole file", "whole files")
            )
        );
        assert!(d.pictures() + d.whole_files() > 0);
        // One record differs and one is in the source alone. The home's
        // records change, which no stage reads.
        let mut r = pose::read(&home, &cells[0]).unwrap();
        r.model.push_str(" of later");
        pose::write(&home, &r).unwrap();
        fs::remove_file(pose::record_path(&home, &cells[1])).unwrap();
        let l = ladder();
        assert!(
            notes(&l).len() == 1
                && notes(&l)[0].starts_with(
                    "pose records: 2 differ between the home's run and the theme's source; besides them "
                ),
            "{:?}",
            notes(&l)
        );
        assert_eq!(stages(&l), stages(&before));
        assert!(
            crate::ladder::text(&l).contains("    note: pose records: 2 differ between"),
            "{}",
            crate::ladder::text(&l)
        );
    }

    /// The home keeps a pose's picked picture under the pose
    /// (`poses/CELL/SHA.png`) and the source under `kept/`: that is the
    /// same picture in both places and no difference.
    #[test]
    fn a_picked_picture_under_its_pose_in_the_home_is_in_both_places() {
        let m = made();
        keep_picture(&m.repo, &sha('c'));
        let d = m.drift();
        assert_eq!(d.kept_repo_only.named.len(), 1, "{d:?}");
        let at = pose::picture(&m.home, "P01", &sha('c'));
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, "c").unwrap();
        let d = m.drift();
        assert_eq!((d.count(), d.kept_both), (0, 2), "{d:?}");
        assert_eq!(m.cmd().exit, 0);
        // A candidate's picture in the home that a record there names and
        // the source lacks is in the home only. One no record names is a
        // candidate like any other, and no difference.
        m.change(&m.home, "P02", |r| r.picked = sha('f'));
        for (cell, c) in [("P02", 'f'), ("P02", '9')] {
            let at = pose::picture(&m.home, cell, &sha(c));
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(&at, "x").unwrap();
        }
        let d = m.drift();
        assert_eq!(
            d.kept_home_only,
            Pictures {
                named: vec![Named {
                    sha256: sha('f'),
                    by: vec!["P02".to_owned()]
                }],
                unnamed: vec![]
            }
        );
    }

    /// A reference tagged `outline` is treated as `orig` is: expected in
    /// the home only and counted apart, and a difference of its own kind
    /// when the source keeps it. A candidate's line names them too.
    #[test]
    fn an_outline_is_expected_in_the_home_only_and_a_shape_kept_in_the_source_is_a_difference() {
        let m = made();
        m.change(&m.home, "P01", |r| {
            let a = r.approved_recipe.as_mut().unwrap();
            let pose::Kept::Is(refs) = &mut a.references else {
                panic!()
            };
            refs.push(sent("outline", &sha('d')));
        });
        m.change(&m.repo, "P01", |r| {
            r.approved_recipe = pose::read(&m.home, "P01").unwrap().approved_recipe;
        });
        keep_picture(&m.home, &sha('d'));
        // An original only a candidate's line names.
        keep_picture(&m.home, &sha('e'));
        fs::write(
            m.home.join("poses/P02.candidates.jsonl"),
            format!(
                "{{\"sha256\":\"{}\",\"references\":[{{\"tag\":\"orig\",\"sha256\":\"{}\",\"from\":\"orig\"}}]}}\n",
                sha('c'),
                sha('e')
            ),
        )
        .unwrap();
        let d = m.drift();
        assert_eq!(d.count(), 0, "{d:?}");
        assert_eq!(
            (d.originals_home_only.len(), d.outlines_home_only.len()),
            (2, 1)
        );
        let o = m.cmd();
        assert_eq!(o.exit, 0);
        assert!(
            o.text.contains("3 pictures of the original's shape are in the home's run only, as expected (2 tagged orig, 1 tagged outline): none is kept in the theme's source, and gp theme pose refs makes both kinds again from your ROM\n"),
            "{}",
            o.text
        );
        assert_eq!(
            (&o.json["originals_expected"], &o.json["outlines_expected"]),
            (&json!(2), &json!(1))
        );
        // The source keeps the outline: a difference of its own kind,
        // whether the home has the picture or not.
        keep_picture(&m.repo, &sha('d'));
        for gone in [false, true] {
            if gone {
                fs::remove_file(m.home.join("kept").join(format!("{}.png", sha('d')))).unwrap();
            }
            let o = m.cmd();
            assert_eq!(o.exit, 1);
            assert_eq!(o.json["differences"], 1);
            assert_eq!(
                o.json["shapes_in_source"],
                json!([{"sha256": sha('d'), "kind": "outline", "by": ["P01"]}])
            );
            assert!(
                o.text.contains("kept/dddddddddddd.png: a picture of the original's shape is kept in the theme's source (tagged outline, named by P01)\n")
                    && o.text.contains("1 picture of the original's shape kept in the theme's source;"),
                "{}",
                o.text
            );
            assert_eq!(
                o.json["kept_repo_only"],
                json!({"named": [], "unnamed": []})
            );
        }
    }

    /// Each kept picture of the source that no record there names is
    /// listed with what else there still names it, whether the home has
    /// it or not, so a person sees which are safe to take away. The list
    /// is no difference, and the one the home lacks is none either.
    #[test]
    fn a_kept_picture_of_the_source_no_record_names_says_what_else_names_it() {
        let m = made();
        // In both places and named by nothing; by a candidate's line and
        // the ledger; and the bytes of a file of refs/ a refs.json names.
        for run in [&m.home, &m.repo] {
            keep_picture(run, &sha('1'));
            keep_picture(run, &sha('2'));
        }
        let face = b"a face, drawn new";
        let face_sha = crate::theme_pose_refs::sha_of(face);
        fs::create_dir_all(m.repo.join("refs")).unwrap();
        fs::write(m.repo.join("refs/face.png"), face).unwrap();
        fs::write(m.repo.join("kept").join(format!("{face_sha}.png")), face).unwrap();
        fs::write(
            m.repo.join("poses/P02.refs.json"),
            r#"{"face": "face.png"}"#,
        )
        .unwrap();
        fs::write(
            m.repo.join("poses/P01.candidates.jsonl"),
            format!("{{\"sha256\":\"{}\",\"round\":1}}\n", sha('2')),
        )
        .unwrap();
        for run in [&m.home, &m.repo] {
            fs::write(
                run.join("ledger.jsonl"),
                format!("{{\"call\":1,\"sha256\":\"{}\"}}\n", sha('2')),
            )
            .unwrap();
        }
        let d = m.drift();
        let got: Vec<(String, bool, Vec<String>)> = d
            .source_unnamed
            .iter()
            .map(|u| (u.sha256.clone(), u.in_home, u.named_else.clone()))
            .collect();
        let mut want = vec![
            (sha('1'), true, vec![]),
            (
                sha('2'),
                true,
                vec![
                    "P01's candidates' lines".to_owned(),
                    "the ledger".to_owned(),
                ],
            ),
            (
                face_sha.clone(),
                false,
                vec![
                    "refs/face.png, the same bytes".to_owned(),
                    "P02's refs.json, as refs/face.png".to_owned(),
                ],
            ),
        ];
        want.sort();
        assert_eq!(got, want);
        // The one the home lacks is no difference: no record names it.
        assert_eq!(d.count(), 0);
        assert_eq!(d.kept_repo_only.unnamed, std::slice::from_ref(&face_sha));
        let t = text(&d);
        assert!(
            t.contains("3 kept pictures in the theme's source are named by no pose's record there: 2 still named by something else there (a candidate's line, the ledger, a refs.json, a file of refs/, an element record's input) and 1 by nothing gp reads\n")
                && t.contains("  kept/111111111111.png: the home has it too; named by nothing else\n")
                && t.contains("  kept/222222222222.png: the home has it too; still named by P01's candidates' lines, the ledger\n"),
            "{t}"
        );
        assert_eq!(m.cmd().json["source_unnamed"].as_array().unwrap().len(), 3);
    }

    /// `sheets/sheets.json` is compared too, and a value that differs is
    /// named by its path: a part's flip the source's copy lacks.
    #[test]
    fn the_sheets_are_compared_and_a_value_that_differs_is_named() {
        let m = made();
        let sheets = |flip: &str| {
            format!(
                "{{\"sheets\":[{{\"id\":\"sheet-01\",\"cells\":[{{\"cell\":\"P01\",\"parts\":[{{\"key\":\"a\"{flip}}}]}}]}}]}}\n"
            )
        };
        for (run, flip) in [(&m.home, ",\"flip\":true"), (&m.repo, "")] {
            fs::create_dir_all(run.join("sheets")).unwrap();
            fs::write(run.join("sheets/sheets.json"), sheets(flip)).unwrap();
        }
        let d = m.drift();
        assert_eq!(d.count(), 1);
        let f = d
            .files
            .iter()
            .find(|f| f.file == "sheets/sheets.json")
            .unwrap();
        assert_eq!(f.state, "differ");
        assert_eq!(
            f.fields,
            [Field {
                field: "sheets[0].cells[0].parts[0].flip".to_owned(),
                home: "true".to_owned(),
                repo: "absent".to_owned()
            }]
        );
        let t = text(&d);
        assert!(
            t.contains("sheets/sheets.json: differs (1 line in the home's run, 1 line in the theme's source)\n  sheets/sheets.json: sheets[0].cells[0].parts[0].flip: home true | repo absent\n")
                && t.contains("gp theme pose land would carry sheets/sheets.json into the theme's source\n"),
            "{t}"
        );
        assert_eq!(d.carryable.files, ["sheets/sheets.json"]);
        // The same sheets: no difference.
        fs::write(m.repo.join("sheets/sheets.json"), sheets(",\"flip\":true")).unwrap();
        assert_eq!(m.drift().count(), 0);
    }

    /// A pose with a record in the home only is a difference when it is
    /// approved there, and work in progress when it is not. A kept
    /// picture that is a Git LFS pointer on disk is named. A folder is
    /// not compared with itself.
    #[test]
    fn work_in_progress_is_no_difference_a_pointer_is_and_one_folder_is_refused() {
        let m = made();
        let mut p3 = record("P03");
        p3.approved = false;
        pose::write(&m.home, &p3).unwrap();
        let d = m.drift();
        assert_eq!(
            (d.count(), &d.records.home_working[..]),
            (0, &["P03".to_owned()][..])
        );
        assert!(
            text(&d).contains("1 pose has a record in the home's run only and is not approved there, so no difference: P03\n"),
            "{}",
            text(&d)
        );
        m.change(&m.home, "P03", |r| r.approved = true);
        let d = m.drift();
        assert_eq!(
            (d.count(), &d.records.home_only[..]),
            (1, &["P03".to_owned()][..])
        );
        fs::remove_file(pose::record_path(&m.home, "P03")).unwrap();
        fs::write(
            m.repo.join("kept").join(format!("{}.png", sha('a'))),
            "version https://git-lfs.github.com/spec/v1\noid sha256:aa\nsize 9\n",
        )
        .unwrap();
        let d = m.drift();
        assert_eq!(d.count(), 1);
        assert_eq!(d.pointers_repo, [format!("{}.png", sha('a'))]);
        assert!(
            text(&d).contains(".png: in the theme's source it is a Git LFS pointer and not its picture (git lfs pull writes the picture)\n"),
            "{}",
            text(&d)
        );
        let e = crate::theme_pose::run(
            &PoseCmd::Drift {
                game: G.to_owned(),
                theme: T.to_owned(),
                run: Some(m.repo.clone()),
                src: Some(m.src.clone()),
            },
            &m.paths,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("a folder is not compared with itself"), "{e}");
    }

    /// The command writes nothing, and it refuses a place that is not
    /// there by name.
    #[test]
    fn the_command_writes_nothing_and_names_a_folder_that_is_not_there() {
        let m = made();
        m.change(&m.home, "P02", |r| r.model = "another".to_owned());
        let listing = |d: &Path| {
            let mut all = Vec::new();
            let mut todo = vec![d.to_path_buf()];
            while let Some(p) = todo.pop() {
                for e in fs::read_dir(&p).unwrap().flatten() {
                    if e.path().is_dir() {
                        todo.push(e.path());
                    } else {
                        all.push((e.path(), fs::read(e.path()).unwrap()));
                    }
                }
            }
            all.sort();
            all
        };
        let before = listing(m._d.path());
        assert_eq!(m.cmd().exit, 1);
        assert_eq!(listing(m._d.path()), before);
        fs::remove_dir_all(&m.repo).unwrap();
        let e = crate::theme_pose::run(
            &PoseCmd::Drift {
                game: G.to_owned(),
                theme: T.to_owned(),
                run: Some(m.home.clone()),
                src: Some(m.src.clone()),
            },
            &m.paths,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(
            e.ends_with("is not there: the theme's source keeps no copy of its run"),
            "{e}"
        );
        assert_eq!(ladder_note(&m.home, &m.repo), None);
    }
}
