//! A change to a game lands as a commit, and the after-commit play check
//! holds it (GitHub issue 195; docs/loop.md, "The screen check after a
//! commit"). This replaces the model gate.
//!
//! A commit lands a change: on the games checkout's main, made in a tree
//! of its own (a loop worker's worktree, or a detached worktree the runner
//! makes for a change of its own: a corpus import, a look's lock, an old
//! card's patch) and moved onto main by a fast-forward ([`crate::git::land`]).
//! The games repo's own hooks run on the commit. Then `gp clip check GAME
//! --since OLD` measures the screens of the clips the commit can move
//! against the scoreboard, keeps every clip that didn't fall as its new
//! measure in the scoreboard's cache (the score record), holds the game's
//! locked looks (approved.toml), and exits 1 when a clip fell. A fall is
//! said on the row whose change it was; the commit stays (it is the
//! landing), and the board keeps the number the next commit must get back
//! to. A game with no clips (one made here) is held to its own checks
//! instead: `gp validate`, its baselines, its code's tests, and
//! `gp level verify` on the stages the landing changed
//! ([`crate::land_stages`]), and `gp theme look painters` on the themes it
//! did.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

use crate::git::git;
use crate::land_stages::Found;

/// A landing: main moved from `from` to `to`, by `commits` commits.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Landed {
    pub from: String,
    pub to: String,
    pub commits: usize,
}

impl Landed {
    pub(crate) fn words(&self) -> String {
        format!(
            "{} commit(s) landed on main: {}..{}",
            self.commits,
            short(&self.from),
            short(&self.to)
        )
    }
}

fn short(s: &str) -> &str {
    &s[..s.len().min(10)]
}

/// How many times a landing is made again on a tip that moved under it.
const TIP_TRIES: usize = 3;

/// The commit branch `onto` of `repo` is at.
fn tip_of(repo: &Path, onto: &str) -> Result<String> {
    git(repo, &["rev-parse", &format!("refs/heads/{onto}")])
}

/// Removes the worktree `tree` of `repo`, if any.
fn clear(repo: &Path, tree: &Path) {
    let w = tree.to_string_lossy();
    let _ = git(repo, &["worktree", "remove", "--force", &w]);
    let _ = std::fs::remove_dir_all(tree);
    let _ = git(repo, &["worktree", "prune"]);
}

/// Makes a change in a detached worktree `tree` of `repo` at `onto`'s tip
/// with `change`, commits what it changed under `folder` (the game's
/// folder; nothing else of the tree) with `message`, and lands the commit
/// on `onto`. None when the change changed nothing. The tree is removed
/// afterwards, whatever happened.
pub(crate) fn commit_in_tree(
    repo: &Path,
    onto: &str,
    tree: &Path,
    folder: &str,
    message: &str,
    change: impl FnOnce(&Path) -> Result<()>,
) -> Result<Option<Landed>> {
    clear(repo, tree);
    if let Some(d) = tree.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tip = tip_of(repo, onto)?;
    let out = (|| -> Result<Option<Landed>> {
        git(
            repo,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &tree.to_string_lossy(),
                &tip,
            ],
        )?;
        change(tree)?;
        git(tree, &["add", "-A", "--", folder])?;
        let staged = git(tree, &["diff", "--cached", "--name-only", "--", folder])?;
        if staged.is_empty() {
            return Ok(None);
        }
        git(tree, &["commit", "-q", "-m", message])?;
        land_tree(repo, onto, tree, &tip).map(Some)
    })();
    clear(repo, tree);
    out
}

