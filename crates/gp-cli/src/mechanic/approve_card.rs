//! The pose editor's APPROVE brought into the games repo (row
//! approve-writes-into-the-repo-theme). APPROVE fits the picked candidate
//! into the page's copy of the theme (`$GP_HOME/work/themes/ID`), which no
//! landing reads; the game's `GAME/themes/ID` in the games repo is the
//! theme that ships and the one loop workers land on. So each approval
//! also raises a model gate card whose patch, made on a worktree of the
//! games tip (with the approval cards still waiting applied first, and
//! named as `--after`), brings what the approval wrote:
//!
//! - each file fit wrote, changed or took away under the copy's `theme/`,
//!   whole (Git LFS stores a picture as the repo's attributes say);
//! - for `art.txt` and `made-from.txt`, only the lines fit changed: the
//!   repo's `pic NAME` lines for a picture the fit drew become the copy's,
//!   other lines fit took out go and those it added are put at the end,
//!   and the rest of the repo's file stays as it is;
//! - the pose's record from the run folder, under `GAME/themes/ID-src/pose-run/`:
//!   `poses/CELL.toml`, `CELL.candidates.jsonl`, `CELL.refs.json`,
//!   `CELL/frame.json`, and the picked picture as `kept/SHA.png`, where
//!   the repo keeps every approved pose's picture (from the run's
//!   `kept/SHA.png`, or its candidate `poses/CELL/SHA.png`). The
//!   original's own pictures (`original.png`, `ref-*.png`) stay out.
//!
//! | File | What |
//! |---|---|
//! | `$GP_HOME/work/theme-approvals/GAME/ID/CELL-MS.patch` | One approval's patch, the card's `--patch` |

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sha2::Digest as _;

/// The text files whose lines are brought one by one, not whole.
const BY_LINE: [&str; 2] = ["art.txt", "made-from.txt"];

