//! `gp theme picture regenerate` against stand-ins: the image service of
//! the element commands' tests and a pose editor that says what it was
//! asked. No paid call is made.

use std::cell::RefCell;
use std::fs;

use super::*;
use crate::theme_element_item::tests::{BROWN, made_up, paths, result, service_heard};

fn regen<'a>(run: &'a Path, id: &'a str, dry_run: bool) -> Regen<'a> {
    Regen {
        game: "mosshop",
        theme: "hilltop",
        id,
        dry_run,
        yes: true,
        run: Some(run),
        api: "http://127.0.0.1:9",
        poll_ms: 1,
        person: crate::theme_generate::Person::here(),
        model: None,
    }
}

/// The barrel's record with a seed and a model version that is not
/// today's, and a derived record that flips the barrel.
fn with_seed_and_a_derived(f: &Folders) {
    let mut r = element::read(&f.src, "barrel").unwrap();
    let Source::Prompt(p) = &mut r.source else {
        panic!("a prompt record")
    };
    p.seed = Some(77);
    p.model_version = "runway 2020-01-01 seedream5.5".into();
    element::write(&f.src, &r).unwrap();
    let barrel = element::sha_of(&fs::read(f.theme.join("art/barrel.png")).unwrap());
    let flipped = element::from_text(&format!(
        r#"format = "gp-element 1"
id = "barrel-back"

[source]
kind = "derived"

[[source.input]]
name = "barrel"
sha256 = "{barrel}"
from = "element:barrel#art/barrel.png"

[[step]]
op = "flip"
on = "barrel"
as = "back"
across = "x"

[[output]]
file = "art/barrel-back.png"
from = "back"
size = [32, 32]
sha256 = "{barrel}"
"#
    ))
    .unwrap();
    element::write(&f.src, &flipped).unwrap();
}

/// GitHub issue 179: the dry run names the call, its cost, the seed and
/// the model version that changed, and the derived picture it would build
/// again; it makes no call and writes nothing.
#[test]
fn a_dry_run_says_the_call_its_cost_and_what_changed_and_makes_none() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    with_seed_and_a_derived(&f);
    let (client, said, _) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
    let p = paths(d.path());
    let o = regenerate(&f, &regen(&run, "barrel", true), &p, Some(&client), None).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(said.try_iter().all(|l| !l.starts_with("POST")));
    assert!(o.text.contains("regenerate barrel: one new call from its record (model seedream5.5, seed 77 kept but not sent: seedream5.5 takes no seed)"), "{}", o.text);
    assert!(
        o.text
            .contains("model version CHANGED: the record's is runway 2020-01-01 seedream5.5"),
        "{}",
        o.text
    );
    assert!(
        o.text
            .contains("built again after the call and shown old against new: barrel-back"),
        "{}",
        o.text
    );
    assert!(o.text.contains("credits"), "{}", o.text);
    assert_eq!(o.json["regenerate"]["derived"], json!(["barrel-back"]));
    assert!(element::candidates(&f.src, "barrel").is_empty());
    assert!(!compare_dir(&p.home, "mosshop", "hilltop", "barrel").exists());
}

/// The call against the stand-in: one POST, a candidate kept with today's
/// model version, and the barrel and its derived picture written old
/// beside new under the home; the theme and the records are as they were.
#[test]
fn a_regenerate_keeps_a_candidate_and_shows_the_derived_picture_old_against_new() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    with_seed_and_a_derived(&f);
    let barrel_record = fs::read(element::record_path(&f.src, "barrel")).unwrap();
    let theme_before = fs::read(f.theme.join("art/barrel.png")).unwrap();
    let (client, said, bodies) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
    let p = paths(d.path());
    let o = regenerate(&f, &regen(&run, "barrel", false), &p, Some(&client), None).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(said.try_iter().filter(|l| l.starts_with("POST")).count(), 1);
    // seedream takes no seed, so none was sent.
    let body = bodies.try_iter().next().unwrap();
    assert!(!body.contains("\"seed\""), "{body}");
    let all = element::candidates(&f.src, "barrel");
    assert_eq!(all.len(), 1);
    assert_eq!(
        all[0].settings["model_version"],
        model_version("seedream5.5")
    );
    let to = compare_dir(&p.home, "mosshop", "hilltop", "barrel");
    for file in ["art/barrel.png", "art/barrel-back.png"] {
        assert!(
            to.join("compare").join(file).is_file(),
            "{file}: {}",
            o.text
        );
        assert!(to.join("new").join(file).is_file(), "{file}");
    }
    assert!(!to.join(".theme").exists());
    // The derived picture is the new barrel flipped.
    let new = Rgba::from_png(&fs::read(to.join("new/art/barrel.png")).unwrap()).unwrap();
    let back = Rgba::from_png(&fs::read(to.join("new/art/barrel-back.png")).unwrap()).unwrap();
    assert_eq!(back.get(0, 0), new.get(new.width - 1, 0));
    assert!(
        o.text.contains("nothing is kept until it is approved"),
        "{}",
        o.text
    );
    assert_eq!(
        fs::read(element::record_path(&f.src, "barrel")).unwrap(),
        barrel_record
    );
    assert_eq!(
        fs::read(f.theme.join("art/barrel.png")).unwrap(),
        theme_before
    );
    assert!(!f.theme.join("art/barrel-back.png").exists());
}

