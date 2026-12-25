//! `gp game changed`, `gp game keep` and `gp game drop`: a game's folder as
//! a working copy (GitHub issue 332). A game is tuned by playing: the person
//! says what feels wrong, an agent changes the game's files, the page builds
//! and plays the change, and nothing is committed for them to see it. These
//! three say what differs from the game as it was last kept, keep it as one
//! commit, or put the files back.
//!
//! | The game's folder | Where "as it was last kept" is |
//! |---|---|
//! | Inside a git work tree (a game in a games checkout, or a repo of its own) | That repo's HEAD, for the folder's own files. Keep commits those files and no others |
//! | Anywhere else (a copy under `$GP_HOME/work/mcp`) | A repo gp keeps for it outside the folder, `$GP_HOME/work/kept/NAME.git`, made with the copy (`gp game new --empty`, `template_fork`), or for a folder with none the first time any of the three is asked, with the folder as it then was as its first commit. Nothing is written into the folder |
//!
//! Drop loses nothing: what it takes away is first kept as a commit under
//! `refs/gp/dropped/` in the same repo, and it says which.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;

/// The most model paths one file's change lists.
const MOST_PATHS: usize = 24;

/// A game's folder and the repo that holds it as last kept.
pub(crate) struct Kept {
    dir: PathBuf,
    name: String,
    /// The repo gp keeps for a folder outside every work tree; None for a
    /// folder inside one.
    store: Option<PathBuf>,
}

