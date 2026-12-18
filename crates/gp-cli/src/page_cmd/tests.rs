use super::*;
use crate::registry::{Writing, open, publish_cmd, reindex_cmd};
use gp_package::registry::{Signer, init};

/// A built page as a release carries it, made up: built with the owner's
/// PostHog key, its own game and theme.
fn carried(dir: &Path) -> PathBuf {
    let p = dir.join("carried");
    fs::create_dir_all(p.join("game")).unwrap();
    fs::write(
        p.join("index.html"),
        "<!doctype html>\n<html><head><title>Rooftop</title>\n<link rel=\"stylesheet\" href=\"page.css\">\n</head><body>\n<h1 id=\"title\" class=\"sign\">Rooftop</h1>\n<p id=\"about-analytics\">This page counts visits.</p>\n<script type=\"module\" src=\"page.js\"></script>\n<script src=\"posthog.js\"></script>\n<script src=\"posthog-init.js\"></script>\n</body></html>\n",
    )
    .unwrap();
    for f in [
        "page.css",
        "page.js",
        "posthog.js",
        "posthog-init.js",
        "_headers",
    ] {
        fs::write(p.join(f), "// made up\n").unwrap();
    }
    for f in [
        "game/index.html",
        "game/install.js",
        "game/gp-registry.wasm",
    ] {
        fs::write(p.join(f), "made up").unwrap();
    }
    fs::write(
        p.join("page.json"),
        serde_json::to_string_pretty(&json!({
            "title": "Rooftop",
            "game": "acme/rooftop",
            "source": {"name": "acme-registry", "url": "https://raw.githubusercontent.com/acme/registry/main"},
            "content": "acme/harbor-lights",
            "player": "nes",
            "rom": {"kind": "nes", "game": "rooftop"},
            "howto": ["Arrows move."],
            "trademark": "Made up.",
            "analytics": {"posthog": {"key": "phc_owner", "host": "https://us.i.posthog.com"}},
        }))
        .unwrap(),
    )
    .unwrap();
    p
}

fn spec<'a>() -> Spec<'a> {
    Spec {
        source: None,
        registry: None,
        source_root: None,
        home: None,
        themes: None,
        themes_root: None,
        content: None,
        game: None,
        facts: None,
        title: None,
        link_registry: true,
        posthog: None,
    }
}

fn read_json(p: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

/// #161: a page from the carried one with a registry of the builder's own:
/// page.json says it, analytics are off and the carried key is gone, and
/// the page check passes.
#[test]
fn a_page_of_your_own_reads_your_registry_and_sends_no_analytics() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let out = d.path().join("mine");
    let o = build(
        &from,
        &out,
        &Spec {
            source: Some("https://raw.githubusercontent.com/acme/games-registry/main/"),
            themes: Some("https://raw.githubusercontent.com/acme/themes/main"),
            ..spec()
        },
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let p = read_json(&out.join("page.json"));
    assert_eq!(
        p["source"]["url"],
        "https://raw.githubusercontent.com/acme/games-registry/main"
    );
    assert_eq!(p["source"]["name"], "games-registry");
    assert_eq!(
        p["themes"]["url"],
        "https://raw.githubusercontent.com/acme/themes/main"
    );
    assert_eq!(p["link_registry"], true);
    assert!(p.get("analytics").is_none(), "{p}");
    assert_eq!(p["game"], "acme/rooftop");
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(!html.contains("posthog"), "{html}");
    assert!(!html.contains("about-analytics"), "{html}");
    assert!(!out.join("posthog.js").exists());
    assert!(o.text.contains("ok      analytics: off"), "{}", o.text);
    // Built again over itself, it is replaced; --no-link-registry turns r= off.
    build(
        &from,
        &out,
        &Spec {
            source: Some("https://raw.githubusercontent.com/acme/games-registry/main"),
            link_registry: false,
            title: Some("Acme <Games>"),
            ..spec()
        },
    )
    .unwrap();
    let p = read_json(&out.join("page.json"));
    assert!(p.get("link_registry").is_none());
    assert!(p.get("themes").is_none());
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(html.contains("<title>Acme &lt;Games&gt;</title>"), "{html}");
}

#[test]
fn analytics_are_on_only_with_the_builders_key() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let out = d.path().join("mine");
    let o = build(
        &from,
        &out,
        &Spec {
            source: Some("https://raw.githubusercontent.com/acme/registry/main"),
            posthog: Some(("phc_mine123", "https://eu.i.posthog.com/")),
            ..spec()
        },
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let p = read_json(&out.join("page.json"));
    assert_eq!(p["analytics"]["posthog"]["key"], "phc_mine123");
    assert_eq!(
        p["analytics"]["posthog"]["host"],
        "https://eu.i.posthog.com"
    );
    assert!(out.join("posthog.js").is_file());
    let Err(bad) = build(
        &from,
        &d.path().join("bad"),
        &Spec {
            source: Some("https://raw.githubusercontent.com/acme/registry/main"),
            posthog: Some(("not-a-key", "https://us.i.posthog.com")),
            ..spec()
        },
    ) else {
        panic!("a key that isn't one is refused");
    };
    assert!(bad.to_string().contains("phc_"), "{bad}");
}

#[test]
fn what_it_is_given_is_held_to_its_shape_before_anything_is_written() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let out = d.path().join("mine");
    let err = |s: Spec| match build(&from, &out, &s) {
        Err(e) => e.to_string(),
        Ok(o) => panic!("built: {}", o.text),
    };
    // No --source: the carried page's own registry, kept as it is.
    let o = build(&from, &out, &spec()).unwrap();
    assert_eq!(
        read_json(&out.join("page.json"))["source"]["url"],
        "https://raw.githubusercontent.com/acme/registry/main"
    );
    assert_eq!(o.exit, 0, "{}", o.text);
    fs::remove_dir_all(&out).unwrap();
    assert!(
        err(Spec {
            source: Some("http://example.com/reg"),
            ..spec()
        })
        .contains("https")
    );
    assert!(
        err(Spec {
            source: Some("https://example.com/reg"),
            game: Some("acme/other"),
            ..spec()
        })
        .contains("--facts")
    );
    assert!(!out.exists());
    // A folder of other files is not replaced.
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("notes.txt"), "mine").unwrap();
    assert!(
        err(Spec {
            source: Some("https://example.com/reg"),
            ..spec()
        })
        .contains("no page.json")
    );
    assert!(out.join("notes.txt").is_file());
}