/// Lands the commits the worktree `tree` of `repo` has on top of `base`
/// onto branch `onto`: put on `onto`'s tip first when it moved past
/// `base` (a rebase, given up when it conflicts), then a fast-forward.
fn land_tree(repo: &Path, onto: &str, tree: &Path, base: &str) -> Result<Landed> {
    let commits: usize = git(tree, &["rev-list", "--count", &format!("{base}..HEAD")])?
        .parse()
        .unwrap_or(0);
    let mut last = String::new();
    for _ in 0..TIP_TRIES {
        let tip = tip_of(repo, onto)?;
        if git(tree, &["merge-base", "--is-ancestor", &tip, "HEAD"]).is_err()
            && let Err(e) = git(tree, &["rebase", "-q", &tip])
        {
            let _ = git(tree, &["rebase", "--abort"]);
            bail!(
                "the change doesn't go onto {onto}'s tip {}: {e:#}",
                short(&tip)
            );
        }
        let to = git(tree, &["rev-parse", "HEAD"])?;
        match crate::git::land(repo, onto, &tip, &to) {
            Ok(()) => {
                return Ok(Landed {
                    from: tip,
                    to,
                    commits,
                });
            }
            Err(e) => last = format!("{e:#}"),
        }
        if tip_of(repo, onto)? == tip {
            break;
        }
    }
    bail!("it couldn't land on {onto}: {last}")
}

/// Lands a loop worker's branch: the commits its worktree `wt` (of the
/// games checkout `repo`) has that `onto` doesn't, put on `onto`'s tip.
/// None when it has none.
pub(crate) fn land_branch(repo: &Path, wt: &Path, onto: &str) -> Result<Option<Landed>> {
    let tip = tip_of(repo, onto)?;
    let ahead: usize = git(wt, &["rev-list", "--count", &format!("{tip}..HEAD")])?
        .parse()
        .unwrap_or(0);
    if ahead == 0 {
        return Ok(None);
    }
    // Uncommitted work stays in the tree: only commits land.
    let base = git(wt, &["merge-base", &tip, "HEAD"])?;
    land_tree(repo, onto, wt, &base).map(Some)
}

/// The files the commits of the worktree `wt` change against `onto`'s tip
/// in `repo`, paths from the top of the checkout.
pub(crate) fn branch_files(repo: &Path, wt: &Path, onto: &str) -> Result<Vec<String>> {
    let tip = tip_of(repo, onto)?;
    let base = git(wt, &["merge-base", &tip, "HEAD"])?;
    Ok(git(wt, &["diff", "--name-only", &base, "HEAD"])?
        .lines()
        .map(str::to_owned)
        .filter(|l| !l.is_empty())
        .collect())
}

/// What the after-commit play check said.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Checked {
    /// A clip's screen fell, a locked look moved, a check of the game's own
    /// failed, or a check couldn't run.
    pub fell: bool,
    /// Its words, the last lines.
    pub lines: Vec<String>,
    /// The checks that ran, as the person would type them.
    pub ran: Vec<String>,
    /// What the landing's note says beside them and fails nothing: a stage
    /// `gp level verify` refused or couldn't check, by name.
    pub notes: Vec<String>,
}

/// The checks a landing on the game in `dir` is held to, each gp's words
/// before the folder and after it: the screens of its clips when it has
/// any, else a game made here's own (GitHub issue 371: `gp clip check`
/// exits 2 on a game with no clips, which read as a fall).
fn checks_of(dir: &Path, from: &str) -> Vec<(&'static str, Vec<String>)> {
    if !own_checks_fit(dir) {
        return vec![("clip check", vec!["--since".into(), from.into()])];
    }
    let mut out = vec![("validate", Vec::new())];
    if dir.join("baselines").is_dir() {
        out.push(("interp baselines", Vec::new()));
    }
    if dir.join("ext/Cargo.toml").is_file() {
        out.push(("game test", Vec::new()));
    }
    out
}

/// Whether the game in `dir` has no clips for `gp clip check` to hold (no
/// corpus.toml and no scoreboard.toml), so its own checks are run.
fn own_checks_fit(dir: &Path) -> bool {
    !dir.join("corpus.toml").is_file() && !dir.join("scoreboard.toml").is_file()
}

/// The checks of a game with no clips in the games checkout `games`, as a
/// worker runs them in its tree (`gp validate GAME`); None for a game whose
/// clips `gp clip check` holds.
pub(crate) fn own_checks(games: &Path, game: &str) -> Option<Vec<String>> {
    let dir = games.join(game);
    (dir.is_dir() && own_checks_fit(&dir)).then(|| {
        checks_of(&dir, "")
            .iter()
            .map(|(c, _)| format!("gp {c} {game}"))
            .collect()
    })
}

