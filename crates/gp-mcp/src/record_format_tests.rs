//! The format line on the records this crate reads and writes (GitHub
//! issue 205; gp_theme::record_format): a pose's record and its
//! candidates' lines, an element's record and its candidates' lines, and a
//! card. A record written before the line reads as version 1, a record
//! gp writes carries it, and one of a version this gp does not read is
//! refused, by name where the reader gives a reason.

use std::fs;

use serde_json::json;

use crate::{asks, element, pose};

#[test]
fn a_pose_record_is_written_with_its_line_and_an_old_one_still_reads() {
    let d = tempfile::tempdir().unwrap();
    let run = d.path();
    let r = pose::Record {
        cell: "R01".into(),
        prompt: "a baker".into(),
        ..pose::Record::default()
    };
    pose::write(run, &r).unwrap();
    let text = fs::read_to_string(pose::record_path(run, "R01")).unwrap();
    // Written as the picture record (GitHub issue 206).
    assert!(text.starts_with("format = \"gp-pose 2\"\n"), "{text}");
    assert_eq!(pose::read(run, "R01").unwrap(), r);
    // One written before the line.
    fs::write(
        pose::record_path(run, "R02"),
        "cell = \"R02\"\nprompt = \"a cook\"\n",
    )
    .unwrap();
    assert_eq!(pose::read(run, "R02").unwrap().prompt, "a cook");
}

#[test]
fn a_pose_record_of_an_unknown_version_is_not_read() {
    let d = tempfile::tempdir().unwrap();
    let run = d.path();
    fs::create_dir_all(run.join("poses")).unwrap();
    fs::write(
        pose::record_path(run, "R01"),
        "format = \"gp-pose 3\"\ncell = \"R01\"\napproved = true\n",
    )
    .unwrap();
    assert_eq!(pose::read(run, "R01"), None);
    assert!(!pose::approved(run, "R01"));
}

#[test]
fn a_pose_candidate_line_carries_its_line_and_an_unknown_version_is_left_out() {
    let d = tempfile::tempdir().unwrap();
    let run = d.path();
    let pic = run.join("result.png");
    fs::write(&pic, b"first").unwrap();
    let made = pose::Made {
        model: "m",
        credits: 1,
        outline: None,
        prompt: "a baker",
        refs: Vec::new(),
    };
    let c = pose::add_candidate(run, "R01", &pic, &made).unwrap();
    let f = run.join("poses/R01.candidates.jsonl");
    let text = fs::read_to_string(&f).unwrap();
    assert!(
        text.starts_with("{\"format\":\"gp-pose-candidate 1\","),
        "{text}"
    );
    assert_eq!(pose::candidates(run, "R01"), vec![c.clone()]);
    // A line of a newer gp is not read as one of these.
    let newer = "{\"format\":\"gp-pose-candidate 3\",\"sha256\":\"x\",\"round\":2,\"model\":\"m\",\"credits\":1}\n";
    fs::write(&f, format!("{text}{newer}")).unwrap();
    assert_eq!(pose::candidates(run, "R01"), vec![c]);
}

#[test]
fn an_element_record_with_no_line_reads_and_an_unknown_version_is_refused_by_name() {
    let text = "format = \"gp-element 1\"\nid = \"keg\"\n";
    let e = element::from_text(&text.replace("gp-element 1", "gp-element 4")).unwrap_err();
    assert!(e.contains("\"gp-element 4\""), "{e}");
    let e = element::from_text(&text.replace("gp-element 1", "gp-pose 1")).unwrap_err();
    assert!(e.contains("\"gp-pose 1\""), "{e}");
    // With no line, it is read as version 1: what fails is its own
    // missing source, not the line.
    let e = element::from_text("id = \"keg\"\n").unwrap_err();
    assert!(e.contains("source"), "{e}");
    assert_eq!(
        element::FORMAT,
        gp_theme::record_format::Kind::Element.line()
    );
}

#[test]
fn a_card_is_written_with_its_line_read_without_it_and_refused_when_newer() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path();
    let dir = asks::dir(home);
    fs::create_dir_all(&dir).unwrap();
    // A card written before the line reads as it is.
    fs::write(dir.join("a-1.json"), r#"{"id": "a-1", "state": "open"}"#).unwrap();
    assert_eq!(
        asks::read(home, "a-1"),
        Some(json!({"id": "a-1", "state": "open"}))
    );
    // A change writes it with the line, and a read takes it out again.
    asks::update(home, "a-1", |v| {
        v["state"] = json!("no");
        Ok(())
    })
    .unwrap();
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("a-1.json")).unwrap()).unwrap();
    assert_eq!(raw["format"], "gp-card 1");
    assert_eq!(
        asks::read(home, "a-1"),
        Some(json!({"id": "a-1", "state": "no"}))
    );
    // A newer gp's card is neither read nor listed.
    fs::write(
        dir.join("a-2.json"),
        r#"{"format": "gp-card 2", "id": "a-2", "state": "open"}"#,
    )
    .unwrap();
    assert_eq!(asks::read(home, "a-2"), None);
    assert!(asks::all(home).iter().all(|v| v["id"] != "a-2"));
}
