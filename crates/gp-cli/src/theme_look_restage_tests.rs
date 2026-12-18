//! The runner's restage after a theme landing (crate::serve::runner) on a
//! made-up home and games checkout: gp-cli's, since the runner is; the
//! restage is gp-theme-cli's theme_look/restage.rs.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::{Outcome, journeys};
use gp_theme_cli::theme_look::restage::approvals_dir;
use gp_theme_cli::theme_look::restage::tests::{card, git, land, theme_files};
use gp_theme_cli::theme_look::stage::{MARK, stage};

/// The row restage-copy-after-a-theme-landing's measure: on a made-up
/// home and games checkout, a landed model gate card that changes
/// GAME/themes/NAME leaves the page's copy equal to the repo's theme,
/// and a picture approved in the copy after that card was raised, its
/// approval card still waiting, stays in the copy with its pic line.
#[test]
fn a_theme_landing_restages_the_page_copy_keeping_open_approvals() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let games = d.path().join("games");
    let paths = crate::test_paths(&home);
    let gdir = games.join("rooftop");
    let repo = gdir.join("themes/neon");
    fs::create_dir_all(repo.join("theme/art")).unwrap();
    fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
    fs::write(
        repo.join("package.toml"),
        "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
    )
    .unwrap();
    fs::write(
        repo.join("theme/look.txt"),
        "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
    )
    .unwrap();
    fs::write(
        repo.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\n",
    )
    .unwrap();
    fs::write(repo.join("theme/art/hero.png"), b"hero one").unwrap();
    git(&games, &["init", "-q", "-b", "main"]);
    git(&games, &["add", "-A"]);
    git(&games, &["commit", "-q", "-m", "tip"]);

    // The page's copy, staged from the repo.
    let game = crate::theme_look::game_of(&gdir).unwrap();
    let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
    let o = stage(&paths, &repo, &game, true, false, &ok).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let copy = journeys::themes_root(&home).join("neon");
    let now = gp_mcp::asks::now_ms();

    // A landing that changes the theme: the copy is the repo's again.
    fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
    fs::write(
        repo.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\n",
    )
    .unwrap();
    land(&home, &games, "ask-1", now);
    let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!(done[0]["restaged"][0]["ok"], true, "{done:?}");
    assert_eq!(
        theme_files(&copy.join("theme")),
        theme_files(&repo.join("theme"))
    );
    // Each card once.
    assert!(crate::serve::runner::restage_after_landings(&paths, &games, now).is_empty());

    // A picture approved in the copy, its card waiting.
    fs::write(copy.join("theme/art/cook.png"), b"the approved cook").unwrap();
    fs::write(
        copy.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n",
    )
    .unwrap();
    let approval = approvals_dir(&home).join("rooftop/neon/R01-1.patch");
    fs::create_dir_all(approval.parent().unwrap()).unwrap();
    fs::write(
        &approval,
        "diff --git a/rooftop/themes/neon/theme/art.txt b/rooftop/themes/neon/theme/art.txt\n--- a/rooftop/themes/neon/theme/art.txt\n+++ b/rooftop/themes/neon/theme/art.txt\n@@ -1,3 +1,4 @@\n gp-art 1\n pic hero art/hero.png 16 16 0 0\n room sign\n+pic cook art/cook.png 16 16 0 0\ndiff --git a/rooftop/themes/neon/theme/art/cook.png b/rooftop/themes/neon/theme/art/cook.png\nnew file mode 100644\n--- /dev/null\n+++ b/rooftop/themes/neon/theme/art/cook.png\n@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:00\n+size 17\n",
    )
    .unwrap();
    card(
        &home,
        "ask-2",
        json!({"state": "open", "made_ms": now, "argv": ["--patch", approval, "--message", "m"]}),
    );

    // Another landing (a worker's): the repo's change comes, and the
    // approval stays.
    fs::write(repo.join("theme/art/hero.png"), b"hero three").unwrap();
    land(&home, &games, "ask-3", now);
    let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
    assert_eq!(
        done[0]["restaged"][0]["carried"],
        json!(["ask-2"]),
        "{done:?}"
    );
    assert_eq!(
        fs::read(copy.join("theme/art/hero.png")).unwrap(),
        b"hero three"
    );
    assert_eq!(
        fs::read(copy.join("theme/art/cook.png")).unwrap(),
        b"the approved cook"
    );
    assert_eq!(
        fs::read_to_string(copy.join("theme/art.txt")).unwrap(),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\nroom sign\npic cook art/cook.png 16 16 0 0\n"
    );
    // The copy as it was is kept.
    assert!(
        journeys::themes_root(&home)
            .join(".restaged/neon/theme/art/cook.png")
            .is_file()
    );
}

