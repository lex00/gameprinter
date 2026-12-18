use super::*;
use crate::registry::{Writing, open, publish_cmd, reindex_cmd};
use gp_package::registry::{Signer, init};
use std::path::PathBuf;

/// A made-up package, published into a registry folder, then fetched into
/// a folder of its own as gp game fetch writes it (its files, and one the
/// fetch added beside them).
fn published() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let reg = d.path().join("registry");
    let pkg = d.path().join("hop");
    fs::create_dir_all(pkg.join("play")).unwrap();
    fs::write(
        pkg.join("package.toml"),
        "[package]\nname = \"acme/hop\"\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = \"Hop\"\n",
    )
    .unwrap();
    fs::write(
        pkg.join("model.toml"),
        "[model]\nname = \"hop\"\njump = 3\n",
    )
    .unwrap();
    fs::write(pkg.join("play/sprite.bin"), [0u8, 1, 2, 3]).unwrap();
    let reg_s = reg.to_string_lossy().into_owned();
    init(
        &*open(&reg_s),
        "made-up",
        &Signer::none(),
        &[],
        &[("acme".to_owned(), Vec::new())],
        "2026-01-01",
    )
    .unwrap();
    publish_cmd(
        &reg_s,
        &pkg,
        ("acme/hop", "0.1.0"),
        ("game", "Hop"),
        &[],
        None,
        Writing::default(),
    )
    .unwrap();
    reindex_cmd(
        &reg_s,
        (&["acme/hop@0.1.0".to_owned()], true, &[]),
        None,
        Writing::default(),
    )
    .unwrap();
    let fetched = d.path().join("fetched");
    fs::create_dir_all(&fetched).unwrap();
    for f in ["package.toml", "model.toml"] {
        fs::copy(pkg.join(f), fetched.join(f)).unwrap();
    }
    fs::create_dir_all(fetched.join("play")).unwrap();
    fs::write(fetched.join("play/sprite.bin"), [0u8, 1, 2, 3]).unwrap();
    (d, reg, fetched)
}

fn send<'a>(dir: &'a Path, from: &'a str, gh: &'a str, dry_run: bool) -> Send<'a> {
    Send {
        dir,
        from,
        to: "acme/hop",
        id: None,
        dry_run,
        gh,
    }
}

#[test]
fn a_changed_text_file_is_sent_as_a_patch_and_lifted_or_binary_files_are_not() {
    let (_d, reg, dir) = published();
    let from = reg.to_string_lossy().into_owned();
    // Nothing changed: nothing to send.
    let o = run(&send(&dir, &from, "gh", true)).unwrap();
    assert_eq!(o.exit, 1, "{}", o.text);
    // A number changed, a picture the fetch lifted, and a binary changed.
    fs::write(
        dir.join("model.toml"),
        "[model]\nname = \"hop\"\njump = 4\n",
    )
    .unwrap();
    fs::write(dir.join("play/lifted.png"), b"\x89PNG made up").unwrap();
    fs::write(dir.join("play/sprite.bin"), [9u8, 0, 9]).unwrap();
    let o = run(&send(&dir, &from, "gh", true)).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(o.json["sent"], false);
    let body = o.json["body"].as_str().unwrap();
    assert!(
        body.contains("-jump = 3") && body.contains("+jump = 4"),
        "{body}"
    );
    assert!(body.contains("+++ b/model.toml"), "{body}");
    assert!(!body.contains("PNG"), "{body}");
    let left = o.json["left_out"].to_string();
    assert!(
        left.contains("play/lifted.png") && left.contains("play/sprite.bin"),
        "{left}"
    );
}

#[test]
fn the_send_opens_one_issue_with_gh_and_nothing_else() {
    let (d, reg, dir) = published();
    let from = reg.to_string_lossy().into_owned();
    fs::write(
        dir.join("model.toml"),
        "[model]\nname = \"hop\"\njump = 5\n",
    )
    .unwrap();
    let said = d.path().join("gh-args.txt");
    let gh = d.path().join("gh");
    fs::write(
        &gh,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\ncat > /dev/null\necho https://github.com/acme/hop/issues/7\n",
            said.display()
        ),
    )
    .unwrap();
    gp_mcp::proc::make_executable(&gh).unwrap();
    let gh_s = gh.to_string_lossy().into_owned();
    let o = run(&send(&dir, &from, &gh_s, false)).unwrap();
    assert_eq!(o.json["sent"], true, "{}", o.text);
    assert_eq!(o.json["issue"], "https://github.com/acme/hop/issues/7");
    let args = fs::read_to_string(&said).unwrap();
    assert_eq!(args.lines().count(), 1, "{args}");
    assert!(args.starts_with("issue create --repo acme/hop"), "{args}");
}

#[test]
fn a_bad_repo_is_refused() {
    let (_d, reg, dir) = published();
    let from = reg.to_string_lossy().into_owned();
    let mut s = send(&dir, &from, "gh", true);
    s.to = "acme";
    assert!(run(&s).is_err());
}

#[test]
fn contributors_are_the_verdicts_people_and_not_their_channels() {
    let d = tempfile::tempdir().unwrap();
    let theme = d.path().join("neon");
    fs::create_dir_all(&theme).unwrap();
    fs::create_dir_all(d.path().join("neon-src")).unwrap();
    fs::write(
        d.path().join("neon-src/verdicts.jsonl"),
        "{\"kind\":\"approved\",\"by\":\"page\"}\n{\"kind\":\"approved\",\"by\":\"Ana Example\"}\n{\"kind\":\"sent_back\",\"by\":\"chat\"}\n",
    )
    .unwrap();
    let mut files = BTreeMap::new();
    files.insert(
        "package.toml".to_owned(),
        b"[package]\nname = \"acme/neon\"\ncontributors = [\"Bo\"]\n".to_vec(),
    );
    files.insert(
        "theme/verdicts.jsonl".to_owned(),
        b"{\"by\":\"Cy\"}\n{\"by\":\"editor\"}\n".to_vec(),
    );
    let names = credit(
        &theme,
        &mut files,
        ("acme/neon", "0.1.0"),
        ("content", "Neon"),
    )
    .unwrap();
    assert_eq!(names, ["Bo", "Cy", "Ana Example"]);
    let t: toml::Table = String::from_utf8(files["package.toml"].clone())
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(t["package"]["contributors"].as_array().unwrap().len(), 3);
    assert_eq!(t["package"]["name"].as_str(), Some("acme/neon"));
    // Nobody to credit: package.toml left as it is, and none written.
    let bare = d.path().join("bare");
    fs::create_dir_all(&bare).unwrap();
    let mut none = BTreeMap::new();
    assert!(
        credit(&bare, &mut none, ("a/b", "0.1.0"), ("content", "B"))
            .unwrap()
            .is_empty()
    );
    assert!(none.is_empty());
}