/// A drawn, derived or adopted picture is refused with the way gp makes
/// it, and no call is made.
#[test]
fn a_picture_made_with_no_call_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    with_seed_and_a_derived(&f);
    let p = paths(d.path());
    let Err(e) = regenerate(&f, &regen(&run, "barrel-back", true), &p, None, None) else {
        panic!("a derived picture made again")
    };
    let e = e.to_string();
    assert!(
        e.contains("gp theme element build mosshop hilltop barrel-back"),
        "{e}"
    );
    let Err(e) = regenerate(&f, &regen(&run, "nothing", true), &p, None, None) else {
        panic!("no record made again")
    };
    let e = e.to_string();
    assert!(e.contains("no element or pose record named nothing"), "{e}");
}

/// A gen4 model takes the recorded seed, and the call sends it.
#[test]
fn a_seed_goes_to_a_model_that_takes_one() {
    assert!(crate::theme_generate::seeded("gen4_image"));
    assert!(crate::theme_generate::seeded("gen4_image_turbo"));
    assert!(!crate::theme_generate::seeded("seedream5.5"));
    assert!(!crate::theme_generate::seeded("gpt_image_2"));
}

/// The pose editor's stand-in: each call said, and a reply.
struct Heard(RefCell<Vec<String>>);

impl PoseServe for Heard {
    fn call(&self, method: &str, rest: &str, body: Option<&Value>) -> Result<Value, String> {
        self.0.borrow_mut().push(format!(
            "{method} {rest} {}",
            body.map(Value::to_string).unwrap_or_default()
        ));
        Ok(json!({"state": "making"}))
    }
}

/// An approved pose is unlocked and made again on its recorded model
/// through the pose editor; its dry run says the cost and asks nothing.
#[test]
fn an_approved_pose_is_unlocked_and_made_again_on_its_model() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let p = paths(d.path());
    let mut rec = gp_mcp::pose::Record {
        cell: "hop-1".into(),
        model: "gen4_image".into(),
        prompt: "A frog mid-hop.".into(),
        approved: true,
        ..Default::default()
    };
    rec.approved_ms = 1;
    gp_mcp::pose::write(&run, &rec).unwrap();
    let heard = Heard(RefCell::new(Vec::new()));
    let o = regenerate(&f, &regen(&run, "hop-1", true), &p, None, Some(&heard)).unwrap();
    assert!(
        o.text
            .contains("regenerate pose hop-1: one call on gen4_image"),
        "{}",
        o.text
    );
    assert!(o.text.contains("it is unlocked first"), "{}", o.text);
    assert!(heard.0.borrow().is_empty());
    let o = regenerate(&f, &regen(&run, "hop-1", false), &p, None, Some(&heard)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let said = heard.0.borrow();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("POST hop-1/unlock"), "{said:?}");
    assert!(said[1].starts_with("POST hop-1/generate"), "{said:?}");
    assert!(said[1].contains("\"models\":[\"gen4_image\"]"), "{said:?}");
}

