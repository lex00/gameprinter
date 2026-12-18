//! A ROM theme's ladder on a made-up theme (crate::theme_catalogue's, in
//! a made-up games checkout and home in a temp folder): no ROM, no call.

use std::collections::BTreeMap;
use std::fs;

use gp_mcp::pose::Kept;
use gp_mcp::{element, layers};
use serde_json::json;

use super::*;
use crate::theme_catalogue::tests as cat;
use crate::theme_element::ElementCmd;

const G: &str = "mosshop";
const T: &str = "hilltop";

/// The catalogue's made-up theme where gp finds a theme: the games
/// checkout's GAME/themes/THEME/theme and THEME-src, and the run folder
/// in the home.
///
/// Eight pictures: two approved poses (hero, pose R01, a complete recipe;
/// guest, pose R02, whose recipe's settings and gp are unknown and whose
/// look is R01), an item with an approved prompt record (lamp), a
/// building block whose input changed (tile), one a script makes (sign),
/// two adopted pictures (wall; shelf, whose record says item) and one
/// with no record (cup).
struct Made {
    _d: tempfile::TempDir,
    paths: Paths,
    games: PathBuf,
    theme: PathBuf,
    src: PathBuf,
    run: PathBuf,
}

fn made() -> Made {
    let d = tempfile::tempdir().unwrap();
    let (theme0, src0, run0) = cat::made_up(d.path());
    let paths = cat::paths(d.path());
    let games = d.path().join("games");
    let themes = games.join(G).join("themes");
    let (theme, src) = folders(&games, G, T);
    let run = pose::run_dir(&paths.home, G, T);
    fs::create_dir_all(themes.join(T)).unwrap();
    fs::create_dir_all(run.parent().unwrap()).unwrap();
    fs::write(games.join(G).join("package.toml"), "").unwrap();
    fs::rename(theme0, &theme).unwrap();
    fs::rename(src0, &src).unwrap();
    fs::rename(run0, &run).unwrap();
    Made {
        _d: d,
        paths,
        games,
        theme,
        src,
        run,
    }
}

impl Made {
    fn ladder(&self) -> Ladder {
        derive(&self.paths, &self.games, G, T, None).unwrap()
    }

    /// Sets whether pose `cell` is approved.
    fn approve(&self, cell: &str, on: bool) {
        let mut r = pose::read(&self.run, cell).unwrap();
        r.approved = on;
        pose::write(&self.run, &r).unwrap();
    }

    /// An adopted record for every picture that has none.
    fn adopt_the_rest(&self) {
        let cmd = ElementCmd::Adopt {
            game: G.into(),
            theme: T.into(),
            files: Vec::new(),
            id: None,
            why: None,
            made_by: None,
            class: None,
            note: None,
            all_unrecorded: true,
            plan: None,
            write: true,
            src: Some(self.src.clone()),
            theme_dir: Some(self.theme.clone()),
        };
        assert_eq!(
            crate::theme_element::run(&cmd, &self.paths).unwrap().exit,
            0
        );
    }

    /// The guest's recipe with its settings known, so that only gp's
    /// version is unknown.
    fn guest_lacks_only_gp(&self) {
        let mut r = pose::read(&self.run, "R02").unwrap();
        let a = r.approved_recipe.as_mut().unwrap();
        a.settings = Kept::Is(BTreeMap::from([("ratio".to_owned(), "1:1".to_owned())]));
        assert_eq!(a.unknown(), ["gp"]);
        pose::write(&self.run, &r).unwrap();
    }
}

fn stage<'a>(l: &'a Ladder, key: &str) -> &'a Stage {
    l.stages
        .iter()
        .find(|s| s.key == key)
        .unwrap_or_else(|| panic!("no stage {key}"))
}

