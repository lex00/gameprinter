//! A model folder's files: `model.toml` and, optionally, part files
//! `model/NAME.toml` (docs/model.md, "A model in parts").
//!
//! The model is the text of `model.toml` followed by each part's, in name
//! order, parsed as one TOML document. A table or key given in two files
//! is refused with both files named, and an error names the file and the
//! line in it.
//!
//! This is the one reader ([`read`], [`Files::read`]) and the one writer
//! ([`write`], [`Files::write`]) of a model folder. Nothing else joins
//! [`MODEL_FILE`] to a folder to read or write a model. A copy takes
//! [`paths`], every file of the model.
//!
//! A folder with a `model/` folder is written by a fixed rule:
//! `model/board-LEVEL.toml` holds `levels.LEVEL.present.board`,
//! `model/scenes.toml` the scenes, `model/evidence.toml` the evidence, and
//! `model.toml` the rest. A folder without one keeps one file.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::model::{BoardLook, Evidence};
use crate::{Error, MODEL_FILE, Model};

/// The folder of a model's part files, beside `model.toml`.
pub const PARTS_DIR: &str = "model";

/// The part that holds the scenes.
pub const SCENES_PART: &str = "scenes.toml";

/// The part that holds the evidence.
pub const EVIDENCE_PART: &str = "evidence.toml";

/// True when `dir` holds a model: it has a `model.toml`.
pub fn exists(dir: &Path) -> bool {
    dir.join(MODEL_FILE).is_file()
}

/// True when `dir`'s model is in parts: it has a `model/` folder.
pub fn has_parts(dir: &Path) -> bool {
    dir.join(PARTS_DIR).is_dir()
}

/// The path of `dir`'s `model.toml`, for a message or a watch. Read and
/// write the model through [`read`] and [`write`].
pub fn main_file(dir: &Path) -> PathBuf {
    dir.join(MODEL_FILE)
}

/// Every file of `dir`'s model that is there: `model.toml`, then each part
/// in name order. A copy or a digest of the model takes these.
pub fn paths(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if exists(dir) {
        out.push(dir.join(MODEL_FILE));
    }
    out.extend(part_paths(dir));
    out
}

