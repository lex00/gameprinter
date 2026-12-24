//! `gp clip check`: every clip's screen measured after a commit and held to
//! the scoreboard (docs/loop.md, "The screen check after a commit").
//!
//! Each clip of the game's corpus has a line on the scoreboard (its own,
//! or the default line [`crate::scoreboard::lines`] gives it). The check
//! runs the picture check (`gp picture GAME --run GAME --clip ID`) on the
//! clips a change can move, compares each clip's background and sprites
//! with the line's kept measure, prints what moved, and exits 1 when a
//! clip's screen fell or could not be measured. A clip that measures the
//! same or better is kept on the board as its new measure; a clip that fell
//! is not (unless `--accept`), so the board still holds the number the
//! next commit must get back to.
//!
//! Which clips: with `--since REV`, the game's files changed from REV to
//! the working tree (and files not yet tracked). A change to the game's
//! themes, looks, scoreboard or words moves no clip of the game's own
//! screen; a change to one clip's presses moves that clip; anything else
//! (the model, the mapping, the hooks, the corpus) moves every clip.
//! Without `--since`, every clip is measured. The check needs the person's
//! ROM, so it runs in the games repo (its `just screens` recipe), not in
//! gameprinter's own `just check`.
//!
//! It is the after-commit play check that replaced the model gate (GitHub
//! issue 195, crate::land): when it measures any clip, it also holds the
//! game's locked looks (approved.toml, crate::approved): a locked frame
//! drawn further from the original than when the owner approved it, or
//! not drawn, fails the check as a clip that fell does.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;
use crate::scoreboard::{self, Numbers};

/// Files of a game whose change moves no clip of its own screen: its
/// themes, the looks the owner approved, the scoreboard, the quest log's
/// plan and its words.
const NOT_SCREEN: [&str; 4] = ["themes/", "approved.toml", scoreboard::FILE, "triage.toml"];

/// The clips a change can move.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Which {
    /// Every clip, with the first changed file that moves them all.
    All(String),
    /// These clips: only their own presses changed.
    Some(Vec<String>),
    /// No file of the game's screen changed.
    None,
}

/// Which of `clips` the files `changed` (paths from the games repo's top,
/// `GAME/...` for this game's) can move.
pub(crate) fn which_clips(prefix: &str, changed: &[String], clips: &[String]) -> Which {
    let prefix = if prefix.is_empty() || prefix.ends_with('/') {
        prefix.to_owned()
    } else {
        format!("{prefix}/")
    };
    let mut some: Vec<String> = Vec::new();
    for f in changed {
        let Some(rel) = f.strip_prefix(&prefix) else {
            continue;
        };
        if NOT_SCREEN.iter().any(|n| {
            if n.ends_with('/') {
                rel.starts_with(n)
            } else {
                rel == *n
            }
        }) || rel.ends_with(".md")
        {
            continue;
        }
        let own = rel.strip_prefix("inputs/").and_then(|name| {
            clips
                .iter()
                .find(|c| name == format!("{c}.presses") || name == format!("{c}.start.presses"))
        });
        match own {
            Some(c) => {
                if !some.contains(c) {
                    some.push(c.clone());
                }
            }
            None => return Which::All(f.clone()),
        }
    }
    if some.is_empty() {
        Which::None
    } else {
        Which::Some(some)
    }
}

/// One clip's result.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Checked {
    pub clip: String,
    pub now: Result<Numbers, String>,
    pub was: Option<Numbers>,
}

impl Checked {
    /// Whether its screen fell: background or sprites a smaller share of
    /// their frames than the kept measure, or no measure now where there
    /// was one (a clip never measured before is no fall).
    pub(crate) fn fell(&self) -> bool {
        match (&self.now, &self.was) {
            (Err(_), _) => true,
            (Ok(_), None) => false,
            (Ok(n), Some(w)) => {
                scoreboard::moved(n.background, Some(w.background)) == "down"
                    || scoreboard::moved(n.sprites, Some(w.sprites)) == "down"
            }
        }
    }

