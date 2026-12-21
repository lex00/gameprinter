//! A theme's ladder as the loop reads it: its first unfinished stage as
//! the loop's answer (crate::next), kept while nothing it reads changes,
//! and `gp progress GAME/THEME`. The ladder itself is gp-theme-cli's
//! theme_ladder.rs; this half is gp-cli's, since the answer is the loop's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gp_evidence::Paths;
use gp_mcp::pose;
use serde_json::{Value, json};

use crate::Outcome;
use crate::ladder::{Ladder, Who};
use crate::theme_ladder::{KIND, derive, name_of, themes_in};

/// The ladder's first unfinished stage as the loop's answer, with its
/// step open (crate::steps): one derived step a theme, touching
/// `theme:GAME/THEME`, whose commands are the ones its command line
/// names. None when no measured stage has anything left.
pub(crate) fn answer(l: &Ladder) -> Option<crate::next::Answer> {
    use crate::next as n;
    let (stage, next) = (l.first()?, l.next.as_ref()?);
    let mut s = n::step(
        match next.who {
            Who::Gp => n::Who::Tools,
            Who::Agent => n::Who::Agent,
            Who::Person => n::Who::Person,
        },
        next.says.clone(),
    )
    .touch(format!("theme:{}", l.subject));
    if let Some(c) = &next.cli {
        s = s.cli(c.clone());
    }
    if let Some(p) = &next.page {
        s = s.page(p.clone());
    }
    // The id holds while every stage's count does.
    let facts = json!({
        "stages": l.stages.iter().map(|s| json!({
            "key": s.key,
            "measured": s.measured,
            "done": s.done,
            "total": s.total,
        })).collect::<Vec<_>>(),
    });
    let mut steps = [s];
    let open = crate::steps::settle(KIND, Some(&l.subject), &facts, &mut steps);
    let [next_step] = steps;
    Some(n::Answer {
        version: n::VERSION,
        journey: KIND,
        subject: Some(l.subject.clone()),
        stage: n::StageId {
            id: stage.key.clone(),
            n: u8::try_from(stage.n).unwrap_or(u8::MAX),
            of: u8::try_from(l.stages.len()).unwrap_or(u8::MAX),
            name: name_of(&stage.key),
        },
        stands: format!("{} {}", crate::ladder::stands(l), next.why),
        next: next_step,
        also: Vec::new(),
        open,
        halted: None,
        running: Vec::new(),
        waits_for_yes: Vec::new(),
        clue: None,
        changes: 0,
        page_changes: 0,
        facts,
        steps: Vec::new(),
        copies: Vec::new(),
    })
}

/// Every theme's answer in the games checkout, for `gp loop steps`: each
/// game's themes that have a source folder, in the games' order.
pub(crate) fn answers(paths: &Paths, games: &Path, all: &[String]) -> Vec<crate::next::Answer> {
    let mut out = Vec::new();
    for g in all {
        for t in themes_in(games, g) {
            out.extend(kept_answer(paths, games, g, &t));
        }
    }
    out
}