/// GitHub issue 279: without --yes, a person at a terminal is shown the
/// cost and asked; an answer other than yes unlocks nothing and asks the
/// pose editor for nothing.
#[test]
fn a_pose_regenerate_asks_at_a_terminal_and_a_no_makes_no_call() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let p = paths(d.path());
    let mut rec = gp_mcp::pose::Record {
        cell: "hop-1".into(),
        model: "gen4_image".into(),
        prompt: "A frog mid-hop.".into(),
        approved: true,
        ..Default::default()
    };
    rec.approved_ms = 1;
    gp_mcp::pose::write(&run, &rec).unwrap();
    let heard = Heard(RefCell::new(Vec::new()));
    let mut g = regen(&run, "hop-1", false);
    g.yes = false;
    g.person = crate::theme_generate::Person {
        terminal: true,
        var: |_| None,
        answer: || Ok("no\n".to_owned()),
    };
    let e = regenerate(&f, &g, &p, None, Some(&heard))
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("not confirmed"), "{e}");
    assert!(heard.0.borrow().is_empty(), "{:?}", heard.0.borrow());
    // The person's yes makes it.
    g.person.answer = || Ok("yes\n".to_owned());
    let o = regenerate(&f, &g, &p, None, Some(&heard)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(heard.0.borrow().len(), 2);
}

/// GitHub issue 287: a call on a model that takes a seed picks one, sends
/// it and keeps it on the candidate; the approval keeps it in the record,
/// and a regenerate sends the same seed.
#[test]
fn a_seed_is_picked_sent_kept_and_sent_again_by_a_regenerate() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let mut r = element::read(&f.src, "barrel").unwrap();
    let Source::Prompt(p) = &mut r.source else {
        panic!("a prompt record")
    };
    p.model = "gen4_image".into();
    p.seed = None;
    element::write(&f.src, &r).unwrap();
    let (client, said, bodies) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
    let paths = paths(d.path());
    let models = vec!["gen4_image".to_owned()];
    let o = crate::theme_element_item::generate(
        &f,
        &Generate {
            game: "mosshop",
            theme: "hilltop",
            id: "barrel",
            models: &models,
            count: 1,
            dry_run: false,
            yes: true,
            budget: None,
            run: Some(&run),
            api: "http://127.0.0.1:9",
            poll_ms: 1,
            seed: None,
        },
        &paths,
        Some(&client),
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(said.try_iter().filter(|l| l.starts_with("POST")).count(), 1);
    let body: Value = serde_json::from_str(&bodies.try_iter().next().unwrap()).unwrap();
    let sent = body["seed"].as_u64().expect("a seed sent");
    let all = element::candidates(&f.src, "barrel");
    assert_eq!(all[0].settings["seed"], sent.to_string());
    crate::theme_element_item::approve(&f, "barrel", Some(&all[0].sha256), true).unwrap();
    let r = element::read(&f.src, "barrel").unwrap();
    let Source::Prompt(p) = &r.source else {
        panic!("a prompt record")
    };
    assert_eq!(p.seed, Some(sent), "the record keeps the seed");
    // The regenerate sends the recorded seed.
    let o = regenerate(
        &f,
        &regen(&run, "barrel", false),
        &paths,
        Some(&client),
        None,
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let body: Value = serde_json::from_str(&bodies.try_iter().next().unwrap()).unwrap();
    assert_eq!(body["seed"].as_u64(), Some(sent), "{body}");
    let all = element::candidates(&f.src, "barrel");
    assert_eq!(all.last().unwrap().settings["seed"], sent.to_string());
}

/// GitHub issue 287: a pose's regenerate asks the pose editor for the
/// seed its approved candidate's call sent, on a model that takes one,
/// and for none on a model that takes none.
#[test]
fn a_pose_regenerate_sends_the_recorded_seed() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let p = paths(d.path());
    for (model, sent) in [
        ("gen4_image", json!(4_242_u64)),
        ("seedream5.5", Value::Null),
    ] {
        let mut rec = gp_mcp::pose::Record {
            cell: "hop-1".into(),
            model: model.into(),
            prompt: "A frog mid-hop.".into(),
            approved: true,
            approved_recipe: Some(gp_mcp::pose::ApprovedRecipe {
                model: model.into(),
                seed: Some(4242),
                ..Default::default()
            }),
            ..Default::default()
        };
        rec.approved_ms = 1;
        gp_mcp::pose::write(&run, &rec).unwrap();
        let heard = Heard(RefCell::new(Vec::new()));
        let o = regenerate(&f, &regen(&run, "hop-1", false), &p, None, Some(&heard)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["seed"], json!(4242), "{}", o.json);
        let said = heard.0.borrow();
        let body: Value =
            serde_json::from_str(said[1].strip_prefix("POST hop-1/generate ").unwrap()).unwrap();
        assert_eq!(body["seed"], sent, "{model}: {body}");
        assert_eq!(body["models"], json!([model]));
        if sent.is_null() {
            assert!(o.text.contains("seed 4242 kept but not sent"), "{}", o.text);
        } else {
            assert!(o.text.contains(", seed 4242\n"), "{}", o.text);
        }
    }
}

