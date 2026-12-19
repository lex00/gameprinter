//! A reach test per workflow (GitHub issue 276, from #116): for each
//! ladder of gp_mcp::ladders, every rung is reached. A ladder whose rungs
//! a reader of gp names (next, gp progress, the theme ladder, a copy's
//! journey, the host road) is walked from an empty state, one change at a
//! time, taking the rung the reader names as now at each state; the
//! hints (gp_mcp::ladders::HINTS) reach the rest. A ladder only a skill
//! or a person walks (a character's poses, an element, a level, a fix to
//! a published game) has no reader that names its rungs, so its walk is
//! its own order, and its data is held: each hint names a rung it has,
//! and each hint's command is gp's. gp_mcp::ladders::unreached says what
//! is wrong; it fails on a rung nothing leads to and on a rung a walk or
//! a hint names that the ladder lacks.

use std::collections::BTreeSet;

use gp_mcp::ladders::{self, ALL, HINTS, Ladder, in_order, unreached};

use crate::journeys::{Check, NewFacts, Origin, ThemeFacts, new_stage, theme_stage};
use crate::next::{self, Request, Row, Whole};
use crate::progress::{self, SourceFacts};
use crate::progress_measure::{ClipCode, Measured};

/// The port's road, as `next` names its stage, from nothing on this
/// computer to the game online.
fn road() -> Vec<&'static str> {
    let mut f = next::Facts::default();
    let mut out = Vec::new();
    let mut at = |f: &next::Facts| {
        let a = next::answer(f);
        out.push(ladders::ROAD.rung(&a.stage.id).key);
    };
    at(&f);
    f.roms = vec!["g.nes".into()];
    at(&f);
    f.games = vec!["g".into()];
    at(&f);
    f.game = Some("g".into());
    f.title = "G".into();
    f.rom_found = true;
    at(&f);
    f.player_mapped = true;
    at(&f);
    f.session_clips = 1;
    f.not_kept = vec!["walk 1".into()];
    at(&f);
    f.not_kept.clear();
    f.corpus_clips = 1;
    at(&f);
    f.scores = Some(next::Scores {
        clips: 1,
        exact: 0,
        ..next::Scores::default()
    });
    at(&f);
    f.rows = vec![Row {
        mechanic: "jump".into(),
        you: Some(Request::default()),
        ..Row::default()
    }];
    at(&f);
    f.rows.clear();
    f.scores = Some(next::Scores {
        clips: 1,
        exact: 1,
        ..next::Scores::default()
    });
    at(&f);
    f.whole = Whole::Parts {
        together: 1,
        of: 2,
        level: "1".into(),
    };
    at(&f);
    f.whole = Whole::Same;
    at(&f);
    f.published = Some("https://example.com/g".into());
    at(&f);
    out
}

/// The port's measures, as `gp progress` names the first stage not
/// done, each stage's facts made true in turn.
fn port_measures() -> Vec<&'static str> {
    let mut f = progress::Facts::default();
    let mut out = Vec::new();
    let mut at = |f: &progress::Facts| {
        let first = progress::ladder(f).into_iter().find(|s| !s.done);
        out.push(first.map_or("", |s| s.key));
    };
    at(&f);
    f.source = SourceFacts {
        id: "g".into(),
        registered: true,
        verified: true,
        rom: Some("g.nes".into()),
        labels: Some("labels.toml".into()),
        labels_recipe: String::new(),
    };
    at(&f);
    f.measured = Some(Measured {
        ram: vec![0x10],
        ..Measured::default()
    });
    f.named_ram = [0x10].into();
    f.entities = ["hero", "walker"].map(String::from).into();
    f.player = Some("hero".into());
    at(&f);
    f.mapped_kinds = ["walker".to_owned()].into();
    f.scores = Some(progress::Scores {
        measured_kinds: ["walker".to_owned()].into(),
        ..progress::Scores::default()
    });
    at(&f);
    f.game_levels = ["1".to_owned()].into();
    f.model_levels = ["1".to_owned()].into();
    f.starts = Some((1, 1));
    at(&f);
    f.missing = Some(0);
    at(&f);
    if let Some(m) = f.measured.as_mut() {
        m.code = 10;
        m.clips = Some(ClipCode {
            clips: 1,
            code: 10,
            shared: 10,
            only: 0,
        });
    }
    f.mutants = Some((1, 1));
    at(&f);
    if let Some(s) = f.scores.as_mut() {
        s.clips = 1;
        s.exact = 1;
    }
    at(&f);
    // Every picture matches: Picture and sound is still not done.
    if let Some(s) = f.scores.as_mut() {
        s.picture = Some(100);
    }
    at(&f);
    out
}