/// GitHub issue 101: an approved pose kept as approved by decision is
/// done in Recipes and Rebuilds, each with a count of its own, though its
/// recipe has unknown fields; a pose picture stale only by what the
/// decision was made against is not stale in Stale, with its own count.
/// Without a decision each stage counts as before. A change after the
/// decision (the look's pose picks another picture; a layer's words
/// change) makes the pose not done again in all three, and so does
/// approving the pose with another picture.
#[test]
fn a_pose_kept_as_approved_is_done_in_recipes_stale_and_rebuilds_while_its_decision_stands() {
    let m = made();
    m.adopt_the_rest();
    // The look's pose picked another picture since the guest's.
    let mut look = pose::read(&m.run, "R01").unwrap();
    let first_pick = std::mem::replace(&mut look.picked, "b".repeat(64));
    pose::write(&m.run, &look).unwrap();
    let keep = |cells: &[&str], remove: bool| {
        let cmd = crate::theme_pose::PoseCmd::Keep {
            game: G.into(),
            theme: T.into(),
            cells: cells.iter().map(|c| (*c).to_owned()).collect(),
            why: (!remove).then(|| "The approved one reads better.".to_owned()),
            by: None,
            date: (!remove).then(|| "2026-12-02".to_owned()),
            remove,
            write: true,
            src: Some(m.src.clone()),
        };
        let o = crate::theme_pose::run(&cmd, &m.paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
    };
    let note = |l: &Ladder, key: &str| {
        stage(l, key)
            .notes
            .iter()
            .find(|n| n.contains("kept as approved by decision"))
            .cloned()
    };

    // No decision: the guest is not done in any of the three.
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert_eq!(
        stage(&l, "recipes").not_done,
        ["pose R02: unknown settings, gp"]
    );
    let stale_before = at(&l, "stale");
    assert!(!stale_before.2);
    assert!(
        stage(&l, "stale")
            .not_done
            .iter()
            .any(|n| n.contains("guest")),
        "{:?}",
        stage(&l, "stale").not_done
    );
    let rebuilds_before = at(&l, "rebuilds");
    assert!(
        stage(&l, "rebuilds")
            .not_done
            .iter()
            .any(|n| n.contains("guest"))
    );
    for key in ["recipes", "stale", "rebuilds"] {
        assert_eq!(note(&l, key), None, "{key}");
    }

    // Kept as approved: done in each, with its own count.
    keep(&["R02"], false);
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (2, 2, true));
    assert_eq!(
        note(&l, "recipes").as_deref(),
        Some("1 is kept as approved by decision, and counted done")
    );
    assert_eq!(
        at(&l, "stale"),
        (stale_before.0 + 1, stale_before.1, stale_before.2)
    );
    assert!(
        !stage(&l, "stale")
            .not_done
            .iter()
            .any(|n| n.contains("guest"))
    );
    assert_eq!(
        note(&l, "stale").as_deref(),
        Some(
            "1 pose picture is kept as approved by decision against what changed before it, and counted not stale"
        )
    );
    assert_eq!(
        at(&l, "rebuilds"),
        (rebuilds_before.0 + 1, rebuilds_before.1, false)
    );
    assert!(
        !stage(&l, "rebuilds")
            .not_done
            .iter()
            .any(|n| n.contains("guest"))
    );
    assert_eq!(
        note(&l, "rebuilds").as_deref(),
        Some("1 pose picture is kept as approved by decision, and counted done")
    );

    // The look's pose picks yet another picture, after the decision: the
    // guest is not done in any of the three again, and Stale says what
    // the decision was made against.
    look.picked = "c".repeat(64);
    pose::write(&m.run, &look).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert_eq!(at(&l, "stale"), stale_before);
    assert_eq!(at(&l, "rebuilds"), rebuilds_before);
    assert!(
        stage(&l, "stale").not_done.iter().any(|n| n.contains(
            "the decision by owner on 2026-12-02 to keep its approved picture was made against the earlier one"
        )),
        "{:?}",
        stage(&l, "stale").not_done
    );
    for key in ["recipes", "stale", "rebuilds"] {
        assert_eq!(note(&l, key), None, "{key}");
    }

    // The look as it first was, and the guest kept again with nothing
    // stale: done in Recipes and Rebuilds, and Stale has no pose to note.
    look.picked = first_pick;
    pose::write(&m.run, &look).unwrap();
    keep(&["R02"], true);
    keep(&["R02"], false);
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (2, 2, true));
    assert_eq!(note(&l, "stale"), None);
    let stale_clean = at(&l, "stale");
    assert_eq!(stale_clean.0, stale_before.0 + 1);
    // A layer's words change after the decision: stale again, and not
    // done in Recipes.
    let words = layers::read(&m.run).unwrap().theme.global;
    layers::save(&m.run, "global", "Dim pixel art.", "person").unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert!(at(&l, "stale").0 < stale_clean.0);
    assert!(
        stage(&l, "stale")
            .not_done
            .iter()
            .any(|n| n.contains("layer global changed since the decision was made")),
        "{:?}",
        stage(&l, "stale").not_done
    );
    layers::save(&m.run, "global", &words, "person").unwrap();
    assert_eq!(at(&m.ladder(), "recipes"), (2, 2, true));

    // Approved with another picture: the decision is not counted.
    let mut r = pose::read(&m.run, "R02").unwrap();
    r.picked = "d".repeat(64);
    pose::write(&m.run, &r).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert_eq!(at(&l, "rebuilds"), rebuilds_before);
    for key in ["recipes", "stale", "rebuilds"] {
        assert_eq!(note(&l, key), None, "{key}");
    }
}

/// A stage's count and whether it is finished.
fn at(l: &Ladder, key: &str) -> (usize, usize, bool) {
    let s = stage(l, key);
    assert!(s.measured, "{key} is not measured");
    (s.done, s.total, s.finished)
}

fn first(l: &Ladder) -> &str {
    l.first_unfinished.as_deref().unwrap_or("none")
}

fn next(l: &Ladder) -> &Next {
    l.next.as_ref().expect("a next step")
}