/// The barrel's record naming the shared layers at today's versions, as
/// an approval writes them.
fn with_recorded_layers(f: &Folders, run: &Path) -> Vec<gp_mcp::layers::LayerVersion> {
    let l = gp_mcp::layers::read(run).unwrap();
    let mut r = element::read(&f.src, "barrel").unwrap();
    let Source::Prompt(p) = &mut r.source else {
        panic!("a prompt record")
    };
    p.layers = ["look", "scene:yard:setting", "ref:style"]
        .iter()
        .map(|k| gp_mcp::layers::LayerVersion {
            layer: (*k).to_owned(),
            sha256: gp_mcp::pose::sha_of(gp_mcp::layers::text_of(&l, k).unwrap().trim()),
        })
        .collect();
    let v = p.layers.clone();
    element::write(&f.src, &r).unwrap();
    v
}

/// GitHub issue 276: a layer changed since the record was made: the
/// regenerate sends the recorded version's words, from the layers'
/// history, not today's; `generate` itself sends today's.
#[test]
fn an_element_regenerates_with_the_layer_versions_its_record_names() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let recorded = with_recorded_layers(&f, &run);
    let today = "Crayon on butcher paper, loud colours.";
    gp_mcp::layers::save(&run, "look", today, "person").unwrap();
    let p = paths(d.path());
    let o = regenerate(&f, &regen(&run, "barrel", true), &p, None, None).unwrap();
    let prompt = o.json["prompt"].as_str().unwrap();
    assert!(
        prompt.contains(crate::theme_element_item::tests::LOOK) && !prompt.contains(today),
        "{prompt}"
    );
    assert_eq!(o.json["layers"], json!(recorded));
    assert!(
        o.text
            .contains("its words: the shared layers at the versions its record names (look "),
        "{}",
        o.text
    );
    // A first make takes today's words.
    let models = ["seedream5.5".to_owned()];
    let o = crate::theme_element_item::generate(
        &f,
        &Generate {
            game: "mosshop",
            theme: "hilltop",
            id: "barrel",
            models: &models,
            count: 1,
            dry_run: true,
            yes: true,
            budget: None,
            run: Some(&run),
            api: "http://127.0.0.1:9",
            poll_ms: 1,
            seed: None,
        },
        &p,
        None,
    )
    .unwrap();
    assert!(o.json["prompt"].as_str().unwrap().contains(today));
}

/// GitHub issue 276: a recorded version the layers' history no longer
/// holds stops the regenerate before any call, and says which.
#[test]
fn a_recorded_layer_version_no_longer_there_stops_the_regenerate() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    with_recorded_layers(&f, &run);
    let mut r = element::read(&f.src, "barrel").unwrap();
    let Source::Prompt(pr) = &mut r.source else {
        panic!("a prompt record")
    };
    pr.layers[0].sha256 = "a".repeat(64);
    element::write(&f.src, &r).unwrap();
    let (client, said, _) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
    let p = paths(d.path());
    let Err(e) = regenerate(&f, &regen(&run, "barrel", false), &p, Some(&client), None) else {
        panic!("the regenerate went on")
    };
    let e = e.to_string();
    assert!(
        e.contains("element barrel: its record was made with layer version look at aaaaaaaaaaaa, and it is no longer there"),
        "{e}"
    );
    assert!(said.try_iter().all(|l| !l.starts_with("POST")));
    assert!(element::candidates(&f.src, "barrel").is_empty());
}