/// What a theme's derivation reads, as one number: every file and folder
/// under the theme's folder (`GAME/themes/THEME`), its source folder
/// (`THEME-src`, which holds the pose run), the home's run folder, and
/// the pose run that one is linked to when it is another place, each by
/// its path, its size and when it was last written. A landing, an
/// approval, a make and an edit by hand each write a file under one of
/// these, so the number changes. With it comes the newest time of writing
/// among them: a file system keeps that time only so finely, so a file
/// written twice within a moment at the same size can keep one time, and
/// an answer derived within [`SETTLE`] of the newest write is not kept
/// (as git does not trust a file as old as its index). What the number
/// cannot see: a file changed at the same size with its time of writing
/// set back by hand (`touch -r`).
fn stamp(paths: &Paths, games: &Path, g: &str, t: &str) -> (u64, Option<std::time::SystemTime>) {
    use std::hash::{Hash, Hasher};
    type Seen = (
        std::collections::hash_map::DefaultHasher,
        Option<std::time::SystemTime>,
    );
    fn walk(d: &Path, depth: usize, seen: &mut Seen) {
        let mut all: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        all.sort_by_key(std::fs::DirEntry::file_name);
        for e in all {
            e.file_name().hash(&mut seen.0);
            // A link is followed: what it names is what is read.
            let Ok(m) = std::fs::metadata(e.path()) else {
                0u8.hash(&mut seen.0);
                continue;
            };
            m.len().hash(&mut seen.0);
            m.modified().ok().hash(&mut seen.0);
            seen.1 = seen.1.max(m.modified().ok());
            if m.is_dir() && depth < 24 {
                1u8.hash(&mut seen.0);
                walk(&e.path(), depth + 1, seen);
                2u8.hash(&mut seen.0);
            }
        }
    }
    let home = pose::run_dir(&paths.home, g, t);
    let themes = games.join(g).join("themes");
    let mut roots = vec![
        themes.join(t),
        themes.join(format!("{t}-src")),
        home.clone(),
    ];
    if let Some(linked) = pose::linked_source(&home).filter(|l| !l.starts_with(&roots[1])) {
        roots.push(linked);
    }
    let mut seen: Seen = (std::collections::hash_map::DefaultHasher::new(), None);
    for r in &roots {
        r.hash(&mut seen.0);
        let m = std::fs::metadata(r).ok();
        m.as_ref()
            .map(|m| (m.len(), m.modified().ok()))
            .hash(&mut seen.0);
        seen.1 = seen.1.max(m.and_then(|m| m.modified().ok()));
        walk(r, 0, &mut seen);
    }
    (seen.0.finish(), seen.1)
}

/// How long after the newest write an answer is derived again on each
/// ask before it is kept ([`stamp`]).
const SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// A theme's answer as last derived, with the [`stamp`] it was derived at
/// and how many times it has been derived in this process.
#[derive(Default)]
struct KeptAnswer {
    at: Option<u64>,
    /// Whether the newest write was at least [`SETTLE`] before the stamp
    /// was taken: only then is the answer given again.
    settled: bool,
    answer: Option<crate::next::Answer>,
    derived: u64,
}

type KeptKey = (PathBuf, PathBuf, String, String);

