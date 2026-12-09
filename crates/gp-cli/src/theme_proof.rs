//! The proof that a record with a script step gave its files when gp ran
//! it (docs/formats/element.md, "A script record's proof"; GitHub issue
//! 101).
//!
//! A script is run only on the person's yes (`gp theme element check
//! --run-scripts`), so `gp theme catalogue` and `gp progress GAME/THEME`,
//! which run none, could never say that such a record still makes its
//! pictures. The proof is what a run leaves for them: when check has run
//! a record's scripts and every output equals its file, it adds one line
//! to `elements/proved/ID.jsonl` in the theme's source folder, with the
//! sha256 of the record's file, of each script, of each input that is a
//! file and of each output's file, gp's version and when.
//!
//! The file's last line is the proof. It holds while every one of those
//! hashes is the file's now; a record, script, input or output that
//! changed since makes it stale, and what changed is named. A run that
//! gives other pixels while a proof holds adds a line that says so, which
//! ends the proof. Lines are only ever added, so the file is a new file or
//! added lines in the games checkout.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use anyhow::{Context, Result};
use gp_mcp::element::{self, Record, Source, Step};
use serde::{Deserialize, Serialize};

use crate::theme_element::{Folders, from_file, short};

/// The format word each line starts with.
pub(crate) const FORMAT: &str = "gp-element-proof 1";

/// What stands in for a hash of a file that can't be read.
const GONE: &str = "not there";

/// One file the proof names, with its bytes' sha256 at the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Named {
    /// What it is to the record, in words: `the script PATH (step N)`,
    /// `input NAME (FROM)`, `step N's input NAME (FROM)`, or an output's
    /// file as art.txt names it.
    pub(crate) what: String,
    pub(crate) sha256: String,
}

/// One run of a record's scripts, as a line of its proof file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Line {
    pub(crate) format: String,
    pub(crate) element: String,
    /// Whether every output the run made equals its file.
    pub(crate) equal: bool,
    /// The record's file, `elements/ID.toml`.
    pub(crate) record_sha256: String,
    pub(crate) scripts: Vec<Named>,
    pub(crate) inputs: Vec<Named>,
    pub(crate) outputs: Vec<Named>,
    /// gp's version at the run.
    pub(crate) gp: String,
    /// When, in ms since the epoch.
    pub(crate) at_ms: u64,
}

/// A script record's proof, as it stands now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Proof {
    /// No run of its scripts left one.
    None,
    /// The last run gave the files, and nothing it names changed since:
    /// when and with which gp, in words.
    Holds(String),
    /// There is one and it does not hold: each reason.
    Stale(Vec<String>),
}

/// The folder of a theme's proofs, in its source folder.
pub(crate) fn dir(src: &std::path::Path) -> PathBuf {
    element::dir(src).join("proved")
}

/// An element's proof file.
pub(crate) fn path(src: &std::path::Path, id: &str) -> PathBuf {
    dir(src).join(format!("{id}.jsonl"))
}

fn sha_at(p: &std::path::Path) -> String {
    fs::read(p).map_or_else(|_| GONE.to_owned(), |b| element::sha_of(&b))
}

/// The hashes a proof names, as the files are now. Nothing is run.
fn now(f: &Folders, r: &Record, equal: bool) -> Line {
    let of = |from: &str| from_file(f, from).map_or_else(|_| GONE.to_owned(), |p| sha_at(&p));
    let mut inputs = Vec::new();
    if let Source::Derived(d) = &r.source {
        inputs.extend(d.inputs.iter().map(|i| Named {
            what: format!("input {} ({})", i.name, i.from),
            sha256: of(&i.from),
        }));
    }
    let mut scripts = Vec::new();
    for (at, step) in r.steps.iter().enumerate() {
        let Step::Script {
            run, inputs: given, ..
        } = step
        else {
            continue;
        };
        scripts.push(match crate::theme_script::script_now(&f.src, run) {
            Ok((path, sha)) => Named {
                what: format!("the script {path} (step {})", at + 1),
                sha256: sha,
            },
            Err(_) => Named {
                what: format!("the script of step {} (`{}`)", at + 1, run.join(" ")),
                sha256: GONE.to_owned(),
            },
        });
        inputs.extend(
            given
                .iter()
                .filter(|i| !i.from.starts_with("picture:"))
                .map(|i| Named {
                    what: format!("step {}'s input {} ({})", at + 1, i.name, i.from),
                    sha256: of(&i.from),
                }),
        );
    }
    Line {
        format: FORMAT.to_owned(),
        element: r.id.clone(),
        equal,
        record_sha256: sha_at(&element::record_path(&f.src, &r.id)),
        scripts,
        inputs,
        outputs: r
            .outputs
            .iter()
            .map(|o| Named {
                what: o.file.clone(),
                sha256: sha_at(&crate::theme_element::output_file(f, &o.file)),
            })
            .collect(),
        gp: env!("CARGO_PKG_VERSION").to_owned(),
        at_ms: crate::journeys::now_ms(),
    }
}

