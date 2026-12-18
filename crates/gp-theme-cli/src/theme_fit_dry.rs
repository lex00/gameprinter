//! `gp theme fit --dry-run` (row theme-fit-dry-run): the fit runs into a
//! scratch copy of the theme folder, and what it would change is read off
//! the copy against the folder: the pictures it adds, the ones it
//! replaces, the ones no rule names any more (their files stay), and each
//! rule file's lines dropped and added. Nothing in the folder is written.
//!
//! A rule file is a `.txt` or `.toml` file (art.txt, look.txt,
//! made-from.txt, theme.toml); every other file is a picture or a sound.
//! A rule names a file when one of its words, cut at spaces, quotes, `=`,
//! `,` and brackets, is that file's path in the folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::Outcome;

/// The most lines of a list the text shows; the JSON has them all.
const SHOWN: usize = 40;

/// What a fit changes in a theme folder, by path in it (`/` between
/// folders).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    /// Pictures a rule named before and none names after.
    pub unnamed: Vec<String>,
    /// Each rule file that changes: its lines dropped and its lines added.
    pub rules: BTreeMap<String, (Vec<String>, Vec<String>)>,
    pub unchanged: usize,
}

fn is_rules(rel: &str) -> bool {
    Path::new(rel)
        .extension()
        .is_some_and(|e| e == "txt" || e == "toml")
}

/// Every file under `dir`, by its path in it.
fn files(dir: &Path) -> Result<BTreeSet<String>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        for e in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
            let p = e?.path();
            if p.is_dir() {
                walk(root, &p, out)?;
            } else if let Ok(rel) = p.strip_prefix(root) {
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.insert(parts.join("/"));
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// `from` copied whole to `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for rel in files(from)? {
        let dst = to.join(&rel);
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        fs::copy(from.join(&rel), &dst).with_context(|| format!("copying {rel}"))?;
    }
    Ok(())
}

/// The pictures of `dir` its rule files name, each rule file's path taken
/// as the folder its words are read from too (`theme/art.txt` naming
/// `art/a.png` names `theme/art/a.png`).
fn named(dir: &Path, all: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for rel in all.iter().filter(|r| is_rules(r)) {
        let Ok(text) = fs::read_to_string(dir.join(rel)) else {
            continue;
        };
        let base = rel.rsplit_once('/').map_or("", |(b, _)| b);
        let words = text
            .split(|c: char| c.is_whitespace() || "\"'=,[]".contains(c))
            .filter(|w| !w.is_empty());
        for w in words {
            let w = w.trim_start_matches("./");
            for p in [w.to_owned(), format!("{base}/{w}")] {
                if !is_rules(&p) && all.contains(&p) {
                    out.insert(p);
                }
            }
        }
    }
    out
}

/// Lines of `old` not in `new` and of `new` not in `old`, each as often as
/// it is more in one than the other, in the order they stand.
fn line_diff(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
    fn count(t: &str) -> BTreeMap<&str, usize> {
        let mut m = BTreeMap::new();
        for l in t.lines() {
            *m.entry(l).or_insert(0) += 1;
        }
        m
    }
    let (co, cn) = (count(old), count(new));
    let only = |text: &str, this: &BTreeMap<&str, usize>, other: &BTreeMap<&str, usize>| {
        let mut left: BTreeMap<&str, usize> = this
            .iter()
            .map(|(l, n)| (*l, n.saturating_sub(other.get(l).copied().unwrap_or(0))))
            .collect();
        let mut out = Vec::new();
        for l in text.lines() {
            if let Some(n) = left.get_mut(l).filter(|n| **n > 0) {
                *n -= 1;
                out.push(l.to_owned());
            }
        }
        out
    };
    (only(old, &co, &cn), only(new, &cn, &co))
}

