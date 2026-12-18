//! One source for each copied fact (GitHub issue 212;
//! docs/formats/sources.md). A fact a package folder needs in more than one
//! file has one file that is its source; every other place is a copy.
//! [`FACTS`] is the one table of them: the doc names the same rows, and
//! [`check`] reads the copies of the rows it can check and names each one
//! that disagrees with its source. `gp package check-sources DIR` prints
//! them and, with `--write`, rewrites the copies from their sources; `gp
//! package scan`, which the games repo's commit hook runs on each package
//! a commit changes, fails on them too.
//!
//! A copy is rewritten in place: only its value on its own line changes,
//! so every comment and the order of the file stay as the file's writer
//! keeps them.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::Outcome;
use crate::template::sha256_hex;

/// How a fact's copies are kept equal to its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// [`check`] reads them in a package folder, and `--write` rewrites
    /// them.
    Checked,
    /// Something else makes them from the source: the words say what.
    Made(&'static str),
}

/// One copied fact: its source and its copies, as docs/formats/sources.md
/// names them.
pub(crate) struct Fact {
    pub what: &'static str,
    pub source: &'static str,
    pub copies: &'static [&'static str],
    pub kept: Kept,
}

/// Every copied fact. The doc's table has a row for each, in this order.
pub(crate) const FACTS: &[Fact] = &[
    Fact {
        what: "A ROM set's SHA-256",
        source: "roms.toml [[source]] sha256, by the source's id",
        copies: &[
            "package.toml [[rom.entry]] sha256, the entry of the same id",
            "template.toml [source] accepts, by its id",
            "template.toml [[loads]] accepts, by its source",
            "corpus.toml [target] rom, by its game",
        ],
        kept: Kept::Checked,
    },
    Fact {
        what: "An asset map's hash",
        source: "the SHA-256 of the asset map file itself",
        copies: &[
            "package.toml [[rom.entry]] asset_map_sha256, for its asset_map",
            "template.toml [recipe] asset_map_sha256, for its asset_map",
            "template.toml [[loads]] asset_map_sha256, for its asset_map",
        ],
        kept: Kept::Checked,
    },
    Fact {
        what: "The corpus's name, version and recipes hash",
        source: "corpus.toml [corpus] name, version and recipes",
        copies: &["package.toml [corpus] name, version and recipes"],
        kept: Kept::Checked,
    },
    Fact {
        what: "A package's name",
        source: "package.toml [package] name",
        copies: &[
            "template.toml [template] game, the name after the namespace",
            "theme/look.txt id, the name after the namespace",
        ],
        kept: Kept::Checked,
    },
    Fact {
        what: "A theme's title",
        source: "package.toml [package] title",
        copies: &["theme/look.txt title"],
        kept: Kept::Checked,
    },
    Fact {
        what: "A package's name and version, published",
        source: "package.toml [package] name and version",
        copies: &[
            "gp registry publish's --name and --version",
            "the registry's packages/NAME/VERSION and its list files",
            "the published record, $GP_HOME/work/published/GAME.json",
        ],
        kept: Kept::Made(
            "gp registry publish reads them from package.toml and refuses a --name or --version that differs; the registry's files and the record are written by the publish",
        ),
    },
    Fact {
        what: "A ROM set's lifted hash",
        source: "the lift of the ROM through its asset map",
        copies: &[
            "package.toml [[rom.entry]] lifted_sha256",
            "template.toml [recipe] lifted_sha256",
        ],
        kept: Kept::Made(
            "it needs the ROM: gp package scan names a stale one when the ROM is here, and gp template build --write rewrites an authored game's",
        ),
    },
    Fact {
        what: "gp's version",
        source: "crates/gp-cli/Cargo.toml version, in gameprinter",
        copies: &[
            "Cargo.lock's gp-cli version",
            "plugin/.claude-plugin/plugin.json version",
            ".claude-plugin/marketplace.json plugins[].version",
            "the release's tag, v and the version",
            "the Homebrew formula's version",
            "gp --version",
            "CHANGELOG.md's heading for the release",
        ],
        kept: Kept::Made(
            "the release stamps the first three and cuts the tag (chant.config.ts, release.version), the publish writes the formula, the build reads Cargo.toml for gp --version, and the cut fails when CHANGELOG.md has no section for the version (scripts/release/changelog.sh)",
        ),
    },
];