/// The proof file's last line: None when there is no file or no line,
/// an error when the line is not one this gp reads.
fn last(f: &Folders, id: &str) -> Option<Result<Line, String>> {
    let text = fs::read_to_string(path(&f.src, id)).ok()?;
    let line = text.lines().rev().find(|l| !l.trim().is_empty())?;
    Some(match serde_json::from_str::<Line>(line) {
        Ok(l) if l.format == FORMAT && l.element == id => Ok(l),
        Ok(l) => Err(format!(
            "its last line is {:?} for element {:?}, not {FORMAT:?} for this one",
            l.format, l.element
        )),
        Err(e) => Err(format!("its last line can't be read: {e}")),
    })
}

/// What of `was` is not as `is`: each file named whose hash is another,
/// and each named by one and not the other.
fn changed(was: &Line, is: &Line) -> Vec<String> {
    let mut out = Vec::new();
    let since = |what: &str, a: &str, b: &str| {
        format!(
            "{what} changed since it was proved: proved {}, now {}",
            short(a),
            short(b)
        )
    };
    if was.record_sha256 != is.record_sha256 {
        out.push(since(
            &format!("the record elements/{}.toml", is.element),
            &was.record_sha256,
            &is.record_sha256,
        ));
    }
    for (kind, a, b) in [
        ("", &was.scripts, &is.scripts),
        ("", &was.inputs, &is.inputs),
        ("the output ", &was.outputs, &is.outputs),
    ] {
        for n in b {
            match a.iter().find(|x| x.what == n.what) {
                Some(x) if x.sha256 == n.sha256 => {}
                Some(x) => out.push(since(&format!("{kind}{}", n.what), &x.sha256, &n.sha256)),
                None => out.push(format!("{kind}{} is not in the proof", n.what)),
            }
        }
        for x in a.iter().filter(|x| !b.iter().any(|n| n.what == x.what)) {
            out.push(format!(
                "{kind}{} is in the proof and no longer in the record",
                x.what
            ));
        }
    }
    out
}

/// When a line's run was and with which gp: `on 2026-12-02 14:05 UTC with
/// gp 0.1.2`.
fn run_words(l: &Line) -> String {
    format!(
        "on {} with gp {}",
        crate::theme_catalogue::when(l.at_ms),
        l.gp
    )
}

/// The proof of record `r` as it stands now. Reads and hashes the files
/// it names; starts no process and writes nothing.
pub(crate) fn read(f: &Folders, r: &Record) -> Proof {
    match last(f, &r.id) {
        None => Proof::None,
        Some(Err(e)) => Proof::Stale(vec![e]),
        Some(Ok(l)) if !l.equal => Proof::Stale(vec![format!(
            "the last run of its scripts, {}, gave other pixels than its files",
            run_words(&l)
        )]),
        Some(Ok(l)) => {
            let reasons = changed(&l, &now(f, r, true));
            if reasons.is_empty() {
                Proof::Holds(run_words(&l))
            } else {
                Proof::Stale(reasons)
            }
        }
    }
}

/// Keeps what a run of `r`'s scripts found, `equal` being whether every
/// output it made is its file. An equal run adds a proof line unless the
/// proof there already holds; a run that differs adds a line that ends a
/// proof that held, and nothing otherwise. Gives what was written, in
/// words, or None when nothing was.
pub(crate) fn settle(f: &Folders, r: &Record, equal: bool) -> Result<Option<String>> {
    let line = now(f, r, equal);
    let held = matches!(last(f, &r.id), Some(Ok(l)) if l.equal && changed(&l, &line).is_empty());
    if equal == held {
        return Ok(None);
    }
    let p = path(&f.src, &r.id);
    fs::create_dir_all(dir(&f.src)).with_context(|| dir(&f.src).display().to_string())?;
    let ends_whole = fs::read(&p).map_or(true, |b| b.is_empty() || b.ends_with(b"\n"));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .with_context(|| p.display().to_string())?;
    // The line and its newline in one write, so a line another process
    // appends at the same time is never inside it (local file systems).
    let text = serde_json::to_string(&line)?;
    let text = format!("{}{text}\n", if ends_whole { "" } else { "\n" });
    file.write_all(text.as_bytes())
        .with_context(|| p.display().to_string())?;
    let name = format!("elements/proved/{}.jsonl", r.id);
    Ok(Some(if equal {
        format!(
            "{}: its scripts gave its {}, and {name} keeps the proof",
            r.id,
            crate::theme_element::plural(r.outputs.len(), "file", "files")
        )
    } else {
        format!(
            "{}: its scripts gave other pixels, and {name} says its proof no longer holds",
            r.id
        )
    }))
}