    fn words(&self) -> String {
        let layer = |name: &str, now: [u64; 2], was: Option<[u64; 2]>| {
            let mv = scoreboard::moved(now, was);
            match was {
                Some(w) if mv != "same" => {
                    format!(
                        "{name} {} of {} {mv} (was {} of {})",
                        now[0], now[1], w[0], w[1]
                    )
                }
                Some(_) => format!("{name} {} of {} same", now[0], now[1]),
                None => format!("{name} {} of {} (first measure)", now[0], now[1]),
            }
        };
        match &self.now {
            Err(e) => format!("{}: not measured: {e}", self.clip),
            Ok(n) => format!(
                "{}: {}, {}{}",
                self.clip,
                layer("background", n.background, self.was.map(|w| w.background)),
                layer("sprites", n.sprites, self.was.map(|w| w.sprites)),
                if self.fell() { "  FELL" } else { "" }
            ),
        }
    }

    fn json(&self) -> Value {
        let pair = |p: [u64; 2]| json!({"matched": p[0], "total": p[1]});
        json!({
            "clip": self.clip,
            "background": self.now.as_ref().ok().map(|n| pair(n.background)),
            "sprites": self.now.as_ref().ok().map(|n| pair(n.sprites)),
            "was": self.was.map(|w| json!({"background": pair(w.background), "sprites": pair(w.sprites)})),
            "moved": self.now.as_ref().ok().map(|n| json!({
                "background": scoreboard::moved(n.background, self.was.map(|w| w.background)),
                "sprites": scoreboard::moved(n.sprites, self.was.map(|w| w.sprites)),
            })),
            "fell": self.fell(),
            "error": self.now.as_ref().err(),
        })
    }
}

/// Measures `clips` of the game with `measure`, each against its kept
/// measure on the board, and keeps every clip that didn't fall (and with
/// `accept`, every clip measured) as the board's new measure under `key`.
pub(crate) fn check(
    home: &Path,
    game: &str,
    clips: &[String],
    accept: bool,
    key: impl Fn(&str) -> String,
    mut measure: impl FnMut(&str) -> Result<Numbers, String>,
) -> Vec<Checked> {
    let cache = scoreboard::read_cache(home, game);
    let mut out = Vec::new();
    let account = gp_mcp::progress::Progress::start(2 * gp_mcp::progress::FEW_MINUTES);
    for (n, clip) in clips.iter().enumerate() {
        account.at(&format!("{n} of {} clips measured", clips.len()));
        let was = cache.lines.get(clip).and_then(|e| e.now);
        let now = measure(clip);
        let c = Checked {
            clip: clip.clone(),
            now,
            was,
        };
        if let Ok(n) = c.now
            && (accept || !c.fell())
        {
            let _ = scoreboard::record(home, game, clip, &key(clip), Ok(n));
        }
        out.push(c);
    }
    out
}