/// A copy that disagrees with its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Disagreement {
    /// The file holding the copy, relative to the package folder.
    pub file: String,
    /// Where in it, as `[table] key` (`[[table]] #N key` for the Nth of
    /// an array of tables, from 1).
    pub key: String,
    /// What the copy says.
    pub value: String,
    /// The source's file, its key and what it says.
    pub source_file: String,
    pub source_key: String,
    pub source_value: String,
    /// How `--write` rewrites the copy, or None when it can't (the source
    /// has no value to copy).
    edit: Option<Edit>,
}

/// One value rewritten on its own line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Edit {
    /// A TOML key in the Nth (from 0) table of that header, with its new
    /// value as TOML.
    Toml {
        table: String,
        nth: usize,
        key: String,
        value: String,
    },
    /// A line of a line format (`id NAME`) that starts with the word.
    Word { word: &'static str, value: String },
}

fn read_toml(dir: &Path, file: &str) -> Result<Option<toml::Table>> {
    let p = dir.join(file);
    let Ok(text) = fs::read_to_string(&p) else {
        return Ok(None);
    };
    let t = text
        .parse::<toml::Table>()
        .with_context(|| format!("reading {}", p.display()))?;
    Ok(Some(t))
}

fn s<'a>(t: &'a toml::Table, table: &str, key: &str) -> Option<&'a str> {
    t.get(table)?.get(key)?.as_str()
}

fn tables<'a>(t: &'a toml::Table, path: &[&str]) -> Vec<&'a toml::Table> {
    let mut v: Option<&toml::Value> = None;
    for (i, p) in path.iter().enumerate() {
        v = if i == 0 {
            t.get(*p)
        } else {
            v.and_then(|x| x.get(*p))
        };
    }
    v.and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(toml::Value::as_table).collect())
        .unwrap_or_default()
}

fn quoted(v: &str) -> String {
    toml::Value::String(v.to_owned()).to_string()
}

/// The copies of a list of one string, `accepts = ["..."]`, as a word.
fn one_of(v: Option<&toml::Value>) -> Option<String> {
    let a = v?.as_array()?;
    Some(
        a.iter()
            .map(|x| x.as_str().unwrap_or("?"))
            .collect::<Vec<_>>()
            .join(", "),
    )
}

struct Copy<'a> {
    file: &'a str,
    key: String,
    value: Option<String>,
    edit: (String, usize, &'a str),
    /// The value as TOML, for the edit.
    as_toml: fn(&str) -> String,
}