/// A registry folder holding acme/hop, a game whose play/page.json plays
/// it from its own pictures.
fn registry_with_a_game(dir: &Path) -> PathBuf {
    let reg = dir.join("reg");
    let spec = reg.display().to_string();
    init(
        &*open(&spec),
        "acme-registry",
        &Signer::none(),
        &[],
        &[("acme".to_owned(), Vec::new())],
        "2026-01-01",
    )
    .unwrap();
    let pkg = dir.join("hop");
    fs::create_dir_all(pkg.join("play")).unwrap();
    fs::write(
        pkg.join("package.toml"),
        "[package]\nname = \"acme/hop\"\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = \"Hop\"\n",
    )
    .unwrap();
    fs::write(
        pkg.join("play/page.json"),
        serde_json::to_string(&json!({
            "format": 1, "title": "Hop", "player": "own",
            "rom": {"kind": "none", "game": "hop"},
            "howto": ["Jump with X."], "made_by": "Acme",
        }))
        .unwrap(),
    )
    .unwrap();
    publish_cmd(
        &spec,
        &pkg,
        ("acme/hop", "0.1.0"),
        ("game", "Hop"),
        &[],
        None,
        Writing::default(),
    )
    .unwrap();
    reindex_cmd(
        &spec,
        (&["acme/hop@0.1.0".to_owned()], true, &[]),
        None,
        Writing::default(),
    )
    .unwrap();
    reg
}

/// #162: one game hosted in one folder: the page and the registry beside
/// it, the page's source the folder itself, its own game the registry's,
/// and the check reads the registry as a page does.
#[test]
fn one_game_is_hosted_in_one_folder_with_no_registry_repo() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let reg = registry_with_a_game(d.path());
    let out = d.path().join("site");
    let o = build(
        &from,
        &out,
        &Spec {
            registry: Some(&reg),
            game: Some("acme/hop"),
            ..spec()
        },
    )
    .unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let p = read_json(&out.join("page.json"));
    assert_eq!(p["source"]["url"], ".");
    assert_eq!(p["source"]["name"], "acme-registry");
    assert_eq!(p["game"], "acme/hop");
    assert_eq!(p["title"], "Hop");
    assert_eq!(p["rom"]["kind"], "none");
    assert_eq!(p["made_by"], "Acme");
    assert!(
        p.get("trademark").is_none(),
        "the carried game's line is gone"
    );
    assert!(
        p["content"].is_null(),
        "the carried theme is the carried game's"
    );
    assert!(out.join("registry.toml").is_file());
    assert!(out.join("catalog.toml").is_file());
    assert!(
        o.text
            .contains("ok      registry: in the folder, listing acme/hop"),
        "{}",
        o.text
    );
    // A game the registry doesn't list is refused.
    let Err(err) = build(
        &from,
        &d.path().join("other"),
        &Spec {
            registry: Some(&reg),
            game: Some("acme/other"),
            ..spec()
        },
    ) else {
        panic!("a game the registry doesn't list is refused");
    };
    assert!(err.to_string().contains("lists no acme/other"), "{err}");
}