fn run(c: &mut Command, what: &str) -> Result<String> {
    let o = c.output().with_context(|| format!("running {what}"))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let out = String::from_utf8_lossy(&o.stdout);
        bail!(
            "{what}: {}",
            [err.trim(), out.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

impl Kept {
    /// The game in `dir` as something already holds it: None for one in no
    /// work tree that gp has made no repo for yet. Writes nothing.
    pub(crate) fn followed(dir: &Path, paths: &Paths) -> Result<Option<Self>> {
        let k = Self::at(dir, paths)?;
        let held = k.store.as_ref().is_none_or(|s| s.join("HEAD").is_file());
        Ok(held.then_some(k))
    }

    /// The game in `dir` and the repo that holds it, or would.
    fn at(dir: &Path, paths: &Paths) -> Result<Self> {
        let dir = dir
            .canonicalize()
            .with_context(|| dir.display().to_string())?;
        if !gp_model::parts::exists(&dir) {
            bail!("{} holds no game (no model.toml)", dir.display());
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .context("the game's folder has no name")?;
        let inside = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .is_ok_and(|o| o.status.success());
        let store = (!inside).then(|| {
            paths
                .home
                .join("work")
                .join("kept")
                .join(format!("{name}.git"))
        });
        Ok(Self { dir, name, store })
    }

    /// The game in `dir`, with gp's own repo for it made if it is in no
    /// work tree.
    pub(crate) fn open(dir: &Path, paths: &Paths) -> Result<Self> {
        let k = Self::at(dir, paths)?;
        if let Some(store) = k.store.clone()
            && !store.join("HEAD").is_file()
        {
            fs::create_dir_all(&store).with_context(|| store.display().to_string())?;
            run(
                Command::new("git")
                    .arg("init")
                    .arg("-q")
                    .arg("--bare")
                    .arg(&store),
                "git init",
            )?;
            // A hook crate's own build folder is never the game's.
            fs::write(store.join("info").join("exclude"), "target/\n.DS_Store\n")?;
            run(k.git().args(["add", "-A", "--", "."]), "git add")?;
            run(
                k.commit().args([
                    "-q",
                    "--allow-empty",
                    "-m",
                    &format!("{} as it was when gp first followed its changes", k.name),
                ]),
                "git commit",
            )?;
        }
        Ok(k)
    }

    /// gp's own repo for a game just made in `dir`, the game as it is now
    /// kept in it: what every later change counts from. A repo an earlier
    /// game of the name left goes on from here. A folder in a git work tree
    /// is that repo's, and nothing is written.
    fn start(dir: &Path, paths: &Paths) -> Result<()> {
        let k = Self::open(dir, paths)?;
        if k.store.is_none() || k.changed()?.is_empty() {
            return Ok(());
        }
        run(k.git().args(["add", "-A", "--", "."]), "git add")?;
        let said = format!("{} as it was made", k.name);
        run(k.commit().args(["-q", "-m", &said]), "git commit")?;
        Ok(())
    }

    /// git, run on the game's folder. A page asks what differs every few
    /// seconds, so a status leaves the index's lock to a commit running
    /// beside it.
    fn git(&self) -> Command {
        let mut c = Command::new("git");
        c.env("GIT_OPTIONAL_LOCKS", "0");
        c.current_dir(&self.dir);
        if let Some(s) = &self.store {
            c.env("GIT_DIR", s).env("GIT_WORK_TREE", &self.dir);
        }
        c
    }

    /// `git commit`, as the person in a repo of theirs and as gp in its own.
    fn commit(&self) -> Command {
        let mut c = self.git();
        if self.store.is_some() {
            c.args(["-c", "user.name=gp", "-c", "user.email=gp@localhost"]);
            c.args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ]);
        }
        c.arg("commit");
        c
    }

    /// Each file of the folder that differs from the game as last kept, by
    /// its path in the folder: `added`, `changed` or `removed`.
    pub(crate) fn changed(&self) -> Result<BTreeMap<String, &'static str>> {
        // Paths from the folder itself, each file of a new folder listed.
        let out = run(
            self.git().args([
                "-c",
                "core.quotePath=false",
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--no-renames",
                "--",
                ".",
            ]),
            "git status",
        )?;
        let prefix = run(
            self.git().args(["rev-parse", "--show-prefix"]),
            "git rev-parse",
        )
        .unwrap_or_default();
        let prefix = prefix.trim();
        let mut files = BTreeMap::new();
        for line in out.lines().filter(|l| l.len() > 3) {
            let (code, path) = line.split_at(3);
            let path = path.trim_matches('"');
            let path = path.strip_prefix(prefix).unwrap_or(path);
            let how = match code.trim() {
                "??" | "A" | "AM" => "added",
                c if c.contains('D') => "removed",
                _ => "changed",
            };
            files.insert(path.to_owned(), how);
        }
        Ok(files)
    }

    /// The game's files as last kept, by their paths in the folder.
    pub(crate) fn files(&self) -> Result<Vec<String>> {
        let out = run(
            self.git().args([
                "-c",
                "core.quotePath=false",
                "ls-tree",
                "-r",
                "--name-only",
                "HEAD",
                ".",
            ]),
            "git ls-tree",
        )?;
        Ok(out.lines().map(str::to_owned).collect())
    }

    /// A file's text as last kept, None when it wasn't there.
    pub(crate) fn kept_text(&self, rel: &str) -> Option<String> {
        let o = self
            .git()
            .args(["show", &format!("HEAD:./{rel}")])
            .output()
            .ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    }

    /// What differs, a line a file: for a TOML file the values that moved,
    /// by their path in it.
    pub(crate) fn differs(&self) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        for (rel, how) in self.changed()? {
            let mut values = Vec::new();
            if how == "changed" && rel.ends_with(".toml") {
                let old = self.kept_text(&rel).unwrap_or_default();
                let new = fs::read_to_string(self.dir.join(&rel)).unwrap_or_default();
                if let (Ok(o), Ok(n)) = (old.parse::<toml::Table>(), new.parse::<toml::Table>()) {
                    leaves(
                        "",
                        Some(&toml::Value::Table(o)),
                        Some(&toml::Value::Table(n)),
                        &mut values,
                    );
                }
            }
            let more = values.len().saturating_sub(MOST_PATHS);
            values.truncate(MOST_PATHS);
            out.push(json!({"file": rel, "how": how, "values": values, "more": more}));
        }
        Ok(out)
    }
}

