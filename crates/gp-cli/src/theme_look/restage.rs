//! The page's copy of a theme staged again after a landing changed the
//! game's theme in the games repo (row restage-copy-after-a-theme-landing).
//! The page draws a game's theme from the person's copy
//! (`$GP_HOME/work/themes/ID`) before the game's own `GAME/themes/ID`, so a
//! model gate card that lands a change to the repo's theme left the page
//! showing the old one. After such a landing gp serve's runner
//! ([`crate::serve::runner`]) puts the repo's theme on the page again, as
//! `gp theme look stage GAME/themes/ID --as-shipped` does, and keeps the
//! approvals made in the copy whose cards haven't landed yet:
//!
//! - the copy as it was is kept whole in `$GP_HOME/work/themes/.restaged/ID`
//!   (the last one only), and a copy of the person's that no stage made is
//!   set aside as `gp theme look stage` sets it aside, for `--off`;
//! - the repo's theme is staged under the shipped theme's package name,
//!   with no check of its own: the gate checked it as it landed;
//! - each approval card still waiting (a model gate card whose patch the
//!   pose editor's APPROVE wrote, under `$GP_HOME/work/theme-approvals/`)
//!   names the files under `theme/` it brings: each picture is carried over
//!   from the old copy whole, and of `art.txt` and `made-from.txt` the old
//!   copy's `pic` lines for each picture the card changed take the place
//!   of the repo's, the other lines it adds come in and those it takes out
//!   go.
//!
//! `.staged.json` names the cards carried (`carried`) and the folder kept
//! (`kept`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use super::stage::{MARK, copy_tree, stage};
use crate::Outcome;
use crate::journeys;

/// Where an approval card's patch is kept (the pose editor's APPROVE
/// writes it there): `$GP_HOME/work/theme-approvals/GAME/ID/`.
pub(crate) fn approvals_dir(home: &Path) -> PathBuf {
    home.join("work").join("theme-approvals")
}

/// Where the copy as it was before a restage is kept.
const KEPT: &str = ".restaged";

/// The text files whose lines are carried one by one, not whole.
const BY_LINE: [&str; 2] = ["art.txt", "made-from.txt"];

/// What a patch does to one file below a theme's `theme/` folder.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Touch {
    pub plus: Vec<String>,
    pub minus: Vec<String>,
    pub deleted: bool,
}

/// The part of `path` below `themes/ID/theme/`, with ID.
fn below_theme(path: &str) -> Option<(&str, &str)> {
    let at = if path.starts_with("themes/") {
        0
    } else {
        path.find("/themes/")? + 1
    };
    let rest = &path[at + "themes/".len()..];
    let (id, rest) = rest.split_once('/')?;
    let file = rest.strip_prefix("theme/")?;
    (!id.is_empty() && !file.is_empty()).then_some((id, file))
}

/// Each file of a theme `patch` changes, by theme id and its path below
/// `theme/`, with the lines it adds and takes out.
pub(crate) fn touched(patch: &str) -> BTreeMap<String, BTreeMap<String, Touch>> {
    let mut out: BTreeMap<String, BTreeMap<String, Touch>> = BTreeMap::new();
    let mut at: Option<(String, String)> = None;
    let mut in_hunk = false;
    for l in patch.lines() {
        if let Some(rest) = l.strip_prefix("diff --git ") {
            in_hunk = false;
            // `a/P b/P`: the b side, else the a side.
            let b = rest.rsplit_once(" b/").map(|(_, b)| b);
            let a = rest
                .split_once(" b/")
                .map(|(a, _)| a.trim_start_matches("a/"));
            at = b
                .and_then(below_theme)
                .or_else(|| a.and_then(below_theme))
                .map(|(i, f)| (i.to_owned(), f.to_owned()));
            if let Some((i, f)) = &at {
                out.entry(i.clone())
                    .or_default()
                    .entry(f.clone())
                    .or_default();
            }
            continue;
        }
        let Some((i, f)) = &at else { continue };
        let t = out
            .entry(i.clone())
            .or_default()
            .entry(f.clone())
            .or_default();
        if !in_hunk {
            if l == "+++ /dev/null" || l.starts_with("deleted file mode") {
                t.deleted = true;
            }
            if l.starts_with("@@") {
                in_hunk = true;
            }
            continue;
        }
        if let Some(x) = l.strip_prefix('+') {
            t.plus.push(x.to_owned());
        } else if let Some(x) = l.strip_prefix('-') {
            t.minus.push(x.to_owned());
        }
    }
    out
}

