//! Tests of `gp theme pose make` on a made-up game, theme and character.
//! The image service is the stand-in the pose editor's tests use, and
//! the editor is its own routes, called in this process. They are
//! gp-cli's since the routes are (crate::mechanic::server); the command is
//! gp-theme-cli's theme_pose_make.rs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Result, bail};
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde_json::{Value, json};

use crate::theme_runway as rw;

use crate::mechanic::server as editor;
use crate::theme_generate as tg;
use crate::theme_pose_editor::tests::{figure, stand_in_service};
use gp_theme_cli::theme_pose_make::*;

const GAME: &str = "agame";
const THEME: &str = "alook";
const WHO: &str = "aguest";
const DESCRIBE: &str = "He is a tall guest in a green hat and a brown coat.";
const FEATURES: &str = "hat, face, colours";

/// A made-up run in a home under `d`: sheets of eight cells (Y02 is drawn
/// in two parts), a piece and an outline for each, the theme's layers
/// with one scene and the character `ahost`, and the options of an
/// enhance run that sends no outline of its own. With `kept`, the layers
/// keep `aguest` too, with his look features, and R01 is a pose of his
/// with one candidate, not approved.
fn made_up(d: &Path, kept: bool) -> (Paths, PathBuf) {
    let paths = crate::test_paths(d);
    let run = pose::run_dir(&paths.home, GAME, THEME);
    for sub in ["sheets", "pieces", "poses"] {
        std::fs::create_dir_all(run.join(sub)).unwrap();
    }
    let cell =
        |c: &str| json!({"cell": c, "slot": "entity.guest", "label": "guest", "pose": "stands"});
    let mut two = cell("Y02");
    two["parts"] = json!([
        {"picture": "sprite-guest-a", "at": [0, 0]},
        {"picture": "sprite-guest-b", "at": [0, 16]},
    ]);
    std::fs::write(
        run.join("sheets/sheets.json"),
        json!({"sheets": [{"id": "sheet-01", "cells": [
            cell("Y01"), two, cell("Y03"), cell("Y04"), cell("Y05"), cell("Y06"),
            cell("R01"), cell("R02"),
        ]}]})
        .to_string(),
    )
    .unwrap();
    for c in ["Y01", "Y02", "Y03", "Y04", "Y05", "Y06", "R01", "R02"] {
        for name in [format!("{c}.png"), format!("{c}.outline.png")] {
            std::fs::write(
                run.join("pieces").join(name),
                figure([90, 50, 30, 255]).png(),
            )
            .unwrap();
        }
    }
    #[derive(clap::Parser)]
    struct Cli {
        #[command(flatten)]
        a: tg::GenerateArgs,
    }
    let a = <Cli as clap::Parser>::parse_from(["gp", GAME, "--style", THEME, "--enhance"]).a;
    assert!(!a.silhouette, "the run's own calls send no outline");
    std::fs::write(
        tg::enhance_args_path(&run),
        serde_json::to_string(&a).unwrap(),
    )
    .unwrap();
    let mut l = layers::Layers::default();
    l.theme.global = "Draw him in chalk on flat magenta.".to_owned();
    for (tag, text) in [
        ("outline", "@outline is his silhouette."),
        (
            "look",
            "@look is a finished picture of him: take his {look_features} from it.",
        ),
    ] {
        l.theme.refs.insert(tag.to_owned(), text.to_owned());
    }
    l.scenes.insert(
        "room".to_owned(),
        layers::Scene {
            name: "room".to_owned(),
            proportions: "The whole figure, head to feet.".to_owned(),
            only: "Him alone.".to_owned(),
        },
    );
    let mut who = vec![("ahost", "He is the host.", "")];
    if kept {
        who.push((WHO, DESCRIBE, FEATURES));
    }
    for (name, words, features) in who {
        l.characters.insert(
            name.to_owned(),
            layers::Words {
                name: name.to_owned(),
                description: words.to_owned(),
                look_features: features.to_owned(),
                bank: None,
                ground: String::new(),
                look: String::new(),
                look_form: String::new(),
            },
        );
    }
    layers::write(&run, &l).unwrap();
    if kept {
        a_pose(&run, d, "R01", WHO, false);
    }
    a_pose(&run, d, "R02", "ahost", true);
    (paths, run)
}

/// A pose of `who` with one candidate, approved or not.
fn a_pose(run: &Path, d: &Path, cell: &str, who: &str, approved: bool) {
    layers::set_own(
        run,
        cell,
        &layers::Own {
            pose: Some("Pose and expression, as in @orig: he stands.".to_owned()),
            scene: Some("room".to_owned()),
            character: Some(who.to_owned()),
            ..layers::Own::default()
        },
    )
    .unwrap();
    let f = d.join(format!("{cell}.made.png"));
    std::fs::write(&f, figure([10, 200, 10, 255]).png()).unwrap();
    let made = pose::Made {
        model: "seedream5.5",
        credits: 2,
        outline: Some(0.9),
        prompt: "Draw him.",
        refs: vec!["orig".into()],
    };
    pose::add_candidate(run, cell, &f, &made).unwrap();
    if approved {
        pose::approve(run, cell, None).unwrap();
    }
}

fn spec(cells: &[&str]) -> BTreeMap<String, CellSpec> {
    cells
        .iter()
        .map(|c| {
            (
                (*c).to_owned(),
                CellSpec {
                    pose: format!("Pose and expression, as in @orig: he does what {c} shows."),
                    ..CellSpec::default()
                },
            )
        })
        .collect()
}

fn make<'a>(spec: &'a BTreeMap<String, CellSpec>) -> Make<'a> {
    Make {
        game: GAME,
        theme: THEME,
        character: WHO,
        describe: None,
        look_features: None,
        spec,
        look: None,
        scene: None,
        bank: None,
        ground: None,
        redo: false,
        copy: None,
        board: None,
        look_first: None,
        stage: Stage::Whole,
        phase: Phase::Plain,
        drop_replaced: false,
        actor: None,
        actors: &[],
    }
}

/// Every file under `d` with its bytes.
fn walk(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![d.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap_or_default()));
            }
        }
    }
    out.sort();
    out
}

/// The pose editor's own routes, in this process.
struct Routes {
    paths: Paths,
}

impl Routes {
    fn call(&self, method: &str, rest: &str, body: &Value) -> Result<Value, String> {
        let (status, v) = editor::poses_route_in_test(&self.paths, GAME, THEME, method, rest, body);
        if status == 200 {
            Ok(v)
        } else {
            Err(format!(
                "{} (HTTP {status})",
                v["error"].as_str().unwrap_or("")
            ))
        }
    }
}

impl Editor for Routes {
    fn pose(&self, cell: &str) -> Result<Value, String> {
        self.call("GET", cell, &Value::Null)
    }

    fn generate(&self, cell: &str) -> Result<Value, String> {
        self.call("POST", &format!("{cell}/generate"), &json!({"models": []}))
    }
}

/// An editor that says every pose is being made.
struct Busy;

impl Editor for Busy {
    fn pose(&self, _: &str) -> Result<Value, String> {
        Ok(json!({"making": {"state": "making"}}))
    }