/// The copy's `theme/` folder before fit wrote into it.
#[derive(Debug, Default)]
pub(crate) struct Before {
    /// Each file by its path under `theme/`, with its sha256.
    shas: BTreeMap<String, String>,
    /// [`BY_LINE`]'s files' text.
    texts: BTreeMap<String, String>,
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// Every file under `dir`, by its `/`-separated path below it.
fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(r) = p.strip_prefix(dir) {
                out.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

impl Before {
    /// The copy whose root (holding `theme/`) is `copy`, as it is now.
    pub(crate) fn of(copy: &Path) -> Before {
        let theme = copy.join("theme");
        let mut b = Before::default();
        for f in files(&theme) {
            let Ok(bytes) = fs::read(theme.join(&f)) else {
                continue;
            };
            if BY_LINE.contains(&f.as_str()) {
                b.texts
                    .insert(f.clone(), String::from_utf8_lossy(&bytes).into_owned());
            }
            b.shas.insert(f, sha_hex(&bytes));
        }
        b
    }
}

/// `pic NAME` of a line, when it is a `pic` line.
fn pic_key(l: &str) -> Option<&str> {
    let mut w = l.split_whitespace();
    (w.next() == Some("pic")).then(|| w.next()).flatten()
}

/// The repo's `repo` text with the lines fit changed from `before` to
/// `after` (in the copy) put in, as the module says.
pub(crate) fn merge_lines(repo: &str, before: &str, after: &str) -> String {
    let was: BTreeSet<&str> = before.lines().collect();
    let now: BTreeSet<&str> = after.lines().collect();
    let added: Vec<&str> = after.lines().filter(|l| !was.contains(l)).collect();
    let gone: BTreeSet<&str> = before.lines().filter(|l| !now.contains(l)).collect();
    // The pictures whose pic lines fit changed: the repo's lines for them
    // become the copy's, where the repo's first one was.
    let keys: BTreeSet<&str> = added
        .iter()
        .chain(gone.iter())
        .filter_map(|l| pic_key(l))
        .collect();
    let copy_lines = |k: &str| -> Vec<&str> {
        after
            .lines()
            .filter(|l| pic_key(l) == Some(k))
            .collect::<Vec<_>>()
    };
    let mut out: Vec<&str> = Vec::new();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    for l in repo.lines() {
        if let Some(k) = pic_key(l).filter(|k| keys.contains(k)) {
            if placed.insert(k) {
                out.extend(copy_lines(k));
            }
            continue;
        }
        if gone.contains(l) {
            continue;
        }
        out.push(l);
    }
    let have: BTreeSet<&str> = out.iter().copied().collect();
    for l in added {
        if have.contains(l) {
            continue;
        }
        match pic_key(l) {
            Some(k) if placed.contains(k) => {}
            Some(k) => {
                placed.insert(k);
                out.extend(copy_lines(k));
            }
            None => out.push(l),
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// What one approval is: whose, where it was fitted and where it goes.
pub(crate) struct Approval<'a> {
    pub home: &'a Path,
    /// The game's name, as the card names it.
    pub game: &'a str,
    /// The game's folder in the games checkout.
    pub game_dir: &'a Path,
    /// The theme's id: `GAME/themes/ID` in the repo.
    pub theme: &'a str,
    /// The copy fit wrote into (holding `theme/`), and it before the fit.
    pub copy: &'a Path,
    pub before: &'a Before,
    /// The pose editor's run folder, the cell and the picked candidate.
    pub run: &'a Path,
    pub cell: &'a str,
    pub sha: &'a str,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    crate::gate::git(dir, args)
}

/// The approval cards of `game` still waiting (open, holding a yes or
/// running), oldest first, with their patches.
fn waiting(home: &Path, game: &str) -> Vec<(String, PathBuf)> {
    let ours = approvals_dir(home);
    crate::serve::runner::pending_cards(home, game, gp_mcp::asks::now_ms())
        .into_iter()
        .filter_map(|a| {
            let argv = a["argv"].as_array()?;
            let i = argv.iter().position(|v| v == "--patch")?;
            let p = PathBuf::from(argv.get(i + 1)?.as_str()?);
            p.starts_with(&ours)
                .then(|| (a["id"].as_str().unwrap_or_default().to_owned(), p))
        })
        .collect()
}

fn approvals_dir(home: &Path) -> PathBuf {
    home.join("work").join("theme-approvals")
}

/// The pose record's files, each as (its path below the run folder, its
/// path below the repo's `pose-run`). The picked picture goes to
/// `kept/SHA.png`, where the repo keeps every approved pose's picture
/// (row last-call-pose-cards-keep-picked-picture), from the run's `kept/`
/// when the run kept it there, else from the pose's candidates.
fn record_files(run: &Path, cell: &str, sha: &str) -> Vec<(String, String)> {
    let c = gp_mcp::pose::safe(cell);
    let s = gp_mcp::pose::safe(sha);
    let kept = format!("kept/{s}.png");
    let picked = [kept.clone(), format!("poses/{c}/{s}.png")]
        .into_iter()
        .find(|f| run.join(f).is_file())
        .map(|f| (f, kept));
    [
        format!("poses/{c}.toml"),
        format!("poses/{c}.candidates.jsonl"),
        format!("poses/{c}.refs.json"),
        format!("poses/{c}/frame.json"),
    ]
    .into_iter()
    .filter(|f| run.join(f).is_file())
    .map(|f| (f.clone(), f))
    .chain(picked)
    .collect()
}

/// Raises the approval's model gate card: `{ask, patch, files, after}`,
/// or null when the approval changed nothing the repo doesn't have.
pub(crate) fn raise(a: &Approval) -> Result<Value> {
    let root = PathBuf::from(git(a.game_dir, &["rev-parse", "--show-toplevel"])?);
    let game_dir = a
        .game_dir
        .canonicalize()
        .unwrap_or(a.game_dir.to_path_buf());
    let rel = game_dir
        .strip_prefix(root.canonicalize().unwrap_or(root.clone()))
        .context("the game's folder isn't in its git checkout")?
        .to_string_lossy()
        .replace('\\', "/");
    if a.copy
        .canonicalize()
        .is_ok_and(|c| c.starts_with(root.canonicalize().unwrap_or(root.clone())))
    {
        bail!("the approval was fitted into a games checkout itself, not a copy");
    }
    let theme_rel = format!("{rel}/themes/{}", a.theme);
    let src_rel = format!("{rel}/themes/{}-src/pose-run", a.theme);
    if !root.join(&theme_rel).join("theme").is_dir() {
        bail!("{theme_rel} isn't in the games repo, so the approval stays in your copy only");
    }

    let dir = approvals_dir(a.home).join(a.game).join(a.theme);
    fs::create_dir_all(&dir)?;
    let made = gp_mcp::asks::now_ms();
    let name = format!("{}-{made}", gp_mcp::pose::safe(a.cell));
    let wt = dir.join(format!(".tree-{name}"));
    let w = wt.to_string_lossy().into_owned();
    let out = (|| -> Result<Value> {
        git(&root, &["worktree", "add", "--detach", &w, "HEAD"])?;
        // The approval cards still waiting go on first: this one stands on
        // them, as the art.txt lines they add do.
        let mut after = Vec::new();
        for (id, p) in waiting(a.home, a.game) {
            let ps = p.to_string_lossy().into_owned();
            if git(&wt, &["apply", "--index", "--binary", &ps]).is_ok() {
                after.push(id);
            }
        }
        let base = git(&wt, &["write-tree"])?;
        let changed = bring(a, &wt.join(&theme_rel), &wt.join(&src_rel))?;
        git(&wt, &["add", "-A", "--", &theme_rel, &src_rel])?;
        let top = git(&wt, &["write-tree"])?;
        let diff = git(
            &wt,
            &["diff", "--binary", &base, &top, "--", &theme_rel, &src_rel],
        )?;
        if diff.trim().is_empty() {
            return Ok(Value::Null);
        }
        let patch = dir.join(format!("{name}.patch"));
        fs::write(&patch, format!("{diff}\n"))?;
        let ask = card(a, &patch, &after, changed.len())?;
        Ok(json!({"ask": ask, "patch": patch, "files": changed, "after": after}))
    })();
    let _ = git(&root, &["worktree", "remove", "--force", &w]);
    let _ = fs::remove_dir_all(&wt);
    let _ = git(&root, &["worktree", "prune"]);
    out
}

/// Writes the approval into the worktree's theme folder `theme` and pose
/// run `src`; the paths it wrote or took away, below the theme folder.
fn bring(a: &Approval, theme: &Path, src: &Path) -> Result<Vec<String>> {
    let from = a.copy.join("theme");
    let mut changed = Vec::new();
    let now: BTreeMap<String, Vec<u8>> = files(&from)
        .into_iter()
        .filter_map(|f| Some((f.clone(), fs::read(from.join(&f)).ok()?)))
        .collect();
    for (f, bytes) in &now {
        if a.before.shas.get(f) == Some(&sha_hex(bytes)) {
            continue;
        }
        let to = theme.join("theme").join(f);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d)?;
        }
        if BY_LINE.contains(&f.as_str()) {
            let repo = fs::read_to_string(&to).unwrap_or_default();
            let was = a.before.texts.get(f).map_or("", String::as_str);
            fs::write(
                &to,
                merge_lines(&repo, was, &String::from_utf8_lossy(bytes)),
            )?;
        } else {
            fs::write(&to, bytes)?;
        }
        changed.push(format!("theme/{f}"));
    }
    for f in a.before.shas.keys().filter(|f| !now.contains_key(*f)) {
        let to = theme.join("theme").join(f);
        if !BY_LINE.contains(&f.as_str()) && to.is_file() {
            fs::remove_file(&to)?;
            changed.push(format!("theme/{f}"));
        }
    }
    for (from, to) in record_files(a.run, a.cell, a.sha) {
        let to = src.join(&to);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d)?;
        }
        fs::copy(a.run.join(&from), &to)?;
    }
    Ok(changed)
}

