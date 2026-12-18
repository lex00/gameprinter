//! Sending a change from a fetched folder, with no fork (GitHub issue 163),
//! and the credit a published version carries.
//!
//! `gp registry send DIR --from REGISTRY --to OWNER/REPO`: DIR is a folder
//! `gp game fetch` (or `gp theme fetch`) wrote and the person changed. gp
//! fetches the version DIR's package.toml names again from REGISTRY into a
//! temp folder, compares the two file by file, and opens an issue on
//! OWNER/REPO (the game's own repo, say) with the change as a patch in its
//! text: no fork, no clone, no branch. Only files the published version
//! holds are sent, and only as text: a file the fetch added (the art it
//! lifted from the person's ROM, say) or one that isn't text is left out
//! and named, so nothing made from a ROM leaves the machine. A patch over
//! [`MAX_BODY`] bytes is refused: a fork carries a change that size.
//! `--dry-run` prints the issue and opens nothing; through gp_run the send
//! asks the person first (a publish). `gh` is the GitHub command line,
//! logged in as the person; `$GP_GH` names another program in its place.
//!
//! [`credit`] fills package.toml's `contributors` at publish: the authors
//! of the commits that touched the folder (when it is in a git work tree)
//! and the `by` of the verdicts beside it (`verdicts.jsonl` in the folder,
//! or in its sibling `NAME-src` folder) that name a person, not a channel.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};
use gp_package::registry::Reader;
use serde_json::{Value, json};

use crate::Outcome;

/// The most bytes an issue's text may hold (GitHub takes 65536 characters).
pub(crate) const MAX_BODY: usize = 60_000;

/// The words a verdict's `by` gives for where it was said or a role, which
/// name nobody to credit.
const NOT_A_NAME: &[&str] = &[
    "",
    "page",
    "editor",
    "chat",
    "agent",
    "gp",
    "owner",
    "the owner",
    "clip agent",
    "loop",
];

/// What to send, and where.
pub(crate) struct Send<'a> {
    pub dir: &'a Path,
    pub from: &'a str,
    pub to: &'a str,
    pub id: Option<&'a str>,
    pub dry_run: bool,
    pub gh: &'a str,
}

/// A file of DIR set beside the published version.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Changed,
    Removed,
}

/// `OWNER/REPO`, each part GitHub's characters.
fn repo_ok(s: &str) -> bool {
    let ok = |p: &str| {
        !p.is_empty()
            && !p.starts_with('.')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    matches!(s.split_once('/'), Some((o, r)) if ok(o) && ok(r))
}

/// Every file under `dir`, by `/` path, with its bytes.
fn files_of(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).with_context(|| d.display().to_string())? {
            let p = e?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir)?.to_string_lossy().replace('\\', "/");
                out.insert(rel, fs::read(&p)?);
            }
        }
    }
    Ok(out)
}

/// Text a patch can carry: UTF-8 with no NUL.
fn text(b: &[u8]) -> Option<&str> {
    std::str::from_utf8(b).ok().filter(|t| !t.contains('\0'))
}

/// The unified diff of one file, from git's own diff of two temp files.
fn diff(path: &str, old: &str, new: &str) -> Result<String> {
    let d = tempfile::tempdir()?;
    let (a, b) = (d.path().join("a"), d.path().join("b"));
    fs::write(&a, old)?;
    fs::write(&b, new)?;
    let o = Command::new("git")
        .args(["diff", "--no-index", "--no-color", "-U3", "--"])
        .arg(&a)
        .arg(&b)
        .stdin(Stdio::null())
        .output()
        .context("running git diff")?;
    // 1 is "they differ"; anything else is git's trouble.
    if o.status.code() != Some(1) && o.status.code() != Some(0) {
        bail!("git diff failed: {}", String::from_utf8_lossy(&o.stderr));
    }
    let body = String::from_utf8_lossy(&o.stdout);
    // git names the temp files; the patch names the package's path.
    let hunks = body
        .lines()
        .skip_while(|l| !l.starts_with("@@"))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("--- a/{path}\n+++ b/{path}\n{hunks}\n"))
}

