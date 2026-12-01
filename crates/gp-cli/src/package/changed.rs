//! `gp package changed` and `gp package passed`: which package folders of
//! a checkout changed, so a games repo's hook, workflow and `just
//! check-all` test only those (docs/packages.md, "Which packages
//! changed"). The rule is here, in gp, so the three callers ask the same
//! question and get the same answer.
//!
//! A file belongs to the nearest folder above it with a package.toml, so a
//! theme's file is the theme's. A game whose ROM entries change (its
//! roms.toml or package.toml) takes every package inside its folder with it,
//! as a theme's scan compares the theme with them. A file outside every
//! package is sorted by the checkout's `changed.toml`: `every` lists the
//! files and folders the checks read (any change to one is a change to every
//! package), `none` the ones they don't (page/, README.md). A file in
//! neither counts as every package, and gp says so on stderr, so a file
//! nobody sorted never lets a change through untested.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Outcome;

/// The checkout's file that sorts the files outside every package.
pub const RULES_FILE: &str = "changed.toml";

/// What `changed.toml` says: path patterns, a folder's ending in `/`.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rules {
    /// Files and folders the checks read: a change to one is a change to
    /// every package.
    #[serde(default)]
    pub every: Vec<String>,
    /// Files and folders no check reads: a change to one is none.
    #[serde(default)]
    pub none: Vec<String>,
    /// Whether the checkout has the file.
    #[serde(skip)]
    pub found: bool,
}

impl Rules {
    pub(crate) fn read(root: &Path) -> Result<Self> {
        let f = root.join(RULES_FILE);
        if !f.is_file() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?;
        let mut r: Self = toml::from_str(&text).with_context(|| f.display().to_string())?;
        r.found = true;
        Ok(r)
    }

    fn sort(&self, path: &str) -> Outside {
        let hit = |pats: &[String]| pats.iter().any(|p| matches(p, path));
        if hit(&self.every) {
            Outside::Every
        } else if hit(&self.none) {
            Outside::None
        } else {
            Outside::Unlisted
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outside {
    Every,
    None,
    Unlisted,
}

/// Whether `path` is the file `pat` names, or under the folder it names
/// (a pattern ending in `/`).
fn matches(pat: &str, path: &str) -> bool {
    match pat.strip_suffix('/') {
        Some(dir) => path.starts_with(&format!("{dir}/")),
        None => path == pat,
    }
}

/// The package a path is in: the nearest folder above it in `packages`.
fn owner<'a>(path: &str, packages: &'a BTreeSet<String>) -> Option<&'a String> {
    packages
        .iter()
        .filter(|p| path.starts_with(&format!("{p}/")))
        .max_by_key(|p| p.len())
}

/// Whether `path` is a package's own ROM entries file.
fn rom_entries(path: &str, package: &str) -> bool {
    path == format!("{package}/roms.toml") || path == format!("{package}/package.toml")
}

/// The packages inside `package`'s folder (its themes).
fn inside<'a>(
    package: &'a str,
    packages: &'a BTreeSet<String>,
) -> impl Iterator<Item = &'a String> {
    packages
        .iter()
        .filter(move |p| p.starts_with(&format!("{package}/")))
}

/// What changed, by the rule.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Changed {
    /// The changed package folders, relative to the checkout.
    pub packages: BTreeSet<String>,
    /// The folders whose package.toml was deleted.
    pub gone: BTreeSet<String>,
    /// The packages a changed file under `ext/` is in.
    pub hooks: BTreeSet<String>,
    /// Why every package counts as changed, when it does.
    pub every_because: Vec<String>,
    /// Changed files outside every package that changed.toml doesn't sort.
    pub unlisted: Vec<String>,
}