/// The check after a landing from `from`, with the gp `gp`, in the games
/// checkout `games` (the home `home`): `gp clip check GAME --since FROM`,
/// the screens of the clips the landing can move held to the scoreboard,
/// or for a game with no clips its own checks ([`checks_of`]), the stages
/// the landing changed ([`stage_checks`]) and the themes ([`theme_checks`]).
pub(crate) fn play_check(gp: &Path, home: &Path, games: &Path, game: &str, from: &str) -> Checked {
    let dir: PathBuf = crate::labels::game_folder(games, game).unwrap_or_else(|| games.join(game));
    let mut all = Checked {
        fell: false,
        lines: Vec::new(),
        ran: Vec::new(),
        notes: Vec::new(),
    };
    let run = |check: &str, on: &Path, after: &[String]| {
        Command::new(gp)
            .args(check.split(' '))
            .arg(on)
            .args(after)
            .current_dir(games)
            .env("GP_HOME", home)
            .env("GP_GAMES_DIR", games)
            .env("GP_NO_HINTS", "1")
            .stdin(Stdio::null())
            .output()
            .with_context(|| format!("gp {check} didn't run"))
    };
    for (check, after) in checks_of(&dir, from) {
        let out = run(check, &dir, &after);
        all.ran.push(format!("gp {check}"));
        let (fell, mut lines) = match out {
            Ok(o) => {
                let text = String::from_utf8_lossy(&o.stdout);
                let err = String::from_utf8_lossy(&o.stderr);
                let lines: Vec<String> = text
                    .lines()
                    .chain(err.lines())
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect();
                (!o.status.success(), lines)
            }
            Err(e) => (true, vec![format!("{e:#}")]),
        };
        let keep = lines.len().saturating_sub(8);
        all.lines.extend(lines.drain(keep..));
        if fell {
            // The last line, which its row shows, is the failing check's.
            all.fell = true;
            return all;
        }
    }
    if own_checks_fit(&dir) {
        let run = |check: &str, on: &Path, after: &[String]| run(check, on, after);
        let mut failed = stage_checks(&dir, from, &mut all, run);
        failed.extend(theme_checks(&dir, from, &mut all, run));
        // The last check and the last line, which its row shows, are a
        // failing one's.
        all.fell = !failed.is_empty();
        for (check, line) in failed {
            all.ran.push(check);
            all.lines.push(line);
        }
    }
    all
}

/// A check that failed, as the person would type it, and what it said.
type Failed = (String, String);

/// Each large-art theme of the game in `dir` that the landing from `from`
/// changed, held to `gp theme look painters`: gp's two painters paint it the
/// same (GitHub issue 397). One it can't play is named and fails nothing.
fn theme_checks(
    dir: &Path,
    from: &str,
    all: &mut Checked,
    run: impl Fn(&str, &Path, &[String]) -> Result<std::process::Output>,
) -> Vec<Failed> {
    // A commit that can't be read was said by the stages' check.
    let files = git(
        dir,
        &["diff", "--name-only", "--relative", from, "--", "themes"],
    )
    .unwrap_or_default();
    let themes: BTreeSet<&str> = files
        .lines()
        .filter_map(|f| f.strip_prefix("themes/")?.split_once('/'))
        .map(|(theme, _)| theme)
        .collect();
    let mut failed = Vec::new();
    for theme in themes {
        let at = dir.join("themes").join(theme);
        if gp_look::shown::look_dir(&at).is_none() {
            continue;
        }
        let name = format!("gp theme look painters themes/{theme}");
        let out = run(
            "theme look painters",
            &at,
            &["--game".into(), dir.to_string_lossy().into_owned()],
        );
        let last = |b: &[u8]| {
            let text = String::from_utf8_lossy(b);
            let last = text.lines().map(str::trim).rfind(|l| !l.is_empty());
            last.unwrap_or("it said nothing").to_owned()
        };
        match out {
            Ok(o) if o.status.success() => all.ran.push(name),
            Ok(o) if o.status.code() == Some(1) => {
                failed.push((name, format!("theme {theme}: {}", last(&o.stdout))));
            }
            Ok(o) => {
                let why = last(&o.stderr);
                let why = why.strip_prefix("gp: ").unwrap_or(&why);
                all.notes.push(format!(
                    "theme {theme}: its painters weren't compared: {why}"
                ));
            }
            Err(e) => all.notes.push(format!(
                "theme {theme}: its painters weren't compared: {e:#}"
            )),
        }
    }
    failed
}