/// A landing keeps the copy's own work that no card names (owner
/// 2026-12-04: ET04's landing took the pour, the cheerleader and the
/// guests' arms out of a theme's copy): a new picture, a picture the
/// repo didn't change, the lines it added and took out, all beside the
/// landing's own change; a picture both changed is the repo's, named.
#[test]
fn a_landing_keeps_the_copys_own_work() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let games = d.path().join("games");
    let paths = crate::test_paths(&home);
    let gdir = games.join("rooftop");
    let repo = gdir.join("themes/neon");
    fs::create_dir_all(repo.join("theme/art")).unwrap();
    fs::write(gdir.join(gp_model::MODEL_FILE), "").unwrap();
    fs::write(
        repo.join("package.toml"),
        "[package]\nname = \"shop/neon\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Neon\"\nlicense = \"CC0-1.0\"\n",
    )
    .unwrap();
    fs::write(
        repo.join("theme/look.txt"),
        "gp-look 1\nid neon\ntitle Neon\nart art.txt\n",
    )
    .unwrap();
    fs::write(
        repo.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/stream.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\n",
    )
    .unwrap();
    for (f, b) in [
        ("hero", "hero one"),
        ("stream", "stream"),
        ("cook", "cook one"),
        ("sign", "sign one"),
    ] {
        fs::write(repo.join(format!("theme/art/{f}.png")), b).unwrap();
    }
    git(&games, &["init", "-q", "-b", "main"]);
    git(&games, &["add", "-A"]);
    git(&games, &["commit", "-q", "-m", "tip"]);
    let game = crate::theme_look::game_of(&gdir).unwrap();
    let ok = |_: &Path| Ok(Outcome::ok(json!({"findings": []}), "fine".into()));
    assert_eq!(
        stage(&paths, &repo, &game, true, false, &ok).unwrap().exit,
        0
    );
    let copy = journeys::themes_root(&home).join("neon");
    let now = gp_mcp::asks::now_ms();

    // The copy's own work: a new picture with its line, the tap's line
    // swapped for another, the sign repainted, the cook repainted.
    fs::write(copy.join("theme/art/pour.png"), b"the pour").unwrap();
    fs::write(copy.join("theme/art/sign.png"), b"sign two").unwrap();
    fs::write(copy.join("theme/art/cook.png"), b"cook mine").unwrap();
    fs::write(
        copy.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/pour.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\n",
    )
    .unwrap();

    // A landing: the hero and the cook repainted, a room line added.
    fs::write(repo.join("theme/art/hero.png"), b"hero two").unwrap();
    fs::write(repo.join("theme/art/cook.png"), b"cook theirs").unwrap();
    fs::write(
        repo.join("theme/art.txt"),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/stream.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\nroom sign\n",
    )
    .unwrap();
    land(&home, &games, "ask-1", now);
    let done = crate::serve::runner::restage_after_landings(&paths, &games, now);
    assert_eq!(done[0]["restaged"][0]["ok"], true, "{done:?}");

    let read = |f: &str| fs::read(copy.join("theme").join(f)).unwrap();
    assert_eq!(read("art/hero.png"), b"hero two");
    assert_eq!(read("art/pour.png"), b"the pour");
    assert_eq!(read("art/sign.png"), b"sign two");
    assert_eq!(read("art/cook.png"), b"cook theirs");
    assert_eq!(
        String::from_utf8(read("art.txt")).unwrap(),
        "gp-art 1\npic hero art/hero.png 16 16 0 0\npic tap art/pour.png 16 16 0 0\npic cook art/cook.png 16 16 0 0\nroom sign\n"
    );
    let said = done[0]["restaged"][0].to_string();
    assert!(said.contains("art/cook.png"), "{said}");
    // The next restage starts from the new tip, so the copy's work
    // isn't taken for the repo's.
    let mark: Value = serde_json::from_slice(&fs::read(copy.join(MARK)).unwrap()).unwrap();
    assert_eq!(
        mark["commit"].as_str().unwrap(),
        git(&games, &["rev-parse", "HEAD"]).trim()
    );
}