/// GitHub issue 116, landing 2: the made-up theme taken up the ladder a
/// stage at a time. At each point the first unfinished stage, its count
/// and its one step (who, the command or the page, why) are what the
/// theme's data gives, and the stages before it are done.
#[test]
fn a_theme_at_each_point_up_the_ladder_gives_its_first_unfinished_stage_count_and_step() {
    let m = made();

    // As made: one picture has no record.
    let l = m.ladder();
    assert_eq!(l.subject, "mosshop/hilltop");
    assert_eq!(l.kind, "rom theme");
    assert_eq!(
        l.stages.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
        STAGES.map(|(k, _)| k)
    );
    assert_eq!(first(&l), "catalogue");
    assert_eq!(at(&l, "catalogue"), (7, 8, false));
    assert_eq!(stage(&l, "catalogue").not_done, ["art/cup.png: no record"]);
    assert_eq!(
        stage(&l, "catalogue").notes,
        ["2 pose, 2 item, 2 building block, 1 of unknown class with an adopted record"]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.cli.as_deref(),
        Some(
            "gp theme element new mosshop hilltop ID --kind derived --out FILE --write, or gp theme element adopt mosshop hilltop FILE --write"
        )
    );
    assert_eq!(
        n.why,
        "1 picture art.txt draws has no record, so nothing says what made it; the first is art/cup.png."
    );
    // Only an unfinished stage has a step, and the ladder's is the first's.
    assert_eq!(stage(&l, "catalogue").next.as_ref(), Some(n));
    assert!(stage(&l, "look").next.is_none());

    // The cup adopted: every picture has a record. The look anchor not
    // approved: no character has an approved look.
    m.adopt_the_rest();
    m.approve("R01", false);
    let l = m.ladder();
    assert_eq!(at(&l, "catalogue"), (8, 8, true));
    assert_eq!(first(&l), "look");
    assert_eq!(at(&l, "look"), (0, 2, false));
    assert_eq!(
        stage(&l, "look").not_done,
        [
            "guest: its look anchor, pose R01, is not approved",
            "hero: its look anchor, pose R01, is not approved"
        ]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Person);
    assert_eq!(
        n.says,
        "Approve guest's look anchor, pose R01: GENERATE, pick a candidate, APPROVE."
    );
    assert_eq!(n.cli, None);
    assert_eq!(
        n.page.as_deref(),
        Some("gp serve's page for mosshop with the theme hilltop picked: POSES, pose R01")
    );
    assert!(
        n.why.ends_with("0 of 2 characters have an approved one."),
        "{}",
        n.why
    );

    // The anchor approved and its follower not: the look is decided, a
    // pose's picture is open.
    m.approve("R01", true);
    m.approve("R02", false);
    let l = m.ladder();
    assert_eq!(at(&l, "look"), (2, 2, true));
    assert_eq!(first(&l), "characters");
    assert_eq!(at(&l, "characters"), (1, 2, false));
    assert_eq!(
        stage(&l, "characters").not_done,
        ["art/guest.png (pose R02): not approved"]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Person);
    assert_eq!(
        n.says,
        "Approve pose R02: GENERATE, pick a candidate, APPROVE."
    );
    assert!(n.page.as_deref().unwrap().ends_with("POSES, pose R02"));
    // Only approved poses have a recipe to ask for.
    assert_eq!(at(&l, "recipes"), (1, 1, true));

    // Both approved: the guest's recipe lacks its settings and gp.
    m.approve("R02", true);
    let l = m.ladder();
    assert_eq!(at(&l, "characters"), (2, 2, true));
    assert_eq!(first(&l), "recipes");
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert_eq!(
        stage(&l, "recipes").not_done,
        ["pose R02: unknown settings, gp"]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Gp);
    assert_eq!(
        n.cli.as_deref(),
        Some("gp theme pose recipe-fill mosshop hilltop --write")
    );
    assert_eq!(
        n.why,
        "1 of 2 approved poses' recipes lack more than gp's version; the first is pose R02: unknown settings, gp."
    );

    // The settings known: the recipes are done, and an item is adopted.
    m.guest_lacks_only_gp();
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (2, 2, true));
    assert_eq!(first(&l), "items");
    assert_eq!(at(&l, "items"), (1, 2, false));
    assert_eq!(
        stage(&l, "items").not_done,
        ["art/shelf.png (element shelf): its record's source is adopted, not a prompt"]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.cli.as_deref(),
        Some(
            "gp theme element new mosshop hilltop shelf --kind prompt --like art/shelf.png --write, then gp theme element generate mosshop hilltop shelf, then gp theme element candidates mosshop hilltop shelf, then gp theme element approve mosshop hilltop shelf --write"
        )
    );
    assert!(
        n.says
            .starts_with("Give item shelf a prompt record in place of the one it has"),
        "{}",
        n.says
    );

    // The shelf no item, and the lamp's prompt record not approved: the
    // step makes it and approves a candidate.
    let mut shelf = element::read(&m.src, "shelf").unwrap();
    shelf.class = None;
    element::write(&m.src, &shelf).unwrap();
    let lamp = element::read(&m.src, "lamp").unwrap();
    let mut open = lamp.clone();
    open.approved = None;
    element::write(&m.src, &open).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "items"), (0, 1, false));
    assert_eq!(
        stage(&l, "items").not_done,
        ["art/lamp.png (element lamp): its prompt record is not approved"]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.cli.as_deref(),
        Some(
            "gp theme element generate mosshop hilltop lamp, then gp theme element candidates mosshop hilltop lamp, then gp theme element approve mosshop hilltop lamp --write"
        )
    );
    assert!(n.says.contains("asks for the person's yes"), "{}", n.says);

    // The lamp approved as it was: the building blocks do not rebuild.
    element::write(&m.src, &lamp).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "items"), (1, 1, true));
    assert_eq!(first(&l), "blocks");
    assert_eq!(at(&l, "blocks"), (0, 2, false));
    let left = &stage(&l, "blocks").not_done;
    assert!(
        left[0].starts_with("art/tile.png (element tile): differs: 64 pixels differ (100%)"),
        "{left:?}"
    );
    assert!(
        left[1].starts_with("art/sign.png (element sign): recorded: its script was not run"),
        "{left:?}"
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.cli.as_deref(),
        Some("gp theme element build mosshop hilltop tile")
    );
    // The tile's input as it was at its build: it rebuilds, and the
    // script's picture is the one left, with the step that runs a script.
    fs::copy(m.theme.join("art/tile.png"), m.src.join("swatch.png")).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "blocks"), (1, 2, false));
    let n = next(&l);
    assert_eq!(
        n.cli.as_deref(),
        Some("gp theme element check mosshop hilltop --only sign --run-scripts")
    );
    assert!(n.says.contains("asks for the person's yes"), "{}", n.says);

    // The sign adopted in place of its script's record: the blocks are
    // done. The global words saved again: both poses were made from the
    // old ones.
    fs::remove_file(element::record_path(&m.src, "sign")).unwrap();
    m.adopt_the_rest();
    layers::save(&m.run, "global", "Soft chalk.", "person").unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "blocks"), (1, 1, true));
    assert_eq!(first(&l), "stale");
    assert_eq!(at(&l, "stale"), (6, 8, false));
    let left = &stage(&l, "stale").not_done;
    assert_eq!(left.len(), 2);
    assert!(
        left[0].starts_with(
            "art/hero.png (pose R01): layer global changed since its approved picture"
        ),
        "{left:?}"
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Person);
    assert_eq!(
        n.says,
        "Make pose R01 again with its words and look as they are now, and approve the result."
    );
    assert!(n.page.as_deref().unwrap().ends_with("POSES, pose R01"));
    assert_eq!(
        n.cli.as_deref(),
        Some("gp theme picture regenerate mosshop hilltop R01 --dry-run")
    );

    // The words as they were: nothing is stale, and what is left is the
    // pictures gp cannot make again.
    layers::save(&m.run, "global", cat::GLOBAL, "person").unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "stale"), (8, 8, true));
    assert_eq!(first(&l), "rebuilds");
    assert_eq!(at(&l, "rebuilds"), (4, 8, false));
    assert_eq!(
        stage(&l, "rebuilds").not_done,
        [
            "art/sign.png (element sign): adopted",
            "art/wall.png (element wall): adopted",
            "art/shelf.png (element shelf): adopted",
            "art/cup.png (element cup): adopted",
        ]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.cli.as_deref(),
        Some(
            "gp theme catalogue mosshop hilltop --state adopted, then gp theme element new mosshop hilltop ID --kind derived --out FILE --write, then gp theme element build mosshop hilltop ID --write; or gp theme element keep mosshop hilltop sign --why TEXT --write"
        )
    );
    assert_eq!(
        n.why,
        "4 of 8 pictures are done (4 can be made again, 0 kept as shipped by decision); the first that is not is art/sign.png: adopted."
    );
    // Seven measured stages are done, one is not, four are not measured.
    let text = crate::ladder::text(&l);
    assert!(
        text.starts_with(
            "mosshop/hilltop: a rom theme's ladder, 12 stages (7 done, 1 not done, 4 not measured yet)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("\nFirst unfinished: 8. Rebuilds, 4 of 8 pictures.\nNext (your agent): List the pictures in state adopted"),
        "{text}"
    );
}