fn kept_of(
    paths: &Paths,
    games: &Path,
    g: &str,
    t: &str,
) -> std::sync::Arc<std::sync::Mutex<KeptAnswer>> {
    static KEPT: std::sync::Mutex<BTreeMap<KeptKey, std::sync::Arc<std::sync::Mutex<KeptAnswer>>>> =
        std::sync::Mutex::new(BTreeMap::new());
    let key = (
        paths.home.clone(),
        games.to_path_buf(),
        g.to_owned(),
        t.to_owned(),
    );
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

/// The theme's answer for `gp loop steps`: the one kept from the last
/// derivation in this process while nothing the derivation reads has
/// changed since ([`stamp`]), else derived now and kept. gp serve asks
/// every few seconds, for the page and for its runner, and a derivation
/// of a large theme takes seconds (GitHub issue 230). Two asks at once
/// wait for one derivation: the second finds the first's answer kept.
/// The stamp is taken before the derivation, so a write made while it
/// runs is seen by the next ask, and an answer derived within [`SETTLE`]
/// of the newest write is derived again on the next ask.
fn kept_answer(paths: &Paths, games: &Path, g: &str, t: &str) -> Option<crate::next::Answer> {
    let kept = kept_of(paths, games, g, t);
    let mut k = kept
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let taken = std::time::SystemTime::now();
    let (now, newest) = stamp(paths, games, g, t);
    if k.at != Some(now) || !k.settled {
        // One read of each folder's link file for the whole derivation.
        k.answer = pose::links_read_once(|| derive(paths, games, g, t, None))
            .ok()
            .and_then(|l| answer(&l));
        k.at = Some(now);
        k.settled = newest.is_none_or(|n| n + SETTLE <= taken);
        k.derived += 1;
    }
    k.answer.clone()
}

/// How many times the theme's answer has been derived in this process.
#[cfg(test)]
fn derivations(paths: &Paths, games: &Path, g: &str, t: &str) -> u64 {
    kept_of(paths, games, g, t)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .derived
}

/// `gp progress GAME/THEME [--next] [--keep]`.
pub(crate) fn run(paths: &Paths, g: &str, t: &str, next: bool, keep: bool) -> Result<Outcome> {
    let games = crate::roms_cmd::games_dir(None)
        .context("no games checkout found: run it there, or set GP_GAMES_DIR")?;
    run_in(paths, &games, g, t, next, keep)
}

/// [`run`] on the games checkout `games`. Without `next`, the ladder is
/// set against the last run kept in the theme's source folder
/// (ladder::KEPT_FILE): the stages whose counts changed are printed, and
/// the exit is 1 when one fell. `keep` adds this run's counts to that
/// file, unless they are the last kept run's.
fn run_in(
    paths: &Paths,
    games: &Path,
    g: &str,
    t: &str,
    next: bool,
    keep: bool,
) -> Result<Outcome> {
    let l = derive(paths, games, g, t, None)?;
    if !next {
        let src = games.join(g).join("themes").join(format!("{t}-src"));
        let file = src.join(crate::ladder::KEPT_FILE);
        let was = crate::ladder::last_kept(&file)?;
        let since = was.as_ref().map(|w| crate::ladder::since(&l, w));
        let now = crate::ladder::Kept::of(&l, gp_cli_kit::journeys::now_ms());
        let mut v = serde_json::to_value(&l)?;
        let mut text = crate::ladder::text(&l);
        text.push_str("\n\n");
        match &since {
            Some(s) => {
                v["since"] = serde_json::to_value(s)?;
                text.push_str(&crate::ladder::since_text(s).join("\n"));
            }
            None => text.push_str(&format!(
                "No run is kept yet ({}): --keep keeps this one, and later runs say what changed since",
                file.display()
            )),
        }
        if keep {
            anyhow::ensure!(
                src.is_dir(),
                "{g}/{t} has no source folder ({}), so there is nowhere to keep its ladder",
                src.display()
            );
            let same = was.as_ref().is_some_and(|w| w.stages == now.stages);
            if !same {
                crate::ladder::keep(&file, &now)?;
            }
            v["kept"] = json!({ "file": file, "written": !same });
            text.push_str(&if same {
                format!(
                    "\nNot kept again: the counts are the last kept run's ({})",
                    file.display()
                )
            } else {
                format!("\nKept in {}", file.display())
            });
        }
        let fell = since.as_ref().is_some_and(|s| !s.fell.is_empty());
        return Ok(Outcome {
            json: v,
            text,
            exit: u8::from(fell),
        });
    }
    // The step as the loop lists it, so the id here is the one gp loop
    // steps and gp_run's `step` know.
    // The first line, as next's for a port (GitHub issue 253): where an
    // ask about a picture goes, read again after a context summary.
    let text = format!(
        "{}\n{}",
        gp_mcp::server::PICTURE_ASK,
        crate::ladder::next_text(&l)
    );
    let mut v: Value = match answer(&l) {
        Some(mut a) => {
            crate::wrong::apply_home(&paths.home, &mut a);
            crate::next::json_of(&a)
        }
        None => json!({
            "version": crate::next::VERSION,
            "journey": KIND,
            "subject": l.subject,
            "stands": crate::ladder::stands(&l),
            "next": null,
            "open": [],
        }),
    };
    v["why"] = json!(l.next.as_ref().map(|n| n.why.clone()));
    v["text"] = json!(text);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;

    use super::*;
    use gp_theme_cli::theme_ladder::tests::{G, Made, T, made};

    /// The loop lists one derived step for a theme that has a source folder
    /// in the games checkout: `gp loop steps` has it open with the commands
    /// its command line names, a write citing it may run those and no other,
    /// its id is the one the ladder's own answer has and changes when a
    /// stage's count does, and nothing is written to list it. A theme with no
    /// source folder has no step, and the runner starts no worker on a
    /// theme's step.
    #[test]
    fn the_loop_lists_a_themes_step_with_the_commands_it_allows() {
        let m = made();
        // A second theme with no source folder: no ladder, no step.
        let bare = m.games.join(G).join("themes/plain/theme");
        fs::create_dir_all(&bare).unwrap();
        fs::write(bare.join("art.txt"), "gp-art 1\nscale 4\n").unwrap();
        assert_eq!(themes_in(&m.games, G), ["hilltop"]);

        let snapshot = |dir: &Path| -> Vec<(String, Vec<u8>)> {
            crate::theme_look::files_under(dir)
                .into_iter()
                .map(|f| {
                    let bytes = fs::read(dir.join(&f)).unwrap();
                    (f, bytes)
                })
                .collect()
        };
        let was = (snapshot(&m.games), snapshot(&m.run));
        let steps = |m: &Made| -> Vec<Value> {
            crate::loop_cmd::steps_json(&m.paths, Some(&m.games))["open"]
                .as_array()
                .unwrap()
                .clone()
        };
        let themes = |open: &[Value]| -> Vec<Value> {
            open.iter()
                .filter(|s| s["journey"] == "rom theme")
                .cloned()
                .collect()
        };
        let open = steps(&m);
        let mine = themes(&open);
        assert_eq!(mine.len(), 1, "{open:?}");
        let s = &mine[0];
        assert_eq!(s["subject"], "mosshop/hilltop");
        assert_eq!(s["who"], "agent");
        assert_eq!(s["touches"], json!(["theme:mosshop/hilltop"]));
        assert_eq!(
            s["commands"],
            json!(["theme element new", "theme element adopt"])
        );
        assert!(
            s["says"]
                .as_str()
                .unwrap()
                .starts_with("Give each picture with no record one"),
            "{s}"
        );
        // Listing it derived it: no file of the theme or its run changed.
        assert!(was == (snapshot(&m.games), snapshot(&m.run)));
        // The same step, by the same id, from the ladder's own answer.
        let a = answer(&m.ladder()).unwrap();
        let id = s["id"].as_str().unwrap();
        assert_eq!(a.next.id, id);
        assert_eq!(
            (a.journey, a.stage.id.as_str(), a.stage.n, a.stage.of),
            ("rom theme", "catalogue", 1, 12)
        );
        assert!(
            a.stands.starts_with(
                "First unfinished: 1. Catalogue, 7 of 8 pictures. 1 picture art.txt draws has no record"
            ),
            "{}",
            a.stands
        );
        // A write citing the step runs the commands it names and no other.
        assert!(crate::steps::step_allows(&open, id, "theme element adopt"));
        assert!(crate::steps::step_allows(&open, id, "theme element new"));
        assert!(!crate::steps::step_allows(&open, id, "theme generate"));
        assert!(!crate::steps::step_allows(&open, id, "theme fit"));
        // The runner starts no worker on it: its workers are for quest-log rows.
        let started = crate::serve::runner::plan(&mine, &[], &BTreeSet::new(), 2, 0);
        assert_eq!(started, Vec::<Value>::new());

        // The stage moved: another step, with another id, the person's.
        m.adopt_the_rest();
        m.approve("R02", false);
        let mine = themes(&steps(&m));
        assert_eq!(mine.len(), 1);
        assert_ne!(mine[0]["id"], *id);
        assert_eq!(mine[0]["who"], "person");
        assert_eq!(mine[0]["commands"], json!([]));
        assert_eq!(
            mine[0]["how"]["page"],
            "gp serve's page for mosshop with the theme hilltop picked: POSES, pose R02"
        );
    }

    /// GitHub issue 253: `next` on a theme (gp progress GAME/THEME --next,
    /// which the MCP tool `next` runs for a theme) says first where an ask
    /// about a picture goes, in its text and its JSON's.
    #[test]
    fn next_on_a_theme_sends_a_picture_ask_to_the_pending_page_first() {
        let m = made();
        let o = run_in(&m.paths, &m.games, G, T, true, false).unwrap();
        assert_eq!(o.text.lines().next(), Some(gp_mcp::server::PICTURE_ASK));
        assert_eq!(
            o.json["text"].as_str().unwrap().lines().next(),
            Some(gp_mcp::server::PICTURE_ASK)
        );
        assert!(
            o.text.lines().nth(1).is_some_and(|l| !l.is_empty()),
            "{}",
            o.text
        );
    }

    /// GitHub issue 316: a theme's ladder keeps its counts and says when a
    /// stage fell. With no kept run the ladder says so and writes nothing;
    /// --keep adds one line and not a second for the same counts; a later
    /// run prints the stages that changed and exits 0 when none fell; and
    /// against a kept run with less left in a stage, it names the stage
    /// as fallen and exits 1.
    #[test]
    fn a_kept_run_is_what_the_next_is_set_against_and_a_fall_exits_1() {
        let m = made();
        let file = m.src.join(crate::ladder::KEPT_FILE);
        let lines = || {
            fs::read_to_string(&file)
                .unwrap_or_default()
                .lines()
                .count()
        };
        let o = run_in(&m.paths, &m.games, G, T, false, false).unwrap();
        assert_eq!(o.exit, 0);
        assert!(o.text.contains("No run is kept yet"), "{}", o.text);
        assert!(o.json.get("since").is_none());
        assert!(!file.exists());

        let o = run_in(&m.paths, &m.games, G, T, false, true).unwrap();
        assert_eq!((o.exit, lines()), (0, 1));
        assert_eq!(o.json["kept"]["written"], true);
        let o = run_in(&m.paths, &m.games, G, T, false, true).unwrap();
        assert_eq!(
            (o.exit, lines()),
            (0, 1),
            "the same counts are not kept twice"
        );
        assert_eq!(o.json["kept"]["written"], false);
        assert!(o.text.contains("no stage's count changed"), "{}", o.text);

        // The catalogue's last picture gets its record: a rise, no fall.
        m.adopt_the_rest();
        let o = run_in(&m.paths, &m.games, G, T, false, false).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["since"]["fell"], json!([]));
        assert!(
            o.text
                .contains(" 1. Catalogue: 8 of 8 pictures (was 7 of 8), 0 left, was 1"),
            "{}",
            o.text
        );
        assert_eq!(lines(), 1, "a run without --keep writes nothing");

        // Against a kept run in which Catalogue had nothing left and this
        // one has: put the kept line back to before the adoption's counts
        // turned round, by keeping now and reading a theme a picture short.
        let o = run_in(&m.paths, &m.games, G, T, false, true).unwrap();
        assert_eq!((o.exit, lines()), (0, 2));
        let m2 = made();
        fs::copy(&file, m2.src.join(crate::ladder::KEPT_FILE)).unwrap();
        let o = run_in(&m2.paths, &m2.games, G, T, false, false).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.json["since"]["fell"]
                .as_array()
                .unwrap()
                .contains(&json!("catalogue")),
            "{}",
            o.json["since"]
        );
        assert!(
            o.text
                .contains("FELL  1. Catalogue: 7 of 8 pictures (was 8 of 8), 1 left, was 0"),
            "{}",
            o.text
        );
    }

    /// The loop's answer for a theme is derived once and given again while
    /// nothing under the theme, its source and its run is written (GitHub
    /// issue 230: gp serve derived it whole for every ask of the page and
    /// every look of its runner). A write changes the answer on the next
    /// ask, an answer derived just after a write is not trusted, and two
    /// asks at once make one derivation.
    #[test]
    fn the_loops_answer_is_kept_until_something_it_reads_is_written() {
        let m = made();
        let ask = || answers(&m.paths, &m.games, &[G.to_owned()]);
        let derived = || derivations(&m.paths, &m.games, G, T);
        let settle = || std::thread::sleep(SETTLE + std::time::Duration::from_millis(300));
        assert_eq!(derived(), 0);
        let first = ask();
        assert_eq!(first.len(), 1);
        assert_eq!(derived(), 1);
        // The theme's files are older than the settle time now: the next ask
        // derives once more at most, and the asks after it read no pose.
        settle();
        assert_eq!(ask(), first);
        let n = derived();
        assert!(n <= 2, "{n}");
        for _ in 0..3 {
            assert_eq!(ask(), first);
        }
        assert_eq!(derived(), n, "no write, no derivation");

        // An approval and two adoptions: the next ask says the new stage.
        m.adopt_the_rest();
        m.approve("R02", false);
        let second = ask();
        assert_ne!(second, first);
        assert_eq!(second[0].next.who, crate::next::Who::Person);
        assert_eq!(derived(), n + 1);
        // Derived within the settle time of that write: not trusted yet.
        assert_eq!(ask(), second);
        assert_eq!(derived(), n + 2);

        // A file written in the home's run alone is a write too, and two asks
        // at once after it wait for one derivation.
        fs::write(m.run.join("note.txt"), "by hand").unwrap();
        settle();
        let n = derived();
        std::thread::scope(|s| {
            let a = s.spawn(ask);
            let b = s.spawn(ask);
            assert_eq!(a.join().unwrap(), second);
            assert_eq!(b.join().unwrap(), second);
        });
        assert_eq!(derived(), n + 1);
        assert_eq!(ask(), second);
        assert_eq!(derived(), n + 1);
    }
}