/// Every leaf that differs between two TOML values, as `path: old -> new`.
fn leaves(path: &str, old: Option<&toml::Value>, new: Option<&toml::Value>, out: &mut Vec<Value>) {
    use toml::Value as V;
    if old == new {
        return;
    }
    let join = |k: &str| {
        if path.is_empty() {
            k.to_owned()
        } else {
            format!("{path}.{k}")
        }
    };
    match (old, new) {
        (Some(V::Table(a)), Some(V::Table(b))) => {
            let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            for k in keys {
                leaves(&join(k), a.get(k), b.get(k), out);
            }
        }
        (Some(V::Array(a)), Some(V::Array(b)))
            if a.iter().chain(b).any(|v| v.is_table()) && !a.is_empty() && !b.is_empty() =>
        {
            for i in 0..a.len().max(b.len()) {
                leaves(&format!("{path}[{i}]"), a.get(i), b.get(i), out);
            }
        }
        _ => {
            let say = |v: Option<&V>| v.map(|v| short(&v.to_string()));
            out.push(json!({"path": path, "was": say(old), "is": say(new)}));
        }
    }
}

/// A value's text, cut to a line a person reads.
fn short(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 60 {
        format!("{}...", one.chars().take(57).collect::<String>())
    } else {
        one
    }
}

/// The lines `differs` gives, as text.
fn lines(d: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for f in d {
        out.push(format!(
            "  {:<8} {}",
            f["how"].as_str().unwrap_or(""),
            f["file"].as_str().unwrap_or("")
        ));
        for v in f["values"].as_array().into_iter().flatten() {
            let s = |k: &str| v[k].as_str().unwrap_or("nothing").to_owned();
            out.push(format!(
                "             {}: {} -> {}",
                s("path"),
                s("was"),
                s("is")
            ));
        }
        if let Some(n) = f["more"].as_u64().filter(|n| *n > 0) {
            out.push(format!("             and {n} more values"));
        }
    }
    out
}

/// What the page and `next` show of a game's folder: whether it differs
/// from the game as last kept, and how. Makes gp's own repo for a folder in
/// no work tree the first time it is asked.
pub(crate) fn status(dir: &Path, paths: &Paths) -> Result<Value> {
    let k = Kept::open(dir, paths)?;
    let d = k.differs()?;
    Ok(json!({
        "game": k.name, "dir": k.dir, "differs": !d.is_empty(), "files": d,
        "kept_in": match &k.store { Some(s) => json!(s), None => json!("the folder's own git repo") },
    }))
}

/// Starts gp's record of a game just made ([`Kept::start`]). The game is
/// made all the same when that fails, as with no git on the machine, and
/// this then says why.
pub(crate) fn started(dir: &Path, paths: &Paths) -> Option<String> {
    let e = Kept::start(dir, paths).err()?;
    Some(format!(
        "gp couldn't start its record of the game, which KEEP and DROP count from ({e:#}); gp game changed {} starts it",
        dir.display()
    ))
}

/// `gp game changed DIR`, and with `made` its hidden `--made`, which
/// `template_fork` asks of the copy it made.
pub fn changed(dir: &Path, made: bool, paths: &Paths) -> Result<Outcome> {
    if made {
        Kept::start(dir, paths)?;
    }
    let v = status(dir, paths)?;
    let d = v["files"].as_array().cloned().unwrap_or_default();
    let name = v["game"].as_str().unwrap_or_default();
    let text = if d.is_empty() {
        format!("{name}: nothing differs from the game as it was last kept")
    } else {
        let mut t = vec![format!(
            "{name}: {} file(s) differ from the game as it was last kept, and nothing of them is committed:",
            d.len()
        )];
        t.extend(lines(&d));
        t.push(format!(
            "gp game keep {0} keeps them as one commit; gp game drop {0} puts the game back.",
            dir.display()
        ));
        t.join("\n")
    };
    Ok(Outcome::ok(v, text))
}