/// GitHub issue 101, kept as shipped (the owner 2026-12-02: a picture
/// may be kept as it ships and counted, not remade). An adopted picture
/// whose record keeps the decision is done in Catalogue, Items, Building
/// blocks and Stale, each with a note of how many are kept, and in
/// Rebuilds, whose note always prints both numbers: how many can be made
/// again, and how many more are kept by decision. An adopted picture with
/// no decision is still not done, and the step names the command that
/// records one. A kept picture whose file changed since is adopted and
/// changed: not done in Items, Building blocks, Stale or Rebuilds.
#[test]
fn a_picture_kept_as_shipped_is_done_in_each_stage_and_a_changed_one_is_not() {
    let m = made();
    m.adopt_the_rest();
    m.guest_lacks_only_gp();
    fs::copy(m.theme.join("art/tile.png"), m.src.join("swatch.png")).unwrap();
    // The sign adopted, as a building block.
    fs::remove_file(element::record_path(&m.src, "sign")).unwrap();
    m.adopt_the_rest();
    let mut sign = element::read(&m.src, "sign").unwrap();
    sign.class = Some(element::Class::Block);
    element::write(&m.src, &sign).unwrap();
    let keep = |ids: &[&str]| {
        let cmd = ElementCmd::Keep {
            game: G.into(),
            theme: T.into(),
            ids: ids.iter().map(|i| (*i).to_owned()).collect(),
            why: Some("They stay as they ship.".into()),
            by: None,
            at: Some("2026-12-02".into()),
            plan: None,
            write: true,
            src: Some(m.src.clone()),
            theme_dir: Some(m.theme.clone()),
        };
        let o = crate::theme_element::run(&cmd, &m.paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
    };
    let kept_note = |l: &Ladder, key: &str| {
        stage(l, key)
            .notes
            .iter()
            .find(|n| n.contains("kept as shipped"))
            .cloned()
    };

    // No decision yet: the adopted item, block and the rest are not done.
    let l = m.ladder();
    assert_eq!(at(&l, "catalogue"), (8, 8, true));
    assert_eq!(at(&l, "items"), (1, 2, false));
    assert_eq!(at(&l, "blocks"), (1, 2, false));
    assert_eq!(at(&l, "stale"), (8, 8, true));
    assert_eq!(at(&l, "rebuilds"), (4, 8, false));
    assert_eq!(
        stage(&l, "rebuilds").notes[1..],
        [
            "4 of 8 can be made again; 0 more are kept as shipped by decision",
            "4 pictures are adopted with no decision recorded, which gp cannot make again: each counts as not done until it has a record gp can run, or gp theme element keep records the decision that it stays as it ships",
        ]
    );
    for key in ["items", "blocks", "stale"] {
        assert_eq!(kept_note(&l, key), None, "{key}");
    }

    // The shelf (an item), the sign (a block) and the wall kept.
    keep(&["shelf", "sign", "wall"]);
    let l = m.ladder();
    assert_eq!(at(&l, "catalogue"), (8, 8, true));
    assert_eq!(at(&l, "items"), (2, 2, true));
    assert_eq!(at(&l, "blocks"), (2, 2, true));
    assert_eq!(at(&l, "stale"), (8, 8, true));
    let one = "1 is kept as shipped by decision, and counted done";
    assert_eq!(kept_note(&l, "items").as_deref(), Some(one));
    assert_eq!(kept_note(&l, "blocks").as_deref(), Some(one));
    assert_eq!(
        kept_note(&l, "stale").as_deref(),
        Some("3 are kept as shipped by decision, and counted done")
    );
    assert_eq!(first(&l), "rebuilds");
    assert_eq!(at(&l, "rebuilds"), (7, 8, false));
    assert_eq!(
        stage(&l, "rebuilds").not_done,
        ["art/cup.png (element cup): adopted"]
    );
    assert_eq!(
        stage(&l, "rebuilds").notes[1..],
        [
            "4 of 8 can be made again; 3 more are kept as shipped by decision",
            "1 picture is adopted with no decision recorded, which gp cannot make again: each counts as not done until it has a record gp can run, or gp theme element keep records the decision that it stays as it ships",
        ]
    );
    let n = next(&l);
    assert_eq!(n.who, Who::Agent);
    assert_eq!(
        n.why,
        "7 of 8 pictures are done (4 can be made again, 3 kept as shipped by decision); the first that is not is art/cup.png: adopted."
    );
    assert!(
        n.cli
            .as_deref()
            .unwrap()
            .ends_with("; or gp theme element keep mosshop hilltop cup --why TEXT --write"),
        "{:?}",
        n.cli
    );
    let text = crate::ladder::text(&l);
    for line in [
        " 8. Rebuilds: 7 of 8 pictures, not done",
        "    note: 4 of 8 can be made again; 3 more are kept as shipped by decision",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line {line:?} in\n{text}"
        );
    }

    // The cup kept too: Rebuilds is done, and still prints both numbers.
    keep(&["cup"]);
    let l = m.ladder();
    assert_eq!(at(&l, "rebuilds"), (8, 8, true));
    assert_eq!(
        stage(&l, "rebuilds").notes[1..],
        ["4 of 8 can be made again; 4 more are kept as shipped by decision"]
    );
    assert_ne!(first(&l), "rebuilds");

    // The shelf's and the sign's files changed since their records: each
    // is adopted and changed, and done in none of the four.
    cat::png(&m.theme.join("art/shelf.png"), 8, 8, [7, 7, 7, 255]);
    cat::png(&m.theme.join("art/sign.png"), 8, 8, [8, 8, 8, 255]);
    let l = m.ladder();
    assert_eq!(at(&l, "catalogue"), (8, 8, true));
    assert_eq!(at(&l, "items"), (1, 2, false));
    assert_eq!(at(&l, "blocks"), (1, 2, false));
    assert_eq!(at(&l, "stale"), (6, 8, false));
    assert_eq!(at(&l, "rebuilds"), (6, 8, false));
    assert_eq!(kept_note(&l, "items"), None);
    assert_eq!(kept_note(&l, "blocks"), None);
    assert_eq!(
        stage(&l, "rebuilds").not_done,
        [
            "art/sign.png (element sign): adopted",
            "art/shelf.png (element shelf): adopted",
        ]
    );
    assert_eq!(
        stage(&l, "rebuilds").notes[1],
        "4 of 8 can be made again; 2 more are kept as shipped by decision"
    );
    let stale = &stage(&l, "stale").not_done;
    assert_eq!(stale.len(), 2, "{stale:?}");
    assert!(
        stale[0].starts_with("art/sign.png (element sign): the file changed since it was adopted"),
        "{stale:?}"
    );
}