/// The names of every file of `dir`'s model, relative to `dir`, with `/`
/// between folder and file (`model.toml`, `model/scenes.toml`).
pub fn names(dir: &Path) -> Vec<String> {
    paths(dir)
        .iter()
        .filter_map(|p| p.strip_prefix(dir).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// True for a path, relative to a game's folder, that is a file of its
/// model: `model.toml` or `model/NAME.toml`.
pub fn is_model_file(rel: &str) -> bool {
    let rel = rel.replace('\\', "/");
    rel == MODEL_FILE
        || rel
            .strip_prefix(PARTS_DIR)
            .and_then(|r| r.strip_prefix('/'))
            .is_some_and(|n| !n.contains('/') && n.ends_with(".toml"))
}

fn part_paths(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir.join(PARTS_DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .collect();
    out.sort();
    out
}

/// A model's files and their text: `model.toml` first, then the parts by
/// name. Names are relative to the folder (`model/scenes.toml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub files: Vec<(String, String)>,
}

impl Files {
    /// The files of `dir`'s model. A folder without `model.toml` is an
    /// error.
    pub fn read(dir: &Path) -> Result<Self, Error> {
        let mut files = Vec::new();
        for p in paths(dir) {
            let text = fs::read_to_string(&p)
                .map_err(|e| Error::Io(format!("reading {}: {e}", p.display())))?;
            let name = p.strip_prefix(dir).map_or_else(
                |_| p.display().to_string(),
                |r| r.to_string_lossy().replace('\\', "/"),
            );
            files.push((name, text));
        }
        if files.first().is_none_or(|(n, _)| n != MODEL_FILE) {
            return Err(Error::Io(format!(
                "reading {}: there is no {MODEL_FILE}",
                dir.join(MODEL_FILE).display()
            )));
        }
        Ok(Self { files })
    }

    /// One file, `model.toml`, holding `text`.
    pub fn one(text: impl Into<String>) -> Self {
        Self {
            files: vec![(MODEL_FILE.to_owned(), text.into())],
        }
    }

    /// True when the model has part files.
    pub fn in_parts(&self) -> bool {
        self.files.len() > 1
    }

    /// The model's text: every file's, one after another, with a line
    /// break between two when the first doesn't end in one. A model in one
    /// file is that file's text.
    pub fn joined(&self) -> String {
        let mut out = String::new();
        for (i, _) in self.files.iter().enumerate() {
            out.push_str(&self.files[i].1);
            if self.breaks(i) {
                out.push('\n');
            }
        }
        out
    }

    /// True when [`Self::joined`] puts a line break after file `i`.
    fn breaks(&self, i: usize) -> bool {
        let t = &self.files[i].1;
        i + 1 < self.files.len() && !t.is_empty() && !t.ends_with('\n')
    }

    /// The file and the line in it (from 1) of a byte of [`Self::joined`].
    pub fn locate(&self, at: usize) -> (&str, usize) {
        let mut start = 0;
        let last = self.files.len().saturating_sub(1);
        for (i, (name, t)) in self.files.iter().enumerate() {
            let len = t.len() + usize::from(self.breaks(i));
            if at < start + len || i == last {
                let within = &t[..at.saturating_sub(start).min(t.len())];
                return (name, within.matches('\n').count() + 1);
            }
            start += len;
        }
        (MODEL_FILE, 1)
    }

    /// The model, from the files parsed as one TOML document. An error
    /// names the file and the line in it, and a table or key given twice
    /// names both files.
    pub fn parse(&self) -> Result<Model, Error> {
        for (i, (name, text)) in self.files.iter().enumerate() {
            let alone: toml::Table = toml::from_str(text).map_err(|e| at_line(name, text, &e))?;
            if i > 0
                && let Some((k, _)) = alone.iter().find(|(_, v)| !v.is_table())
            {
                return Err(Error::Parse(format!(
                    "{name}: `{k}` is outside a table; a part file holds tables only"
                )));
            }
        }
        let text = self.joined();
        if toml::from_str::<toml::Table>(&text).is_err() {
            // Each file parses alone, so two of them give one thing twice.
            for (k, (second, b)) in self.files.iter().enumerate().skip(1) {
                for (first, a) in &self.files[..k] {
                    let both = format!("{a}\n{b}");
                    if let Err(e) = toml::from_str::<toml::Table>(&both) {
                        let line = e.span().map_or(1, |s| {
                            let off = s.start.saturating_sub(a.len() + 1);
                            b[..off.min(b.len())].matches('\n').count() + 1
                        });
                        let said = b.lines().nth(line - 1).unwrap_or("").trim();
                        return Err(Error::Parse(format!(
                            "{second} line {line}: {} `{said}` (given in {first} too)",
                            e.message().trim()
                        )));
                    }
                }
            }
        }
        match Model::parse(&text) {
            Ok(m) => Ok(m),
            Err(Error::Parse(_)) => {
                let e = toml::from_str::<Model>(&text).err();
                Err(Error::Parse(
                    match e.as_ref().and_then(|e| e.span().map(|s| (e, s))) {
                        Some((e, s)) => {
                            let (file, line) = self.locate(s.start);
                            format!("{file} line {line}: {}", needs(e.message().trim()))
                        }
                        None => format!(
                            "{}: {}",
                            self.files
                                .iter()
                                .map(|(n, _)| n.as_str())
                                .collect::<Vec<_>>()
                                .join(", "),
                            e.map_or_else(
                                || "the model doesn't parse".to_owned(),
                                |e| e.message().trim().to_owned()
                            )
                        ),
                    },
                ))
            }
            Err(e) => Err(e),
        }
    }

    /// The canonical files of `model`: one `model.toml`, or with `parts`
    /// the files the rule gives (the module's doc).
    pub fn of(model: &Model, parts: bool) -> Self {
        if !parts {
            return Self::one(model.to_toml());
        }
        let mut rest = model.clone();
        let mut files = Vec::new();
        let mut boards: Vec<(String, String)> = Vec::new();
        for (name, level) in &mut rest.levels {
            if let Some(board) = level.core.present.as_mut().and_then(|p| p.board.take()) {
                boards.push((
                    format!("{PARTS_DIR}/board-{name}.toml"),
                    to_text(&BoardPart {
                        levels: BTreeMap::from([(
                            name.as_str(),
                            BoardLevel {
                                present: BoardPresent { board: &board },
                            },
                        )]),
                    }),
                ));
            }
        }
        let scenes = std::mem::take(&mut rest.scenes);
        let evidence = std::mem::take(&mut rest.evidence);
        files.push((MODEL_FILE.to_owned(), rest.to_toml()));
        files.extend(boards);
        if !evidence.is_empty() {
            files.push((
                format!("{PARTS_DIR}/{EVIDENCE_PART}"),
                to_text(&EvidencePart {
                    evidence: &evidence,
                }),
            ));
        }
        if !scenes.is_empty() {
            files.push((
                format!("{PARTS_DIR}/{SCENES_PART}"),
                to_text(&ScenesPart { scenes: &scenes }),
            ));
        }
        files[1..].sort();
        Self { files }
    }

    /// Writes the files into `dir`, and with parts the `model/` folder;
    /// a part file there that isn't one of them is removed.
    pub fn write(&self, dir: &Path) -> Result<(), Error> {
        let io = |p: &Path, e: std::io::Error| Error::Io(format!("writing {}: {e}", p.display()));
        if self.in_parts() || has_parts(dir) {
            let parts = dir.join(PARTS_DIR);
            fs::create_dir_all(&parts).map_err(|e| io(&parts, e))?;
        }
        for (name, text) in &self.files {
            let p = dir.join(name);
            if fs::read_to_string(&p).is_ok_and(|t| &t == text) {
                continue;
            }
            fs::write(&p, text).map_err(|e| io(&p, e))?;
        }
        for p in part_paths(dir) {
            let name = p
                .strip_prefix(dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if !self.files.iter().any(|(n, _)| *n == name) {
                fs::remove_file(&p).map_err(|e| io(&p, e))?;
            }
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct BoardPart<'a> {
    levels: BTreeMap<&'a str, BoardLevel<'a>>,
}

#[derive(Serialize)]
struct BoardLevel<'a> {
    present: BoardPresent<'a>,
}

#[derive(Serialize)]
struct BoardPresent<'a> {
    board: &'a BoardLook,
}

#[derive(Serialize)]
struct EvidencePart<'a> {
    evidence: &'a BTreeMap<String, Evidence>,
}

#[derive(Serialize)]
struct ScenesPart<'a> {
    scenes: &'a BTreeMap<String, crate::scene::Scene>,
}

fn to_text<T: Serialize>(part: &T) -> String {
    toml::to_string(part).expect("a parsed model serializes")
}

/// A parse error's words with what the table needs, for a field left out:
/// "missing field `hitbox`" alone sent a person who typed a new kind of
/// body to the schema (GitHub issue 327).
fn needs(message: &str) -> String {
    let Some(field) = message
        .strip_prefix("missing field `")
        .and_then(|m| m.strip_suffix('`'))
    else {
        return message.to_owned();
    };
    let what = match field {
        "hitbox" => {
            "a kind of body needs a `hitbox` table (`x`, `y`, `w`, `h`, in pixels from its top left) beside its `size`"
        }
        "size" => "a kind of body needs `size = [W, H]` in pixels",
        _ => "this table needs it",
    };
    format!("{message}: {what} (docs/model.md says what each table takes)")
}

fn at_line(name: &str, text: &str, e: &toml::de::Error) -> Error {
    let line = e.span().map_or(1, |s| {
        text[..s.start.min(text.len())].matches('\n').count() + 1
    });
    Error::Parse(format!("{name} line {line}: {}", needs(e.message().trim())))
}

/// The file of a model laid out by the rule that holds a model path's
/// fact: `model/evidence.toml` for `evidence...`, `model/scenes.toml` for
/// `scenes...`, `model/board-LEVEL.toml` for `levels.LEVEL.present.board...`,
/// else `model.toml`. One file is always `model.toml`.
pub fn file_for(path: &str, parts: bool) -> String {
    if !parts {
        return MODEL_FILE.to_owned();
    }
    let steps: Vec<&str> = path.split(['.', '[']).collect();
    match steps.as_slice() {
        ["evidence", ..] => format!("{PARTS_DIR}/{EVIDENCE_PART}"),
        ["scenes", ..] => format!("{PARTS_DIR}/{SCENES_PART}"),
        ["levels", level, "present", "board", ..] => format!("{PARTS_DIR}/board-{level}.toml"),
        _ => MODEL_FILE.to_owned(),
    }
}

/// The model in `dir`, from `model.toml` and its parts.
pub fn read(dir: &Path) -> Result<Model, Error> {
    Files::read(dir)?.parse()
}

/// The model's text in `dir`: every file's, joined. Use it where a model is
/// read as plain TOML or its text is hashed.
pub fn read_text(dir: &Path) -> Result<String, Error> {
    Ok(Files::read(dir)?.joined())
}

/// The files a path names: a model folder's, a folder's `model.toml` with
/// its parts, or another file alone (a model written somewhere else).
pub fn files_at(path: &Path) -> Result<Files, Error> {
    if path.is_dir() {
        return Files::read(path);
    }
    if path.file_name().is_some_and(|n| n == MODEL_FILE)
        && let Some(dir) = path.parent()
    {
        return Files::read(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        });
    }
    let text = fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("reading {}: {e}", path.display())))?;
    let name = path.display().to_string();
    Ok(Files {
        files: vec![(name, text)],
    })
}