/// The model gate card for `patch`: its id.
fn card(a: &Approval, patch: &Path, after: &[String], n: usize) -> Result<String> {
    let message = format!(
        "{}: pose {} approved in the pose editor comes into themes/{}. The pose editor fitted candidate {} into the page's copy ({} file{} of theme/ written or taken away there: the pictures whole, art.txt and made-from.txt by the lines the fit changed), and the pose's record (its words, candidates, refs, frame and the picked picture) goes into themes/{}-src/pose-run. Expect: {} in play draws the approved picture for that pose, as the page's copy does. Checked: made by the pose editor's APPROVE on the games tip, with the approval cards before it applied first",
        a.game,
        a.cell,
        a.theme,
        &a.sha[..a.sha.len().min(12)],
        n,
        if n == 1 { "" } else { "s" },
        a.theme,
        a.theme,
    );
    let see = format!(
        "The {} theme in the game's own repository gets the picture you approved for pose {}, the same as your copy on this page already shows.",
        a.theme, a.cell
    );
    let p = patch.to_string_lossy().into_owned();
    let mut argv = vec![
        "--patch".to_owned(),
        p.clone(),
        "--message".to_owned(),
        message.clone(),
    ];
    for id in after {
        argv.extend(["--after".to_owned(), id.clone()]);
    }
    argv.extend(["--see".to_owned(), see.clone(), a.game.to_owned()]);
    let values = vec![
        ("game".to_owned(), a.game.to_owned()),
        ("patch".to_owned(), p),
        ("message".to_owned(), message),
        ("see".to_owned(), see),
    ];
    let made = gp_mcp::asks::make(
        a.home,
        &gp_mcp::asks::New {
            command: "model gate",
            argv: &argv,
            values: &values,
            about: "",
            needs: gp_mcp::policy::Ask::Publish,
            cost: None,
            plan: None,
            held: None,
            step: None,
        },
    )
    .map_err(anyhow::Error::msg)?;
    Ok(made["id"].as_str().unwrap_or_default().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn sh(dir: &Path, args: &[&str]) {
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
    }

    /// The repo's pic line for a picture fit drew becomes the copy's, a
    /// line fit took out goes, one it added comes at the end, and the
    /// repo's own lines stay.
    #[test]
    fn the_lines_fit_changed_go_into_the_repos_file() {
        let repo = "gp-art 1\npic hat art/hat.png 8 8 0 0\nroom sign\npic cook art/old-cook.png 16 16 0 0\n";
        let before = "gp-art 1\npic hat art/hat.png 8 8 0 0\npic cook art/older.png 16 16 0 0\n#+ recolor cook 1=-\n";
        let after = "gp-art 1\npic hat art/hat.png 8 8 0 0\npic cook art/cook.png 16 16 0 0\npic cook@1 art/cook-bank1.png 16 16 0 0\n";
        assert_eq!(
            merge_lines(repo, before, after),
            "gp-art 1\npic hat art/hat.png 8 8 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\npic cook@1 art/cook-bank1.png 16 16 0 0\n"
        );
    }

    /// The measure of row approve-writes-into-the-repo-theme: on a made-up
    /// home and games checkout, an approval in the page's copy raises a
    /// model gate card whose patch, applied to the games tip, gives
    /// GAME/themes/NAME the approved sprite (same sha256), its pic and
    /// made-from lines with the repo's own kept, and the pose record under
    /// NAME-src/pose-run with no picture of the original's; a second
    /// approval's card stands on the first.
    #[test]
    fn an_approval_raises_a_gate_card_that_brings_it_into_the_repo_theme() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let gdir = games.join("rooftop");
        let repo_theme = gdir.join("themes/neon/theme");
        fs::create_dir_all(repo_theme.join("art")).unwrap();
        fs::write(gdir.join("model.toml"), "").unwrap();
        fs::write(
            repo_theme.join("art.txt"),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/old.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(repo_theme.join("made-from.txt"), "made-with seedream5.5\n").unwrap();
        fs::write(repo_theme.join("art/old.png"), b"old").unwrap();
        sh(&games, &["init", "-q"]);
        sh(&games, &["add", "-A"]);
        sh(&games, &["commit", "-q", "-m", "tip"]);

        // The page's copy, older than the repo in places (no room line).
        let copy = home.join("work/themes/neon");
        fs::create_dir_all(copy.join("theme/art")).unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/old.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(copy.join("theme/made-from.txt"), "made-with seedream5.5\n").unwrap();
        let before = Before::of(&copy);

        // The pose run, with its record and the picked candidate.
        let run = gp_mcp::pose::run_dir(&home, "rooftop", "neon");
        let pick = d.path().join("pick.png");
        fs::write(&pick, b"the cook, redrawn").unwrap();
        let made = gp_mcp::pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "draw the cook",
            refs: vec!["orig".into()],
        };
        let c = gp_mcp::pose::add_candidate(&run, "R01", &pick, &made).unwrap();
        fs::write(gp_mcp::pose::original_path(&run, "R01"), b"the original").unwrap();
        fs::write(gp_mcp::pose::frame_path(&run, "R01"), "{}").unwrap();
        gp_mcp::pose::approve(&run, "R01", Some(&c.sha256)).unwrap();

        // What fit --large wrote into the copy.
        let sprite = b"\x89PNG\r\n\x1a\n\0\0\0fitted cook pixels\0\xff".to_vec();
        fs::write(copy.join("theme/art/sprite-cook-0f.png"), &sprite).unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n",
        )
        .unwrap();
        fs::write(
            copy.join("theme/made-from.txt"),
            "made-with seedream5.5\ncell sheet-01 R01 sprite-cook-0f\n",
        )
        .unwrap();

        let a = Approval {
            home: &home,
            game: "rooftop",
            game_dir: &gdir,
            theme: "neon",
            copy: &copy,
            before: &before,
            run: &run,
            cell: "R01",
            sha: &c.sha256,
        };
        let v = raise(&a).unwrap();
        let ask = v["ask"].as_str().unwrap();
        let card = gp_mcp::asks::read(&home, ask).unwrap();
        assert_eq!(card["command"], "model gate");
        assert_eq!(card["game"], "rooftop");
        assert_eq!(card["state"], "open");
        let patch = crate::serve::runner::card_patch(&home, "rooftop", &card).unwrap();
        let text = String::from_utf8_lossy(&patch);
        assert!(!text.contains("original.png"), "{text}");
        assert!(text.contains("rooftop/themes/neon-src/pose-run/poses/R01.toml"));

        // Applied to the tip in a worktree of its own.
        let wt = d.path().join("check");
        sh(
            &games,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                "HEAD",
            ],
        );
        let pf = d.path().join("card.patch");
        fs::write(&pf, &patch).unwrap();
        sh(&wt, &["apply", "--binary", &pf.to_string_lossy()]);
        let theme = wt.join("rooftop/themes/neon/theme");
        assert_eq!(
            sha_hex(&fs::read(theme.join("art/sprite-cook-0f.png")).unwrap()),
            sha_hex(&sprite)
        );
        assert_eq!(
            fs::read_to_string(theme.join("art.txt")).unwrap(),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\n"
        );
        assert_eq!(
            fs::read_to_string(theme.join("made-from.txt")).unwrap(),
            "made-with seedream5.5\ncell sheet-01 R01 sprite-cook-0f\n"
        );
        let src = wt.join("rooftop/themes/neon-src/pose-run");
        let rec: toml::Table =
            toml::from_str(&fs::read_to_string(src.join("poses/R01.toml")).unwrap()).unwrap();
        assert_eq!(rec["approved"].as_bool(), Some(true));
        // Row last-call-pose-cards-keep-picked-picture: the picked picture
        // is kept where the repo keeps every approved pose's, kept/SHA.png,
        // and not a second time among the pose's candidates.
        assert_eq!(
            fs::read(src.join(format!("kept/{}.png", c.sha256))).unwrap(),
            b"the cook, redrawn"
        );
        assert!(!src.join(format!("poses/R01/{}.png", c.sha256)).exists());
        assert!(src.join("poses/R01.candidates.jsonl").is_file());
        assert!(!src.join("poses/R01/original.png").exists());

        // A second approval while the first card waits stands on it.
        let before = Before::of(&copy);
        fs::write(copy.join("theme/art/sprite-cook-10.png"), b"another").unwrap();
        fs::write(
            copy.join("theme/art.txt"),
            "gp-art 1\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\npic sprite-cook-10 art/sprite-cook-10.png 16 16 0 0\n",
        )
        .unwrap();
        let v2 = raise(&Approval {
            before: &before,
            ..a
        })
        .unwrap();
        assert_eq!(v2["after"], json!([ask]));
        let second = gp_mcp::asks::read(&home, v2["ask"].as_str().unwrap()).unwrap();
        let p2 = crate::serve::runner::card_patch(&home, "rooftop", &second).unwrap();
        let p2f = d.path().join("second.patch");
        fs::write(&p2f, &p2).unwrap();
        sh(&wt, &["apply", "--binary", &p2f.to_string_lossy()]);
        assert_eq!(
            fs::read_to_string(theme.join("art.txt")).unwrap(),
            "gp-art 1\nroom sign\npic sprite-cook-0f art/sprite-cook-0f.png 16 16 0 0\npic sprite-cook-10 art/sprite-cook-10.png 16 16 0 0\n"
        );
    }
}