/// The rule for gp's version: an approved pose whose recipe's only
/// unknown field is gp's version counts as done in Recipes and as one
/// that can be made again in Rebuilds, apart from the complete ones, and
/// both numbers are printed, by the ladder and by the catalogue's own
/// line. Any other unknown field blocks, and so does a picture the recipe
/// names that the run no longer has.
#[test]
fn a_recipe_that_lacks_only_gps_version_counts_with_a_note_and_both_numbers_are_printed() {
    let m = made();
    let catalogue = || {
        let v = crate::theme_catalogue::read(&m.paths, G, T, &m.theme, &m.src, None).unwrap();
        let rows = v["rows"].as_array().unwrap().clone();
        let guest = rows
            .into_iter()
            .find(|r| r["file"] == "art/guest.png")
            .unwrap();
        (v, guest)
    };
    // Settings and gp unknown: not the note's case.
    let (v, guest) = catalogue();
    assert_eq!(
        (v["remake"].as_u64(), v["remake_noted"].as_u64()),
        (Some(2), Some(0))
    );
    assert_eq!(guest["state"], "incomplete");
    assert!(guest.get("lacks_only_gp").is_none(), "{guest}");
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    assert_eq!(
        stage(&l, "recipes").notes[0],
        "strict, every field known: 1 of 2; counting the 0 whose only unknown field is gp's version: 1 of 2"
    );
    assert_eq!(at(&l, "rebuilds"), (2, 8, false));

    // Only gp unknown: counted, with the note, and both numbers.
    m.guest_lacks_only_gp();
    let (v, guest) = catalogue();
    assert_eq!(
        (v["remake"].as_u64(), v["remake_noted"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(guest["state"], "incomplete", "the strict state is kept");
    assert_eq!(guest["lacks_only_gp"], true);
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (2, 2, true));
    assert_eq!(
        stage(&l, "recipes").notes,
        [
            "strict, every field known: 1 of 2; counting the 1 whose only unknown field is gp's version: 2 of 2",
            "a recipe whose only unknown field is gp's version counts as done: a candidate made before gp kept its version never recorded it and nothing can fill it in. Any other unknown field, and a picture the recipe names that the run no longer has, blocks",
        ]
    );
    assert_eq!(at(&l, "rebuilds"), (3, 8, false));
    assert_eq!(
        stage(&l, "rebuilds").notes[0],
        "strict, as the catalogue counts complete: 2 of 8; counting the 1 pose's picture whose recipe lacks only gp's version: 3 of 8"
    );
    assert!(
        !stage(&l, "rebuilds")
            .not_done
            .iter()
            .any(|n| n.contains("guest")),
        "{:?}",
        stage(&l, "rebuilds").not_done
    );
    let text = crate::ladder::text(&l);
    for line in [
        " 4. Recipes: 2 of 2 approved poses, done",
        "    note: strict, every field known: 1 of 2; counting the 1 whose only unknown field is gp's version: 2 of 2",
        " 8. Rebuilds: 3 of 8 pictures, not done",
        "    note: strict, as the catalogue counts complete: 2 of 8; counting the 1 pose's picture whose recipe lacks only gp's version: 3 of 8",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line {line:?} in\n{text}"
        );
    }

    // The approved picture gone from the run: gp's version is no longer
    // all it lacks, and nothing fills a picture in.
    let sha = pose::read(&m.run, "R02").unwrap().picked;
    fs::remove_file(pose::picture(&m.run, "R02", &sha)).unwrap();
    let (v, guest) = catalogue();
    assert_eq!(v["remake_noted"].as_u64(), Some(0));
    assert!(guest.get("lacks_only_gp").is_none(), "{guest}");
    let l = m.ladder();
    assert_eq!(at(&l, "recipes"), (1, 2, false));
    let left = &stage(&l, "recipes").not_done;
    assert!(
        left[0].starts_with("pose R02: unknown gp; no longer there: the approved picture ("),
        "{left:?}"
    );
    // recipe-fill still has a field to try for.
    assert_eq!(stage(&l, "recipes").next.as_ref().unwrap().who, Who::Gp);
}

/// A stage nothing answers says not measured yet with what would measure
/// it, has no count and no step, and is never the first unfinished one.
/// Without a run folder the three stages that ask the poses say so too,
/// and the ladder goes on from what the catalogue alone answers.
#[test]
fn a_stage_with_no_data_says_not_measured_yet_and_what_would_measure_it() {
    let m = made();
    let l = m.ladder();
    for (key, would) in [
        (
            "sound",
            "A record with a recipe for each sound role would measure it",
        ),
        (
            "in_game",
            "Checks graded against the approved poses' candidates would measure it",
        ),
        ("played", "Reports as records and an ACCEPT on a version"),
        (
            "published",
            "A read of the index against the theme's files would measure it",
        ),
    ] {
        let s = stage(&l, key);
        assert!(!s.measured && !s.finished, "{key}");
        assert_eq!((s.done, s.total), (0, 0), "{key}");
        assert!(s.next.is_none() && s.not_done.is_empty(), "{key}");
        assert!(s.not_measured.contains(would), "{key}: {}", s.not_measured);
        assert_eq!(s.count(), "not measured yet");
    }
    let text = crate::ladder::text(&l);
    assert!(
        text.contains(
            "\n11. Played: not measured yet\n    asks: did the owner play the theme and accept this version, with no report open?\n    nothing records the owner's acceptance of a theme as played: no report is kept as data and no accept names a theme version."
        ),
        "{text}"
    );

    // No run folder: the poses' stages are not measured, with why.
    m.adopt_the_rest();
    let away = m.run.with_file_name("away");
    fs::rename(&m.run, &away).unwrap();
    let l = m.ladder();
    for key in ["look", "characters", "recipes"] {
        let s = stage(&l, key);
        assert!(!s.measured, "{key}");
        assert!(
            s.not_measured
                .starts_with("no run folder was read (neither ")
                && s.not_measured.ends_with("(pose-run), would measure it."),
            "{key}: {}",
            s.not_measured
        );
    }
    assert_eq!(at(&l, "catalogue"), (8, 8, true));
    // The first unfinished stage is the next one that is measured.
    assert_eq!(first(&l), "items");
    assert!(
        l.read[1].starts_with("no run folder (neither "),
        "{:?}",
        l.read
    );
    let text = crate::ladder::text(&l);
    assert!(
        text.starts_with(
            "mosshop/hilltop: a rom theme's ladder, 12 stages (1 done, 4 not done, 7 not measured yet)\n"
        ),
        "{text}"
    );
    // The copy an approval keeps in the source folder is read in its place.
    fs::rename(&away, m.src.join("pose-run")).unwrap();
    let l = m.ladder();
    assert_eq!(at(&l, "characters"), (2, 2, true));
    assert_eq!(first(&l), "recipes");
}

/// The JSON is the ladder the text is written from: read back from the
/// JSON alone it prints the same text, whole and as --next, and the
/// fields a page needs are there by name. Not-done things past the
/// text's cap are all in the JSON.
#[test]
fn the_json_holds_everything_the_text_says() {
    let m = made();
    let l = m.ladder();
    let v = serde_json::to_value(&l).unwrap();
    let back: Ladder = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back, l);
    assert_eq!(crate::ladder::text(&back), crate::ladder::text(&l));
    assert_eq!(
        crate::ladder::next_text(&back),
        crate::ladder::next_text(&l)
    );
    assert_eq!(v["subject"], "mosshop/hilltop");
    assert_eq!(v["first_unfinished"], "catalogue");
    assert_eq!(v["next"]["who"], "agent");
    let s = &v["stages"][0];
    assert_eq!(
        (
            &s["n"],
            &s["key"],
            &s["name"],
            &s["measured"],
            &s["done"],
            &s["total"],
            &s["unit"],
            &s["finished"]
        ),
        (
            &json!(1),
            &json!("catalogue"),
            &json!("Catalogue"),
            &json!(true),
            &json!(7),
            &json!(8),
            &json!("pictures"),
            &json!(false)
        )
    );
    assert_eq!(s["not_done"], json!(["art/cup.png: no record"]));
    assert_eq!(s["next"], v["next"]);
    assert_eq!(v["stages"][10]["measured"], false);
    assert!(
        v["stages"][10]["not_measured"]
            .as_str()
            .unwrap()
            .contains("ACCEPT")
    );
    // Every word of the text is in the JSON's strings or is a label.
    let text = crate::ladder::text(&l);
    for s in &l.stages {
        assert!(
            text.contains(&format!("{:>2}. {}: {}", s.n, s.name, s.count())),
            "{text}"
        );
        assert!(
            text.contains(&format!("    asks: {}", s.question)),
            "{text}"
        );
    }
    assert_eq!(
        crate::ladder::next_text(&l),
        "mosshop/hilltop, a rom theme: First unfinished: 1. Catalogue, 7 of 8 pictures.\nNext (your agent): Give each picture with no record one: an element's record gp can run again, or an adopted record for a picture kept as it ships.\n  in a terminal: gp theme element new mosshop hilltop ID --kind derived --out FILE --write, or gp theme element adopt mosshop hilltop FILE --write\n  why: 1 picture art.txt draws has no record, so nothing says what made it; the first is art/cup.png."
    );

    // Seven pictures with no record: the text lists five and says how
    // many more, the JSON has all seven.
    for id in ["lamp", "tile", "sign", "wall", "shelf"] {
        fs::remove_file(element::record_path(&m.src, id)).unwrap();
    }
    let mut art = fs::read_to_string(m.theme.join("art.txt")).unwrap();
    art.push_str("pic frame-8-0.png art/mug.png 16 16 0 0\n");
    fs::write(m.theme.join("art.txt"), art).unwrap();
    cat::png(&m.theme.join("art/mug.png"), 8, 8, [9, 9, 9, 255]);
    let l = m.ladder();
    assert_eq!(at(&l, "catalogue"), (2, 9, false));
    assert_eq!(stage(&l, "catalogue").not_done.len(), 7);
    let text = crate::ladder::text(&l);
    assert!(
        text.contains(
            "    not done: art/lamp.png: no record\n    not done: art/tile.png: no record\n    not done: art/sign.png: no record\n    not done: art/wall.png: no record\n    not done: art/shelf.png: no record\n    and 2 more (--json lists all)\n"
        ),
        "{text}"
    );
    assert!(!text.contains("art/cup.png: no record"), "{text}");
    assert_eq!(
        stage(&l, "catalogue").not_done[5..],
        ["art/cup.png: no record", "art/mug.png: no record"]
    );
    assert_eq!(
        serde_json::to_value(&l).unwrap()["stages"][0]["not_done"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
}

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

/// `GAME/THEME` is two folder names; a folder that holds a game's model
/// is a game whatever its path, and so is one name.
#[test]
fn a_subject_is_a_theme_when_it_is_two_names() {
    assert_eq!(subject("mosshop/hilltop"), Some(("mosshop", "hilltop")));
    assert_eq!(subject("mosshop"), None);
    assert_eq!(subject("a/b/c"), None);
    assert_eq!(subject("../hilltop"), None);
    assert_eq!(subject("mosshop/"), None);
    let d = tempfile::tempdir().unwrap();
    let game = d.path().join("g");
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("model.toml"), "").unwrap();
    assert_eq!(subject(game.to_str().unwrap()), None);
}

/// GitHub issue 101: a record with a script step counts while the proof
/// a run left holds. The made-up theme's sign is made by a tiny stand-in
/// script that copies one of two declared inputs, the right one unless a
/// marker file outside the source folder is there. A run that differs
/// writes no proof; an equal one writes one line, and then the catalogue
/// (state complete, one more picture that can be made again) and the
/// ladder (Building blocks, Rebuilds) count the sign with no script run,
/// while check without the flag still classes it recorded and says the
/// proof holds. A changed script, input, record or output each makes the
/// proof stale, named as such, and put back it holds again. A run that
/// differs while the proof holds adds a line that ends it. As an item
/// with a new proof the sign is done in Items. No other record's row
/// changes and no other record gets a proof.
#[test]
fn a_script_record_counts_while_its_proof_holds_and_each_change_makes_it_stale() {
    let m = made();
    fs::copy(m.theme.join("art/tile.png"), m.src.join("swatch.png")).unwrap();
    let mark = m.games.join("other-pixels");
    let script = m.src.join("scripts/sign/make.sh");
    fs::write(
        &script,
        format!(
            "if [ -f \"{}\" ]; then cp \"$GP_ELEMENT_IN/other.png\" sign.png; else cp \"$GP_ELEMENT_IN/sign.png\" sign.png; fi\n",
            mark.display()
        ),
    )
    .unwrap();
    let kept = m.src.join("sign-kept.png");
    fs::copy(m.theme.join("art/sign.png"), &kept).unwrap();
    let mut sign = element::read(&m.src, "sign").unwrap();
    let element::Step::Script {
        run,
        script_sha256,
        inputs,
        ..
    } = &mut sign.steps[0]
    else {
        panic!("the sign's first step is its script");
    };
    *run = vec!["/bin/sh".into(), "scripts/sign/make.sh".into()];
    *script_sha256 = element::sha_of(&fs::read(&script).unwrap());
    let input = |name: &str, from: &str, file: &std::path::Path| element::ScriptInput {
        name: name.to_owned(),
        from: from.to_owned(),
        sha256: element::sha_of(&fs::read(file).unwrap()),
    };
    *inputs = vec![
        input("sign.png", "file:sign-kept.png", &kept),
        input("other.png", "file:swatch.png", &m.src.join("swatch.png")),
    ];
    assert_eq!(element::problems(&sign), Vec::<String>::new());
    element::write(&m.src, &sign).unwrap();

    let check = |run_scripts: bool| {
        let cmd = ElementCmd::Check {
            game: G.into(),
            theme: T.into(),
            only: None,
            strict: false,
            records: false,
            no_build: false,
            run_scripts,
            src: Some(m.src.clone()),
            theme_dir: Some(m.theme.clone()),
        };
        crate::theme_element::run(&cmd, &m.paths).unwrap()
    };
    let class_of = |o: &crate::Outcome, file: &str| {
        o.json["pictures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["file"] == file)
            .map(|p| p["class"].as_str().unwrap().to_owned())
            .unwrap()
    };
    let cat = || crate::theme_catalogue::read(&m.paths, G, T, &m.theme, &m.src, None).unwrap();
    let row = |v: &serde_json::Value, file: &str| {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["file"] == file)
            .cloned()
            .unwrap()
    };
    let others = |v: &serde_json::Value| -> Vec<serde_json::Value> {
        v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["file"] != "art/sign.png")
            .cloned()
            .collect()
    };
    let proof = crate::theme_proof::path(&m.src, "sign");
    let lines = || -> Vec<serde_json::Value> {
        fs::read_to_string(&proof)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    let sign_left = |l: &Ladder, key: &str| {
        stage(l, key)
            .not_done
            .iter()
            .find(|n| n.starts_with("art/sign.png"))
            .cloned()
    };

    // No proof: recorded, and not counted.
    let before = cat();
    assert_eq!(row(&before, "art/sign.png")["state"], "recorded");
    assert_eq!(before["remake"], 3);
    let l = m.ladder();
    assert_eq!(at(&l, "blocks"), (1, 2, false));
    assert_eq!(at(&l, "rebuilds"), (3, 8, false));

    // A run that gives other pixels writes none.
    fs::write(&mark, "").unwrap();
    let o = check(true);
    assert_eq!(class_of(&o, "art/sign.png"), "differs");
    assert_eq!(o.json["proofs"], json!([]));
    assert!(!o.text.contains("proofs written"), "{}", o.text);
    assert!(!crate::theme_proof::dir(&m.src).exists());

    // An equal run writes one line, with every hash.
    fs::remove_file(&mark).unwrap();
    let o = check(true);
    assert_eq!(class_of(&o, "art/sign.png"), "recipe");
    assert!(
        o.text.ends_with(
            "proofs written (gp theme catalogue and gp progress read them, and run no script):\n  sign: its scripts gave its 1 file, and elements/proved/sign.jsonl keeps the proof\n"
        ),
        "{}",
        o.text
    );
    let sha = |p: &std::path::Path| element::sha_of(&fs::read(p).unwrap());
    let got = lines();
    assert_eq!(got.len(), 1);
    let at_ms = got[0]["at_ms"].as_u64().unwrap();
    assert!(at_ms > 0);
    assert_eq!(
        got[0],
        json!({
            "format": "gp-element-proof 1",
            "element": "sign",
            "equal": true,
            "record_sha256": sha(&element::record_path(&m.src, "sign")),
            "scripts": [{"what": "the script scripts/sign/make.sh (step 1)", "sha256": sha(&script)}],
            "inputs": [
                {"what": "step 1's input sign.png (file:sign-kept.png)", "sha256": sha(&kept)},
                {"what": "step 1's input other.png (file:swatch.png)", "sha256": sha(&m.src.join("swatch.png"))},
            ],
            "outputs": [{"what": "art/sign.png", "sha256": sha(&m.theme.join("art/sign.png"))}],
            "gp": env!("CARGO_PKG_VERSION"),
            "at_ms": at_ms,
        })
    );
    let only: Vec<String> = fs::read_dir(crate::theme_proof::dir(&m.src))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(only, ["sign.jsonl"]);

    // With no script run, the catalogue and the ladder count it, and no
    // other record's row is another.
    let words = format!(
        "on {} with gp {}",
        crate::theme_catalogue::when(at_ms),
        env!("CARGO_PKG_VERSION")
    );
    let after = cat();
    let r = row(&after, "art/sign.png");
    assert_eq!(r["state"], "complete");
    assert_eq!(r["check"], "recorded");
    assert_eq!(
        r["detail"],
        json!([format!(
            "its script was not run here: a run of gp theme element check --run-scripts proved it equal {words}, and its record, scripts, inputs and files are as they were then"
        )])
    );
    assert_eq!(after["remake"], 4);
    assert_eq!(others(&after), others(&before));
    let l = m.ladder();
    assert_eq!(at(&l, "blocks"), (2, 2, true));
    assert_eq!(at(&l, "rebuilds"), (4, 8, false));
    let o = check(false);
    assert_eq!(class_of(&o, "art/sign.png"), "recorded");
    assert!(
        o.text.contains(&format!(
            "  art/sign.png  element sign: its script was not run (--run-scripts runs it); a run proved it equal {words}, and the proof holds\n"
        )),
        "{}",
        o.text
    );
    // A second equal run adds nothing.
    let was = fs::read(&proof).unwrap();
    assert_eq!(check(true).json["proofs"], json!([]));
    assert_eq!(fs::read(&proof).unwrap(), was);

    // Each of the four changes makes the proof stale, named as such, and
    // put back, the proof holds again.
    let record = element::record_path(&m.src, "sign");
    let art = m.theme.join("art/sign.png");
    let mut noted = sign.clone();
    noted.note = "A note written after the run.".into();
    let changes: [(&std::path::Path, Vec<u8>, &str); 4] = [
        (
            &script,
            [fs::read(&script).unwrap(), b"# a later edit\n".to_vec()].concat(),
            "its proof is stale: the script scripts/sign/make.sh (step 1) changed since it was proved: proved ",
        ),
        (
            &kept,
            fs::read(m.theme.join("art/wall.png")).unwrap(),
            "its proof is stale: step 1's input sign.png (file:sign-kept.png) changed since it was proved: proved ",
        ),
        (
            &record,
            element::to_text(&noted).unwrap().into_bytes(),
            "its proof is stale: the record elements/sign.toml changed since it was proved: proved ",
        ),
        (
            &art,
            fs::read(m.theme.join("art/wall.png")).unwrap(),
            "its proof is stale: the output art/sign.png changed since it was proved: proved ",
        ),
    ];
    for (file, bytes, want) in changes {
        let good = fs::read(file).unwrap();
        fs::write(file, bytes).unwrap();
        let v = cat();
        let r = row(&v, "art/sign.png");
        assert_ne!(r["state"], "complete", "{want}");
        let detail = r["detail"].to_string();
        assert!(detail.contains(want), "{want}: {detail}");
        assert_eq!(v["remake"], 3, "{want}");
        let l = m.ladder();
        assert_eq!(at(&l, "blocks"), (1, 2, false), "{want}");
        let left = sign_left(&l, "blocks").unwrap();
        assert!(left.contains(want), "{want}: {left}");
        let o = check(false);
        assert!(o.text.contains(want), "{want}: {}", o.text);
        fs::write(file, good).unwrap();
        assert_eq!(at(&m.ladder(), "blocks"), (2, 2, true), "{want}");
        assert_eq!(fs::read(&proof).unwrap(), was, "{want}");
    }

    // A run that differs while the proof holds adds a line that ends it.
    fs::write(&mark, "").unwrap();
    let o = check(true);
    assert_eq!(
        o.json["proofs"],
        json!([
            "sign: its scripts gave other pixels, and elements/proved/sign.jsonl says its proof no longer holds"
        ])
    );
    fs::remove_file(&mark).unwrap();
    let got = lines();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1]["equal"], false);
    assert!(fs::read(&proof).unwrap().starts_with(&was));
    let r = row(&cat(), "art/sign.png");
    assert_eq!(r["state"], "recorded");
    let ended = r["detail"][1].as_str().unwrap().to_owned();
    assert!(
        ended.starts_with("its proof is stale: the last run of its scripts, on ")
            && ended.ends_with(", gave other pixels than its files"),
        "{ended}"
    );
    assert_eq!(at(&m.ladder(), "blocks"), (1, 2, false));
    // Another differing run adds nothing more.
    fs::write(&mark, "").unwrap();
    assert_eq!(check(true).json["proofs"], json!([]));
    fs::remove_file(&mark).unwrap();
    assert_eq!(lines().len(), 2);

    // The sign as an item: it is not done in Items until a run proves it
    // again, and the step is that run.
    sign.class = Some(element::Class::Item);
    element::write(&m.src, &sign).unwrap();
    let mut shelf = element::read(&m.src, "shelf").unwrap();
    shelf.class = None;
    element::write(&m.src, &shelf).unwrap();
    m.adopt_the_rest();
    m.guest_lacks_only_gp();
    let l = m.ladder();
    assert_eq!(at(&l, "items"), (1, 2, false));
    let left = sign_left(&l, "items").unwrap();
    assert!(
        left.starts_with(
            "art/sign.png (element sign): its record is recorded: its script was not run: gp theme element check --run-scripts runs it; its proof is stale: the last run of its scripts, on "
        ),
        "{left}"
    );
    assert_eq!(first(&l), "items");
    let n = next(&l);
    assert_eq!(
        n.cli.as_deref(),
        Some("gp theme element check mosshop hilltop --only sign --run-scripts")
    );
    assert!(n.says.contains("asks for the person's yes"), "{}", n.says);
    assert!(
        n.why.starts_with(
            "1 of 2 item pictures can be made again or are kept by decision; the first that is neither is art/sign.png: its record is recorded: "
        ),
        "{}",
        n.why
    );
    assert_eq!(check(true).json["proofs"].as_array().unwrap().len(), 1);
    assert_eq!(lines().len(), 3);
    let l = m.ladder();
    assert_eq!(at(&l, "items"), (2, 2, true));
    assert_eq!(
        stage(&l, "items").notes,
        ["1 is made by a record with no prompt that, run again, gives the file, and counted done"]
    );
    assert_eq!(at(&l, "blocks"), (1, 1, true));
}

/// An actor's state (research report 116): done with every pose approved,
/// waiting for picks while one not approved has a candidate, else no look
/// pose.
#[test]
fn an_actors_state_is_done_waiting_or_no_look_pose() {
    assert_eq!(actor_state(&[(true, 2), (true, 1)]), "done");
    assert_eq!(actor_state(&[(true, 2), (false, 3)]), "waiting for picks");
    assert_eq!(actor_state(&[(false, 0), (false, 0)]), "no look pose");
    assert_eq!(actor_state(&[]), "done");
}
