use super::*;

#[test]
fn a_github_remote_by_any_of_its_spellings() {
    let want = Some(("acme".to_owned(), "harbor-registry".to_owned()));
    for url in [
        "https://github.com/acme/harbor-registry",
        "https://github.com/acme/harbor-registry.git",
        "https://github.com/acme/harbor-registry/",
        "git@github.com:acme/harbor-registry.git",
        "ssh://git@github.com/acme/harbor-registry.git",
    ] {
        assert_eq!(github_of(url), want, "{url}");
    }
    for url in [
        "/tmp/acme-registry.git",
        "https://gitlab.com/acme/harbor-registry",
        "https://github.com/acme",
        "https://github.com/acme/harbor/registry",
        "https://github.com/acme/<x>",
    ] {
        assert_eq!(github_of(url), None, "{url}");
    }
}

#[test]
fn the_raw_address() {
    assert_eq!(
        raw_of("acme", "harbor-registry", "main"),
        "https://raw.githubusercontent.com/acme/harbor-registry/main"
    );
}

#[test]
fn with_no_registry_yet_the_first_step_is_the_repo() {
    let o = host(&HostArgs {
        dir: None,
        github: None,
        theme: Some("acme/harbor-lights"),
        theme_dir: None,
        game: Some("acme/rooftop"),
    })
    .unwrap();
    assert_eq!(o.json["stage"]["n"], 1, "{}", o.text);
    assert_eq!(o.json["next"]["who"], "person");
    assert_eq!(o.json["raw"], Value::Null);
    assert_eq!(o.json["steps"].as_array().unwrap().len(), 7);
    // Every step that writes to the outside world says to ask first.
    for s in o.json["steps"].as_array().unwrap() {
        let writes = s["cli"].as_array().unwrap().iter().any(|c| {
            let c = c.as_str().unwrap();
            [
                "init",
                "grant",
                "copy",
                "publish",
                "reindex",
                "page deploy",
                "gh repo create",
            ]
            .iter()
            .any(|w| c.contains(w))
        });
        if writes {
            assert_eq!(s["asks_first"], true, "{s}");
        }
    }
}

/// #187: the page of one's own is built and uploaded from the same folder
/// (the deploy once dropped the release check's BUNDLE_DIR), and the link
/// on the public page names the registry with r=.
#[test]
fn the_page_is_deployed_from_the_folder_it_is_built_in_and_the_link_names_the_registry() {
    let o = host(&HostArgs {
        dir: None,
        github: None,
        theme: Some("acme/harbor-lights"),
        theme_dir: None,
        game: Some("acme/rooftop"),
    })
    .unwrap();
    let steps = o.json["steps"].as_array().unwrap();
    let cli: Vec<&str> = steps[6]["cli"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let built = cli
        .iter()
        .find_map(|c| c.strip_prefix("gp page build "))
        .and_then(|c| c.split_whitespace().next())
        .unwrap();
    for c in cli.iter().filter(|c| c.starts_with("gp page deploy")) {
        assert_eq!(c.split_whitespace().nth(3), Some(built), "{c}");
    }
    let link = steps[5]["cli"][0].as_str().unwrap();
    assert!(
        link.contains("p?g=acme/rooftop&c=acme/harbor-lights&r=https://raw.githubusercontent.com/OWNER/REPO/main"),
        "{link}"
    );
}

/// #187: every place that describes sharing a theme says the same thing,
/// word for word: the road, host_your_own's description, the theme
/// journey's share step, the site's pages and the docs.
#[test]
fn every_place_describing_theme_sharing_says_the_same_thing() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut places: Vec<(String, String)> = [
        "docs/host-your-own.md",
        "docs/web.md",
        "site/src/content/docs/host-your-own.md",
        "site/src/content/docs/themes.md",
    ]
    .iter()
    .map(|f| {
        (
            (*f).to_owned(),
            std::fs::read_to_string(repo.join(f)).unwrap_or_default(),
        )
    })
    .collect();
    places.push((
        "host_your_own's description".into(),
        gp_mcp::host::host_description().to_owned(),
    ));
    let o = host(&HostArgs {
        dir: None,
        github: None,
        theme: None,
        theme_dir: None,
        game: None,
    })
    .unwrap();
    places.push(("gp registry host".into(), o.text));
    places.push((
        "the theme journey's share step".into(),
        crate::journeys::share_step(),
    ));
    let wrong: Vec<&str> = places
        .iter()
        .filter(|(_, t)| !t.replace('\n', " ").contains(THEME_SHARING))
        .map(|(n, _)| n.as_str())
        .collect();
    assert!(
        wrong.is_empty(),
        "these don't quote registry_host::THEME_SHARING word for word: {wrong:?}"
    );
}