/// GitHub issue 276: an element with no picture yet (its record not
/// approved, naming no model) gets its first through regenerate, the call
/// gp theme element generate makes, on --model; without one it says to
/// give it. Nothing is approved.
#[test]
fn an_element_with_no_picture_gets_its_first_by_generates_path() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let mut r = element::read(&f.src, "barrel").unwrap();
    assert!(r.approved.is_none());
    let Source::Prompt(pr) = &mut r.source else {
        panic!("a prompt record")
    };
    pr.model = element::UNKNOWN.into();
    element::write(&f.src, &r).unwrap();
    let p = paths(d.path());
    let Err(e) = regenerate(&f, &regen(&run, "barrel", true), &p, None, None) else {
        panic!("no model, and it went on")
    };
    assert!(
        e.to_string()
            .contains("give the first call's with --model MODEL"),
        "{e}"
    );
    let (client, said, _) = service_heard(vec![result(200, 200, [20, 30, 60, 90], BROWN)]);
    let mut g = regen(&run, "barrel", false);
    g.model = Some("seedream5.5");
    let o = regenerate(&f, &g, &p, Some(&client), None).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(
        o.text.starts_with("regenerate barrel: it has no picture yet, so this is its first, the call gp theme element generate makes (model seedream5.5)"),
        "{}",
        o.text
    );
    assert_eq!(o.json["regenerate"]["first"], true);
    assert_eq!(said.try_iter().filter(|l| l.starts_with("POST")).count(), 1);
    let all = element::candidates(&f.src, "barrel");
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].model, "seedream5.5");
    assert!(element::read(&f.src, "barrel").unwrap().approved.is_none());
    // Approved, a regenerate makes it again on its record's model, and
    // refuses --model.
    crate::theme_element_item::approve(&f, "barrel", None, true).unwrap();
    let Err(e) = regenerate(&f, &g, &p, None, None) else {
        panic!("--model on an approved picture went on")
    };
    assert!(
        e.to_string()
            .contains("--model is for a picture with none yet"),
        "{e}"
    );
}

/// GitHub issue 276: a cell of the run's sheets with no record, and a
/// pose record with no candidate, get their first through the pose
/// editor's GENERATE, on the run's kept enhance model or --model.
#[test]
fn a_pose_with_no_picture_gets_its_first_through_the_editors_generate() {
    let d = tempfile::tempdir().unwrap();
    let (f, run) = made_up(d.path());
    let p = paths(d.path());
    fs::create_dir_all(run.join("sheets")).unwrap();
    fs::write(
        run.join("sheets/sheets.json"),
        json!({"sheets": [{"cells": [{"cell": "hop-2", "pictures": [["sprite-frog-02@0"]]}]}]})
            .to_string(),
    )
    .unwrap();
    let heard = Heard(RefCell::new(Vec::new()));
    // No model kept and none given: said.
    let Err(e) = regenerate(&f, &regen(&run, "hop-2", true), &p, None, Some(&heard)) else {
        panic!("no model, and it went on")
    };
    assert!(e.to_string().contains("--model MODEL"), "{e}");
    let mut g = regen(&run, "hop-2", true);
    g.model = Some("gen4_image");
    let o = regenerate(&f, &g, &p, None, Some(&heard)).unwrap();
    assert!(
        o.text.starts_with("regenerate pose hop-2: it has no picture yet, so this is its first, the pose editor's GENERATE: one call on gen4_image"),
        "{}",
        o.text
    );
    assert!(heard.0.borrow().is_empty());
    g.dry_run = false;
    let o = regenerate(&f, &g, &p, None, Some(&heard)).unwrap();
    assert_eq!((o.exit, &o.json["first"]), (0, &json!(true)), "{}", o.text);
    {
        let said = heard.0.borrow();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("POST hop-2/generate")
                && said[0].contains("\"models\":[\"gen4_image\"]")
                && said[0].contains("\"origin\":\"generate\""),
            "{said:?}"
        );
    }
    // A record with no candidate: the same, on the model the run keeps.
    gp_mcp::pose::write(
        &run,
        &gp_mcp::pose::Record {
            cell: "hop-2".into(),
            ..Default::default()
        },
    )
    .unwrap();
    fs::create_dir_all(run.join("poses")).unwrap();
    let mut kept: Value = serde_json::to_value(
        <crate::theme_generate::GenerateArgs as clap::FromArgMatches>::from_arg_matches(
            &<crate::theme_generate::GenerateArgs as clap::Args>::augment_args(clap::Command::new(
                "g",
            ))
            .get_matches_from(["g", "agame", "--style", "paper"]),
        )
        .unwrap(),
    )
    .unwrap();
    kept["enhance_model"] = json!("seedream5.5");
    fs::write(run.join("poses/enhance.json"), kept.to_string()).unwrap();
    let o = regenerate(&f, &regen(&run, "hop-2", false), &p, None, Some(&heard)).unwrap();
    assert_eq!(o.json["model"], "seedream5.5", "{}", o.text);
    assert!(heard.0.borrow()[1].contains("\"models\":[\"seedream5.5\"]"));
}