/// The game's files changed from `rev` to the working tree, and files not
/// yet tracked, as paths from the repo's top; and the game folder's own
/// path from there.
fn changed_since(game_dir: &Path, rev: &str) -> Result<(Vec<String>, String)> {
    let git = |args: &[&str]| -> Result<String> {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(game_dir)
            .args(args)
            .output()
            .context("git")?;
        if !out.status.success() {
            bail!(
                "git {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let prefix = git(&["rev-parse", "--show-prefix"])?.trim().to_owned();
    let mut files: Vec<String> = git(&["diff", "--name-only", rev, "--", "."])?
        .lines()
        .map(str::to_owned)
        .collect();
    files.extend(
        git(&[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "--",
            ".",
        ])?
        .lines()
        .map(str::to_owned),
    );
    Ok((files, prefix))
}

/// `gp clip check GAME [--since REV] [--clips ID...] [--module M] [--accept]`.
pub(crate) fn run(
    paths: &Paths,
    game_dir: &Path,
    since: Option<&str>,
    only: &[String],
    module: Option<&Path>,
    accept: bool,
) -> Result<Outcome> {
    let game_dir = std::fs::canonicalize(game_dir)
        .with_context(|| format!("{}: no such folder", game_dir.display()))?;
    let game = game_dir
        .file_name()
        .and_then(|n| n.to_str())
        .context("the game folder has no name")?
        .to_owned();
    let games: PathBuf = game_dir
        .parent()
        .context("the game folder has no parent")?
        .to_owned();
    let lines = scoreboard::lines(&game_dir)
        .with_context(|| format!("{game} has no corpus.toml and no {}", scoreboard::FILE))?
        .map_err(anyhow::Error::msg)?;
    // A clip's picture line, once each (an own-draws line measures no screen).
    let mut clips: Vec<String> = Vec::new();
    for l in lines.iter().filter(|l| !l.own_draws) {
        if !clips.contains(&l.clip) {
            clips.push(l.clip.clone());
        }
    }
    for c in only {
        if !clips.contains(c) {
            bail!("{game}'s corpus has no clip {c}");
        }
    }
    if !only.is_empty() {
        clips.retain(|c| only.contains(c));
    }
    let mut why = "every clip (no --since)".to_owned();
    if let Some(rev) = since {
        let (changed, prefix) = changed_since(&game_dir, rev)?;
        match which_clips(&prefix, &changed, &clips) {
            Which::All(f) => why = format!("every clip: {f} changed since {rev}"),
            Which::Some(s) => {
                why = format!("the clips whose presses changed since {rev}");
                clips.retain(|c| s.contains(c));
            }
            Which::None => {
                why = format!("no file of {game}'s screen changed since {rev}");
                clips.clear();
            }
        }
    }
    let gp = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gp"));
    let keys = scoreboard::KeyBase::of(&game_dir);
    let checked = check(
        &paths.home,
        &game,
        &clips,
        accept,
        |c| keys.key(&game_dir, c, &gp),
        |c| scoreboard::measure(&gp, &games, &game, c, module),
    );
    // The locked looks, when the change can move any clip.
    let looks = if clips.is_empty() {
        Vec::new()
    } else {
        match crate::approved::read(&game_dir) {
            Ok(looks) if looks.is_empty() => Vec::new(),
            Ok(looks) => crate::approved::check(paths, &game_dir, module, None, &game, &looks),
            Err(e) => vec![format!("{}: {e}", crate::approved::FILE)],
        }
    };
    let mut o = outcome(&game, &why, &checked);
    with_looks(&mut o, &looks);
    Ok(o)
}

/// The check's outcome with the locked looks that moved (`moved`, in
/// words): each a line, and the exit 1 when there is one.
pub(crate) fn with_looks(o: &mut Outcome, moved: &[String]) {
    o.json["looks_moved"] = json!(moved);
    if moved.is_empty() {
        return;
    }
    o.text.push('\n');
    o.text.push_str(&moved.join("\n"));
    o.text
        .push_str(&format!("\n{} locked look(s) moved", moved.len()));
    o.exit = 1;
}

/// The check's output: a line for each clip, then how many fell; exit 1
/// when any did.
pub(crate) fn outcome(game: &str, why: &str, checked: &[Checked]) -> Outcome {
    let fell: Vec<&str> = checked
        .iter()
        .filter(|c| c.fell())
        .map(|c| c.clip.as_str())
        .collect();
    let mut text = vec![format!("{game}: screens of {why}: {} clips", checked.len())];
    text.extend(checked.iter().map(Checked::words));
    text.push(if fell.is_empty() {
        format!("{game}: no clip's screen fell")
    } else {
        format!(
            "{game}: {} clip(s) fell or weren't measured: {}",
            fell.len(),
            fell.join(", ")
        )
    });
    Outcome {
        json: json!({
            "game": game,
            "which": why,
            "clips": checked.iter().map(Checked::json).collect::<Vec<_>>(),
            "fell": fell,
        }),
        text: text.join("\n"),
        exit: u8::from(!fell.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(bg: u64, sp: u64) -> Numbers {
        Numbers {
            background: [bg, 100],
            sprites: [sp, 100],
            ..Numbers::default()
        }
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_change_moves_the_clips_it_can() {
        let clips = ids(&["hop.a.001", "hop.b.001"]);
        let w = |files: &[&str]| which_clips("hop", &ids(files), &clips);
        assert_eq!(w(&[]), Which::None);
        assert_eq!(
            w(&[
                "hop/themes/x/look.toml",
                "hop/approved.toml",
                "hop/scoreboard.toml",
                "hop/notes.md",
                "other/model.toml"
            ]),
            Which::None,
            "themes, looks, the board, words and another game move nothing"
        );
        assert_eq!(
            w(&["hop/inputs/hop.b.001.presses"]),
            Which::Some(ids(&["hop.b.001"]))
        );
        assert_eq!(
            w(&["hop/ext/src/lib.rs"]),
            Which::All("hop/ext/src/lib.rs".into()),
            "a hooks change moves every clip"
        );
        assert_eq!(
            w(&["hop/inputs/hop.a.001.start.presses", "hop/model.toml"]),
            Which::All("hop/model.toml".into())
        );
        assert_eq!(
            which_clips("", &ids(&["inputs/hop.a.001.presses"]), &clips),
            Which::Some(ids(&["hop.a.001"])),
            "the game at the repo's top"
        );
    }

    /// A hooks change that makes a clip's screen worse is reported, exits
    /// 1, and leaves the board's number for the next commit to get back
    /// to; a clip that held or rose is kept as the new measure.
    #[test]
    fn a_hooks_change_that_worsens_a_clip_s_screen_is_reported() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let clips = ids(&["hop.a.001", "hop.b.001", "hop.c.001"]);
        // The board before the change.
        let before = check(
            h,
            "hop",
            &clips,
            false,
            |_| "k1".into(),
            |c| {
                Ok(match c {
                    "hop.a.001" => n(100, 100),
                    "hop.b.001" => n(90, 80),
                    _ => n(50, 50),
                })
            },
        );
        assert!(before.iter().all(|c| !c.fell()), "first measures");
        // The hooks change: a's sprites fall, b rises, c can't be measured.
        let after = check(
            h,
            "hop",
            &clips,
            false,
            |_| "k2".into(),
            |c| match c {
                "hop.a.001" => Ok(n(100, 97)),
                "hop.b.001" => Ok(n(95, 80)),
                _ => Err("the module didn't build".into()),
            },
        );
        let o = outcome("hop", "every clip: hop/ext/src/lib.rs changed", &after);
        assert_eq!(o.exit, 1);
        assert_eq!(o.json["fell"], json!(["hop.a.001", "hop.c.001"]));
        assert!(
            o.text
                .contains("hop.a.001: background 100 of 100 same, sprites 97 of 100 down (was 100 of 100)  FELL"),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("hop.c.001: not measured: the module didn't build"),
            "{}",
            o.text
        );
        let cache = scoreboard::read_cache(h, "hop");
        assert_eq!(
            cache.lines["hop.a.001"].now,
            Some(n(100, 100)),
            "the fall isn't kept"
        );
        assert_eq!(cache.lines["hop.a.001"].key, "k1");
        assert_eq!(cache.lines["hop.b.001"].now, Some(n(95, 80)), "the rise is");
        assert_eq!(cache.lines["hop.b.001"].key, "k2");
        // Again with the fall accepted: kept, and the next check passes.
        check(
            h,
            "hop",
            &clips[..1],
            true,
            |_| "k3".into(),
            |_| Ok(n(100, 97)),
        );
        let again = check(
            h,
            "hop",
            &clips[..1],
            false,
            |_| "k3".into(),
            |_| Ok(n(100, 97)),
        );
        assert_eq!(outcome("hop", "x", &again).exit, 0);
        // A locked look that moved fails a check whose clips held.
        let mut o = outcome("hop", "x", &again);
        with_looks(
            &mut o,
            &["hop.walk.001 frame 3: further from the original".into()],
        );
        assert_eq!(o.exit, 1);
        assert!(o.text.ends_with("1 locked look(s) moved"), "{}", o.text);
    }

    #[test]
    fn a_longer_clip_compares_by_share() {
        let c = Checked {
            clip: "x".into(),
            now: Ok(Numbers {
                background: [190, 200],
                sprites: [200, 200],
                ..Numbers::default()
            }),
            was: Some(n(95, 100)),
        };
        assert!(!c.fell(), "190 of 200 is 95 of 100");
    }
}