/// The game's baselines that no longer replay, or why they couldn't be
/// replayed: what Keep says has to be recorded again.
fn baselines_now(dir: &Path, paths: &Paths) -> Value {
    if !dir.join(gp_interp::baseline::DIR).is_dir() {
        return json!({"has": false});
    }
    match crate::search::baselines_cmd(dir, None, false, None, false, paths) {
        Ok(o) => {
            let differ: Vec<Value> = o.json["baselines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["ok"] != json!(true))
                .map(|b| json!({"baseline": b["baseline"], "problems": b["problems"]}))
                .collect();
            json!({"has": true, "differ": differ})
        }
        Err(e) => json!({"has": true, "error": format!("{e:#}")}),
    }
}

/// `gp game keep DIR [-m WORDS]`: everything changed since the game was
/// last kept, as one commit.
pub fn keep(dir: &Path, message: Option<&str>, paths: &Paths) -> Result<Outcome> {
    let k = Kept::open(dir, paths)?;
    let d = k.differs()?;
    if d.is_empty() {
        return Ok(Outcome::ok(
            json!({"game": k.name, "kept": false, "files": []}),
            format!("{}: nothing to keep; it is as it was last kept", k.name),
        ));
    }
    let subject = match message {
        Some(m) => m.to_owned(),
        None => format!("{}: {} file(s) changed while tuning", k.name, d.len()),
    };
    run(k.git().args(["add", "-A", "--", "."]), "git add")?;
    run(
        k.commit().args(["-q", "-m", &subject, "--", "."]),
        "git commit (the game is as it was, with its changes still in its files)",
    )?;
    let commit = run(
        k.git().args(["rev-parse", "--short", "HEAD"]),
        "git rev-parse",
    )?
    .trim()
    .to_owned();
    let base = baselines_now(&k.dir, paths);
    let mut text = vec![format!(
        "{}: kept as one commit, {commit} ({subject}): {} file(s)",
        k.name,
        d.len()
    )];
    text.extend(lines(&d));
    let differ = base["differ"].as_array().cloned().unwrap_or_default();
    if let Some(e) = base["error"].as_str() {
        text.push(format!(
            "Its baselines couldn't be replayed ({e}): gp interp baselines {} says which to record again.",
            k.dir.display()
        ));
    } else if !differ.is_empty() {
        text.push(format!(
            "{} baseline(s) no longer replay and have to be recorded again, if the change was meant to change play: gp interp baselines {} --write (then keep again):",
            differ.len(),
            k.dir.display()
        ));
        for b in &differ {
            text.push(format!("  {}", b["baseline"].as_str().unwrap_or("")));
        }
    } else if base["has"] == json!(true) {
        text.push("Its baselines replay as recorded: none to record again.".to_owned());
    } else {
        text.push("It has no baselines to record again.".to_owned());
    }
    Ok(Outcome::ok(
        json!({"game": k.name, "kept": true, "commit": commit, "subject": subject,
               "files": d, "baselines": base}),
        text.join("\n"),
    ))
}

/// `gp game drop DIR`: the folder's files as they were last kept. What is
/// taken away is kept first as a commit of its own, so a drop made by
/// mistake can be had back.
pub fn drop(dir: &Path, paths: &Paths) -> Result<Outcome> {
    let k = Kept::open(dir, paths)?;
    let d = k.differs()?;
    if d.is_empty() {
        return Ok(Outcome::ok(
            json!({"game": k.name, "dropped": false, "files": []}),
            format!("{}: nothing to drop; it is as it was last kept", k.name),
        ));
    }
    // The folder as it is, as a commit no branch holds: a tree made with an
    // index of its own, so the repo's own index is left alone.
    // In a folder of this drop's own: one server drops from more than one page.
    let scratch = tempfile::tempdir()?;
    let index = scratch.path().join("index");
    let with_index = |c: &mut Command| {
        c.env("GIT_INDEX_FILE", &index);
    };
    let saved = (|| -> Result<String> {
        let mut c = k.git();
        with_index(&mut c);
        run(c.args(["read-tree", "HEAD"]), "git read-tree")?;
        let mut c = k.git();
        with_index(&mut c);
        run(c.args(["add", "-A", "--", "."]), "git add")?;
        let mut c = k.git();
        with_index(&mut c);
        let tree = run(c.arg("write-tree"), "git write-tree")?;
        let mut c = k.git();
        c.args(["-c", "user.name=gp", "-c", "user.email=gp@localhost"]);
        let commit = run(
            c.args([
                "commit-tree",
                tree.trim(),
                "-p",
                "HEAD",
                "-m",
                &format!("{}: dropped by gp game drop", k.name),
            ]),
            "git commit-tree",
        )?;
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let name = format!("refs/gp/dropped/{}/{at}", k.name);
        run(
            k.git().args(["update-ref", &name, commit.trim()]),
            "git update-ref",
        )?;
        Ok(name)
    })();
    let saved = saved.map_err(|e| anyhow!("{e:#}; nothing was dropped"))?;
    run(
        k.git().args(["checkout", "-q", "HEAD", "--", "."]),
        "git checkout",
    )?;
    // What the game didn't have when last kept goes; a build folder git
    // ignores stays.
    for (rel, how) in k.changed()? {
        if how == "added" {
            let _ = fs::remove_file(k.dir.join(rel));
        }
    }
    let left = k.changed()?;
    let mut text = vec![format!(
        "{}: put back as it was last kept: {} file(s)",
        k.name,
        d.len()
    )];
    text.extend(lines(&d));
    text.push(format!(
        "What was dropped is kept as the commit {saved}: `git checkout {saved} -- .` in the game's folder has it back{}.",
        match &k.store {
            Some(s) => format!(" (with GIT_DIR={} GIT_WORK_TREE={})", s.display(), k.dir.display()),
            None => String::new(),
        }
    ));
    if !left.is_empty() {
        text.push(format!(
            "{} file(s) still differ: {}",
            left.len(),
            left.keys().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(Outcome {
        json: json!({"game": k.name, "dropped": true, "files": d, "saved_as": saved,
                     "still_differ": left.keys().collect::<Vec<_>>()}),
        text: text.join("\n"),
        exit: u8::from(!left.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(home: &Path) -> Paths {
        Paths {
            home: home.to_owned(),
            store: home.join("store"),
            roms: home.join("roms"),
        }
    }

    fn game(root: &Path) -> PathBuf {
        let dir = root.join("my_hop");
        fs::create_dir_all(dir.join("ext/src")).unwrap();
        fs::write(
            dir.join("model.toml"),
            "[model]\nname = \"my_hop\"\n\n[entities.player.run]\nwalk_speed = 1\n",
        )
        .unwrap();
        fs::write(dir.join("ext/src/lib.rs"), "// one\n").unwrap();
        dir
    }

    /// A folder in no work tree: gp's own repo holds it as last kept, a
    /// changed number is named by its path, keep makes one commit of
    /// everything, and drop puts the files back and keeps what it took.
    #[test]
    fn a_copy_is_followed_kept_as_one_commit_and_dropped_back() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let p = paths(&home);
        let dir = game(tmp.path());
        assert_eq!(status(&dir, &p).unwrap()["differs"], json!(false));
        assert!(
            !dir.join(".git").exists(),
            "nothing is written into the game"
        );

        let model = fs::read_to_string(dir.join("model.toml")).unwrap();
        fs::write(
            dir.join("model.toml"),
            model.replace("walk_speed = 1", "walk_speed = 2"),
        )
        .unwrap();
        fs::write(dir.join("ext/src/lib.rs"), "// two\n").unwrap();
        fs::write(dir.join("notes.txt"), "new\n").unwrap();
        let v = status(&dir, &p).unwrap();
        let files = v["files"].as_array().unwrap();
        assert_eq!(files.len(), 3, "{v}");
        let m = files.iter().find(|f| f["file"] == "model.toml").unwrap();
        assert_eq!(m["values"][0]["path"], "entities.player.run.walk_speed");
        assert_eq!(m["values"][0]["was"], "1");
        assert_eq!(m["values"][0]["is"], "2");
        assert!(
            files
                .iter()
                .any(|f| f["file"] == "notes.txt" && f["how"] == "added")
        );

        let k = keep(&dir, Some("a faster walk"), &p).unwrap();
        assert_eq!(k.json["kept"], json!(true));
        assert_eq!(status(&dir, &p).unwrap()["differs"], json!(false));
        let kept = Kept::open(&dir, &p).unwrap();
        let log = run(kept.git().args(["log", "--format=%s"]), "git log").unwrap();
        assert_eq!(log.lines().count(), 2, "one commit after the first: {log}");
        assert_eq!(log.lines().next(), Some("a faster walk"));
        assert_eq!(keep(&dir, None, &p).unwrap().json["kept"], json!(false));

        fs::write(dir.join("ext/src/lib.rs"), "// three\n").unwrap();
        fs::write(dir.join("stray.txt"), "x").unwrap();
        let d = drop(&dir, &p).unwrap();
        assert_eq!(d.exit, 0, "{}", d.text);
        assert_eq!(
            fs::read_to_string(dir.join("ext/src/lib.rs")).unwrap(),
            "// two\n"
        );
        assert!(!dir.join("stray.txt").exists());
        assert!(dir.join("notes.txt").is_file(), "a kept file stays");
        // What was dropped can be had back.
        let saved = d.json["saved_as"].as_str().unwrap();
        let was = run(
            kept.git()
                .args(["show", &format!("{saved}:ext/src/lib.rs")]),
            "git show",
        )
        .unwrap();
        assert_eq!(was, "// three\n");
    }

    /// A game inside a repo: keep commits the game's files and leaves the
    /// rest of the repo, staged or not, as it was.
    #[test]
    fn a_new_game_by_an_old_name_starts_its_own_record() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let p = paths(&home);
        let dir = game(tmp.path());
        assert_eq!(started(&dir, &p), None);
        assert!(Kept::followed(&dir, &p).unwrap().is_some());
        // The folder is gone, and another game is made by the name.
        fs::remove_dir_all(&dir).unwrap();
        let dir = game(tmp.path());
        fs::write(dir.join("other.txt"), "another game\n").unwrap();
        assert_eq!(started(&dir, &p), None);
        assert_eq!(status(&dir, &p).unwrap()["differs"], json!(false));
    }

    #[test]
    fn a_game_in_a_repo_keeps_only_its_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("games");
        fs::create_dir_all(&repo).unwrap();
        let g = |args: &[&str]| {
            run(
                Command::new("git")
                    .current_dir(&repo)
                    .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                    .args([
                        "-c",
                        "commit.gpgsign=false",
                        "-c",
                        "core.hooksPath=/dev/null",
                    ])
                    .args(args),
                "git",
            )
            .unwrap()
        };
        g(&["init", "-q"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "user.email", "t@t"]);
        g(&["config", "commit.gpgsign", "false"]);
        let dir = game(&repo);
        fs::write(repo.join("other.txt"), "a\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "first"]);
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let p = paths(&home);

        fs::write(repo.join("other.txt"), "b\n").unwrap();
        g(&["add", "other.txt"]);
        fs::write(dir.join("ext/src/lib.rs"), "// two\n").unwrap();
        let v = status(&dir, &p).unwrap();
        assert_eq!(v["files"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["files"][0]["file"], "ext/src/lib.rs");
        keep(&dir, Some("my_hop: a rule"), &p).unwrap();
        let shown = g(&["show", "--stat", "--format=%s", "HEAD"]);
        assert!(shown.contains("my_hop/ext/src/lib.rs"), "{shown}");
        assert!(!shown.contains("other.txt"), "{shown}");
        assert!(g(&["status", "--porcelain"]).contains("other.txt"));
        assert!(
            !home.join("work/kept").exists(),
            "no repo of gp's own for it"
        );
    }

    #[test]
    fn a_list_of_tables_is_told_by_its_place() {
        let a: toml::Table = "[[spawn]]\nx = 1\n[[spawn]]\nx = 2\n".parse().unwrap();
        let b: toml::Table = "[[spawn]]\nx = 1\n[[spawn]]\nx = 5\n".parse().unwrap();
        let mut out = Vec::new();
        leaves(
            "",
            Some(&toml::Value::Table(a)),
            Some(&toml::Value::Table(b)),
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["path"], "spawn[1].x");
    }
}