/// Every copy of a package folder that disagrees with its source, in the
/// order of [`FACTS`]. A file that isn't there has no copy and is no
/// source; a copy is checked only where both are.
pub(crate) fn check(dir: &Path) -> Result<Vec<Disagreement>> {
    let mut out = Vec::new();
    let package = read_toml(dir, "package.toml")?;
    let template = read_toml(dir, "template.toml")?;
    let corpus = read_toml(dir, "corpus.toml")?;
    let roms = read_toml(dir, "roms.toml")?;

    let mut push = |c: Copy, source: (String, String, Option<String>)| {
        let Some(value) = c.value else { return };
        let (source_file, source_key, source_value) = source;
        if source_value.as_deref() == Some(value.as_str()) {
            return;
        }
        let edit = source_value.as_ref().map(|v| Edit::Toml {
            table: c.edit.0.clone(),
            nth: c.edit.1,
            key: c.edit.2.to_owned(),
            value: (c.as_toml)(v),
        });
        out.push(Disagreement {
            file: c.file.to_owned(),
            key: c.key,
            value,
            source_file,
            source_key,
            source_value: source_value.unwrap_or_else(|| "nothing".to_owned()),
            edit,
        });
    };
    // A ROM set's SHA-256, by the source's id.
    if let Some(roms) = &roms {
        let sha_of = |id: &str| -> (String, String, Option<String>) {
            let row = tables(roms, &["source"])
                .into_iter()
                .find(|r| r.get("id").and_then(toml::Value::as_str) == Some(id));
            (
                "roms.toml".to_owned(),
                format!("[[source]] id = {} sha256", quoted(id)),
                row.and_then(|r| r.get("sha256")?.as_str().map(str::to_owned)),
            )
        };
        if let Some(p) = &package {
            for (i, e) in tables(p, &["rom", "entry"]).into_iter().enumerate() {
                let id = e.get("id").and_then(toml::Value::as_str).unwrap_or("");
                push(
                    Copy {
                        file: "package.toml",
                        key: format!("[[rom.entry]] id = {} sha256", quoted(id)),
                        value: e.get("sha256").and_then(|v| v.as_str()).map(str::to_owned),
                        edit: ("rom.entry".into(), i, "sha256"),
                        as_toml: quoted,
                    },
                    sha_of(id),
                );
            }
        }
        if let Some(t) = &template {
            if let Some(id) = s(t, "source", "id") {
                push(
                    Copy {
                        file: "template.toml",
                        key: "[source] accepts".into(),
                        value: one_of(t.get("source").and_then(|x| x.get("accepts"))),
                        edit: ("source".into(), 0, "accepts"),
                        as_toml: |v| format!("[{}]", quoted(v)),
                    },
                    sha_of(id),
                );
            }
            for (i, l) in tables(t, &["loads"]).into_iter().enumerate() {
                let id = l.get("source").and_then(toml::Value::as_str).unwrap_or("");
                push(
                    Copy {
                        file: "template.toml",
                        key: format!("[[loads]] source = {} accepts", quoted(id)),
                        value: one_of(l.get("accepts")),
                        edit: ("loads".into(), i, "accepts"),
                        as_toml: |v| format!("[{}]", quoted(v)),
                    },
                    sha_of(id),
                );
            }
        }
        if let Some(c) = &corpus
            && let Some(game) = s(c, "target", "game")
        {
            push(
                Copy {
                    file: "corpus.toml",
                    key: "[target] rom".into(),
                    value: s(c, "target", "rom").map(str::to_owned),
                    edit: ("target".into(), 0, "rom"),
                    as_toml: quoted,
                },
                sha_of(game),
            );
        }
    }
    // An asset map's hash: the file's own SHA-256. A map that isn't here
    // (a template whose map is outside the folder) is no source to check
    // against.
    let mut push_map = |c: Copy, rel: Option<&str>| {
        let Some(rel) = rel else { return };
        let Ok(bytes) = fs::read(dir.join(rel)) else {
            return;
        };
        push(
            c,
            (
                rel.to_owned(),
                "its SHA-256".to_owned(),
                Some(sha256_hex(&bytes)),
            ),
        );
    };
    if let Some(p) = &package {
        for (i, e) in tables(p, &["rom", "entry"]).into_iter().enumerate() {
            let id = e.get("id").and_then(toml::Value::as_str).unwrap_or("");
            push_map(
                Copy {
                    file: "package.toml",
                    key: format!("[[rom.entry]] id = {} asset_map_sha256", quoted(id)),
                    value: e
                        .get("asset_map_sha256")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                    edit: ("rom.entry".into(), i, "asset_map_sha256"),
                    as_toml: quoted,
                },
                e.get("asset_map").and_then(toml::Value::as_str),
            );
        }
    }
    if let Some(t) = &template {
        push_map(
            Copy {
                file: "template.toml",
                key: "[recipe] asset_map_sha256".into(),
                value: s(t, "recipe", "asset_map_sha256").map(str::to_owned),
                edit: ("recipe".into(), 0, "asset_map_sha256"),
                as_toml: quoted,
            },
            s(t, "recipe", "asset_map"),
        );
        for (i, l) in tables(t, &["loads"]).into_iter().enumerate() {
            let id = l.get("source").and_then(toml::Value::as_str).unwrap_or("");
            push_map(
                Copy {
                    file: "template.toml",
                    key: format!("[[loads]] source = {} asset_map_sha256", quoted(id)),
                    value: l
                        .get("asset_map_sha256")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned),
                    edit: ("loads".into(), i, "asset_map_sha256"),
                    as_toml: quoted,
                },
                l.get("asset_map").and_then(toml::Value::as_str),
            );
        }
    }

    // The corpus's name, version and recipes hash.
    if let (Some(p), Some(c)) = (&package, &corpus) {
        for key in ["name", "version", "recipes"] {
            push(
                Copy {
                    file: "package.toml",
                    key: format!("[corpus] {key}"),
                    value: s(p, "corpus", key).map(str::to_owned),
                    edit: ("corpus".into(), 0, key),
                    as_toml: quoted,
                },
                (
                    "corpus.toml".to_owned(),
                    format!("[corpus] {key}"),
                    s(c, "corpus", key).map(str::to_owned),
                ),
            );
        }
    }

    // A package's name, after its namespace.
    let name = package
        .as_ref()
        .and_then(|p| s(p, "package", "name"))
        .map(|n| n.rsplit('/').next().unwrap_or(n).to_owned());
    if let (Some(t), Some(name)) = (&template, &name) {
        push(
            Copy {
                file: "template.toml",
                key: "[template] game".into(),
                value: s(t, "template", "game").map(str::to_owned),
                edit: ("template".into(), 0, "game"),
                as_toml: quoted,
            },
            (
                "package.toml".to_owned(),
                "[package] name, after the namespace".into(),
                Some(name.clone()),
            ),
        );
    }

    // A theme's look.txt: its id and title.
    let look_rel = "theme/look.txt";
    if let (Some(p), Ok(look)) = (&package, fs::read_to_string(dir.join(look_rel))) {
        let word = |w: &str| {
            look.lines().find_map(|l| {
                l.strip_prefix(w)?
                    .strip_prefix(' ')
                    .map(|v| v.trim().to_owned())
            })
        };
        let title = s(p, "package", "title").map(str::to_owned);
        for (w, source_key, source) in [
            ("id", "[package] name, after the namespace", name.clone()),
            ("title", "[package] title", title),
        ] {
            let Some(value) = word(w) else { continue };
            let Some(source) = source else { continue };
            if value == source {
                continue;
            }
            out.push(Disagreement {
                file: look_rel.to_owned(),
                key: w.to_owned(),
                value,
                source_file: "package.toml".to_owned(),
                source_key: source_key.to_owned(),
                source_value: source.clone(),
                edit: Some(Edit::Word {
                    word: w,
                    value: source,
                }),
            });
        }
    }
    Ok(out)
}