/// The rule over a list of changed files (git's status letter and path).
/// `packages` are the folders holding a package.toml now.
pub(crate) fn decide(
    packages: &BTreeSet<String>,
    changes: &[(char, String)],
    rules: &Rules,
) -> Changed {
    let mut out = Changed::default();
    for (status, path) in changes {
        if let Some(dir) = path.strip_suffix("/package.toml")
            && *status == 'D'
            && !packages.contains(dir)
        {
            out.gone.insert(dir.to_owned());
        }
    }
    let mut all = packages.clone();
    all.extend(out.gone.iter().cloned());
    for (_, path) in changes {
        match owner(path, &all) {
            Some(p) if out.gone.contains(p) => {}
            Some(p) => {
                out.packages.insert(p.clone());
                if path.starts_with(&format!("{p}/ext/")) {
                    out.hooks.insert(p.clone());
                }
                if rom_entries(path, p) {
                    out.packages.extend(inside(p, packages).cloned());
                }
            }
            None => match rules.sort(path) {
                Outside::Every => out.every_because.push(path.clone()),
                Outside::None => {}
                Outside::Unlisted => {
                    out.every_because.push(path.clone());
                    out.unlisted.push(path.clone());
                }
            },
        }
    }
    if !out.every_because.is_empty() {
        out.packages = packages.clone();
    }
    out
}

/// `git -C root ARGS`, its output as it is.
fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .context("running git")?;
    if !o.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(o.stdout)
}

/// The checkout `dir` is in: its top folder.
pub(crate) fn root_of(dir: &Path) -> Result<PathBuf> {
    let out = git(dir, &["rev-parse", "--show-toplevel"])
        .with_context(|| format!("{} isn't in a git checkout", dir.display()))?;
    Ok(PathBuf::from(String::from_utf8_lossy(&out).trim()))
}

/// The files git sees in the working copy: tracked and still there, and
/// untracked not ignored.
fn files(root: &Path) -> Result<Vec<String>> {
    let out = git(root, &["ls-files", "-co", "--exclude-standard", "-z"])?;
    let mut v: Vec<String> = out
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .filter(|f| root.join(f).is_file())
        .collect();
    v.sort();
    v.dedup();
    Ok(v)
}

/// The package folders of the checkout: each folder with a package.toml
/// git sees.
fn packages_in(files: &[String]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|f| f.strip_suffix("/package.toml"))
        .map(str::to_owned)
        .collect()
}

/// `git diff --name-status` as (letter, path), renames as a delete and an
/// add.
fn diff(root: &Path, args: &[&str]) -> Result<Vec<(char, String)>> {
    let mut all = vec!["diff", "--name-status", "--no-renames", "-z"];
    all.extend_from_slice(args);
    let out = git(root, &all)?;
    let parts: Vec<String> = out
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    Ok(parts
        .chunks(2)
        .filter_map(|c| match c {
            [s, p] => Some((s.chars().next().unwrap_or('M'), p.clone())),
            _ => None,
        })
        .collect())
}

/// How `gp package changed` asks.
pub(crate) enum Since<'a> {
    /// The staged changes.
    Staged,
    /// The changes between REV and HEAD.
    Rev(&'a str),
    /// The changes since each package's last pass under a name.
    Pass { name: &'a str, same_gp_ok: bool },
}

/// One package's pass record: the hash of what it is now and of its hook
/// code, the gp version and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Passed {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<String>,
    pub gp: String,
    pub at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct PassFile {
    #[serde(default)]
    pub passes: BTreeMap<String, Passed>,
}

/// The gp version a pass is recorded with.
pub(crate) fn gp_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// The pass records' file: `home`/work/package-passes/REPO/NAME.json,
/// REPO the checkout's folder name.
pub(crate) fn pass_file(home: &Path, root: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("a pass's name is letters, digits, - and _: {name:?}");
    }
    let repo = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "checkout".into());
    Ok(home
        .join("work")
        .join("package-passes")
        .join(repo)
        .join(format!("{name}.json")))
}