    fn generate(&self, cell: &str) -> Result<Value, String> {
        panic!("{cell}: no call may start");
    }
}

fn paid(editor: &dyn Editor) -> Paid<'_> {
    Paid {
        editor,
        poll: Duration::from_millis(10),
        patience: Duration::from_secs(60),
    }
}

/// The spec is a JSON object of cells. Only the pose sentence is
/// required, a field left out is empty, and a spec that is not JSON,
/// names no cell, has an empty sentence, an unknown field or a name that
/// is no cell's is refused.
#[test]
fn the_spec_reads_as_cells_with_their_own_parts() {
    let s = spec_of(
        r#"{"Y02": {"pose": "He drinks.", "extra": "His fist is closed and empty.", "game_draws": "mug"},
            "Y01": {"pose": "He walks.", "off": ["scene.only"], "scene": "room"}}"#,
    )
    .unwrap();
    assert_eq!(s.keys().collect::<Vec<_>>(), ["Y01", "Y02"]);
    assert_eq!(
        s["Y01"],
        CellSpec {
            pose: "He walks.".into(),
            off: vec!["scene.only".into()],
            scene: Some("room".into()),
            ..CellSpec::default()
        }
    );
    assert_eq!(
        (s["Y02"].extra.as_str(), s["Y02"].game_draws.as_str()),
        ("His fist is closed and empty.", "mug")
    );
    assert!(s["Y02"].off.is_empty() && s["Y02"].scene.is_none());
    for (bad, why) in [
        ("Y01: walks", "the spec is JSON"),
        ("{}", "names no cell"),
        (r#"{"Y01": {"extra": "x"}}"#, "missing field `pose`"),
        (
            r#"{"Y01": {"pose": "x", "look": "R01"}}"#,
            "unknown field `look`",
        ),
        (r#"{"a/b": {"pose": "x"}}"#, "is no cell's name"),
        (
            r#"{"Y01": {"pose": "x", "hint": "bust"}}"#,
            "Y01: \"bust\" is no hint sheet's form: one is figure, head, colours",
        ),
    ] {
        let e = format!("{}", spec_of(bad).unwrap_err());
        assert!(e.contains(why), "{bad}: {e}");
    }
}

/// A dry run lists each call with its references, its prompt's length
/// and its credits, prints the first pose's whole prompt, and writes
/// nothing: every file of the home is byte for byte as it was. With no
/// --look every pose, of one picture or of several parts, sends the
/// original and its outline. With --look every pose sends that pose's
/// picture as the look too, and its prompt has the look sentence with
/// the character's look features.
#[test]
fn a_dry_run_lists_the_calls_and_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (paths, run) = made_up(d.path(), true);
    let before = walk(d.path());
    let s = spec(&["Y01", "Y02"]);
    let mut m = make(&s);
    m.describe = Some("He is a short guest in a red hat.");

    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(walk(d.path()), before, "a dry run wrote something");
    let cells = o.json["cells"].as_array().unwrap();
    for c in cells {
        assert_eq!(
            (&c["refs"], &c["look"]),
            (&json!(["orig", "outline"]), &Value::Null)
        );
    }
    assert_eq!(
        (&cells[0]["parts"], &cells[1]["parts"]),
        (&json!(1), &json!(2))
    );
    // The first pose's whole prompt, composed with the words --describe
    // gives, with the outline's sentence and without the look's.
    let prompt = o.json["first_prompt"]["prompt"].as_str().unwrap();
    assert_eq!(o.json["first_prompt"]["cell"], "Y01");
    assert!(
        prompt.contains("He is a short guest in a red hat."),
        "{prompt}"
    );
    assert!(prompt.contains("he does what Y01 shows"), "{prompt}");
    assert!(prompt.contains("@outline is his silhouette."), "{prompt}");
    assert!(!prompt.contains("@look"), "{prompt}");
    assert!(o.text.contains(prompt));
    assert_eq!(cells[0]["prompt_chars"], prompt.chars().count());
    assert_eq!(cells[0]["limit"], 4000);
    assert_eq!(
        (&o.json["to_make"], &o.json["credits"], &o.json["dollars"]),
        (&json!(2), &json!(8), &json!(0.08))
    );
    assert_eq!(
        (
            &o.json["dry_run"],
            &o.json["written"],
            &o.json["sent"],
            &o.json["saves_layer"],
            &o.json["saves_features"],
        ),
        (
            &json!(true),
            &json!(false),
            &json!(false),
            &json!(true),
            &json!(false)
        )
    );
    for line in [
        "agame alook, character aguest: 2 poses on seedream5.5",
        "  Y01  one picture  sends orig, outline  prompt ",
        "  Y02  2 parts  sends orig, outline  prompt ",
        "2 calls, 8 credits ($0.08) by gp's estimate",
        "would save the character's layer, character:aguest",
        "dry run: nothing sent, nothing written",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    // Nothing suggests a look: a pose sends @orig and @outline alone.
    assert!(!o.text.contains("--look"), "{}", o.text);

    // With --look: both poses send R01's newest candidate as @look, R01
    // being neither approved nor picked, and each prompt has the look
    // sentence with the look features given here.
    m.look = Some("R01");
    m.describe = None;
    m.look_features = Some("hat, face, coat");
    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(walk(d.path()), before);
    for c in o.json["cells"].as_array().unwrap() {
        assert_eq!(
            (&c["refs"], &c["look"]),
            (&json!(["orig", "outline", "look"]), &json!("R01"))
        );
    }
    assert_eq!(
        (&o.json["saves_layer"], &o.json["saves_features"]),
        (&json!(false), &json!(true))
    );
    for line in [
        "  Y01  one picture  sends orig, outline, look (R01's picture)  prompt ",
        "  Y02  2 parts  sends orig, outline, look (R01's picture)  prompt ",
        "would save his look features, character:aguest:look_features",
        "@look is a finished picture of him: take his hat, face, coat from it.",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    assert!(!o.text.contains("no --look"), "{}", o.text);
    // The features the theme keeps already are not saved again.
    m.look_features = Some(FEATURES);
    let planned = plan(&run, &m, &|_| false);
    assert!(!planned.saves_features);
    assert!(
        planned.cells[1]
            .prompt
            .contains("take his hat, face, colours from it")
    );

    // The command's own dry run reads the home's run folder.
    let o = gp_theme_cli::theme_pose_make::run(&paths, &m, true, false).unwrap();
    assert_eq!(o.exit, 0);
    assert_eq!(walk(d.path()), before);
}

/// GitHub issue 137. Y02's first picture is shown in two colour banks
/// and the theme says nothing of a bank, so the plan refuses it before
/// paying and says how to name one. With --bank the pose goes under it,
/// the plan's line says it (the approval fits the pose under it), and
/// the bank is kept on the character's layer, so a later run needs no
/// --bank. Y01 has no game picture named by the sheets and is fitted
/// plain. A dry run writes nothing either way. The next steps name the
/// sheet, the owner's look and gp theme pose approve, and no fit.
#[test]
fn the_fit_step_carries_the_characters_colour_bank() {
    let d = tempfile::tempdir().unwrap();
    let (_paths, run) = made_up(d.path(), true);
    let copy = d.path().join("alook-copy");
    std::fs::create_dir_all(copy.join("theme")).unwrap();
    std::fs::write(copy.join("theme/art.txt"), "gp-art 1\nscale 2\n").unwrap();
    let board: BTreeMap<String, BTreeSet<u8>> =
        [("sprite-guest-a".to_owned(), [0, 3].into_iter().collect())]
            .into_iter()
            .collect();
    let s = spec(&["Y01", "Y02"]);
    let mut m = make(&s);
    m.copy = Some(&copy);
    m.board = Some(&board);
    let before = walk(d.path());

    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 1, "{}", o.text);
    assert!(
        o.text
            .contains("Y02: the board shows sprite-guest-a in colour banks 0, 3,"),
        "{}",
        o.text
    );
    assert!(o.text.contains("--bank K"), "{}", o.text);

    m.bank = Some(4);
    let o = run_on(&run, &m, None);
    assert!(
        o.text.contains("--bank 4: a colour bank is 0 to 3"),
        "{}",
        o.text
    );

    m.bank = Some(3);
    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(
        o.text.contains("credits  fitted under colour bank 3\n"),
        "{}",
        o.text
    );
    assert!(
        o.text.contains("would keep colour bank 3 for aguest"),
        "{}",
        o.text
    );
    assert_eq!(o.json["saves_bank"], 3);
    assert_eq!(o.json["cells"][0]["bank"], Value::Null);
    assert_eq!(o.json["cells"][1]["bank"], 3);
    assert_eq!(walk(d.path()), before, "a dry run wrote something");

    let p = plan(&run, &m, &|_| false);
    assert_eq!(
        next_steps(&m, &p),
        "Next:\n  gp theme pose sheet agame alook Y01 Y02 -o FILE.png, and check each pose against its original. Make a wrong one again in a spec of that cell alone.\n  Show the owner the sheet and say what still differs from the originals.\n  After the owner approves, for the cells they named and no other: gp theme pose approve agame alook Y01 Y02 --dry-run, then gp theme pose approve agame alook Y01 Y02 --land --commit \"MESSAGE\" (skill character-poses).\nNothing is approved: the owner picks.\n"
    );

    // The writes keep the bank, and the next plan has it with no --bank.
    write(&run, &m, &p).unwrap();
    assert_eq!(layers::read(&run).unwrap().characters[WHO].bank, Some(3));
    m.bank = None;
    let p = plan(&run, &m, &|_| false);
    assert_eq!(p.saves_bank, None);
    assert_eq!(p.cells[1].bank, Some(3));
    assert!(p.all_problems().is_empty(), "{:?}", p.all_problems());
}

/// Each refusal stops the whole run before anything is written or sent:
/// a character the theme does not keep with no --describe, empty words,
/// an approved pose, a spec's hint for a pose that sends no hint sheet, a
/// pose being made, a cell the sheets lack, a prompt
/// that names a reference the call does not send, a prompt over the
/// model's limit, a pose whose own references are not exactly the
/// rule's, a part that is no shared part, a look that is a cell of the
/// spec, a look with no candidate, and a look for a character with no
/// look features. A paid run with no gp serve for the home is refused
/// too.
#[test]
fn each_refusal_stops_the_run_before_anything_is_written() {
    let d = tempfile::tempdir().unwrap();
    let (paths, run) = made_up(d.path(), true);
    // Y03 sends another pose's original, by its own references.
    std::fs::write(
        pose::refs_path(&run, "Y03"),
        json!({"poses": ["Y04"]}).to_string(),
    )
    .unwrap();
    a_pose(&run, d.path(), "Y06", "ahost", false);
    let before = walk(d.path());
    let routes = Routes {
        paths: paths.clone(),
    };
    let paid = paid(&routes);
    let refused = |m: &Make, why: &str| {
        for paid in [None, Some(&paid)] {
            let o = run_on(&run, m, paid);
            assert_eq!(o.exit, 1, "{why}\n{}", o.text);
            assert!(o.text.contains(why), "{why}\n{}", o.text);
            assert_eq!(o.json["sent"], false);
            assert_eq!(o.json["written"], false);
            assert_eq!(
                o.text
                    .contains("Stopped before paying, and nothing was written"),
                paid.is_some()
            );
            assert_eq!(walk(d.path()), before, "{why}: something was written");
        }
    };

    let s = spec(&["Y01"]);
    let mut m = make(&s);
    m.character = "astranger";
    refused(
        &m,
        "the theme keeps no character astranger: name him with --describe",
    );
    let s = spec(&["Y01", "R02"]);
    refused(&make(&s), "R02: R02 is approved, so locked");

    // GitHub issue 144: another character's pose is not moved to this one.
    let s = spec(&["Y01", "Y06"]);
    refused(&make(&s), "Y06: Y06 is ahost's pose, not aguest's");

    let s = spec(&["Y01", "Z09"]);
    refused(&make(&s), "Z09: the run's sheets have no cell of that name");

    let mut s = spec(&["Y01"]);
    s.get_mut("Y01").unwrap().hint = Some("colours".into());
    refused(
        &make(&s),
        "Y01: its spec says a hint and its call sends no hint sheet: it sends no @look",
    );
    let mut m = make(&s);
    m.look = Some("R01");
    refused(
        &m,
        "Y01: its spec says a hint and its call sends no hint sheet: the theme's look_sheet is off",
    );

    let mut s = spec(&["Y01"]);
    s.get_mut("Y01").unwrap().extra = "Match the face in @face.".into();
    refused(
        &make(&s),
        "Y01: its prompt names @face and the call does not send it",
    );

    let mut s = spec(&["Y01", "Y04"]);
    s.get_mut("Y04").unwrap().pose = "He waits. ".repeat(500);
    refused(&make(&s), "characters and seedream5.5 takes 4000");

    let s = spec(&["Y03"]);
    refused(
        &make(&s),
        "Y03: its call would send orig, outline, pose_Y04, and the rule gives it orig, outline (A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture)",
    );

    let mut s = spec(&["Y01"]);
    s.get_mut("Y01").unwrap().off = vec!["pose".into()];
    refused(
        &make(&s),
        "Y01: pose is no shared part a pose can leave out",
    );

    let s = spec(&["Y01", "Y02"]);
    let mut m = make(&s);
    m.look = Some("Y01");
    refused(&m, "--look Y01 is a cell of the spec");
    m.look = Some("Y05");
    refused(&m, "--look Y05 has no candidate in the run folder");
    // R02 has a picture, and the character it would be the look of has
    // no look features.
    let mut m = make(&s);
    m.character = "ahost";
    m.look = Some("R02");
    refused(
        &m,
        "the theme's look sentence names ahost's look features and he has none: give --look-features",
    );

    // A pose the editor says is being made.
    let s = spec(&["Y01"]);
    let o = run_on(&run, &make(&s), Some(&self::paid(&Busy)));
    assert_eq!(o.exit, 1);
    assert!(o.text.contains("Y01: is being made now"), "{}", o.text);
    assert_eq!(walk(d.path()), before);

    // A paid run, with the yes, in a home no gp serve runs for.
    let e = format!(
        "{}",
        gp_theme_cli::theme_pose_make::run(&paths, &make(&s), false, true)
            .err()
            .unwrap()
    );
    assert!(e.contains("no gp serve runs for this home"), "{e}");
    assert!(
        e.contains("Nothing was written and nothing was sent"),
        "{e}"
    );
    assert_eq!(walk(d.path()), before);

    // A dry run in a home with no run folder of the theme makes none.
    let other = tempfile::tempdir().unwrap();
    let e = gp_theme_cli::theme_pose_make::run(
        &crate::test_paths(other.path()),
        &make(&s),
        true,
        false,
    )
    .err()
    .unwrap();
    assert!(
        format!("{e}").contains("no run of that theme in this home"),
        "{e}"
    );
    assert_eq!(walk(other.path()), Vec::new());
}

/// The calls under way in a test.
#[derive(Default)]
struct Flight {
    now: AtomicUsize,
    /// The most there were at a moment.
    most: AtomicUsize,
    /// A call goes on only once this many were under way together, so how
    /// many run side by side doesn't hang on how busy the machine is. A
    /// run that never makes as many goes on after a minute, and its test
    /// fails on `most`.
    together: AtomicUsize,
}

impl Flight {
    fn begin(&self) {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        let began = std::time::Instant::now();
        while self.most.load(Ordering::SeqCst) < self.together.load(Ordering::SeqCst)
            && began.elapsed() < Duration::from_secs(60)
        {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn end(&self) {
        self.now.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What makes a pose's call in these tests: gp theme generate's own paid
/// run on the stand-in service, with a made-up call that sends what the
/// pose's own references say now, since the real plan cuts its piece
/// from a ROM. `flight` counts the calls under way.
fn maker(run: &Path, d: &Path, api: String, flight: Arc<Flight>) {
    let (at, game) = (run.to_owned(), d.to_owned());
    editor::maker_in_test(
        run,
        Arc::new(move |a, _| {
            let cell = a.only.first().cloned().unwrap_or_default();
            if a.only.len() != 1 || !a.person || !a.leave_args || !a.again || !a.no_fit {
                bail!("{cell}: not the call the editor's GENERATE makes");
            }
            // The outline goes because the pose's own references say so.
            if !a.silhouette {
                bail!("{cell}: the call sends no outline");
            }
            flight.begin();
            let sent = editor::pose_sent(&at, &cell);
            let refs = sent
                .iter()
                .map(|tag| {
                    let f = match tag.as_str() {
                        "look" => pose::look_of(&at, &cell)
                            .and_then(|l| editor::picked_picture(&at, &l))
                            .unwrap_or_default(),
                        "orig" => at.join("pieces").join(format!("{cell}.png")),
                        other => at.join("pieces").join(format!("{cell}.{other}.png")),
                    };
                    (tag.clone(), tg::Source::File(f))
                })
                .collect();
            let id = format!("enhance:{cell}");
            let call = tg::Call {
                id: id.clone(),
                kind: "cell".into(),
                model: a.enhance_model.clone(),
                ratio: "auto_1k".into(),
                quality: None,
                background: None,
                prompt: layers::prompt(&at, &cell, &sent)
                    .map(|c| c.text)
                    .unwrap_or_default(),
                seed: None,
                refs,
                out: at.join(format!("{cell}.enhanced.png")),
                paste: None,
                credits: 2,
                slots: Vec::new(),
                cells: vec![cell.clone()],
            };
            let mut a = a.clone();
            a.api.clone_from(&api);
            a.poll_ms = 1;
            a.concurrency = 1;
            let key = rw::Key::new("test-key-12345", "the test").unwrap();
            let client = rw::Client::new(&api, key);
            let ledger = tg::Ledger::open(&at.join("ledger.jsonl"))?;
            std::thread::sleep(Duration::from_millis(40));
            let o = tg::paid_run(
                &a,
                &game,
                &at,
                &at.join("sheets"),
                &tg::Manifest::default(),
                vec![call],
                ledger,
                100_000,
                "",
                2,
                &[id].into_iter().collect(),
                &client,
            );
            flight.end();
            o
        }),
    );
}

/// Two runs for a character the theme does not keep yet: his poses
/// with no look, then one the owner asked to make with a look. The
/// first run makes his first pose alone: it saves his layer
/// and his look features, writes the pose's own parts, turns its outline
/// on, reads the pose back from the editor, and makes it through the
/// editor's GENERATE on the stand-in service. Its candidate's recorded
/// references are the original and the outline. The second run makes
/// the rest with the first pose as their look, at most four at a time:
/// each candidate records the original, the outline and the look, and
/// the look sent is the first pose's newest candidate, which nobody
/// picked. A call the service refuses is said as failed with the
/// service's reason. Nothing is approved, and each run ends with the
/// next steps.
#[test]
fn a_second_run_asked_for_a_look_sends_it_with_the_original_and_outline() {
    let d = tempfile::tempdir().unwrap();
    let (paths, run) = made_up(d.path(), false);
    let (api, said) = stand_in_service();
    let flight = Arc::new(Flight::default());
    maker(&run, d.path(), api, flight.clone());
    let routes = Routes { paths };
    let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();

    // The first pose, alone.
    let s = spec(&["Y01"]);
    let mut m = make(&s);
    m.describe = Some(DESCRIBE);
    m.look_features = Some(FEATURES);
    let planned = plan(&run, &m, &|_| false);
    let o = run_on(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(posts(), 1);
    let kept = &layers::read(&run).unwrap().characters[WHO];
    assert_eq!(
        (kept.description.as_str(), kept.look_features.as_str()),
        (DESCRIBE, FEATURES)
    );
    let v = &o.json["made"][0];
    assert_eq!(
        (&v["cell"], &v["state"], &v["round"]),
        (&json!("Y01"), &json!("done"), &json!(1)),
        "{v}"
    );
    assert_eq!(v["refs"], json!(["orig", "outline"]));
    assert!(v["outline"].is_number(), "{v}");
    let first = pose::candidates(&run, "Y01");
    assert_eq!(first.len(), 1);
    assert_eq!(v["sha256"], json!(first[0].sha256));
    assert_eq!(first[0].refs, ["orig", "outline"]);
    assert_eq!(first[0].prompt, planned.cells[0].prompt);
    assert!(first[0].prompt.contains(DESCRIBE));
    assert!(first[0].prompt.contains("@outline is his silhouette."));
    assert!(!first[0].prompt.contains("@look"));
    let refs_of = |cell: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(pose::refs_path(&run, cell)).unwrap())
            .unwrap()
    };
    assert_eq!(
        (&refs_of("Y01")["outline"], &refs_of("Y01")["look"]),
        (&json!(true), &json!(false))
    );
    assert!(o.text.contains(&format!(
        "Y01  done  {}  round 1  outline ",
        pose::sha12(&first[0].sha256)
    )));
    assert!(
        o.text.ends_with(
            "1 made, 0 not\nNext:\n  gp theme pose sheet agame alook Y01 -o FILE.png, and check each pose against its original. Make a wrong one again in a spec of that cell alone.\n  Show the owner the sheet and say what still differs from the originals.\n  After the owner approves, for the cells they named and no other: gp theme pose approve agame alook Y01 --dry-run, then gp theme pose approve agame alook Y01 --land --commit \"MESSAGE\" (skill character-poses).\nNothing is approved: the owner picks.\n"
        ),
        "{}",
        o.text
    );
    assert_eq!(
        o.json["next"],
        json!([
            "gp theme pose sheet agame alook Y01 -o FILE.png",
            "gp theme pose approve agame alook Y01 --dry-run",
            "gp theme pose approve agame alook Y01 --land --commit \"MESSAGE\"",
        ])
    );

    // The rest, with the first pose as their look. Y06's words are ones
    // the stand-in refuses.
    let cells = ["Y02", "Y03", "Y04", "Y05", "Y06"];
    let mut s = spec(&cells);
    s.get_mut("Y03").unwrap().game_draws = "mug".into();
    s.get_mut("Y03").unwrap().extra = "His fist is closed and empty.".into();
    s.get_mut("Y06").unwrap().extra = "refuse-this".into();
    let mut m = make(&s);
    m.look = Some("Y01");
    // The same features again are not a new save.
    m.look_features = Some(FEATURES);
    let planned = plan(&run, &m, &|_| false);
    assert!(!planned.saves_layer && !planned.saves_features);
    flight.together.store(AT_ONCE, Ordering::SeqCst);
    let o = run_on(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 1, "{}", o.text);
    assert_eq!(posts(), 5);
    assert_eq!(
        flight.most.load(Ordering::SeqCst),
        AT_ONCE,
        "four side by side"
    );
    let made = o.json["made"].as_array().unwrap();
    assert_eq!(made.len(), 5);
    for (i, cell) in cells.iter().enumerate().take(4) {
        let v = &made[i];
        assert_eq!(
            (&v["cell"], &v["state"], &v["round"]),
            (&json!(cell), &json!("done"), &json!(1)),
            "{v}"
        );
        assert_eq!(v["refs"], json!(["orig", "outline", "look"]), "{v}");
        let all = pose::candidates(&run, cell);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].refs, ["orig", "outline", "look"]);
        assert_eq!(all[0].prompt, planned.cells[i].prompt);
        assert!(
            all[0]
                .prompt
                .contains("take his hat, face, colours from it")
        );
        // The look each call sent is the first pose's newest candidate.
        let look = all[0]
            .references
            .iter()
            .find(|r| r.tag == "look")
            .unwrap_or_else(|| panic!("{cell}: no look among {:?}", all[0].references));
        assert_eq!(look.sha256, first[0].sha256);
        let r = pose::read(&run, cell).unwrap();
        assert!(!r.approved && r.picked.is_empty());
        let own = r.layers.unwrap();
        assert_eq!((own.character.as_str(), own.scene.as_str()), (WHO, "room"));
        assert_eq!(
            (&refs_of(cell)["outline"], &refs_of(cell)["look"]),
            (&json!(true), &json!("Y01"))
        );
    }
    assert!(
        pose::candidates(&run, "Y03")[0]
            .prompt
            .contains("His fist is closed and empty.")
    );
    assert_eq!(made[4]["state"], "failed");
    assert!(made[4]["sha256"].is_null());
    assert!(
        made[4]["why"].as_str().unwrap().contains("4000"),
        "{}",
        made[4]
    );
    assert!(pose::candidates(&run, "Y06").is_empty());
    assert!(o.text.contains("4 made, 1 not\n"), "{}", o.text);
    assert!(!o.text.contains("This run sent no look"), "{}", o.text);
    assert!(
        o.text
            .contains("  After the owner approves, for the cells they named and no other: gp theme pose approve agame alook Y02 Y03 Y04 Y05 Y06 --dry-run"),
        "{}",
        o.text
    );
    // The first pose is as it was: one candidate, nothing picked.
    assert_eq!(pose::candidates(&run, "Y01"), first);
    assert!(pose::read(&run, "Y01").unwrap().picked.is_empty());

    // The same cell again is one more round beside the first.
    let s = spec(&["Y02"]);
    let mut m = make(&s);
    m.look = Some("Y01");
    let o = run_on(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(o.json["made"][0]["round"], 2);
    assert_eq!(pose::candidates(&run, "Y02").len(), 2);
}

/// GitHub issue 144: approving a candidate makes the pose its candidate's
/// character's again, though a later call said another.
#[test]
fn an_approval_takes_its_candidates_character() {
    let d = tempfile::tempdir().unwrap();
    let (_paths, run) = made_up(d.path(), true);
    let made_as = |who: &str, colour: [u8; 4]| {
        layers::set_own(
            &run,
            "Y06",
            &layers::Own {
                character: Some(who.to_owned()),
                ..layers::Own::default()
            },
        )
        .unwrap();
        let f = d.path().join(format!("Y06-{who}.png"));
        std::fs::write(&f, figure(colour).png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 4,
            outline: Some(0.9),
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let sent = pose::Sent {
            own: pose::read(&run, "Y06").and_then(|r| r.layers),
            ..pose::Sent::default()
        };
        pose::add_candidate_sent(&run, "Y06", &f, &made, Some(&sent))
            .unwrap()
            .sha256
    };
    let first = made_as("ahost", [10, 200, 10, 255]);
    made_as(WHO, [200, 10, 10, 255]);
    let who = || {
        pose::read(&run, "Y06")
            .and_then(|r| r.layers)
            .map(|l| l.character)
            .unwrap_or_default()
    };
    assert_eq!(who(), WHO);
    pose::approve(&run, "Y06", Some(&first)).unwrap();
    assert_eq!(who(), "ahost");
}

/// The made-up run as a theme that sends a hint sheet as `@look`
/// (`look_sheet`), with a look sentence that names no look features, and
/// with sizes in its sheets: Y02 is two parts side by side in a frame
/// wider than tall, Y04 two parts one over the other in a frame taller
/// than wide, and every other cell one square picture.
fn with_hint_sheets(run: &Path) {
    let f = run.join("sheets/sheets.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    for c in v["sheets"][0]["cells"].as_array_mut().unwrap() {
        match c["cell"].as_str().unwrap() {
            "Y02" => {
                c["size"] = json!([64, 32]);
                c["parts"][1]["at"] = json!([32, 0]);
            }
            "Y04" => {
                c["size"] = json!([32, 64]);
                c["parts"] = json!([
                    {"picture": "sprite-guest-c", "at": [0, 0]},
                    {"picture": "sprite-guest-d", "at": [0, 32]},
                ]);
            }
            _ => c["size"] = json!([32, 32]),
        }
    }
    std::fs::write(&f, v.to_string()).unwrap();
    let mut l = layers::read(run).unwrap();
    l.theme.look_sheet = true;
    l.theme.refs.insert(
        "look".to_owned(),
        "@look is him finished, over his colours.".to_owned(),
    );
    layers::write(run, &l).unwrap();
}

fn refs_of(run: &Path, cell: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(pose::refs_path(run, cell)).unwrap()).unwrap()
}

/// The form of the hint sheet, pose by pose. A figure is small in a wide
/// frame when the sheets list its cell in two parts or more and its size
/// is wider than tall: Y02 is, Y04 (two parts, taller than wide) and the
/// cells of one picture are not. With a look and the theme's hint sheets,
/// Y02's form is the colours alone and the others' the character's, else
/// the theme's, else the whole figure; a spec's own `hint` comes before
/// all of them. The dry run prints each pose's form and writes nothing.
/// The writes keep a pose's own form in its references, where the
/// editor reads it, and take it off a pose that has none of its own.
#[test]
fn a_figure_small_in_a_wide_frame_gets_the_colours_hint() {
    let d = tempfile::tempdir().unwrap();
    let (_paths, run) = made_up(d.path(), true);
    with_hint_sheets(&run);
    for (cell, small) in [
        ("Y01", false),
        ("Y02", true),
        ("Y04", false),
        ("Z09", false),
    ] {
        assert_eq!(pose::small_in_wide(&run, cell), small, "{cell}");
    }
    let before = walk(d.path());
    let mut s = spec(&["Y01", "Y02", "Y03", "Y04"]);
    s.get_mut("Y03").unwrap().hint = Some("head".into());
    let mut m = make(&s);
    m.look = Some("R01");
    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(walk(d.path()), before, "a dry run wrote something");
    let hints: Vec<&str> = o.json["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["hint"].as_str().unwrap())
        .collect();
    assert_eq!(hints, ["figure", "colours", "head", "figure"]);
    for line in [
        "  Y01  one picture  sends orig, outline, look (R01's hint sheet, figure)  prompt ",
        "  Y02  2 parts  sends orig, outline, look (R01's hint sheet, colours)  prompt ",
        "  Y03  one picture  sends orig, outline, look (R01's hint sheet, head)  prompt ",
        "  Y04  2 parts  sends orig, outline, look (R01's hint sheet, figure)  prompt ",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }

    // The character's own form, then the theme's, stand in for none.
    let mut l = layers::read(&run).unwrap();
    l.theme.look_sheet_form = "head".to_owned();
    layers::write(&run, &l).unwrap();
    let p = plan(&run, &m, &|_| false);
    assert_eq!(p.cells[0].hint.as_deref(), Some("head"));
    layers::set_cast(&run, WHO, None, Some("colours")).unwrap();
    let p = plan(&run, &m, &|_| false);
    assert_eq!(p.cells[0].hint.as_deref(), Some("colours"));
    layers::set_cast(&run, WHO, None, Some("figure")).unwrap();
    let p = plan(&run, &m, &|_| false);
    let hints: Vec<_> = p.cells.iter().map(|c| c.hint.as_deref().unwrap()).collect();
    assert_eq!(hints, ["figure", "colours", "head", "figure"]);

    // Written: the forms two poses have for themselves, and no other's.
    write(&run, &m, &p).unwrap();
    assert_eq!(refs_of(&run, "Y01").get("hint"), None);
    assert_eq!(refs_of(&run, "Y02")["hint"], "colours");
    assert_eq!(refs_of(&run, "Y03")["hint"], "head");
    assert_eq!(layers::look_form_of(&run, "Y01"), "figure");
    assert_eq!(layers::look_form_of(&run, "Y02"), "colours");
    assert_eq!(editor::hint_form(&run, "Y03"), "head");
    // A later spec with no hint for Y03 takes its own form off.
    let mut plain = s.clone();
    plain.get_mut("Y03").unwrap().hint = None;
    let m = Make { spec: &plain, ..m };
    let p = plan(&run, &m, &|_| false);
    write(&run, &m, &p).unwrap();
    assert_eq!(refs_of(&run, "Y03").get("hint"), None);
    assert_eq!(layers::look_form_of(&run, "Y03"), "figure");
}

/// Empty words take a kept description and kept look features off
/// (GitHub issue 225): `--describe ""` and `--look-features ""` are each
/// a save of nothing, said in the dry run, and written as empty.
#[test]
fn empty_words_take_the_description_and_the_look_features_off() {
    let d = tempfile::tempdir().unwrap();
    let (_paths, run) = made_up(d.path(), true);
    let before = walk(d.path());
    let s = spec(&["Y01"]);
    let mut m = make(&s);
    m.describe = Some("");
    m.look_features = Some("");
    let o = run_on(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    for line in [
        "would save the character's layer, character:aguest, with no description",
        "would take off his look features, character:aguest:look_features",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    assert_eq!(walk(d.path()), before);
    let p = plan(&run, &m, &|_| false);
    assert!(!p.cells[0].prompt.contains(DESCRIBE));
    write(&run, &m, &p).unwrap();
    let kept = &layers::read(&run).unwrap().characters[WHO];
    assert_eq!(
        (kept.description.as_str(), kept.look_features.as_str()),
        ("", "")
    );
    // Nothing to take off a second time.
    let p = plan(&run, &m, &|_| false);
    assert!(!p.saves_layer && !p.saves_features);
}

/// GitHub issue 225: the whole character with --look-first, in the steps
/// the owner takes. The dry run of the whole plans both steps, the
/// second as if the first were made, and writes nothing. --first-only
/// makes Y01 with no look and --describe's words, makes its new picture
/// its pick and the character's kept look with the form `figure`, leaves
/// his description empty and makes no other pose. --rest-only then makes
/// the others with Y01 as their look: Y02, small in a wide frame, gets
/// the colours and the words Y01 was made with, and Y03 the figure and
/// no words of the character. The whole run again is refused without
/// --redo, since Y02 and Y03 name Y01 as their look and nothing is
/// written; with --redo it takes those looks, the kept look and his look
/// features off, makes Y01 again, keeps the new picture, and makes the
/// others from it.
#[test]
fn look_first_makes_the_whole_character_and_can_be_run_again() {
    let d = tempfile::tempdir().unwrap();
    let (paths, run) = made_up(d.path(), true);
    with_hint_sheets(&run);
    let (api, said) = stand_in_service();
    maker(&run, d.path(), api, Arc::default());
    let routes = Routes { paths };
    let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();
    let who = || layers::read(&run).unwrap().characters[WHO].clone();
    let newest = |cell: &str| pose::candidates(&run, cell).pop().unwrap();
    const FIRST: &str = "He is a short guest in a red hat.";

    let s = spec(&["Y01", "Y02", "Y03"]);
    let mut m = make(&s);
    m.look_first = Some("Y01");
    m.describe = Some(FIRST);

    // The dry run of the whole.
    let before = walk(d.path());
    let o = go(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(walk(d.path()), before, "a dry run wrote something");
    for line in [
        "--look-first: Y01 is made first, with no look, and kept as aguest's look",
        "  Y01  one picture  sends orig, outline, with --describe's words  prompt ",
        "would save the character's layer, character:aguest, with no description",
        "Then the others, with Y01 as their look:",
        "  Y02  2 parts  sends orig, outline, look (Y01's hint sheet, colours), with --describe's words  prompt ",
        "  Y03  one picture  sends orig, outline, look (Y01's hint sheet, figure)  prompt ",
        "In all 14 credits ($0.14) by gp's estimate",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    assert_eq!(o.json["first"]["cells"][0]["describes"], true);
    assert_eq!(o.json["rest"]["cells"][1]["describes"], false);

    // --rest-only before any look is kept is refused.
    m.stage = Stage::RestOnly;
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 1, "{}", o.text);
    assert!(
        o.text.contains(
            "Y01 is not aguest's kept look (he keeps none): make it first, with --look-first Y01 --first-only"
        ),
        "{}",
        o.text
    );
    assert_eq!(walk(d.path()), before);
    // A first pose the spec lacks, with --first-only.
    let other = spec(&["Y02"]);
    let o = go(
        &run,
        &Make {
            spec: &other,
            stage: Stage::FirstOnly,
            ..m
        },
        Some(&paid(&routes)),
    );
    assert_eq!(o.exit, 1);
    assert!(
        o.text
            .contains("--look-first Y01: the spec has no such cell")
    );
    assert_eq!(walk(d.path()), before);
    assert_eq!(posts(), 0);

    // --first-only: Y01 alone, kept as the look.
    m.stage = Stage::FirstOnly;
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(posts(), 1);
    let first = newest("Y01");
    assert_eq!(first.refs, ["orig", "outline"]);
    assert!(first.prompt.contains(FIRST), "{}", first.prompt);
    assert!(!first.prompt.contains(DESCRIBE), "{}", first.prompt);
    assert_eq!(pose::read(&run, "Y01").unwrap().picked, first.sha256);
    let kept = who();
    assert_eq!(
        (
            kept.description.as_str(),
            kept.look.as_str(),
            kept.look_form.as_str()
        ),
        ("", "Y01", "figure")
    );
    assert!(
        o.text.contains(&format!(
            "kept Y01 ({}) as aguest's look, its hint sheet's form figure\n",
            pose::sha12(&first.sha256)
        )),
        "{}",
        o.text
    );
    assert!(
        o.text
            .contains("--first-only: the other 2 of the spec are not made."),
        "{}",
        o.text
    );
    assert!(o.json["rest"].is_null());
    for cell in ["Y02", "Y03"] {
        assert!(pose::candidates(&run, cell).is_empty());
    }

    // --rest-only, with no --describe: the words Y01 was made with go
    // with the colours pose and with no other.
    m.stage = Stage::RestOnly;
    m.describe = None;
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(posts(), 2);
    assert_eq!(pose::candidates(&run, "Y01").len(), 1);
    let (wide, close) = (newest("Y02"), newest("Y03"));
    for c in [&wide, &close] {
        assert_eq!(c.refs, ["orig", "outline", "look"]);
        let look = c.references.iter().find(|r| r.tag == "look").unwrap();
        assert_eq!(look.sha256, first.sha256);
    }
    assert!(wide.prompt.contains(FIRST), "{}", wide.prompt);
    assert!(!close.prompt.contains(FIRST), "{}", close.prompt);
    assert_eq!(
        (&refs_of(&run, "Y02")["look"], &refs_of(&run, "Y02")["hint"]),
        (&json!("Y01"), &json!("colours"))
    );
    assert_eq!(refs_of(&run, "Y03")["look"], "Y01");
    assert_eq!(refs_of(&run, "Y03").get("hint"), None);
    assert_eq!(who().description, "");
    // A spec without Y01 goes on from the kept look the same way.
    let p = plan(
        &run,
        &Make {
            spec: &spec(&["Y02"]),
            stage: Stage::Whole,
            phase: Phase::Rest { assumed: false },
            ..m
        },
        &|_| false,
    );
    assert!(p.all_problems().is_empty(), "{:?}", p.all_problems());
    assert_eq!(p.cells[0].look.as_deref(), Some("Y01"));

    // The whole again. Without --redo the poses that name Y01 as their
    // look refuse it, and nothing is written.
    layers::save(
        &run,
        &format!("character:{WHO}:look_features"),
        FEATURES,
        "person",
    )
    .unwrap();
    const AGAIN: &str = "He is a broad guest in a blue cap.";
    m.stage = Stage::Whole;
    m.describe = Some(AGAIN);
    let before = walk(d.path());
    for paid in [None, Some(&paid(&routes))] {
        let o = go(&run, &m, paid);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains(
                "Y01 is a look anchor: 2 of aguest's poses name it as their look in their own references (Y02, Y03), and its call would be refused. With --redo the run takes those looks off"
            ),
            "{}",
            o.text
        );
        assert_eq!(walk(d.path()), before);
    }
    assert_eq!(posts(), 0);

    // With --redo: the dry run says what goes, and the run does it.
    m.redo = true;
    let o = go(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    for line in [
        "would take off his look features, character:aguest:look_features",
        "would take off aguest's kept look, Y01",
        "would take the look Y01 off the own references of Y02, Y03: each then takes his kept look",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    assert_eq!(walk(d.path()), before);
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(posts(), 3);
    let again = newest("Y01");
    assert_ne!(again.sha256, first.sha256);
    assert_eq!(pose::candidates(&run, "Y01").len(), 2);
    assert_eq!(again.refs, ["orig", "outline"]);
    assert!(again.prompt.contains(AGAIN) && !again.prompt.contains(FIRST));
    assert_eq!(pose::read(&run, "Y01").unwrap().picked, again.sha256);
    let kept = who();
    assert_eq!(
        (
            kept.description.as_str(),
            kept.look_features.as_str(),
            kept.look.as_str(),
            kept.look_form.as_str()
        ),
        ("", "", "Y01", "figure")
    );
    for (cell, words) in [("Y02", true), ("Y03", false)] {
        let all = pose::candidates(&run, cell);
        assert_eq!(all.len(), 2, "{cell}");
        let c = all.last().unwrap();
        let look = c.references.iter().find(|r| r.tag == "look").unwrap();
        assert_eq!(look.sha256, again.sha256, "{cell}");
        assert_eq!(c.prompt.contains(AGAIN), words, "{cell}: {}", c.prompt);
        assert!(!c.prompt.contains(FIRST), "{cell}: {}", c.prompt);
    }
    assert_eq!(o.json["look_first"], "Y01");
    assert_eq!(o.json["rest"]["made"].as_array().unwrap().len(), 2);
}

/// What a pose kept from older work, in a --look-first run. Y03's own
/// references name another pose's original and its record words the
/// scene's last part for itself. Without --redo the extra reference
/// refuses the run, the words name --redo, and the dry run says the
/// problem is in the other poses and that the first can be made with
/// --first-only. With --redo the plan takes the reference off, says so
/// under the cell, counts the credits of what is sent, and names the part
/// the pose still words for itself; --drop-replaced takes that off, so
/// the theme's words are sent. --json carries every cell's prompt. The
/// paid run then writes what the plan said.
#[test]
fn look_first_takes_off_what_a_pose_kept_from_older_work() {
    let d = tempfile::tempdir().unwrap();
    let (paths, run) = made_up(d.path(), true);
    with_hint_sheets(&run);
    let (api, said) = stand_in_service();
    maker(&run, d.path(), api, Arc::default());
    let routes = Routes { paths };
    const OWN_ONLY: &str = "Him alone, with nothing in his hands.";
    layers::set_own(
        &run,
        "Y03",
        &layers::Own {
            replace: Some(
                [("scene.only".to_owned(), OWN_ONLY.to_owned())]
                    .into_iter()
                    .collect(),
            ),
            scene: Some("room".to_owned()),
            character: Some(WHO.to_owned()),
            ..layers::Own::default()
        },
    )
    .unwrap();
    editor::pose_refs_change(&run, "Y03", &json!({"add_pose": "Y02"})).unwrap();
    assert_eq!(refs_of(&run, "Y03")["poses"], json!(["Y02"]));

    let s = spec(&["Y01", "Y02", "Y03"]);
    let mut m = make(&s);
    m.look_first = Some("Y01");
    m.describe = Some("He is a short guest in a red hat.");
    let before = walk(d.path());

    // Without --redo: refused, and the dry run says where.
    let o = go(&run, &m, None);
    assert_eq!(o.exit, 1, "{}", o.text);
    for line in [
        "  Y03: its call would send orig, outline, look, pose_Y02, and the rule gives it orig, outline, look (A pose of a character sends @orig and @outline, and every pose but the character's look pose also sends @look, the look pose's picture): with --redo the run takes @pose_Y02 off its own references, or set its references in the pose editor\n",
        "Y01 has no problem and can be made now, with --first-only. The 1 problem listed above is in the other poses: the whole run and --rest-only are refused until it is fixed\n",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    assert_eq!(
        (&o.json["first_problems"], &o.json["rest_problems"]),
        (&json!(0), &json!(1))
    );
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 1, "{}", o.text);
    assert!(
        o.text
            .ends_with("Y01 can be made alone with --first-only\n"),
        "{}",
        o.text
    );
    assert_eq!(walk(d.path()), before);

    // With --redo: the reference goes, and the plan says what stays.
    m.redo = true;
    let o = go(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    for line in [
        "  Y03  one picture  sends orig, outline, look (Y01's hint sheet, figure)  prompt ",
        "      --redo takes @pose_Y02 off its own references\n",
        "      keeps its own wording of scene.only in the theme's place (its record's replace): --drop-replaced takes it off\n",
    ] {
        assert!(o.text.contains(line), "{line}\n{}", o.text);
    }
    let cells = o.json["rest"]["cells"].as_array().unwrap();
    let (y02, y03) = (&cells[0], &cells[1]);
    assert_eq!(y03["refs"], json!(["orig", "outline", "look"]));
    assert_eq!(y03["refs_off"], json!(["pose_Y02"]));
    assert_eq!(y03["replaced"], json!(["scene.only"]));
    assert_eq!(y03["replaced_off"], json!([]));
    assert_eq!(y03["credits"], y02["credits"]);
    let prompt = y03["prompt"].as_str().unwrap();
    assert!(
        prompt.contains(OWN_ONLY) && !prompt.contains("@pose_Y02"),
        "{prompt}"
    );
    for c in cells {
        assert_eq!(
            c["prompt"].as_str().unwrap().chars().count() as u64,
            c["prompt_chars"].as_u64().unwrap()
        );
    }
    assert!(
        !o.json["first"]["cells"][0]["prompt"]
            .as_str()
            .unwrap()
            .is_empty()
    );

    // --drop-replaced: the theme's words in the pose's place.
    m.drop_replaced = true;
    let o = go(&run, &m, None);
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(
        o.text.contains(
            "      its own wording of scene.only is taken off: the theme's layers say it\n"
        ),
        "{}",
        o.text
    );
    let y03 = &o.json["rest"]["cells"][1];
    assert_eq!(y03["replaced"], json!([]));
    assert_eq!(y03["replaced_off"], json!(["scene.only"]));
    let prompt = y03["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("Him alone.") && !prompt.contains(OWN_ONLY),
        "{prompt}"
    );
    assert_eq!(walk(d.path()), before, "a dry run wrote something");

    // The paid run writes it.
    let o = go(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(said.try_iter().filter(|r| r.starts_with("POST")).count(), 3);
    assert_eq!(refs_of(&run, "Y03")["poses"], json!([]));
    assert!(
        pose::read(&run, "Y03")
            .unwrap()
            .layers
            .unwrap()
            .replace
            .is_empty()
    );
    let made = pose::candidates(&run, "Y03").pop().unwrap();
    assert_eq!(made.refs, ["orig", "outline", "look"]);
    assert!(!made.prompt.contains(OWN_ONLY), "{}", made.prompt);
}

/// GitHub issue 223's leftover: a dry run for a character who keeps no
/// ground says the ground farthest from his originals' colours, by hue
/// (GitHub issue 379), and which grounds are safe for him, and says
/// nothing of it once he keeps one or one is given.
#[test]
fn a_dry_run_proposes_the_ground_farthest_from_his_colours() {
    let d = tempfile::tempdir().unwrap();
    let (_paths, run) = made_up(d.path(), true);
    let f = pose::original_path(&run, "Y01");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, figure([160, 0, 160, 255]).png()).unwrap();
    let s = spec(&["Y01"]);
    let o = run_on(&run, &make(&s), None);
    assert!(
        o.text.contains("aguest keeps no ground, so his poses go on magenta; by the hues of his originals gp proposes green (green: the figure's nearest hue is 180° away): --ground green keeps it\n  magenta clashes: 576 of the figure's 576 pixels are within 45° of its hue, the nearest 0° away; safe: green, blue, cyan, yellow\n"),
        "{}",
        o.text
    );
    assert_eq!(o.json["proposed_ground"], "green");
    let given = run_on(
        &run,
        &Make {
            ground: Some("green"),
            ..make(&s)
        },
        None,
    );
    assert!(!given.text.contains("keeps no ground"), "{}", given.text);
    layers::set_ground(&run, WHO, "green").unwrap();
    let o = run_on(&run, &make(&s), None);
    assert!(!o.text.contains("keeps no ground"), "{}", o.text);
    assert!(o.json.get("proposed_ground").is_none());
    assert_eq!(o.json["saves_lighting"], false);
    // GitHub issue 379: the first character of a theme that keeps no
    // lighting is given gp's own words as the theme's lighting layer,
    // with his ground named in them. A theme with characters, as above,
    // is left as it is.
    std::fs::remove_dir_all(run.join("prompts/characters")).unwrap();
    let o = run_on(
        &run,
        &Make {
            describe: Some(DESCRIBE),
            ground: Some("green"),
            ..make(&s)
        },
        None,
    );
    assert!(
        o.text.contains("would give the theme gp's lighting words"),
        "{}",
        o.text
    );
    let prompt = o.json["first_prompt"]["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("Flat, even light") && prompt.contains("rim of the green background"),
        "{prompt}"
    );
}