/// Rewrites a TOML key's value on its own line, in the `nth` table under
/// `table`'s header (`[table]` or `[[table]]`), keeping every other line.
/// Lines inside a multi-line string are never taken for a header.
fn set_toml(text: &str, table: &str, nth: usize, key: &str, value: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let (mut current, mut seen, mut done, mut in_string) = (String::new(), 0usize, false, false);
    let mut header_seen: Option<usize> = None;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if !in_string && t.starts_with('[') {
            let name = t
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_owned();
            current = name;
            if current == table {
                header_seen = Some(seen);
                seen += 1;
            } else {
                header_seen = None;
            }
        }
        let opens = line.matches("\"\"\"").count() + line.matches("'''").count();
        let here = !in_string
            && !done
            && header_seen == Some(nth)
            && current == table
            && t.split_once('=').is_some_and(|(k, _)| k.trim() == key);
        if opens % 2 == 1 {
            in_string = !in_string;
        }
        if here {
            let indent = &line[..line.len() - line.trim_start().len()];
            let end = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let _ = write!(out, "{indent}{key} = {value}{end}");
            done = true;
        } else {
            out.push_str(line);
        }
    }
    done.then_some(out)
}

/// Rewrites the first line `WORD VALUE` of a line format.
fn set_word(text: &str, word: &str, value: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut done = false;
    for line in text.split_inclusive('\n') {
        let is = !done && line.strip_prefix(word).is_some_and(|r| r.starts_with(' '));
        if is {
            let end = if line.ends_with('\n') { "\n" } else { "" };
            let _ = write!(out, "{word} {value}{end}");
            done = true;
        } else {
            out.push_str(line);
        }
    }
    done.then_some(out)
}