/// The model a path names ([`files_at`]).
pub fn read_at(path: &Path) -> Result<Model, Error> {
    files_at(path)?.parse()
}

/// The model's text a path names ([`files_at`]), its files joined.
pub fn read_text_at(path: &Path) -> Result<String, Error> {
    Ok(files_at(path)?.joined())
}

/// The model's text in `dir` and the model it parses as.
pub fn read_both(dir: &Path) -> Result<(String, Model), Error> {
    let f = Files::read(dir)?;
    let m = f.parse()?;
    Ok((f.joined(), m))
}

/// Writes `model` into `dir` in canonical form, keeping its layout: one
/// file, or parts by the rule when `dir` has a `model/` folder.
pub fn write(dir: &Path, model: &Model) -> Result<(), Error> {
    Files::of(model, has_parts(dir)).write(dir)
}

/// Writes a model's text into `dir`. One file is written as it is; a
/// model in parts is parsed and written by the rule, so the text must be a
/// model.
pub fn write_text(dir: &Path, text: &str) -> Result<(), Error> {
    if has_parts(dir) {
        write(dir, &Model::parse(text)?)
    } else {
        Files::one(text).write(dir)
    }
}

/// Splits a one-file model into parts by the rule. The parsed model stays
/// equal.
pub fn split(dir: &Path) -> Result<Files, Error> {
    let model = read(dir)?;
    let files = Files::of(&model, true);
    files.write(dir)?;
    Ok(files)
}