/// `pic NAME` of a line, when it is a `pic` line.
fn pic_key(l: &str) -> Option<&str> {
    let mut w = l.split_whitespace();
    (w.next() == Some("pic")).then(|| w.next()).flatten()
}

/// `new` (the repo's text) with an approval's lines carried over from the
/// copy's `old`: for each picture whose `pic` lines it changed, the old
/// copy's lines for it in place of the repo's; the other lines it added
/// put in, and those it took out (and didn't add again) gone.
pub(crate) fn carry_lines(new: &str, old: &str, t: &Touch) -> String {
    let keys: BTreeSet<&str> = t
        .plus
        .iter()
        .chain(&t.minus)
        .filter_map(|l| pic_key(l))
        .collect();
    let plus: BTreeSet<&str> = t.plus.iter().map(String::as_str).collect();
    let gone: BTreeSet<&str> = t
        .minus
        .iter()
        .map(String::as_str)
        .filter(|l| !plus.contains(l))
        .collect();
    let old_lines =
        |k: &str| -> Vec<&str> { old.lines().filter(|l| pic_key(l) == Some(k)).collect() };
    let mut out: Vec<&str> = Vec::new();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    for l in new.lines() {
        if let Some(k) = pic_key(l).filter(|k| keys.contains(k)) {
            if placed.insert(k) {
                out.extend(old_lines(k));
            }
            continue;
        }
        if gone.contains(l) {
            continue;
        }
        out.push(l);
    }
    for l in &t.plus {
        match pic_key(l) {
            Some(k) => {
                if placed.insert(k) {
                    out.extend(old_lines(k));
                }
            }
            None if !out.contains(&l.as_str()) => out.push(l),
            None => {}
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// Stages the games repo's theme `id` of the game in `game_dir` on the page
/// again, carrying over from the copy there what each approval card in
/// `carry` (its id and patch text) brings, as the module says. `check` is
/// what the stage runs on the new copy.
pub(crate) fn restage_copy(
    paths: &Paths,
    game_dir: &Path,
    id: &str,
    carry: &[(String, String)],
    check: &dyn Fn(&Path) -> Result<Outcome>,
) -> Result<Outcome> {
    let game = super::game_of(game_dir)?;
    let src = game.dir.join("themes").join(id);
    if !src.join("theme").is_dir() {
        bail!("{} has no theme folder to stage", src.display());
    }
    let root = journeys::themes_root(&paths.home);
    let copy = root.join(id);
    if !copy.join("theme").is_dir() {
        bail!(
            "{} isn't on the page, so there is nothing to stage again",
            copy.display()
        );
    }
    // The copy as it was, kept whole.
    let kept = root.join(KEPT).join(id);
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    copy_tree(&copy, &kept)?;

    let staged = stage(paths, &src, &game, true, true, check)?;
    if staged.exit != 0 {
        return Ok(staged);
    }

    // The approvals whose cards wait, from the copy as it was.
    let (old, new) = (kept.join("theme"), copy.join("theme"));
    let mut carried = Vec::new();
    let mut files = BTreeSet::new();
    for (card, patch) in carry {
        let Some(touch) = touched(patch).remove(id) else {
            continue;
        };
        for (f, t) in &touch {
            if f == gp_present::looks::LOOK_FILE || f.split('/').any(|p| p == ".." || p.is_empty())
            {
                continue;
            }
            let (from, to) = (old.join(f), new.join(f));
            if BY_LINE.contains(&f.as_str()) {
                let o = fs::read_to_string(&from).unwrap_or_default();
                let n = fs::read_to_string(&to).unwrap_or_default();
                fs::write(&to, carry_lines(&n, &o, t))
                    .with_context(|| format!("writing {}", to.display()))?;
            } else if from.is_file() {
                if let Some(d) = to.parent() {
                    fs::create_dir_all(d)?;
                }
                fs::copy(&from, &to).with_context(|| format!("copying {}", from.display()))?;
            } else if t.deleted && to.is_file() {
                fs::remove_file(&to)?;
            }
            files.insert(f.clone());
        }
        carried.push(card.clone());
    }
    let mark_file = copy.join(MARK);
    let mut mark: Value = fs::read(&mark_file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    mark["restaged"] = json!(true);
    mark["carried"] = json!(carried);
    mark["kept"] = json!(kept);
    fs::write(&mark_file, serde_json::to_vec_pretty(&mark)?)?;

    let mut json = staged.json;
    json["carried"] = json!(carried);
    json["carried_files"] = json!(files);
    json["kept"] = json!(kept);
    let text = format!(
        "{}Carried over from the copy as it was, for the {} approval card{} still waiting: {} file{}. The copy as it was is kept in {}.\n",
        staged.text,
        carried.len(),
        if carried.len() == 1 { "" } else { "s" },
        files.len(),
        if files.len() == 1 { "" } else { "s" },
        kept.display()
    );
    Ok(Outcome::ok(json, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let o = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    /// A card on file, as gp_mcp::asks keeps it.
    fn card(home: &Path, id: &str, v: Value) {
        let dir = gp_mcp::asks::dir(home);
        fs::create_dir_all(&dir).unwrap();
        let mut v = v;
        v["id"] = json!(id);
        v["command"] = json!("model gate");
        v["game"] = json!("rooftop");
        fs::write(dir.join(format!("{id}.json")), v.to_string()).unwrap();
    }

    /// Lands the games checkout's changes as one commit, with a landed
    /// card whose patch is that commit's.
    fn land(home: &Path, games: &Path, id: &str, now: u64) {
        git(games, &["add", "-A"]);
        git(games, &["commit", "-q", "-m", id]);
        let patch = home.join(format!("{id}.patch"));
        fs::write(&patch, git(games, &["diff", "--binary", "HEAD~1", "HEAD"])).unwrap();
        card(
            home,
            id,
            json!({"state": "used", "made_ms": now - 60_000, "argv": ["--patch", patch, "--message", "m"],
                "ran": {"state": "landed", "done_ms": now, "lines": ["PASS: landed on main"]}}),
        );
    }

    /// Every file of a theme folder, look.txt aside (a stage sets its id).
    fn theme_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        super::super::files_under(dir)
            .into_iter()
            .filter(|f| f != "look.txt")
            .map(|f| {
                let b = fs::read(dir.join(&f)).unwrap();
                (f, b)
            })
            .collect()
    }

    /// The row restage-copy-after-a-theme-landing's measure: on a made-up
    /// home and games checkout, a landed model gate card that changes
    /// GAME/themes/NAME leaves the page's copy equal to the repo's theme,
    /// and a picture approved in the copy after that card was raised, its
    /// approval card still waiting, stays in the copy with its pic line.
    #[test]
    fn a_theme_landing_restages_the_page_copy_keeping_open_approvals() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let paths = crate::test_paths(&home);
        let gdir = games.join("rooftop");
        let repo = gdir.join("themes/neon");
        fs::create_dir_all(repo.join("theme/art")).unwrap();
        fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
        fs::write(
            repo.join("package.toml"),
            "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/look.txt"),
            "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
        )
        .unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(repo.join("theme/art/hero.png"), b"hero one").unwrap();
        git(&games, &["init", "-q", "-b", "main"]);
        git(&games, &["add", "-A"]);
        git(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy, staged from the repo.
        let game = super::super::game_of(&gdir).unwrap();
        let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
        let o = stage(&paths, &repo, &game, true, false, &ok).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let copy = journeys::themes_root(&home).join("neon");
        let now = gp_mcp::asks::now_ms();

        // A landing that changes the theme: the copy is the repo's again.
        fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
        fs::write(
            repo.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\n",
        )
        .unwrap();
        land(&home, &games, "ask-1", now);
        let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
        assert_eq!(done.len(), 1, "{done:?}");
        assert_eq!(done[0]["restaged"][0]["ok"], true, "{done:?}");
        assert_eq!(
            theme_files(&copy.join("theme")),
            theme_files(&repo.join("theme"))
        );
        // Each card once.
        assert!(crate::serve::runner::restage_after_landings(&paths, &games, now).is_empty());

        // A picture approved in the copy, its card waiting.
        fs::write(copy.join("theme/art/cook.png"), b"the approved cook").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n",
        )
        .unwrap();
        let approval = approvals_dir(&home).join("rooftop/neon/R01-1.patch");
        fs::create_dir_all(approval.parent().unwrap()).unwrap();
        fs::write(
            &approval,
            "diff --git a/rooftop/themes/neon/theme/art.txt b/rooftop/themes/neon/theme/art.txt\n--- a/rooftop/themes/neon/theme/art.txt\n+++ b/rooftop/themes/neon/theme/art.txt\n@@ -1,3 +1,4 @@\n gp-art 1\n pic hero art/hero.png 16 16 0 0\n room sign\n+pic cook art/cook.png 16 16 0 0\ndiff --git a/rooftop/themes/neon/theme/art/cook.png b/rooftop/themes/neon/theme/art/cook.png\nnew file mode 100644\n--- /dev/null\n+++ b/rooftop/themes/neon/theme/art/cook.png\n@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:00\n+size 17\n",
        )
        .unwrap();
        card(
            &home,
            "ask-2",
            json!({"state": "open", "made_ms": now, "argv": ["--patch", approval, "--message", "m"]}),
        );

        // Another landing (a worker's): the repo's change comes, and the
        // approval stays.
        fs::write(repo.join("theme/art/hero.png"), b"hero three").unwrap();
        land(&home, &games, "ask-3", now);
        let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
        assert_eq!(
            done[0]["restaged"][0]["carried"],
            json!(["ask-2"]),
            "{done:?}"
        );
        assert_eq!(
            fs::read(copy.join("theme/art/hero.png")).unwrap(),
            b"hero three"
        );
        assert_eq!(
            fs::read(copy.join("theme/art/cook.png")).unwrap(),
            b"the approved cook"
        );
        assert_eq!(
            fs::read_to_string(copy.join("theme/art.txt")).unwrap(),
            "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n"
        );
        // The copy as it was is kept.
        assert!(
            journeys::themes_root(&home)
                .join(".restaged/neon/theme/art/cook.png")
                .is_file()
        );
    }

    /// A patch's files below a theme's `theme/` folder, by theme, with the
    /// lines it adds and takes out; other paths are left out.
    #[test]
    fn a_patch_names_the_theme_files_it_changes() {
        let patch = "diff --git a/rooftop/themes/neon/theme/art.txt b/rooftop/themes/neon/theme/art.txt\n--- a/rooftop/themes/neon/theme/art.txt\n+++ b/rooftop/themes/neon/theme/art.txt\n@@ -1,2 +1,2 @@\n gp-art 1\n-pic cook art/old.png 16 16 0 0\n+pic cook art/cook.png 16 16 0 0\ndiff --git a/rooftop/themes/neon/theme/art/old.png b/rooftop/themes/neon/theme/art/old.png\ndeleted file mode 100644\n--- a/rooftop/themes/neon/theme/art/old.png\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\ndiff --git a/rooftop/themes/neon-src/pose-run/poses/R01.toml b/rooftop/themes/neon-src/pose-run/poses/R01.toml\n--- a/x\n+++ b/x\n@@ -0,0 +1 @@\n+approved = true\n";
        let t = touched(patch);
        assert_eq!(t.keys().collect::<Vec<_>>(), ["neon"]);
        let neon = &t["neon"];
        assert_eq!(neon.keys().collect::<Vec<_>>(), ["art.txt", "art/old.png"]);
        assert_eq!(neon["art.txt"].plus, ["pic cook art/cook.png 16 16 0 0"]);
        assert_eq!(neon["art.txt"].minus, ["pic cook art/old.png 16 16 0 0"]);
        assert!(neon["art/old.png"].deleted && !neon["art.txt"].deleted);
    }
}
