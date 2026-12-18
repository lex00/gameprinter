//! `gp theme look stage`: a theme folder put where gp serve's page finds
//! it, so the page's theme menu offers it beside the game's own (row
//! theme-copy-on-the-page). The page lists a game's themes as
//! `crate::mechanic::live::themes_of` finds them: a row's look folder, the
//! person's theme copies under `$GP_HOME/work/themes/ID/` whose journey says
//! they are of the game, then the game folder's own `themes/ID/`, the first
//! of an id kept. A stage is one such copy, made from the folder named:
//!
//! - its `theme/` folder copied whole, `look.txt`'s id set to the copy's id;
//! - its `package.toml` with its own name (`NAMESPACE/NAME`, the id its last
//!   part), or with `--as-shipped` the game's shipped theme of the same id
//!   (`GAME/themes/ID/package.toml`, as it is), so the copy stands in for
//!   that theme on the page;
//! - checked by `gp theme look check` before anything on the page changes
//!   (problems stop it unless `--anyway`);
//! - a copy of the person's already at that id set aside, with its journey,
//!   under `$GP_HOME/work/themes/.aside/ID/` until `--off` puts it back.
//!
//! `.staged.json` in the copy marks it as a stage: `--off` takes off only a
//! marked copy. Both print the list the page now shows.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use gp_present::looks::{LOOK_FILE, Look};
use serde_json::{Value, json};

use super::{Folder, Game, files_under, game_of, new_theme_name_ok};
use crate::Outcome;
use crate::journeys::{self, Kind};

/// The marker a staged copy holds.
pub(super) const MARK: &str = ".staged.json";
/// Where a person's copy of a staged id waits for `--off`.
const ASIDE: &str = ".aside";

#[derive(clap::Args)]
pub struct StageArgs {
    /// The theme folder to put on the page (holding package.toml and
    /// theme/, or its theme/ folder). With --off, the id it was put on the
    /// page as, or that folder.
    pub dir: PathBuf,
    /// The game: its folder, or its name in the games checkout.
    #[arg(long)]
    pub game: PathBuf,
    /// Give the copy the package name of the game's shipped theme of the
    /// same id (GAME/themes/ID/package.toml), so it stands in for that
    /// theme on the page. Without it the copy keeps its own package name.
    #[arg(long)]
    pub as_shipped: bool,
    /// Take the staged copy off the page and put back whatever it set
    /// aside.
    #[arg(long)]
    pub off: bool,
    /// Put it on the page even when the check finds problems.
    #[arg(long)]
    pub anyway: bool,
    /// Your ROM of the game, for the check (default: one under
    /// $GP_ROM_DIR the game accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
}

pub(super) fn run(a: &StageArgs, paths: &Paths) -> Result<Outcome> {
    let game = game_of(&a.game)?;
    if a.off {
        return off(paths, &a.dir, &game, a.as_shipped);
    }
    let check = |dir: &Path| super::check(dir, &game.dir, a.rom.as_deref(), paths);
    stage(paths, &a.dir, &game, a.as_shipped, a.anyway, &check)
}

/// The game's name, as a theme copy's journey names it.
fn game_name(game: &Game) -> String {
    game.dir
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn package_name(root: &Path) -> Option<String> {
    let t: toml::Table = fs::read_to_string(root.join("package.toml"))
        .ok()?
        .parse()
        .ok()?;
    t.get("package")?.get("name")?.as_str().map(str::to_owned)
}

fn look_of(theme: &Path) -> Result<Look> {
    let f = theme.join(LOOK_FILE);
    let t = fs::read_to_string(&f).with_context(|| {
        format!(
            "{} has no {LOOK_FILE}: it isn't a theme folder",
            theme.display()
        )
    })?;
    Look::read(&t).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))
}