/// A theme copy of the person's own, as its journey names its step.
fn theme_copy() -> Vec<&'static str> {
    let mut f = ThemeFacts::default();
    let mut out = vec![theme_stage(&f)];
    f.from = Some(Origin {
        name: "mosshop".into(),
        kind: "game",
        ..Origin::default()
    });
    f.style = Some("chalk".into());
    out.push(theme_stage(&f));
    f.pictures = 3;
    f.changed_ms = 10;
    out.push(theme_stage(&f));
    f.check = Some(Check {
        at_ms: 20,
        ..Check::default()
    });
    out.push(theme_stage(&f));
    f.played_ms = Some(30);
    out.push(theme_stage(&f));
    f.done = vec!["pictures".into()];
    out.push(theme_stage(&f));
    out
}

/// A new game of the person's own, as its journey names its step. The
/// first two (start it, name it) come before there is a copy: gp game new
/// does both, and its hint says so.
fn new_game() -> Vec<&'static str> {
    let mut f = NewFacts::default();
    let mut out = vec![new_stage(&f)];
    f.assets = true;
    f.built_ms = Some(1);
    out.push(new_stage(&f));
    f.done = vec!["stage".into()];
    out.push(new_stage(&f));
    f.done.push("look".into());
    out.push(new_stage(&f));
    out
}

/// The walk of the ladder of `kind`, as owned keys. Every ladder has
/// one: a new ladder fails [`every_ladder_has_a_walk`] until it does.
fn walk(kind: &str) -> Vec<String> {
    let own = |v: Vec<&str>| v.into_iter().map(str::to_owned).collect();
    match kind {
        "port" => own(road()),
        "port measure" => own(port_measures()),
        "rom theme" => gp_theme_cli::theme_ladder::tests::walk(),
        "theme" => own(theme_copy()),
        "new" => own(new_game()),
        "host" => own(crate::registry_host::walk()),
        // Only a skill or a person walks these: their own order.
        "poses" | "element" | "level" | "improve" => {
            own(in_order(ladders::of(kind).expect("a ladder")))
        }
        k => panic!("the {k} ladder has no reach test: give it a walk here"),
    }
}

fn problems(l: &Ladder) -> Vec<String> {
    let w = walk(l.kind);
    let keys: Vec<&str> = w.iter().map(String::as_str).collect();
    unreached(l, &keys)
}

/// Every command a hint names is one of gp's.
fn commands() -> BTreeSet<String> {
    fn paths(c: &clap::Command, prefix: &str, out: &mut BTreeSet<String>) {
        for s in c.get_subcommands() {
            let p = if prefix.is_empty() {
                s.get_name().to_owned()
            } else {
                format!("{prefix} {}", s.get_name())
            };
            paths(s, &p, out);
            out.insert(p);
        }
    }
    let mut all = BTreeSet::new();
    paths(crate::steps::root(), "", &mut all);
    all
}

#[test]
fn every_ladder_has_a_walk() {
    for l in ALL {
        assert!(!walk(l.kind).is_empty(), "{}", l.kind);
    }
}

/// The port's road: next walks every stage, from no ROM to online.
#[test]
fn the_port_road_reaches_every_rung() {
    assert_eq!(
        road(),
        [
            "no_rom",
            "no_game",
            "which_game",
            "player",
            "first_clips",
            "keep_clips",
            "scoring",
            "fixing",
            "your_play",
            "full_run",
            "run_parts",
            "ready",
            "online"
        ]
    );
    assert_eq!(problems(&ladders::ROAD), Vec::<String>::new());
}