/// What turning `before` into `after` changes.
pub(crate) fn changes(before: &Path, after: &Path) -> Result<Changes> {
    let (was, now) = (files(before)?, files(after)?);
    let mut c = Changes::default();
    for rel in &now {
        let new = fs::read(after.join(rel))?;
        let old = if was.contains(rel) {
            Some(fs::read(before.join(rel))?)
        } else {
            None
        };
        if old.as_ref() == Some(&new) {
            c.unchanged += 1;
            continue;
        }
        if is_rules(rel) {
            let old = old.map(|o| String::from_utf8_lossy(&o).into_owned());
            let (dropped, added) =
                line_diff(old.as_deref().unwrap_or(""), &String::from_utf8_lossy(&new));
            c.rules.insert(rel.clone(), (dropped, added));
        } else if old.is_some() {
            c.replaced.push(rel.clone());
        } else {
            c.added.push(rel.clone());
        }
    }
    let after_named = named(after, &now);
    c.unnamed = named(before, &was)
        .into_iter()
        .filter(|p| !after_named.contains(p))
        .collect();
    Ok(c)
}

fn list(text: &mut String, what: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    let _ = writeln!(text, "{what} ({}):", items.len());
    for i in items.iter().take(SHOWN) {
        let _ = writeln!(text, "  {i}");
    }
    if items.len() > SHOWN {
        let _ = writeln!(
            text,
            "  ... {} more (all of them in --json)",
            items.len() - SHOWN
        );
    }
}

impl Changes {
    fn json(&self) -> Value {
        let rules: BTreeMap<&String, Value> = self
            .rules
            .iter()
            .map(|(f, (d, a))| (f, json!({ "dropped": d, "added": a })))
            .collect();
        json!({
            "added": self.added,
            "replaced": self.replaced,
            "unnamed": self.unnamed,
            "rules": rules,
            "unchanged": self.unchanged,
        })
    }

    fn text(&self, out: &Path) -> String {
        let mut t = format!(
            "dry run: nothing written to {}; this is what the fit would change\n",
            out.display()
        );
        list(&mut t, "pictures added", &self.added);
        list(&mut t, "pictures replaced", &self.replaced);
        list(
            &mut t,
            "pictures no rule names any more (their files stay)",
            &self.unnamed,
        );
        for (f, (dropped, added)) in &self.rules {
            let _ = writeln!(
                t,
                "{f}: {} rule lines dropped, {} added",
                dropped.len(),
                added.len()
            );
            let lines: Vec<String> = dropped
                .iter()
                .map(|l| format!("- {l}"))
                .chain(added.iter().map(|l| format!("+ {l}")))
                .collect();
            for l in lines.iter().take(SHOWN) {
                let _ = writeln!(t, "  {l}");
            }
            if lines.len() > SHOWN {
                let _ = writeln!(
                    t,
                    "  ... {} more (all of them in --json)",
                    lines.len() - SHOWN
                );
            }
        }
        if self.added.is_empty() && self.replaced.is_empty() && self.rules.is_empty() {
            let _ = writeln!(t, "nothing would change");
        }
        let _ = write!(
            t,
            "{} files unchanged. Run again without --dry-run to write it.",
            self.unchanged
        );
        t
    }
}