/// `gp level verify` on each stage of the game in `dir` that the landing
/// from `from` changed, run by `run`, into `all`. Only a stage found
/// unfinishable has failed; every other is still checked.
fn stage_checks(
    dir: &Path,
    from: &str,
    all: &mut Checked,
    run: impl Fn(&str, &Path, &[String]) -> Result<std::process::Output>,
) -> Vec<Failed> {
    let levels = match crate::land_stages::changed(dir, from) {
        Ok(l) => l,
        Err(e) => {
            all.notes.push(format!(
                "the stages it changed couldn't be read, so gp level verify ran on none: {e:#}"
            ));
            return Vec::new();
        }
    };
    let mut failed = Vec::new();
    for level in levels {
        let name = format!("gp level verify --level {level}");
        let out = run(
            "level verify",
            dir,
            &["--level".into(), level.clone(), "--json".into()],
        );
        let found = match &out {
            Ok(o) => crate::land_stages::found(
                &String::from_utf8_lossy(&o.stdout),
                &String::from_utf8_lossy(&o.stderr),
            ),
            Err(e) => Found::Unchecked(format!("{e:#}")),
        };
        match found {
            Found::Unfinishable(said) => {
                failed.push((name, format!("stage {level}: {said}")));
            }
            Found::Finished(said) => {
                all.ran.push(name);
                all.notes
                    .extend(said.map(|s| format!("stage {level}: {s}")));
            }
            Found::Unchecked(why) => all.notes.push(format!("stage {level}: {why}")),
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("games");
        std::fs::create_dir_all(r.join("hilltop")).unwrap();
        let g = |args: &[&str]| git(&r, args).unwrap();
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.name", "t"]);
        g(&["config", "user.email", "t@example.org"]);
        std::fs::write(r.join("hilltop/model.toml"), "a = 1\n").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "start"]);
        (d, r)
    }

    /// A change made in a tree of its own lands on main as one commit,
    /// the person's checkout following; a change of nothing lands nothing.
    #[test]
    fn a_change_in_a_tree_lands_on_main_as_a_commit() {
        let (d, r) = repo();
        let tree = d.path().join("trees/one");
        let landed = commit_in_tree(&r, "main", &tree, "hilltop", "hilltop: b", |t| {
            std::fs::write(t.join("hilltop/model.toml"), "a = 2\n")?;
            Ok(())
        })
        .unwrap()
        .expect("landed");
        assert_eq!(landed.commits, 1);
        assert_eq!(git(&r, &["rev-parse", "HEAD"]).unwrap(), landed.to);
        assert_eq!(
            std::fs::read_to_string(r.join("hilltop/model.toml")).unwrap(),
            "a = 2\n"
        );
        assert!(!tree.exists());
        let none = commit_in_tree(&r, "main", &tree, "hilltop", "nothing", |_| Ok(())).unwrap();
        assert_eq!(none, None);
    }

    /// A worker's branch lands its commits on main, put on main's tip when
    /// main moved since the branch began; a branch with none lands nothing.
    #[test]
    fn a_workers_branch_lands_on_mains_tip() {
        let (d, r) = repo();
        let wt = d.path().join("wt");
        git(
            &r,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "loop/s1",
                &wt.to_string_lossy(),
                "main",
            ],
        )
        .unwrap();
        assert_eq!(land_branch(&r, &wt, "main").unwrap(), None);
        std::fs::write(wt.join("hilltop/notes.md"), "x\n").unwrap();
        git(&wt, &["add", "-A"]).unwrap();
        git(&wt, &["commit", "-q", "-m", "hilltop: notes"]).unwrap();
        // main moves meanwhile.
        std::fs::write(r.join("hilltop/model.toml"), "a = 3\n").unwrap();
        git(&r, &["commit", "-q", "-am", "hilltop: a"]).unwrap();
        let landed = land_branch(&r, &wt, "main").unwrap().expect("landed");
        assert_eq!(landed.commits, 1);
        assert!(r.join("hilltop/notes.md").is_file());
        assert_eq!(
            std::fs::read_to_string(r.join("hilltop/model.toml")).unwrap(),
            "a = 3\n"
        );
    }

    /// A landing on a game with no clips runs the game's own checks, and
    /// falls only when one of them fails; a game with clips keeps the
    /// screen check (GitHub issue 371).
    #[cfg(unix)]
    #[test]
    fn a_landing_on_a_game_with_no_clips_runs_its_own_checks() {
        use std::os::unix::fs::PermissionsExt;
        let (d, r) = repo();
        let gp = d.path().join("gp");
        let script = |body: &str| {
            std::fs::write(&gp, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&gp, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        // As the real gp does: clip check can't run on such a game.
        script("echo \"$1 $2\"; [ \"$1\" = clip ] && exit 2; exit 0");
        let check = || play_check(&gp, d.path(), &r, "hilltop", "abc");
        let c = check();
        assert_eq!((c.fell, c.ran), (false, vec!["gp validate".to_owned()]));
        std::fs::create_dir_all(r.join("hilltop/baselines")).unwrap();
        std::fs::create_dir_all(r.join("hilltop/ext")).unwrap();
        std::fs::write(r.join("hilltop/ext/Cargo.toml"), "").unwrap();
        let ran = ["gp validate", "gp interp baselines", "gp game test"];
        assert_eq!(check().ran, ran);
        assert_eq!(
            own_checks(&r, "hilltop").unwrap(),
            ran.map(|c| format!("{c} hilltop"))
        );
        script("[ \"$1\" = interp ] && { echo jump differs; exit 1; }; exit 0");
        let c = check();
        assert!(c.fell);
        assert_eq!(c.lines.last().unwrap(), "jump differs");
        // A theme the landing changed is painted by both painters: apart, it
        // fails; one the check can't play is named and fails nothing. A
        // folder that is no large-art theme isn't asked about.
        let from = git(&r, &["rev-parse", "HEAD"]).unwrap();
        for f in ["neon/theme/look.txt", "plain/theme.toml"] {
            let p = r.join("hilltop/themes").join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        git(&r, &["add", "-A"]).unwrap();
        git(&r, &["commit", "-q", "-m", "hilltop: a theme"]).unwrap();
        let check_from = || play_check(&gp, d.path(), &r, "hilltop", &from);
        let painters = "gp theme look painters themes/neon".to_owned();
        script("exit 0");
        let c = check_from();
        assert_eq!((c.fell, c.ran.last()), (false, Some(&painters)));
        assert!(!c.ran.iter().any(|r| r.contains("plain")), "{c:?}");
        script(
            "[ \"$1\" = theme ] && { echo frame 9: 40; echo FAIL: art/hat.png is apart; exit 1; }; exit 0",
        );
        let c = check_from();
        assert_eq!((c.fell, c.ran.last()), (true, Some(&painters)));
        assert_eq!(
            c.lines.last().unwrap(),
            "theme neon: FAIL: art/hat.png is apart"
        );
        script("[ \"$1\" = theme ] && { echo gp: no browser >&2; exit 2; }; exit 0");
        let c = check_from();
        assert!(!c.fell && !c.ran.contains(&painters), "{c:?}");
        assert_eq!(
            c.notes,
            ["theme neon: its painters weren't compared: no browser"]
        );
        std::fs::write(r.join("hilltop/scoreboard.toml"), "").unwrap();
        assert_eq!(check().ran, ["gp clip check"]);
        assert_eq!(own_checks(&r, "hilltop"), None);
    }
}