/// The port's measures: gp progress names each stage up to Picture and
/// sound. That stage is never done (picture-gap groups and sound are not
/// measured), so the first stage not done is never Whole game, and no
/// hint sits at it. Held here as it is: the day Picture can be done, this
/// test fails and the walk takes one more step.
#[test]
fn the_port_measures_reach_every_rung_but_the_whole_game() {
    assert_eq!(
        port_measures(),
        [
            "source",
            "memory",
            "objects",
            "levels",
            "mechanics",
            "clips",
            "behaviour",
            "picture",
            "picture"
        ]
    );
    assert_eq!(
        problems(&ladders::PORT),
        ["nothing leads to rung 9 of the port measure ladder, whole"]
    );
}

/// A ROM theme: the theme ladder walks the measured stages from the
/// catalogue to Rebuilds; the stages it does not measure yet (Sound, In
/// the game, Played, Published) are reached by their commands' hints.
#[test]
fn the_rom_theme_ladder_reaches_every_rung() {
    assert_eq!(
        gp_theme_cli::theme_ladder::tests::walk(),
        [
            "catalogue",
            "look",
            "characters",
            "recipes",
            "items",
            "blocks",
            "stale",
            "rebuilds"
        ]
    );
    assert_eq!(problems(&ladders::ROM_THEME), Vec::<String>::new());
}

#[test]
fn a_theme_copy_reaches_every_rung() {
    assert_eq!(
        theme_copy(),
        ["style", "pictures", "check", "see", "change", "share"]
    );
    assert_eq!(problems(&ladders::THEME_COPY), Vec::<String>::new());
}

#[test]
fn a_new_game_reaches_every_rung() {
    assert_eq!(
        new_game(),
        ["see_play", "change_stage", "give_look", "share"]
    );
    assert_eq!(problems(&ladders::NEW), Vec::<String>::new());
}

/// The host road names its steps up to the check from outside, the last
/// it can tell is done; sharing the link and a page of one's own are
/// reached by the hints of gp registry check, gp page build and gp page
/// deploy.
#[test]
fn the_host_road_reaches_every_rung() {
    assert_eq!(
        crate::registry_host::walk(),
        ["repo", "registry", "namespace", "publish", "check"]
    );
    assert_eq!(problems(&ladders::HOST), Vec::<String>::new());
}

/// A character's poses, an element, a level and a fix to a published
/// game: walked by a skill or a person, so their data is what is tested.
/// Every rung in their order, every hint at a rung they have, and every
/// command a hint of theirs names is gp's.
#[test]
fn the_skills_ladders_hold_their_data() {
    let all = commands();
    for l in [
        &ladders::POSES,
        &ladders::ELEMENT,
        &ladders::LEVEL,
        &ladders::IMPROVE,
    ] {
        assert_eq!(problems(l), Vec::<String>::new(), "{}", l.kind);
        for h in HINTS.iter().filter(|h| h.ladder.kind == l.kind) {
            assert!(all.contains(h.cmd), "{}: gp has no {}", l.kind, h.cmd);
        }
    }
}

/// The test fails as it should: on the port's road with a rung added
/// that nothing names, and with a hint at a rung the road lacks.
#[test]
fn a_rung_added_that_nothing_reaches_and_a_hint_at_a_missing_rung_fail() {
    let mut rungs = ladders::ROAD.rungs.to_vec();
    rungs.push(ladders::Rung {
        key: "famous",
        name: "Famous",
        who: ladders::Turn::Person,
        asks: "",
        also: &[],
    });
    let more: &'static Ladder = Box::leak(Box::new(Ladder {
        rungs: Box::leak(rungs.into_boxed_slice()),
        ..ladders::ROAD
    }));
    let w = road();
    assert_eq!(
        unreached(more, &w),
        ["nothing leads to rung 14 of the port ladder, famous"]
    );
    let bad = [ladders::Hint {
        cmd: "roms add",
        ladder: &ladders::ROAD,
        at: "no_roms",
        to: "",
        next: "",
        mcp: &[],
    }];
    assert_eq!(
        ladders::unreached_with(&ladders::ROAD, &w, &bad),
        ["the hint of gp roms add names rung no_roms, which the port ladder lacks"]
    );
}