/// `run` (a fit into the folder it is given) into a scratch copy of `out`,
/// and what it would change in `out`, with `out` left as it was.
pub(crate) fn dry_run(out: &Path, run: impl FnOnce(&Path) -> Result<Outcome>) -> Result<Outcome> {
    let scratch = tempfile::tempdir()?;
    let copy = scratch
        .path()
        .join(out.file_name().unwrap_or("theme".as_ref()));
    if out.is_dir() {
        copy_tree(out, &copy)?;
    }
    let fitted = run(&copy)?;
    let c = changes(out, &copy)?;
    let mut json = c.json();
    json["dry_run"] = json!(true);
    json["theme"] = json!(out);
    json["fit"] = fitted.json;
    if let Some(o) = json["fit"].as_object_mut() {
        o.remove("theme");
    }
    Ok(Outcome::ok(json, c.text(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, rel: &str, bytes: &[u8]) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    /// The row theme-fit-dry-run's measure: a fit run as a dry run writes
    /// nothing into the theme folder and says which pictures it adds,
    /// which it replaces, which no rule names any more, and the rule lines
    /// it drops and adds; a picture it writes the same is unchanged.
    #[test]
    fn a_dry_run_fit_says_what_it_would_change_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("hilltop-neon");
        let art = "gp-art 1\nscale 2\npic sprite-a art/a.png 32 32 0 0\npic sprite-b art/b.png 32 32 0 0\npic sprite-c art/c.png 32 32 0 0\n";
        put(&out, "theme/art.txt", art.as_bytes());
        put(&out, "theme/look.txt", b"gp-look 1\n");
        put(&out, "theme/art/a.png", b"a before");
        put(&out, "theme/art/b.png", b"b");
        put(&out, "theme/art/c.png", b"c");
        let before = files(&out).unwrap();
        // A made-up fit: redraws a, draws c the same, draws d new, and
        // points b's line at d (so b's picture is named by no rule).
        let ran = dry_run(&out, |o| {
            put(o, "theme/art/a.png", b"a after");
            put(o, "theme/art/c.png", b"c");
            put(o, "theme/art/d.png", b"d");
            put(
                o,
                "theme/art.txt",
                b"gp-art 1\nscale 2\npic sprite-a art/a.png 32 32 0 0\npic sprite-c art/c.png 32 32 0 0\npic sprite-b art/d.png 32 32 0 0\n",
            );
            Ok(Outcome::ok(json!({ "theme": o, "fitted": 3 }), String::new()))
        })
        .unwrap();
        let j = &ran.json;
        assert_eq!(j["dry_run"], true);
        assert_eq!(j["added"], json!(["theme/art/d.png"]), "{j}");
        assert_eq!(j["replaced"], json!(["theme/art/a.png"]), "{j}");
        assert_eq!(j["unnamed"], json!(["theme/art/b.png"]), "{j}");
        assert_eq!(
            j["rules"]["theme/art.txt"],
            json!({
                "dropped": ["pic sprite-b art/b.png 32 32 0 0"],
                "added": ["pic sprite-b art/d.png 32 32 0 0"],
            }),
            "{j}"
        );
        assert_eq!(j["unchanged"], 3, "look.txt, b.png and c.png: {j}");
        assert_eq!(j["fit"]["fitted"], 3);
        assert!(
            ran.text.contains("+ pic sprite-b art/d.png"),
            "{}",
            ran.text
        );
        assert!(
            ran.text.contains("- pic sprite-b art/b.png"),
            "{}",
            ran.text
        );
        // The folder is as it was.
        assert_eq!(files(&out).unwrap(), before);
        assert_eq!(fs::read_to_string(out.join("theme/art.txt")).unwrap(), art);
        assert_eq!(fs::read(out.join("theme/art/a.png")).unwrap(), b"a before");
        // A theme.toml's restyle names its pictures by `file = "..."`.
        let t = d.path().join("rooftop-mine");
        put(&t, "theme.toml", b"[[restyle]]\nfile = \"sprites.pix\"\n");
        put(&t, "sprites.pix", b"p");
        let ran = dry_run(&t, |o| {
            put(o, "theme.toml", b"[[restyle]]\nfile = \"tiles.pix\"\n");
            put(o, "tiles.pix", b"q");
            Ok(Outcome::ok(json!({}), String::new()))
        })
        .unwrap();
        assert_eq!(ran.json["added"], json!(["tiles.pix"]));
        assert_eq!(ran.json["unnamed"], json!(["sprites.pix"]));
        assert!(!t.join("tiles.pix").exists());
        // A theme folder not there yet: everything is added, nothing made.
        let new = d.path().join("rooftop-new");
        let ran = dry_run(&new, |o| {
            put(o, "theme.toml", b"id = \"x\"\n");
            Ok(Outcome::ok(json!({}), String::new()))
        })
        .unwrap();
        assert_eq!(
            ran.json["rules"]["theme.toml"]["added"],
            json!(["id = \"x\""])
        );
        assert!(!new.exists());
    }
}