fn read_passes(file: &Path) -> PassFile {
    fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Each package's hash as it is in the working copy, and its hook code's:
/// its own files (path and bytes; a file of a package inside it is that
/// one's), the ROM entries files of each package around it, and every file
/// outside the packages that changed.toml doesn't put in `none`.
fn keys_now(root: &Path, rules: &Rules) -> Result<BTreeMap<String, (String, Option<String>)>> {
    let files = files(root)?;
    let packages = packages_in(&files);
    let bytes = |f: &str| fs::read(root.join(f)).ok();
    let mut own: BTreeMap<&String, blake3::Hasher> = packages
        .iter()
        .map(|p| (p, blake3::Hasher::new()))
        .collect();
    let mut hooks: BTreeMap<&String, blake3::Hasher> = BTreeMap::new();
    let mut outside = blake3::Hasher::new();
    let feed = |h: &mut blake3::Hasher, f: &str| {
        h.update(f.as_bytes());
        h.update(&[0]);
        if let Some(b) = bytes(f) {
            h.update(&b);
        }
        h.update(&[0]);
    };
    for f in &files {
        match owner(f, &packages) {
            Some(p) => {
                feed(own.get_mut(p).expect("every package has a hasher"), f);
                if f.starts_with(&format!("{p}/ext/")) {
                    feed(hooks.entry(p).or_default(), f);
                }
            }
            None if rules.sort(f) == Outside::None => {}
            None => feed(&mut outside, f),
        }
    }
    let outside = outside.finalize().to_hex().to_string();
    let mut out = BTreeMap::new();
    for p in &packages {
        let mut h = blake3::Hasher::new();
        h.update(own[p].finalize().as_bytes());
        // The ROM entries of each package around this one.
        for q in packages.iter().filter(|q| p.starts_with(&format!("{q}/"))) {
            for f in ["roms.toml", "package.toml"] {
                feed(&mut h, &format!("{q}/{f}"));
            }
        }
        h.update(outside.as_bytes());
        out.insert(
            p.clone(),
            (
                h.finalize().to_hex().to_string(),
                hooks.get(p).map(|x| x.finalize().to_hex().to_string()),
            ),
        );
    }
    Ok(out)
}

/// What changed in the checkout at `root`, asked `how`, and the lines for
/// stderr.
pub(crate) fn changed(root: &Path, how: &Since<'_>, home: &Path) -> Result<(Changed, Vec<String>)> {
    let rules = Rules::read(root)?;
    let mut said = Vec::new();
    if !rules.found {
        said.push(format!(
            "gp package changed: {} has no {RULES_FILE}, so a changed file outside every package counts as every package",
            root.display()
        ));
    }
    let packages = packages_in(&files(root)?);
    let mut c = match how {
        Since::Staged => decide(&packages, &diff(root, &["--cached"])?, &rules),
        Since::Rev(rev) => {
            let known = !rev.chars().all(|c| c == '0')
                && git(
                    root,
                    &[
                        "rev-parse",
                        "--verify",
                        "--quiet",
                        &format!("{rev}^{{commit}}"),
                    ],
                )
                .is_ok();
            if known {
                decide(&packages, &diff(root, &[rev, "HEAD"])?, &rules)
            } else {
                said.push(format!(
                    "gp package changed: {rev:?} is no commit here (unknown, or all zeros, as a first push gives), so every package counts as changed"
                ));
                Changed {
                    packages: packages.clone(),
                    every_because: vec![format!("--since {rev}")],
                    ..Changed::default()
                }
            }
        }
        Since::Pass { name, same_gp_ok } => {
            let file = pass_file(home, root, name)?;
            let rec = read_passes(&file);
            let now = keys_now(root, &rules)?;
            let gp = gp_version();
            let mut c = Changed::default();
            for (p, (key, hooks)) in &now {
                match rec.passes.get(p) {
                    None => {
                        c.packages.insert(p.clone());
                        if hooks.is_some() {
                            c.hooks.insert(p.clone());
                        }
                    }
                    Some(was) => {
                        let gp_moved = was.gp != gp && !same_gp_ok;
                        if was.key != *key || gp_moved {
                            c.packages.insert(p.clone());
                        }
                        if hooks.is_some() && (was.hooks != *hooks || gp_moved) {
                            c.hooks.insert(p.clone());
                        }
                        if gp_moved {
                            c.every_because
                                .push(format!("{p} passed on gp {}, this is gp {gp}", was.gp));
                        }
                    }
                }
            }
            for p in rec.passes.keys() {
                if !now.contains_key(p) {
                    c.gone.insert(p.clone());
                }
            }
            if !c.every_because.is_empty() {
                said.push(format!(
                    "gp package changed: a different gp counts as a change ({}); --same-gp-ok leaves it out",
                    c.every_because.join("; ")
                ));
            }
            c
        }
    };
    if !c.unlisted.is_empty() {
        said.push(format!(
            "gp package changed: {} outside every package and not in {RULES_FILE}'s every or none, so every package counts as changed: {}",
            if c.unlisted.len() == 1 { "a changed file is" } else { "changed files are" },
            c.unlisted.join(", ")
        ));
    }
    c.gone.retain(|g| !packages.contains(g));
    Ok((c, said))
}

/// `gp package changed`: the changed package folders, one a line, the gone
/// ones said so; with `module`, only those whose hook code changed.
pub fn changed_cmd(
    dir: Option<&Path>,
    how: &Since<'_>,
    module: bool,
    home: &Path,
) -> Result<Outcome> {
    let here = match dir {
        Some(d) => d.to_owned(),
        None => std::env::current_dir()?,
    };
    let root = root_of(&here)?;
    let (c, said) = changed(&root, how, home)?;
    for l in &said {
        eprintln!("{l}");
    }
    let list: Vec<String> = if module {
        let every = !c.every_because.is_empty();
        c.packages
            .iter()
            .filter(|p| c.hooks.contains(*p) || (every && root.join(p).join("ext").is_dir()))
            .cloned()
            .collect()
    } else {
        c.packages.iter().cloned().collect()
    };
    let mut lines = list.clone();
    if !module {
        lines.extend(
            c.gone
                .iter()
                .map(|g| format!("{g} (gone: its package.toml was deleted)")),
        );
    }
    if lines.is_empty() {
        eprintln!(
            "gp package changed: no package changed{}",
            match how {
                Since::Staged => " in the staged changes".to_owned(),
                Since::Rev(r) => format!(" since {r}"),
                Since::Pass { name, .. } => format!(" since its last pass under {name}"),
            }
        );
    }
    Ok(Outcome {
        json: json!({"root": root, "packages": list, "gone": c.gone,
            "every_because": c.every_because, "unlisted": c.unlisted, "said": said}),
        text: lines.join("\n"),
        exit: 0,
    })
}

/// `gp package passed NAME DIR...`: records each package folder's pass
/// under NAME, as it is now, for `--since-pass NAME`.
pub fn passed_cmd(name: &str, dirs: &[PathBuf], home: &Path) -> Result<Outcome> {
    let first = dirs
        .first()
        .ok_or_else(|| anyhow!("give the package folders that passed"))?;
    let root = root_of(if first.is_dir() {
        first
    } else {
        Path::new(".")
    })?;
    let rules = Rules::read(&root)?;
    let now = keys_now(&root, &rules)?;
    let canon_root = fs::canonicalize(&root)?;
    let mut folders = Vec::new();
    for d in dirs {
        let c = fs::canonicalize(d).with_context(|| format!("{} isn't a folder", d.display()))?;
        let rel = c
            .strip_prefix(&canon_root)
            .map_err(|_| anyhow!("{} isn't in the checkout {}", d.display(), root.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        if !now.contains_key(&rel) {
            bail!(
                "{} has no package.toml git sees, so it isn't a package",
                d.display()
            );
        }
        folders.push(rel);
    }
    let file = pass_file(home, &root, name)?;
    let mut rec = read_passes(&file);
    let at = crate::registry::utc(0)?;
    for f in &folders {
        let (key, hooks) = now[f].clone();
        rec.passes.insert(
            f.clone(),
            Passed {
                key,
                hooks,
                gp: gp_version(),
                at: at.clone(),
            },
        );
    }
    if let Some(p) = file.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(&file, serde_json::to_string_pretty(&rec)? + "\n")
        .with_context(|| format!("writing {}", file.display()))?;
    Ok(Outcome {
        json: json!({"file": file, "name": name, "passed": folders}),
        text: format!(
            "passed under {name}: {} (recorded in {})",
            folders.join(", "),
            file.display()
        ),
        exit: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }

    fn put(root: &Path, f: &str, text: &str) {
        let p = root.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// A made-up checkout: a game with hooks and a theme inside it,
    /// another game, a page folder and a check script outside them.
    fn checkout() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        run(r, &["init", "-q", "-b", "main"]);
        put(r, "hop/package.toml", "[package]\nname = \"made/hop\"\n");
        put(r, "hop/roms.toml", "[[rom]]\nsha256 = \"00\"\n");
        put(r, "hop/model.toml", "a = 1\n");
        put(r, "hop/ext/src/lib.rs", "// hooks\n");
        put(
            r,
            "hop/themes/moss/package.toml",
            "[package]\nname = \"made/moss\"\n",
        );
        put(r, "hop/themes/moss/theme/art.txt", "art\n");
        put(r, "dash/package.toml", "[package]\nname = \"made/dash\"\n");
        put(r, "dash/model.toml", "b = 2\n");
        put(r, "page/index.html", "<p>\n");
        put(r, "README.md", "made up\n");
        put(r, "scripts/guard.sh", "true\n");
        put(r, "justfile", "check:\n");
        put(
            r,
            RULES_FILE,
            "every = [\"scripts/\", \"rust-toolchain.toml\"]\nnone = [\"page/\", \"README.md\"]\n",
        );
        run(r, &["add", "-A"]);
        run(r, &["commit", "-q", "-m", "start"]);
        d
    }

    fn staged(root: &Path) -> (Vec<String>, Vec<String>) {
        let o = changed_cmd(Some(root), &Since::Staged, false, &root.join(".home")).unwrap();
        let list = |k: &str| -> Vec<String> {
            o.json[k]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_owned())
                .collect()
        };
        (list("packages"), list("gone"))
    }

    #[test]
    fn a_changed_file_is_its_nearest_package_s() {
        let d = checkout();
        let r = d.path();
        // A theme's file is the theme's alone.
        put(r, "hop/themes/moss/theme/art.txt", "new art\n");
        run(r, &["add", "-A"]);
        assert_eq!(staged(r).0, ["hop/themes/moss"]);
        run(r, &["commit", "-q", "-m", "art"]);
        // The game's ROM entries take its theme with it.
        put(r, "hop/roms.toml", "[[rom]]\nsha256 = \"01\"\n");
        run(r, &["add", "-A"]);
        assert_eq!(staged(r).0, ["hop", "hop/themes/moss"]);
        run(r, &["commit", "-q", "-m", "roms"]);
        // A file of the game's other than its entries: the game only.
        put(r, "hop/model.toml", "a = 3\n");
        run(r, &["add", "-A"]);
        assert_eq!(staged(r).0, ["hop"]);
        run(r, &["commit", "-q", "-m", "model"]);
        // A check file outside the packages: every one.
        put(r, "scripts/guard.sh", "false\n");
        run(r, &["add", "-A"]);
        assert_eq!(staged(r).0, ["dash", "hop", "hop/themes/moss"]);
        run(r, &["commit", "-q", "-m", "guard"]);
        // A page file: none.
        put(r, "page/index.html", "<p>new\n");
        put(r, "README.md", "new\n");
        run(r, &["add", "-A"]);
        assert!(staged(r).0.is_empty());
        run(r, &["commit", "-q", "-m", "page"]);
        // A file changed.toml doesn't sort: every one, and said.
        put(r, "justfile", "check: build\n");
        run(r, &["add", "-A"]);
        let o = changed_cmd(Some(r), &Since::Staged, false, &r.join(".home")).unwrap();
        assert_eq!(o.json["packages"].as_array().unwrap().len(), 3);
        assert_eq!(o.json["unlisted"], json!(["justfile"]));
        assert!(o.json["said"][0].as_str().unwrap().contains("justfile"));
        run(r, &["commit", "-q", "-m", "just"]);
        // A deleted package is named as gone.
        run(r, &["rm", "-q", "-r", "dash"]);
        let (list, gone) = staged(r);
        assert!(list.is_empty(), "{list:?}");
        assert_eq!(gone, ["dash"]);
        let o = changed_cmd(Some(r), &Since::Staged, false, &r.join(".home")).unwrap();
        assert_eq!(o.text, "dash (gone: its package.toml was deleted)");
    }

    #[test]
    fn since_a_commit_and_an_unknown_one() {
        let d = checkout();
        let r = d.path();
        let home = r.join(".home");
        let head = String::from_utf8(git(r, &["rev-parse", "HEAD"]).unwrap()).unwrap();
        let head = head.trim();
        put(r, "hop/ext/src/lib.rs", "// hooks, changed\n");
        put(r, "dash/model.toml", "b = 3\n");
        run(r, &["add", "-A"]);
        run(r, &["commit", "-q", "-m", "two"]);
        let o = changed_cmd(Some(r), &Since::Rev(head), false, &home).unwrap();
        assert_eq!(o.json["packages"], json!(["dash", "hop"]));
        // --module keeps the one whose hook code changed.
        let o = changed_cmd(Some(r), &Since::Rev(head), true, &home).unwrap();
        assert_eq!(o.json["packages"], json!(["hop"]));
        assert_eq!(o.text, "hop");
        // An unknown commit and a first push's zeros: every package, said.
        for rev in ["0000000000000000000000000000000000000000", "no-such-rev"] {
            let o = changed_cmd(Some(r), &Since::Rev(rev), false, &home).unwrap();
            assert_eq!(
                o.json["packages"],
                json!(["dash", "hop", "hop/themes/moss"])
            );
            assert!(
                o.json["said"][0]
                    .as_str()
                    .unwrap()
                    .contains("every package"),
                "{}",
                o.json
            );
            // With --module, every package with hook code.
            let o = changed_cmd(Some(r), &Since::Rev(rev), true, &home).unwrap();
            assert_eq!(o.json["packages"], json!(["hop"]));
        }
    }

    #[test]
    fn since_a_pass_lists_what_changed_after_it() {
        let d = checkout();
        let r = d.path();
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let pass = |module: bool| {
            let how = Since::Pass {
                name: "check-all",
                same_gp_ok: false,
            };
            changed_cmd(Some(r), &how, module, h).unwrap().json["packages"].clone()
        };
        // Nothing passed yet: every package.
        assert_eq!(pass(false), json!(["dash", "hop", "hop/themes/moss"]));
        passed_cmd(
            "check-all",
            &[r.join("dash"), r.join("hop"), r.join("hop/themes/moss")],
            h,
        )
        .unwrap();
        assert_eq!(pass(false), json!([]));
        // One changed file, committed or not, lists its package.
        put(r, "dash/model.toml", "b = 9\n");
        assert_eq!(pass(false), json!(["dash"]));
        assert_eq!(pass(true), json!([]));
        passed_cmd("check-all", &[r.join("dash")], h).unwrap();
        assert_eq!(pass(false), json!([]));
        // A page file changes nothing; a check script changes every one.
        put(r, "page/index.html", "<p>again\n");
        assert_eq!(pass(false), json!([]));
        put(r, "scripts/guard.sh", "exit 0\n");
        assert_eq!(pass(false), json!(["dash", "hop", "hop/themes/moss"]));
        passed_cmd(
            "check-all",
            &[r.join("dash"), r.join("hop"), r.join("hop/themes/moss")],
            h,
        )
        .unwrap();
        // A pass recorded by another gp: every package, unless told it
        // doesn't count.
        let file = pass_file(h, r, "check-all").unwrap();
        let text = fs::read_to_string(&file).unwrap().replace(
            &format!("\"gp\": \"{}\"", gp_version()),
            "\"gp\": \"0.0.1\"",
        );
        fs::write(&file, text).unwrap();
        assert_eq!(pass(false), json!(["dash", "hop", "hop/themes/moss"]));
        assert_eq!(pass(true), json!(["hop"]));
        let ok = Since::Pass {
            name: "check-all",
            same_gp_ok: true,
        };
        assert_eq!(
            changed_cmd(Some(r), &ok, false, h).unwrap().json["packages"],
            json!([])
        );
        // A package that passed and is gone now is named so.
        fs::remove_dir_all(r.join("dash")).unwrap();
        let o = changed_cmd(Some(r), &ok, false, h).unwrap();
        assert_eq!(o.json["gone"], json!(["dash"]));
        // A folder that isn't a package can't pass.
        assert!(passed_cmd("check-all", &[r.join("page")], h).is_err());
    }

    #[test]
    fn patterns_name_a_file_or_a_folder() {
        assert!(matches("scripts/", "scripts/romguard/x.py"));
        assert!(!matches("scripts/", "scriptsy/x"));
        assert!(matches("README.md", "README.md"));
        assert!(!matches("README.md", "docs/README.md"));
    }
}
