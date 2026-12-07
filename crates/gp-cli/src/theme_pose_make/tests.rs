//! Tests of `gp theme pose make` on a made-up game, theme and character.
//! The image service is the stand-in the pose editor's tests use, and
//! the editor is its own routes, called in this process.

use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::mechanic::server::tests::{figure, stand_in_service};
use crate::theme_generate as tg;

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
        (
            r#"{"Y01": {"pose": "  "}}"#,
            "Y01: its pose sentence is empty",
        ),
        (r#"{"Y01": {"extra": "x"}}"#, "missing field `pose`"),
        (
            r#"{"Y01": {"pose": "x", "look": "R01"}}"#,
            "unknown field `look`",
        ),
        (r#"{"a/b": {"pose": "x"}}"#, "is no cell's name"),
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
    let o = super::run(&paths, &m, true, false).unwrap();
    assert_eq!(o.exit, 0);
    assert_eq!(walk(d.path()), before);
}

/// GitHub issue 137. Y02's first picture is shown in two colour banks
/// and the theme says nothing of a bank, so the plan refuses it before
/// paying and says how to name one. With --bank the pose goes under it,
/// the printed fit step carries it, and the bank is kept on the
/// character's layer, so a later run needs no --bank. Y01 has no game
/// picture named by the sheets and is fitted plain. A dry run writes
/// nothing either way.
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
    let next = next_steps(&run, &m, &p);
    let sheets = run.join("sheets");
    assert!(
        next.contains(&format!(
            "--sheets {} --large -o {} --only CELL --bank 3 for each of Y02,",
            sheets.display(),
            copy.display()
        )),
        "{next}"
    );
    assert!(
        next.contains(&format!(
            "-o {} --only CELL for each of Y01,",
            copy.display()
        )),
        "{next}"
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
/// an approved pose, a pose being made, a cell the sheets lack, a prompt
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
        "the theme keeps no character astranger: say what it is with --describe",
    );
    m.describe = Some("  ");
    refused(&m, "--describe is empty");
    let mut m = make(&s);
    m.look_features = Some("");
    refused(&m, "--look-features is empty");

    let s = spec(&["Y01", "R02"]);
    refused(&make(&s), "R02: R02 is approved, so locked");

    // GitHub issue 144: another character's pose is not moved to this one.
    let s = spec(&["Y01", "Y06"]);
    refused(&make(&s), "Y06: Y06 is ahost's pose, not aguest's");

    let s = spec(&["Y01", "Z09"]);
    refused(&make(&s), "Z09: the run's sheets have no cell of that name");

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
        "Y03: its call would send orig, outline, pose_Y04, and the rule gives it orig, outline",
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
    let o = run_on(&run, &make(&s), Some(&super::tests::paid(&Busy)));
    assert_eq!(o.exit, 1);
    assert!(o.text.contains("Y01: is being made now"), "{}", o.text);
    assert_eq!(walk(d.path()), before);

    // A paid run, with the yes, in a home no gp serve runs for.
    let e = format!(
        "{}",
        super::run(&paths, &make(&s), false, true).err().unwrap()
    );
    assert!(e.contains("no gp serve runs for this home"), "{e}");
    assert!(
        e.contains("Nothing was written and nothing was sent"),
        "{e}"
    );
    assert_eq!(walk(d.path()), before);

    // A dry run in a home with no run folder of the theme makes none.
    let other = tempfile::tempdir().unwrap();
    let e = super::run(&crate::test_paths(other.path()), &make(&s), true, false)
        .err()
        .unwrap();
    assert!(
        format!("{e}").contains("no run of that theme in this home"),
        "{e}"
    );
    assert_eq!(walk(other.path()), Vec::new());
}

/// What makes a pose's call in these tests: gp theme generate's own paid
/// run on the stand-in service, with a made-up call that sends what the
/// pose's own references say now, since the real plan cuts its piece
/// from a ROM. `most` is the most calls in flight at a moment.
fn maker(run: &Path, d: &Path, api: String, most: Arc<(AtomicUsize, AtomicUsize)>) {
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
            let now = most.0.fetch_add(1, Ordering::SeqCst) + 1;
            most.1.fetch_max(now, Ordering::SeqCst);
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
            most.0.fetch_sub(1, Ordering::SeqCst);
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
    let most = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
    maker(&run, d.path(), api, most.clone());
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
    let sheets = run.join("sheets");
    assert!(
        o.text.ends_with(&format!(
            "1 made, 0 not\nNext:\n  gp theme pose sheet agame alook Y01 -o FILE.png, and look at each pose beside its original.\n  gp theme fit agame --sheets {} --large -o THEMECOPY --only CELL for each of Y01, so the game page shows it.\n  Work in the theme itself, with no preview theme.\n  After the owner approves: gp theme pose land agame alook --write and the git commands it prints, then the theme's pictures into the games repo and a commit (skill character-poses, step 9).\nNothing is approved: the owner picks.\n",
            sheets.display()
        )),
        "{}",
        o.text
    );
    assert_eq!(o.json["next"][2], "gp theme pose land agame alook --write");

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
    let o = run_on(&run, &m, Some(&paid(&routes)));
    assert_eq!(o.exit, 1, "{}", o.text);
    assert_eq!(posts(), 5);
    assert_eq!(most.1.load(Ordering::SeqCst), AT_ONCE, "four side by side");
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
            .contains("  After the owner approves: gp theme pose land agame alook --write and the git commands it prints"),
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