/// Joins a model in parts back into one `model.toml` and removes the
/// `model/` folder. The parsed model stays equal.
pub fn join(dir: &Path) -> Result<Files, Error> {
    let model = read(dir)?;
    let files = Files::of(&model, false);
    let parts = dir.join(PARTS_DIR);
    for p in part_paths(dir) {
        fs::remove_file(&p).map_err(|e| Error::Io(format!("removing {}: {e}", p.display())))?;
    }
    files.write(dir)?;
    if parts.is_dir() {
        // Other files in it stay; the folder goes when it is empty.
        let _ = fs::remove_dir(&parts);
    }
    Ok(files)
}

/// Copies `from`'s model files into `to`, parts and all, removing part
/// files in `to` that `from` doesn't have.
pub fn copy(from: &Path, to: &Path) -> Result<(), Error> {
    Files::read(from)?.write(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The small made-up model with a board look on its level and a scene.
    fn whole() -> String {
        let small = crate::tests::SMALL
            .replace("systems = [", "events = [\"demo.over\"]\nsystems = [")
            .replace("\"camera\"]", "\"camera\", \"scenes\"]")
            .replace(
                "[[levels.one.spawn]]\nentity = \"hero\"",
                "[levels.one.present]\nlabel = \"1-1\"\n\n\
                 [levels.one.present.board]\npalette = \"colors\"\n\n\
                 [[levels.one.present.board.palette_writes]]\nat = 0x60\nslot = \"pokes\"\n\n\
                 [[levels.one.spawn]]\nentity = \"hero\"",
            );
        format!(
            "{small}\n[scenes.demo]\nroutine = \"$C400\"\nwhile = \"game.playing\"\nthen = \"demo.over\"\n\n\
             [scenes.demo.actors.hero]\nentity = \"hero\"\nslot = 0\n\n\
             [[scenes.demo.steps]]\npc = \"$C452\"\nwait = {{ frames = {{ imm = \"$C44D\" }} }}\n"
        )
    }

    fn put(dir: &Path, name: &str, text: &str) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn a_model_in_parts_parses_as_the_joined_text() {
        let model = Model::parse(&whole()).unwrap();
        let files = Files::of(&model, true);
        let names: Vec<&str> = files.files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "model.toml",
                "model/board-one.toml",
                "model/evidence.toml",
                "model/scenes.toml"
            ]
        );
        assert!(!files.files[0].1.contains("[scenes"));
        assert!(!files.files[0].1.contains("[evidence"));
        assert!(!files.files[0].1.contains("board"));
        assert!(files.files[0].1.contains("label = \"1-1\""));
        assert_eq!(Model::parse(&files.joined()).unwrap(), model);
        assert_eq!(files.parse().unwrap(), model);

        let d = tempfile::tempdir().unwrap();
        files.write(d.path()).unwrap();
        assert!(has_parts(d.path()));
        assert_eq!(read(d.path()).unwrap(), model);
        assert_eq!(Files::read(d.path()).unwrap(), files);
        assert_eq!(super::names(d.path()), names_of(&files));
        // Writing the model again keeps its layout and its text.
        write(d.path(), &model).unwrap();
        assert_eq!(Files::read(d.path()).unwrap(), files);
        // An error names the file and the line in it.
        let scenes = d.path().join("model/scenes.toml");
        let text = fs::read_to_string(&scenes).unwrap();
        fs::write(&scenes, text.replace("routine = ", "rootine = ")).unwrap();
        let e = read(d.path()).unwrap_err().to_string();
        let line = text.lines().position(|l| l.starts_with("routine")).unwrap() + 1;
        assert!(
            e.starts_with(&format!("model/scenes.toml line {line}:")),
            "{e}"
        );
    }

    fn names_of(f: &Files) -> Vec<String> {
        f.files.iter().map(|(n, _)| n.clone()).collect()
    }

    #[test]
    fn a_key_in_two_parts_is_refused_with_both_files() {
        let model = Model::parse(crate::tests::SMALL).unwrap();
        let d = tempfile::tempdir().unwrap();
        Files::of(&model, true).write(d.path()).unwrap();
        // The same evidence entry in model.toml and in its part.
        let main = fs::read_to_string(d.path().join(MODEL_FILE)).unwrap();
        put(
            d.path(),
            MODEL_FILE,
            &format!("{main}\n[evidence.input]\nsource = \"stated\"\nconfidence = 100\n"),
        );
        let e = read(d.path()).unwrap_err().to_string();
        assert!(e.contains("model/evidence.toml line"), "{e}");
        assert!(e.contains("model.toml too"), "{e}");
        // The same key in two parts.
        put(d.path(), MODEL_FILE, &main);
        put(
            d.path(),
            "model/zz.toml",
            "[evidence.input]\nsource = \"stated\"\nconfidence = 100\n",
        );
        let e = read(d.path()).unwrap_err().to_string();
        assert!(e.starts_with("model/zz.toml line 1:"), "{e}");
        assert!(e.contains("given in model/evidence.toml too"), "{e}");
        // A part's keys go under a table.
        put(d.path(), "model/zz.toml", "loose = 1\n");
        let e = read(d.path()).unwrap_err().to_string();
        assert!(e.contains("model/zz.toml") && e.contains("`loose`"), "{e}");
    }

    #[test]
    fn split_then_join_gives_the_same_text() {
        let model = Model::parse(&whole()).unwrap();
        let one = model.to_toml();
        let d = tempfile::tempdir().unwrap();
        put(d.path(), MODEL_FILE, &one);
        let parts = split(d.path()).unwrap();
        assert!(parts.in_parts());
        assert_eq!(read(d.path()).unwrap(), model);
        assert_eq!(paths(d.path()).len(), 4);
        // Fmt's text of the parts is what split wrote.
        assert_eq!(Files::of(&read(d.path()).unwrap(), true), parts);
        join(d.path()).unwrap();
        assert!(!has_parts(d.path()));
        assert_eq!(fs::read_to_string(d.path().join(MODEL_FILE)).unwrap(), one);
        assert!(is_model_file("model/scenes.toml") && is_model_file("model.toml"));
        assert!(!is_model_file("model/a/b.toml") && !is_model_file("mapping.toml"));
    }

    #[test]
    fn a_missing_field_says_what_the_table_needs() {
        let said = needs("missing field `hitbox`");
        assert!(said.contains("`x`, `y`, `w`, `h`"), "{said}");
        assert!(needs("missing field `other`").contains("docs/model.md"));
        assert_eq!(needs("invalid type: string"), "invalid type: string");
    }
}