/// Rewrites every copy that can be from its source. Returns the copies
/// written.
fn write(dir: &Path, found: &[Disagreement]) -> Result<usize> {
    let mut written = 0;
    for d in found {
        let Some(edit) = &d.edit else { continue };
        let path = dir.join(&d.file);
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let new = match edit {
            Edit::Toml {
                table,
                nth,
                key,
                value,
            } => set_toml(&text, table, *nth, key, value),
            Edit::Word { word, value } => set_word(&text, word, value),
        };
        let Some(new) = new else {
            anyhow::bail!("{}: found no line for {} to rewrite", d.file, d.key);
        };
        fs::write(&path, new).with_context(|| format!("writing {}", path.display()))?;
        written += 1;
    }
    Ok(written)
}

fn line(d: &Disagreement) -> String {
    format!(
        "{} {} is {}, and its source {} {} is {}",
        d.file,
        d.key,
        quoted(&d.value),
        d.source_file,
        d.source_key,
        if d.source_value == "nothing" && d.edit.is_none() {
            "not there".to_owned()
        } else {
            quoted(&d.source_value)
        }
    )
}

fn as_json(d: &Disagreement) -> Value {
    json!({
        "file": d.file,
        "key": d.key,
        "value": d.value,
        "source": {"file": d.source_file, "key": d.source_key, "value": d.source_value},
        "writable": d.edit.is_some(),
    })
}

/// The facts this check doesn't read, with what keeps their copies.
fn kept_elsewhere() -> Value {
    FACTS
        .iter()
        .filter_map(|f| match f.kept {
            Kept::Checked => None,
            Kept::Made(how) => Some(json!({
                "fact": f.what,
                "source": f.source,
                "copies": f.copies,
                "kept": how,
            })),
        })
        .collect()
}

/// `gp package check-sources DIR [--write]`.
pub fn check_cmd(dir: &Path, write_them: bool) -> Result<Outcome> {
    let found = check(dir)?;
    let mut text = String::new();
    if found.is_empty() {
        let _ = write!(
            text,
            "sources: every copied fact in {} agrees with its source",
            dir.display()
        );
        return Ok(Outcome {
            json: json!({"ok": true, "disagree": [], "written": 0, "kept_elsewhere": kept_elsewhere()}),
            text,
            exit: 0,
        });
    }
    let written = if write_them { write(dir, &found)? } else { 0 };
    let stuck = found.iter().filter(|d| d.edit.is_none()).count();
    for d in &found {
        let _ = writeln!(
            text,
            "{}{}",
            match (write_them, d.edit.is_some()) {
                (true, true) => "WROTE ",
                (false, true) => "WOULD WRITE ",
                (_, false) => "NO SOURCE ",
            },
            line(d)
        );
    }
    let _ = write!(
        text,
        "{} copies disagree with their sources; {}",
        found.len(),
        if write_them {
            format!("{written} rewritten from their sources")
        } else {
            "run again with --write to rewrite them from their sources".to_owned()
        }
    );
    if stuck > 0 {
        let _ = write!(
            text,
            "; {stuck} have no source to copy from: add the source, or take the copy out"
        );
    }
    let ok = write_them && stuck == 0;
    Ok(Outcome {
        json: json!({
            "ok": ok,
            "disagree": found.iter().map(as_json).collect::<Vec<_>>(),
            "written": written,
            "kept_elsewhere": kept_elsewhere(),
        }),
        text,
        exit: u8::from(!ok),
    })
}