/// The game's shipped themes, by folder name, with their folders (the kit
/// left out).
fn shipped(game: &Game) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(game.dir.join("themes"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !p.ends_with("kit") && p.join("package.toml").is_file())
        .filter_map(|p| Some((p.file_name()?.to_str()?.to_owned(), p)))
        .collect();
    v.sort();
    v
}

/// What a theme folder is staged as: its id on the page, its package
/// name, and the package.toml text the copy is given.
struct As {
    id: String,
    name: String,
    package: String,
}

fn staged_as(src: &Folder, game: &Game, as_shipped: bool) -> Result<As> {
    let look = look_of(&src.theme)?;
    let own = package_name(&src.root);
    if as_shipped {
        let last = |n: &str| n.rsplit('/').next().unwrap_or(n).to_owned();
        let all = shipped(game);
        let wanted = [Some(look.id.clone()), own.as_deref().map(last)];
        let Some((id, dir)) = all
            .iter()
            .find(|(i, d)| {
                wanted.iter().flatten().any(|w| w == i)
                    || package_name(d)
                        .is_some_and(|n| wanted.iter().flatten().any(|w| *w == last(&n)))
            })
            .cloned()
        else {
            bail!(
                "{} ships no theme {} to stand in for (it ships {}): stage it under its own name, without --as-shipped",
                game.title,
                look.id,
                if all.is_empty() {
                    "none".to_owned()
                } else {
                    all.iter()
                        .map(|(i, _)| i.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
        };
        let package = fs::read_to_string(dir.join("package.toml"))?;
        let name = package_name(&dir)
            .with_context(|| format!("{}/package.toml names no package", dir.display()))?;
        return Ok(As { id, name, package });
    }
    let Some(name) = own else {
        bail!(
            "{} has no package.toml naming its package: give it one (gp theme look new writes one), or stage it --as-shipped",
            src.root.display()
        );
    };
    if !new_theme_name_ok(&name) {
        bail!(
            "`{name}` isn't a theme name the page takes, and a copy named so would leave the menu: name it `{}` in {}/package.toml, or stage it --as-shipped",
            super::fixed_theme_name(&name),
            src.root.display()
        );
    }
    let id = name.rsplit('/').next().unwrap_or(&name).to_owned();
    let package = fs::read_to_string(src.root.join("package.toml"))?;
    Ok(As { id, name, package })
}

/// `package` with its `[package] name` set to `name` and its first line
/// the one `gp theme look new` writes, which names the game.
fn renamed(package: &str, name: &str, game_title: &str) -> Result<String> {
    let t: toml::Table = package.parse().context("reading package.toml")?;
    let title = t
        .get("package")
        .and_then(|p| p.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or(name)
        .to_owned();
    let mut out = format!("# {name}: {title}, a large-art theme for {game_title}.\n");
    let (mut section, mut set) = (String::new(), false);
    for (i, line) in package.lines().enumerate() {
        let tr = line.trim();
        if i == 0 && tr.starts_with('#') {
            continue;
        }
        if tr.starts_with('[') {
            section = tr.to_owned();
        }
        let key = tr.split('=').next().map(str::trim);
        if section == "[package]" && key == Some("name") && tr.contains('=') {
            out.push_str(&format!("name = \"{name}\"\n"));
            set = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !set {
        bail!("package.toml has no [package] name to set");
    }
    Ok(out)
}

/// `look.txt` with its id set to `id`.
fn reid(text: &str, id: &str) -> String {
    text.lines()
        .map(|l| {
            if l.trim().starts_with("id ") || l.trim() == "id" {
                format!("id {id}")
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// The commit `dir`'s git repo is at, when it is in one.
pub(super) fn head_of(dir: &Path) -> Option<String> {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"])
        .output()
        .ok()?;
    let c = String::from_utf8_lossy(&o.stdout).trim().to_owned();
    (o.status.success() && !c.is_empty()).then_some(c)
}

pub(super) fn copy_tree(from: &Path, to: &Path) -> Result<usize> {
    let files = files_under(from);
    for f in &files {
        let p = to.join(f);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        fs::copy(from.join(f), &p)
            .with_context(|| format!("copying {}", from.join(f).display()))?;
    }
    Ok(files.len())
}

/// The rules and the look's file, put in place after every picture they
/// may name.
const PUT_LAST: [&str; 2] = ["art.txt", LOOK_FILE];

/// Puts the new copy `from` in the place of the staged copy `to`, which an
/// open page may be reading, with no moment where a file of either is
/// missing or half written: each file of `from` whose bytes differ is
/// renamed over its place in `to` (a rename on one disk replaces a file in
/// one step), the rules and look.txt last; then each file `to` has and
/// `from` hasn't is removed, and `from` goes. Before, the stage removed
/// `to` whole and moved `from` there, and a restage after each landing
/// wrote its carried files after that, so a tab that asked for a room's
/// piece in between was answered 404 and painted the room without it
/// (GitHub issue 232).
pub(super) fn put_in_place(from: &Path, to: &Path) -> Result<()> {
    let files = files_under(from);
    let last = |f: &String| PUT_LAST.iter().any(|l| f.rsplit('/').next() == Some(*l));
    for f in files
        .iter()
        .filter(|f| !last(f))
        .chain(files.iter().filter(|f| last(f)))
    {
        let (a, b) = (from.join(f), to.join(f));
        let same = fs::metadata(&a)
            .ok()
            .zip(fs::metadata(&b).ok())
            .is_some_and(|(x, y)| x.len() == y.len())
            && fs::read(&a).ok() == fs::read(&b).ok();
        if same {
            continue;
        }
        if let Some(d) = b.parent() {
            fs::create_dir_all(d)?;
        }
        fs::rename(&a, &b).with_context(|| format!("moving {} to {}", a.display(), b.display()))?;
    }
    let kept: BTreeSet<&String> = files.iter().collect();
    for f in files_under(to) {
        // files_under leaves out dot files: the stage's mark stays.
        if !kept.contains(&f) {
            fs::remove_file(to.join(&f))
                .with_context(|| format!("removing {}", to.join(&f).display()))?;
        }
    }
    fs::remove_dir_all(from).with_context(|| format!("removing {}", from.display()))
}

fn move_dir(from: &Path, to: &Path) -> Result<()> {
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    fs::rename(from, to).with_context(|| format!("moving {} to {}", from.display(), to.display()))
}

/// The list the page's theme menu shows for the game now, with the id
/// staged marked, and a line when another folder of that id wins over it.
fn listed(paths: &Paths, game: &Game, staged: Option<&Path>, id: &str) -> (Vec<Value>, String) {
    let found = crate::mechanic::live::themes_of(paths, &game_name(game), Some(&game.dir));
    let mut text = format!("The page's theme menu for {} now:\n", game.title);
    if found.is_empty() {
        text.push_str("  (no themes: the game's own pictures only)\n");
    }
    let mut v = Vec::new();
    for (i, dir) in &found {
        let this = staged.is_some_and(|s| dir.starts_with(s));
        text.push_str(&format!(
            "  {i:<20} {}{}\n",
            dir.display(),
            if this { "  (staged)" } else { "" }
        ));
        v.push(json!({"id": i, "dir": dir, "staged": this}));
    }
    if let Some(s) = staged
        && let Some((_, d)) = found.iter().find(|(i, _)| i == id)
        && !d.starts_with(s)
    {
        text.push_str(&format!(
            "  {id} is drawn from {} on the page, which wins over the staged copy (a row names that folder for its look)\n",
            d.display()
        ));
    }
    (v, text)
}

/// Stages `dir` for the game; `check` is `gp theme look check` on the
/// copy before it goes on the page.
pub(super) fn stage(
    paths: &Paths,
    dir: &Path,
    game: &Game,
    as_shipped: bool,
    anyway: bool,
    check: &dyn Fn(&Path) -> Result<Outcome>,
) -> Result<Outcome> {
    stage_then(paths, dir, game, as_shipped, anyway, check, &mut |_| Ok(()))
}

/// [`stage`], with `fill` run on the new copy (the folder holding its
/// `theme/`) after the check and before it goes on the page: a restage
/// carries the old copy's own work and its waiting approvals into it
/// there, so the page never reads the repo's theme without them.
pub(super) fn stage_then(
    paths: &Paths,
    dir: &Path,
    game: &Game,
    as_shipped: bool,
    anyway: bool,
    check: &dyn Fn(&Path) -> Result<Outcome>,
    fill: &mut dyn FnMut(&Path) -> Result<()>,
) -> Result<Outcome> {
    let src = Folder::of(dir);
    let to_be = staged_as(&src, game, as_shipped)?;
    let id = to_be.id.clone();
    if !journeys::is_name(&id)
        || !crate::mechanic::session::name_ok(&id)
        || !gp_present::looks::valid_id(&id)
    {
        bail!("`{id}` isn't an id the page's theme menu takes");
    }
    let root = journeys::themes_root(&paths.home);
    let target = root.join(&id);
    let aside = root.join(ASIDE).join(&id);
    let marked = target.join(MARK).is_file();
    if target.exists() && !marked && aside.exists() {
        bail!(
            "{} is yours and {} holds an earlier copy set aside: move one of them before staging {id} again",
            target.display(),
            aside.display()
        );
    }

    // The copy, made beside the page's folders and checked there.
    let tmp = root.join(format!(".staging-{id}"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(tmp.join("theme"))?;
    let files = copy_tree(&src.theme, &tmp.join("theme"))?;
    crate::theme_build::put_side_files(&src.theme, &tmp.join("theme"))?;
    let look_txt = fs::read_to_string(src.theme.join(LOOK_FILE))?;
    fs::write(tmp.join("theme").join(LOOK_FILE), reid(&look_txt, &id))?;
    fs::write(
        tmp.join("package.toml"),
        renamed(&to_be.package, &to_be.name, &game.title)?,
    )?;
    let checked = match check(&tmp) {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e.context("checking the copy before it goes on the page"));
        }
    };
    let count = |lvl: &str| {
        checked.json["findings"]
            .as_array()
            .map_or(0, |f| f.iter().filter(|x| x["level"] == json!(lvl)).count())
    };
    let (problems, warnings) = (count("problem"), count("warning"));
    if checked.exit != 0 && !anyway {
        let _ = fs::remove_dir_all(&tmp);
        let (list, now) = listed(paths, game, None, &id);
        return Ok(Outcome {
            json: json!({"ok": false, "id": id, "package": to_be.name, "stopped": "the check found problems",
                "check": checked.json, "themes": list}),
            text: format!(
                "{}\nNot put on the page: the check found {problems} problem{} (fix them, or stage it --anyway). Nothing on the page changed.\n{now}",
                checked.text.trim_end(),
                if problems == 1 { "" } else { "s" }
            ),
            exit: 1,
        });
    }

    if let Err(e) = fill(&tmp) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }

    // What was at the id: a stage gives way, a copy of the person's is set
    // aside with its journey.
    let record = journeys::record_dir(&paths.home, Kind::Theme, &id);
    if marked {
        // A stage's journey is the stage's own. Its copy, which an open
        // page reads, is changed in place, file by file (put_in_place).
        if record.exists() {
            fs::remove_dir_all(&record)?;
        }
    } else {
        if target.exists() {
            move_dir(&target, &aside.join("copy"))?;
        }
        if record.exists() {
            move_dir(&record, &aside.join("journey"))?;
        }
    }
    let set_aside = aside.exists();
    if marked {
        put_in_place(&tmp, &target)?;
    } else {
        move_dir(&tmp, &target)?;
    }
    let now = journeys::now_ms();
    // The commit the folder's repo was at, so a restage can tell the copy's
    // own changes from the repo's (restage.rs, carry_own).
    // The folder whole, not as the command named it from where it ran: gp
    // serve reads the mark from a folder of its own (restage.rs, behind).
    let from = std::path::absolute(&src.root).unwrap_or_else(|_| src.root.clone());
    let mut mark = json!({"from": from, "game": game_name(game), "package": to_be.name,
        "as_shipped": as_shipped, "set_aside": set_aside, "at_ms": now});
    if let Some(c) = head_of(&src.root) {
        mark["commit"] = json!(c);
    }
    fs::write(target.join(MARK), serde_json::to_vec_pretty(&mark)?)?;
    let title = look_of(&target.join("theme")).map_or_else(|_| id.clone(), |l| l.title);
    journeys::write(
        &paths.home,
        Kind::Theme,
        &id,
        "journey.json",
        &json!({"journey": "theme", "name": id, "from": game_name(game), "from_kind": "game",
            "title": title, "made_ms": now, "steps_done": [], "staged_from": src.root}),
    )?;
    journeys::note_check(&paths.home, &target, &checked.json);

    let (list, menu) = listed(paths, game, Some(&target), &id);
    let mut text = format!(
        "Put {title} on the page for {} as {id} (package {}{}): {} files copied from {} into {}.\n",
        game.title,
        to_be.name,
        if as_shipped {
            ", the shipped theme's"
        } else {
            ""
        },
        files,
        src.theme.display(),
        target.display()
    );
    text.push_str(&format!(
        "The check: {problems} problem{}, {warnings} warning{}{}.\n",
        if problems == 1 { "" } else { "s" },
        if warnings == 1 { "" } else { "s" },
        if checked.exit != 0 {
            " (put on anyway)"
        } else {
            ""
        }
    ));
    if set_aside {
        text.push_str(&format!(
            "Your copy that was at {id} waits in {} till --off puts it back.\n",
            aside.display()
        ));
    }
    text.push_str(&menu);
    text.push_str(&format!(
        "Take it off: gp theme look stage {id} --game {} --off\n",
        game_name(game)
    ));
    Ok(Outcome::ok(
        json!({"ok": true, "id": id, "package": to_be.name, "as_shipped": as_shipped, "dir": target,
            "files": files, "set_aside": set_aside, "check": {"problems": problems, "warnings": warnings},
            "themes": list}),
        text,
    ))
}

/// Takes the staged copy of `arg` (an id, or the folder staged) off the
/// page and puts back what it set aside.
pub(super) fn off(paths: &Paths, arg: &Path, game: &Game, as_shipped: bool) -> Result<Outcome> {
    let root = journeys::themes_root(&paths.home);
    let id = match arg.to_str() {
        Some(s) if journeys::is_name(s) && root.join(s).join(MARK).is_file() => s.to_owned(),
        _ if arg.is_dir() => staged_as(&Folder::of(arg), game, as_shipped)?.id,
        _ => arg.to_string_lossy().into_owned(),
    };
    let target = root.join(&id);
    if !target.join(MARK).is_file() {
        bail!(
            "{} isn't a copy gp theme look stage put on the page, so nothing was taken off",
            target.display()
        );
    }
    fs::remove_dir_all(&target)?;
    let record = journeys::record_dir(&paths.home, Kind::Theme, &id);
    if record.exists() {
        fs::remove_dir_all(&record)?;
    }
    let aside = root.join(ASIDE).join(&id);
    let back = aside.join("copy").exists();
    if back {
        move_dir(&aside.join("copy"), &target)?;
    }
    if aside.join("journey").exists() {
        move_dir(&aside.join("journey"), &record)?;
    }
    if aside.exists() {
        fs::remove_dir_all(&aside)?;
    }
    let (list, menu) = listed(paths, game, None, &id);
    let text = format!(
        "Took {id} off the page for {}{}.\n{menu}",
        game.title,
        if back {
            format!("; your copy that was there is back in {}", target.display())
        } else {
            String::new()
        }
    );
    Ok(Outcome::ok(
        json!({"ok": true, "id": id, "off": true, "put_back": back, "themes": list}),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 232: a stage's copy is changed in place, each changed
    /// file renamed over its place, so a file both copies have is there
    /// all the while (an unchanged one is not even written), a file only
    /// the old copy has goes, the stage's mark stays and the new folder
    /// is gone.
    #[test]
    fn a_staged_copy_is_changed_in_place_file_by_file() {
        use std::os::unix::fs::MetadataExt as _;
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("new"), d.path().join("old"));
        for (dir, files) in [
            (
                &from,
                &[
                    ("theme/art.txt", "new rules"),
                    ("theme/pieces/a.png", "same"),
                    ("theme/art/b.png", "b2"),
                ][..],
            ),
            (
                &to,
                &[
                    ("theme/art.txt", "old rules"),
                    ("theme/pieces/a.png", "same"),
                    ("theme/art/b.png", "b1"),
                    ("theme/art/gone.png", "x"),
                    (MARK, "{}"),
                ][..],
            ),
        ] {
            for (f, t) in files {
                let p = dir.join(f);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, t).unwrap();
            }
        }
        let ino = |p: &Path| fs::metadata(p).unwrap().ino();
        let same = ino(&to.join("theme/pieces/a.png"));
        put_in_place(&from, &to).unwrap();
        assert!(!from.exists());
        assert!(to.join(MARK).is_file());
        assert_eq!(
            files_under(&to),
            ["theme/art.txt", "theme/art/b.png", "theme/pieces/a.png"]
        );
        assert_eq!(
            fs::read_to_string(to.join("theme/art.txt")).unwrap(),
            "new rules"
        );
        assert_eq!(
            fs::read_to_string(to.join("theme/art/b.png")).unwrap(),
            "b2"
        );
        assert_eq!(ino(&to.join("theme/pieces/a.png")), same);
    }

    fn look(dir: &Path, id: &str) {
        fs::create_dir_all(dir.join("theme/art")).unwrap();
        fs::write(
            dir.join("theme/look.txt"),
            format!("gp-look 1\nid {id}\ntitle Neon\nart art.txt\n"),
        )
        .unwrap();
        fs::write(dir.join("theme/art.txt"), "gp-art 1\n").unwrap();
    }

    fn package(dir: &Path, name: &str) {
        fs::write(
            dir.join("package.toml"),
            format!("# {name}: Neon, a large-art theme for Somewhere Else.\n[package]\nname = \"{name}\"\nversion = \"0.3.1\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n"),
        )
        .unwrap();
    }

    fn ok(_: &Path) -> Result<Outcome> {
        Ok(Outcome::ok(
            json!({"findings": [{"level": "warning"}]}),
            "fine".into(),
        ))
    }

    fn ids(paths: &Paths, game: &Game) -> Vec<String> {
        let mut v: Vec<String> =
            crate::mechanic::live::themes_of(paths, "rooftop", Some(&game.dir))
                .into_iter()
                .map(|(i, _)| i)
                .collect();
        v.sort();
        v
    }

    /// The fitted copy goes on the page under the shipped theme's package
    /// name, or its own, after its check; a check with problems or a name
    /// the page can't take changes nothing; --off puts back the person's
    /// copy it set aside, with its journey.
    #[test]
    fn a_theme_is_staged_on_the_page_and_taken_off() {
        let d = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(d.path());
        let gdir = d.path().join("games/rooftop");
        fs::create_dir_all(&gdir).unwrap();
        fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
        look(&gdir.join("themes/neon"), "neon");
        package(&gdir.join("themes/neon"), "shop/neon");
        let game = game_of(&gdir).unwrap();

        // The person's own copy at that id, with its journey.
        let mine = journeys::themes_root(d.path()).join("neon");
        look(&mine, "neon");
        journeys::write(
            d.path(),
            Kind::Theme,
            "neon",
            "journey.json",
            &json!({"from": "rooftop", "from_kind": "game", "mine": true}),
        )
        .unwrap();

        // The fitted copy: another package name, a picture.
        let fit = d.path().join("fitted/neon-fit");
        look(&fit, "neon");
        package(&fit, "me/neon-fit");
        fs::write(fit.join("theme/art/hero.png"), b"png").unwrap();

        // A check with problems: nothing changes.
        let bad = |_: &Path| -> Result<Outcome> {
            Ok(Outcome {
                json: json!({"findings": [{"level": "problem"}]}),
                text: "a problem".into(),
                exit: 1,
            })
        };
        let o = stage(&paths, &fit, &game, true, false, &bad).unwrap();
        assert_eq!(o.exit, 1);
        assert!(!mine.join(MARK).exists() && !mine.join("theme/art/hero.png").exists());
        assert!(
            !journeys::themes_root(d.path())
                .join(".staging-neon")
                .exists()
        );

        // As shipped: the shipped package's name, the person's copy aside.
        let o = stage(&paths, &fit, &game, true, false, &ok).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["id"], "neon");
        let pkg = fs::read_to_string(mine.join("package.toml")).unwrap();
        assert!(
            pkg.starts_with("# shop/neon: Neon, a large-art theme for rooftop.\n"),
            "{pkg}"
        );
        assert_eq!(package_name(&mine).as_deref(), Some("shop/neon"));
        assert!(pkg.contains("version = \"0.3.1\""));
        assert!(mine.join("theme/art/hero.png").is_file());
        let found = crate::mechanic::live::themes_of(&paths, "rooftop", Some(&game.dir));
        assert_eq!(
            found.iter().find(|(i, _)| i == "neon").unwrap().1,
            mine.join("theme")
        );
        assert!(o.text.contains("(staged)"), "{}", o.text);
        assert_eq!(
            journeys::read(d.path(), Kind::Theme, "neon", "journey.json")["from"],
            "rooftop"
        );

        // Under its own name, beside it.
        let o = stage(&paths, &fit, &game, false, false, &ok).unwrap();
        assert_eq!(o.json["id"], "neon-fit");
        let own = journeys::themes_root(d.path()).join("neon-fit");
        assert_eq!(package_name(&own).as_deref(), Some("me/neon-fit"));
        assert!(
            fs::read_to_string(own.join("theme/look.txt"))
                .unwrap()
                .contains("\nid neon-fit\n")
        );
        assert_eq!(ids(&paths, &game), ["neon", "neon-fit"]);

        // A name the page can't take is refused before anything is copied.
        package(&fit, "Neon Fit");
        let e = stage(&paths, &fit, &game, false, false, &ok).err().unwrap();
        assert!(e.to_string().contains("isn't a theme name"), "{e}");
        assert_eq!(ids(&paths, &game), ["neon", "neon-fit"]);

        // Off: the own-named one goes; the shipped stand-in gives back the
        // person's copy and its journey.
        off(&paths, Path::new("neon-fit"), &game, false).unwrap();
        assert!(!own.exists());
        let o = off(&paths, Path::new("neon"), &game, false).unwrap();
        assert_eq!(o.json["put_back"], true);
        assert!(!mine.join(MARK).exists() && !mine.join("theme/art/hero.png").exists());
        assert_eq!(
            journeys::read(d.path(), Kind::Theme, "neon", "journey.json")["mine"],
            true
        );
        assert!(
            !journeys::themes_root(d.path())
                .join(ASIDE)
                .join("neon")
                .exists()
        );
        assert_eq!(ids(&paths, &game), ["neon"]);
        // A copy no stage made isn't taken off.
        assert!(off(&paths, Path::new("neon"), &game, false).is_err());
    }
}