/// The package's name and version, from DIR's package.toml.
fn named(dir: &Path) -> Result<(String, String)> {
    let p = dir.join("package.toml");
    let t: toml::Table = fs::read_to_string(&p)
        .with_context(|| {
            format!(
                "{} has no package.toml: is it a folder gp game fetch wrote?",
                dir.display()
            )
        })?
        .parse()
        .context("package.toml")?;
    let s = |k: &str| {
        t.get("package")
            .and_then(|p| p.get(k))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
    };
    match (s("name"), s("version")) {
        (Some(n), Some(v)) => Ok((n, v)),
        _ => bail!(
            "{}'s package.toml names no [package] name and version",
            dir.display()
        ),
    }
}

pub(crate) fn run(a: &Send) -> Result<Outcome> {
    if !repo_ok(a.to) {
        bail!("--to {}: OWNER/REPO, the repo the change goes to", a.to);
    }
    let dir = std::path::absolute(a.dir)?;
    let (name, version) = named(&dir)?;
    let target = crate::registry::open(a.from);
    let reader = Reader::unsigned(&*target).map_err(|e| anyhow!(e))?;
    let spec = format!("{name}@{version}");
    let (name, version, id, _) = crate::game::resolve_id(&reader, a.from, &spec, a.id)?;
    let (_, published) = reader.fetch(&name, &version, &id).map_err(|e| anyhow!(e))?;
    let here = files_of(&dir)?;

    let mut changes: Vec<(String, Change)> = Vec::new();
    let mut left_out: Vec<String> = Vec::new();
    let mut patch = String::new();
    for (path, old) in &published {
        let change = match here.get(path) {
            Some(new) if new == old => continue,
            Some(_) => Change::Changed,
            None => Change::Removed,
        };
        let new = here.get(path).map_or(&[][..], Vec::as_slice);
        match (text(old), text(new)) {
            (Some(o), Some(n)) => {
                patch.push_str(&diff(path, o, n)?);
                changes.push((path.clone(), change));
            }
            _ => left_out.push(format!("{path} (not text)")),
        }
    }
    for path in here.keys().filter(|p| !published.contains_key(*p)) {
        left_out.push(format!("{path} (not in {name}@{version})"));
    }
    if changes.is_empty() {
        let mut text = format!(
            "nothing to send: {} has no text file changed from {name}@{version}",
            dir.display()
        );
        if !left_out.is_empty() {
            let _ = write!(text, "; left out: {}", left_out.join(", "));
        }
        return Ok(Outcome {
            json: json!({"sent": false, "name": name, "version": version, "changes": [], "left_out": left_out}),
            text,
            exit: 1,
        });
    }
    let title = format!("A change to {name}@{version}, from a fetched folder");
    let mut body = format!(
        "A change to {name}@{version} ({id}), made in a folder `gp game fetch` wrote from {} and sent with `gp registry send`. Files changed:\n\n",
        a.from
    );
    for (p, c) in &changes {
        let _ = writeln!(
            body,
            "- `{p}`{}",
            if *c == Change::Removed {
                " (removed)"
            } else {
                ""
            }
        );
    }
    if !left_out.is_empty() {
        let _ = writeln!(
            body,
            "\nLeft out ({}): files not in the published version or not text, which a patch doesn't carry.",
            left_out.len()
        );
    }
    let _ = write!(
        body,
        "\nApply it in the package's folder with `git apply`:\n\n````diff\n{patch}````\n"
    );
    if body.len() > MAX_BODY {
        bail!(
            "the change is {} bytes, more than an issue's text takes ({MAX_BODY}): send it from a fork as a pull request",
            body.len()
        );
    }
    let said: Vec<Value> = changes
        .iter()
        .map(|(p, c)| json!({"path": p, "removed": *c == Change::Removed}))
        .collect();
    let mut json = json!({
        "name": name, "version": version, "id": id, "to": a.to,
        "title": title, "body": body, "changes": said, "left_out": left_out,
    });
    if a.dry_run {
        json["sent"] = json!(false);
        json["dry_run"] = json!(true);
        return Ok(Outcome {
            text: format!(
                "would open an issue on {}: {title}\n{} files changed, {} left out; nothing sent (--dry-run)\n\n{body}",
                a.to,
                changes.len(),
                json["left_out"].as_array().map_or(0, Vec::len)
            ),
            json,
            exit: 0,
        });
    }
    let mut child = Command::new(a.gh)
        .args([
            "issue",
            "create",
            "--repo",
            a.to,
            "--title",
            &title,
            "--body-file",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {}", a.gh))?;
    {
        use std::io::Write as _;
        child
            .stdin
            .take()
            .context("gh's stdin")?
            .write_all(body.as_bytes())?;
    }
    let o = child.wait_with_output()?;
    if !o.status.success() {
        bail!(
            "gh issue create on {} failed: {}",
            a.to,
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    let url = String::from_utf8_lossy(&o.stdout).trim().to_owned();
    json["sent"] = json!(true);
    json["issue"] = json!(url);
    Ok(Outcome {
        text: format!(
            "sent {} files changed from {name}@{version} to {}: {url}",
            changes.len(),
            a.to
        ),
        json,
        exit: 0,
    })
}

/// The names to credit for the folder `dir`: commit authors, oldest
/// first, then verdicts' `by` that name a person.
pub(crate) fn contributors(dir: &Path, files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut add = |n: &str| {
        let n = n.trim();
        if !n.starts_with("check:")
            && !NOT_A_NAME.contains(&n.to_lowercase().as_str())
            && seen.insert(n.to_owned())
        {
            out.push(n.to_owned());
        }
    };
    if gp_evidence::paths::enclosing_git_work_tree(dir).is_some()
        && let Ok(o) = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["log", "--reverse", "--format=%aN", "--", "."])
            .stdin(Stdio::null())
            .output()
        && o.status.success()
    {
        for n in String::from_utf8_lossy(&o.stdout).lines() {
            add(n);
        }
    }
    let mut verdicts: Vec<Vec<u8>> = files
        .iter()
        .filter(|(p, _)| p.rsplit('/').next() == Some(crate::theme_verdicts::FILE))
        .map(|(_, b)| b.clone())
        .collect();
    if let Some(src) = dir
        .file_name()
        .map(|n| dir.with_file_name(format!("{}-src", n.to_string_lossy())))
        && let Ok(b) = fs::read(src.join(crate::theme_verdicts::FILE))
    {
        verdicts.push(b);
    }
    for b in &verdicts {
        for line in String::from_utf8_lossy(b).lines() {
            if let Ok(v) = serde_json::from_str::<Value>(line)
                && let Some(by) = v["by"].as_str()
            {
                add(by);
            }
        }
    }
    out
}

/// Puts `contributors` in the package.toml of `files` (written when the
/// folder has none, with the name, version, kind and title it is
/// published as), keeping the names it already credits. Returns who is
/// credited; with nobody, `files` is left as it is.
pub(crate) fn credit(
    dir: &Path,
    files: &mut BTreeMap<String, Vec<u8>>,
    (name, version): (&str, &str),
    (kind, title): (&str, &str),
) -> Result<Vec<String>> {
    let found = contributors(dir, files);
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let mut t: toml::Table = match files.get("package.toml") {
        Some(b) => String::from_utf8(b.clone())
            .context("package.toml")?
            .parse()
            .context("package.toml")?,
        None => {
            let mut t = toml::Table::new();
            let mut p = toml::Table::new();
            for (k, v) in [
                ("name", name),
                ("version", version),
                ("kind", kind),
                ("title", title),
            ] {
                p.insert(k.into(), toml::Value::String(v.into()));
            }
            t.insert("package".into(), toml::Value::Table(p));
            t
        }
    };
    let pkg = t
        .entry("package")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
        .as_table_mut()
        .context("package.toml's package isn't a table")?;
    let mut names: Vec<String> = pkg
        .get("contributors")
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for n in found {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    pkg.insert(
        "contributors".into(),
        toml::Value::Array(names.iter().cloned().map(toml::Value::String).collect()),
    );
    files.insert("package.toml".into(), toml::to_string(&t)?.into_bytes());
    Ok(names)
}

#[cfg(test)]
mod tests;