/// `gp package scan`'s part: every copy that disagrees with its source is
/// a line of the report and fails the scan, so the games repo's commit
/// hook, which scans each package a commit changes, refuses it.
pub fn add_to_scan(dir: &Path, o: &mut Outcome) -> Result<()> {
    let found = check(dir)?;
    o.json["sources"] = json!({
        "disagree": found.iter().map(as_json).collect::<Vec<_>>(),
    });
    if found.is_empty() {
        return Ok(());
    }
    for d in &found {
        let _ = write!(o.text, "\nSOURCE DISAGREES: {}", line(d));
    }
    let _ = write!(
        o.text,
        "\n{} copies disagree with their sources (docs/formats/sources.md): gp package check-sources {} --write rewrites them",
        found.len(),
        dir.display()
    );
    o.exit = o.exit.max(1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    const MAP: &str = "# a made-up asset map\n";

    /// A made-up game folder whose copies all agree with their sources.
    fn agreeing() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let map_sha = sha256_hex(MAP.as_bytes());
        put(d.path(), "assets/rooftop.toml", MAP);
        put(
            d.path(),
            "roms.toml",
            "# Hashes only.\n[[source]]\nid = \"rooftop\"\nsha256 = \"aa\"\n\n[[source]]\nid = \"rooftop-b\"\nsha256 = \"bb\"\n",
        );
        put(
            d.path(),
            "package.toml",
            &format!(
                "# made up\n[package]\nname = \"made/rooftop\"\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = \"Rooftop\"\n\n[rom]\nhow_to_get = \"\"\"\nA made-up set.\n[not a header]\n\"\"\"\n\n[[rom.entry]]\nid = \"rooftop\"\nsha256 = \"aa\"\nasset_map = \"assets/rooftop.toml\"\nasset_map_sha256 = \"{map_sha}\"\n\n[[rom.entry]]\nid = \"rooftop-b\"\nsha256 = \"bb\"\nasset_map = \"assets/rooftop.toml\"\nasset_map_sha256 = \"{map_sha}\"\n\n[corpus]\nname = \"rooftop\"\nversion = \"1.2.0\"\nrecipes = \"b3:11\"\n"
            ),
        );
        put(
            d.path(),
            "template.toml",
            &format!(
                "[template]\nid = \"rooftop\"\ngame = \"rooftop\"\n\n[source]\nid = \"rooftop\"\naccepts = [\"aa\"]\n\n[recipe]\nasset_map = \"assets/rooftop.toml\"\nasset_map_sha256 = \"{map_sha}\"\n\n[[loads]]\nsource = \"rooftop-b\"\naccepts = [\"bb\"]\nasset_map = \"assets/rooftop.toml\"\nasset_map_sha256 = \"{map_sha}\"\n"
            ),
        );
        put(
            d.path(),
            "corpus.toml",
            "[corpus]\nformat = \"1.0.0\"\nname = \"rooftop\"\nversion = \"1.2.0\"\nrecipes = \"b3:11\"\n\n[target]\ngame = \"rooftop\"\nrom = \"aa\"\n",
        );
        d
    }

    #[test]
    fn a_folder_whose_copies_agree_has_nothing_to_say() {
        let d = agreeing();
        assert_eq!(check(d.path()).unwrap(), []);
        let o = check_cmd(d.path(), false).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
    }

    #[test]
    fn every_copy_that_disagrees_is_named_with_both_values_and_the_source() {
        let d = agreeing();
        let edit = |rel: &str, from: &str, to: &str| {
            let p = d.path().join(rel);
            let t = fs::read_to_string(&p).unwrap();
            assert!(t.contains(from), "{rel}: {from}");
            fs::write(&p, t.replacen(from, to, 1)).unwrap();
        };
        // A stale corpus version, a stale ROM hash in the second entry and
        // a stale asset map pin in the template.
        edit("package.toml", "version = \"1.2.0\"", "version = \"1.0.0\"");
        edit("package.toml", "sha256 = \"bb\"", "sha256 = \"b0\"");
        put(d.path(), "assets/rooftop.toml", "# the map, changed\n");
        let found = check(d.path()).unwrap();
        let keys: Vec<(&str, &str)> = found
            .iter()
            .map(|f| (f.file.as_str(), f.key.as_str()))
            .collect();
        assert!(
            keys.contains(&("package.toml", "[[rom.entry]] id = \"rooftop-b\" sha256")),
            "{keys:?}"
        );
        assert!(
            keys.contains(&("template.toml", "[recipe] asset_map_sha256")),
            "{keys:?}"
        );
        assert!(
            keys.contains(&("package.toml", "[corpus] version")),
            "{keys:?}"
        );
        let v = found.iter().find(|f| f.key == "[corpus] version").unwrap();
        assert_eq!(
            (
                v.value.as_str(),
                v.source_file.as_str(),
                v.source_value.as_str()
            ),
            ("1.0.0", "corpus.toml", "1.2.0")
        );
        let map = found
            .iter()
            .find(|f| f.key == "[recipe] asset_map_sha256")
            .unwrap();
        assert_eq!(map.source_file, "assets/rooftop.toml");
        // The dry run names them, writes nothing and fails.
        let before = fs::read_to_string(d.path().join("package.toml")).unwrap();
        let o = check_cmd(d.path(), false).unwrap();
        assert_eq!(o.exit, 1);
        assert!(
            o.text.contains(
                "WOULD WRITE package.toml [corpus] version is \"1.0.0\", and its source corpus.toml [corpus] version is \"1.2.0\""
            ),
            "{}",
            o.text
        );
        assert_eq!(
            fs::read_to_string(d.path().join("package.toml")).unwrap(),
            before
        );
        // A scan fails on them too.
        let mut scan = Outcome::ok(json!({}), String::new());
        add_to_scan(d.path(), &mut scan).unwrap();
        assert_eq!(scan.exit, 1);
        assert!(
            scan.text
                .contains("SOURCE DISAGREES: package.toml [corpus] version")
        );
        // --write rewrites each copy from its source and nothing else.
        let o = check_cmd(d.path(), true).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(check(d.path()).unwrap(), []);
        let after = fs::read_to_string(d.path().join("package.toml")).unwrap();
        assert!(after.starts_with("# made up\n[package]\n"), "{after}");
        assert!(after.contains("[not a header]\n"), "{after}");
        assert_eq!(after.lines().count(), before.lines().count());
    }

    #[test]
    fn a_copy_with_no_source_row_is_named_and_not_written() {
        let d = agreeing();
        let p = d.path().join("roms.toml");
        let t = fs::read_to_string(&p).unwrap();
        fs::write(&p, t.replace("id = \"rooftop-b\"", "id = \"other\"")).unwrap();
        let o = check_cmd(d.path(), true).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(o.text.contains("NO SOURCE "), "{}", o.text);
    }

    #[test]
    fn a_themes_look_names_the_package_by_its_name_and_title() {
        let d = tempfile::tempdir().unwrap();
        put(
            d.path(),
            "package.toml",
            "[package]\nname = \"made/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Dusk\"\n",
        );
        put(
            d.path(),
            "theme/look.txt",
            "gp-look 1\nid dawn\ntitle Dusk\nart art.txt\n",
        );
        let found = check(d.path()).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            (
                found[0].file.as_str(),
                found[0].key.as_str(),
                found[0].value.as_str()
            ),
            ("theme/look.txt", "id", "dawn")
        );
        check_cmd(d.path(), true).unwrap();
        assert_eq!(
            fs::read_to_string(d.path().join("theme/look.txt")).unwrap(),
            "gp-look 1\nid dusk\ntitle Dusk\nart art.txt\n"
        );
    }

    #[test]
    fn set_toml_rewrites_only_the_nth_tables_key() {
        let t = "[[e]]\nk = 1\n\n[[e]]\nk = 2 # two\n\n[f]\nk = 3\n";
        assert_eq!(
            set_toml(t, "e", 1, "k", "9").unwrap(),
            "[[e]]\nk = 1\n\n[[e]]\nk = 9\n\n[f]\nk = 3\n"
        );
        assert!(set_toml(t, "e", 2, "k", "9").is_none());
    }

    /// The doc names every fact of the table, and every file a checked
    /// fact's source or copies name.
    #[test]
    fn the_doc_names_every_fact() {
        let doc = include_str!("../../../../docs/formats/sources.md");
        for f in FACTS {
            assert!(doc.contains(f.what), "docs/formats/sources.md: {}", f.what);
            assert!(
                doc.contains(f.source),
                "docs/formats/sources.md: {}",
                f.source
            );
            for c in f.copies {
                assert!(doc.contains(c), "docs/formats/sources.md: {c}");
            }
        }
    }
}