#[test]
fn the_check_fails_a_page_with_a_key_and_no_library_or_files_missing() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let out = d.path().join("mine");
    build(
        &from,
        &out,
        &Spec {
            source: Some("https://example.com/reg"),
            ..spec()
        },
    )
    .unwrap();
    fs::remove_file(out.join("page.css")).unwrap();
    fs::write(out.join("posthog.js"), "").unwrap();
    let c = check(&out).unwrap();
    assert_eq!(c.exit, 1);
    assert!(c.text.contains("FAILED  index.html"), "{}", c.text);
    assert!(c.text.contains("FAILED  analytics"), "{}", c.text);
}

/// #187: the host road's deploy uploads the folder the build wrote (the
/// BUNDLE_DIR it once dropped), and only once the page passes its check.
#[test]
fn a_deploy_uploads_the_folder_the_build_wrote() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let out = d.path().join("mine");
    build(
        &from,
        &out,
        &Spec {
            source: Some("https://example.com/reg"),
            ..spec()
        },
    )
    .unwrap();
    let log = d.path().join("npx-args");
    let npx = d.path().join("npx");
    fs::write(
        &npx,
        format!(
            "#!/bin/sh\necho \"$@\" > {}\necho 'Deployed https://mine.acme.workers.dev'\n",
            log.display()
        ),
    )
    .unwrap();
    gp_mcp::proc::make_executable(&npx).unwrap();
    let npx = npx.display().to_string();
    let dry = deploy_with(&out, "mine", true, &npx).unwrap();
    assert_eq!(dry.json["uploaded"], false);
    assert!(!log.exists(), "a dry run runs nothing");
    let o = deploy_with(&out, "mine", false, &npx).unwrap();
    assert_eq!(o.json["address"], "https://mine.acme.workers.dev");
    let args = fs::read_to_string(&log).unwrap();
    assert!(
        args.contains(&format!("deploy --assets {} --name mine", out.display())),
        "{args}"
    );
    assert!(deploy_with(&out, "Not A Name", true, &npx).is_err());
    // A page that fails its check is not uploaded.
    fs::remove_file(out.join("game/install.js")).unwrap();
    fs::remove_file(&log).unwrap();
    let o = deploy_with(&out, "mine", false, &npx).unwrap();
    assert_eq!(o.exit, 1);
    assert!(!log.exists());
}

/// #285: OUT is cleared before the copy, so an OUT that is, holds or is
/// inside the source page or the registry is refused and nothing is lost.
#[test]
fn a_build_never_clears_its_own_source_or_registry() {
    let d = tempfile::tempdir().unwrap();
    let from = carried(d.path());
    let reg = registry_with_a_game(d.path());
    let refused = |out: &Path, s: Spec| match build(&from, out, &s) {
        Err(e) => e.to_string(),
        Ok(o) => panic!("built in {}: {}", out.display(), o.text),
    };
    for out in [from.clone(), d.path().to_owned(), from.join("game")] {
        let e = refused(&out, spec());
        assert!(e.contains("--from"), "{e}");
    }
    for out in [reg.clone(), reg.join("packages")] {
        let e = refused(
            &out,
            Spec {
                registry: Some(&reg),
                ..spec()
            },
        );
        assert!(e.contains("--registry"), "{e}");
    }
    // A path through a link to the source is the source.
    #[cfg(unix)]
    {
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&from, &link).unwrap();
        assert!(refused(&link, spec()).contains("--from"));
    }
    assert!(from.join("page.json").is_file() && from.join("game/install.js").is_file());
    assert!(reg.join("registry.toml").is_file());
    // A folder beside both is built.
    let o = build(&from, &d.path().join("mine"), &spec()).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
}
