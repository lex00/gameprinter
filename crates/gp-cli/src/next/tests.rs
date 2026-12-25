//! The loop's stages read from fixture folders (a games checkout, a home
//! and a ROM folder in a temporary folder, Moss Hop's model and mapping and
//! a made-up ROM image: no ROM bytes in the repo), and the answer's shape.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::progress_measure::{FirstSplit, Measured};

/// An open gate card's step says to press the buttons it has, and the
/// status line carries them for the page; any other card's are YES and NO
/// (gate-card-words-name-its-buttons).
#[test]
fn a_waiting_gate_card_s_step_names_its_buttons() {
    let gate = json!({"id": "1-a", "command": "model gate", "needs": "land", "state": "open",
        "game": "rooftop", "says": "Land the jump."});
    let (yes, press) = ask_waits(&gate);
    assert_eq!(
        press,
        "Your agent waits for your yes: Land the jump. Press YES, LAND IT or NO, with KEEP IT AND FIX THIS or NOT NEEDED ANY MORE under them on the card."
    );
    let buttons = yes.buttons.unwrap();
    assert_eq!(buttons[0]["word"], "YES, LAND IT");
    assert_eq!(buttons[2]["answer"], "fix");
    assert_eq!(buttons[3]["answer"], "not_needed");
    let publish =
        json!({"id": "1-b", "command": "registry publish", "state": "open", "says": "Publish it."});
    let (yes, press) = ask_waits(&publish);
    assert!(press.contains("Press YES or NO, with "), "{press}");
    assert_eq!(yes.buttons.unwrap()[0]["word"], "YES");
}

/// A games checkout, a home and a ROM folder.
struct Fx {
    _d: tempfile::TempDir,
    root: PathBuf,
    paths: gp_evidence::Paths,
    /// The clips' scores the facts carry, as gp serve's background keeps
    /// them (`background_scores`): set by [`Fx::gate`].
    scores: std::cell::RefCell<Option<Scores>>,
}

fn mosshop(f: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../templates/mosshop")
            .join(f),
    )
    .unwrap()
}

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

impl Fx {
    fn new() -> Fx {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_owned();
        for s in ["games", "home", "roms"] {
            fs::create_dir_all(root.join(s)).unwrap();
        }
        let paths = gp_evidence::Paths {
            home: root.join("home"),
            store: root.join("home/store"),
            roms: root.join("roms"),
        };
        Fx {
            _d: d,
            root,
            paths,
            scores: std::cell::RefCell::new(None),
        }
    }

    fn games(&self) -> PathBuf {
        self.root.join("games")
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// A made-up NES image in the ROM folder; its headerless hash.
    fn rom(&self, name: &str, fill: u8) -> String {
        let mut rom = b"NES\x1a\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        rom.extend(vec![fill; 16384 + 8192]);
        let p = self.root.join("roms/nes").join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, &rom).unwrap();
        crate::template::sha256_hex(&rom[16..])
    }

    /// A game folder `g` with Moss Hop's model and mapping (its player
    /// mapped), a ROM it accepts, and the given corpus clips.
    fn game(&self, g: &str, clips: &[&str]) -> PathBuf {
        let sha = self.rom(&format!("{g}.nes"), 7);
        let d = self.games().join(g);
        write(&d.join("package.toml"), "");
        // A port: its ROM is named (a game with no roms.toml is one made
        // here, journeys/tests.rs).
        write(&d.join("roms.toml"), "");
        write(
            &d.join("template.toml"),
            &format!(
                "[template]\ntitle = \"Test Game\"\n\n[source]\nid = \"{g}\"\nplatform = \"nes\"\naccepts = [\"{sha}\"]\n"
            ),
        );
        write(&d.join("model.toml"), &mosshop("model.toml"));
        write(&d.join("mapping.toml"), &mosshop("mapping.toml"));
        if !clips.is_empty() {
            let mut plan = "[corpus]\nformat = \"1.0.0\"\nname = \"t\"\nversion = \"1.0.0\"\nrecipes = \"R\"\n\n[target]\ngame = \"t\"\nrom = \"aa\"\n\n[needs]\nmapping = \"22\"\n".to_owned();
            for (i, id) in clips.iter().enumerate() {
                plan.push_str(&format!("\n[[clip]]\nid = \"{id}\"\nname = \"c{i}\"\nsource = \"played\"\nstart = \"inputs/c{i}.start.presses\"\npresses = \"inputs/c{i}.presses\"\nframes = 10\n"));
                write(
                    &d.join(format!("inputs/c{i}.start.presses")),
                    "gp-presses 0\nframes 4\nstart@1-2\n",
                );
                write(
                    &d.join(format!("inputs/c{i}.presses")),
                    "gp-presses 0\nframes 10\nright@0-5\n",
                );
            }
            write(&d.join("corpus.toml"), &plan);
        }
        d
    }

    /// A session clip of the game's mechanic `m`.
    fn session_clip(&self, g: &str, m: &str, n: u64) {
        write(
            &self
                .home()
                .join(format!("mechanics/{g}/{m}/clips/{n:03}.toml")),
            "start = 0\nframes = 10\n",
        );
        write(
            &self.home().join(format!("mechanics/{g}/{m}/session.toml")),
            "",
        );
    }

    fn queue(&self, g: &str, q: Value) {
        write(
            &self.home().join(format!("mechanics/{g}/queue.json")),
            &q.to_string(),
        );
    }

    /// The clips' scores: `exact` of the clips play the same all the way
    /// (the rest 4 of 10 frames), on the game's model as it stands (or an
    /// older one), as the facts read them from the store they are kept in.
    fn gate(&self, _g: &str, ids: &[&str], exact: usize, stale: bool) {
        let wrong = ids.get(exact).map(|id| (*id).to_owned());
        *self.scores.borrow_mut() = Some(Scores {
            clips: ids.len() as u64,
            exact: exact as u64,
            first_wrong: wrong.as_ref().map(|id| format!("{id} (at its frame 4)")),
            first_wrong_clip: wrong,
            to_score: 0,
            stale,
            fidelity_permille: mean_permille(
                (0..ids.len()).map(|i| if i < exact { 1000 } else { 400 }),
            ),
        });
    }

    /// The whole-game measure, on the model as it stands.
    fn whole(&self, g: &str, first: Option<u64>) {
        let d = self.games().join(g);
        let m = Measured {
            version: crate::progress::VERSION.into(),
            model: crate::progress_measure::model_key(&d),
            whole: Some(crate::progress_measure::Whole {
                from: 4,
                compared: 1000,
                first: first.map(|at| FirstSplit {
                    at,
                    frame: at,
                    original_frame: at + 4,
                    level: "1-1".into(),
                    paths: vec![],
                }),
                ..Default::default()
            }),
            ..Measured::default()
        };
        write(
            &self.home().join(format!("work/progress/{g}/{g}.json")),
            &serde_json::to_string(&m).unwrap(),
        );
    }

    fn facts(&self, g: Option<&str>) -> Facts {
        let mut f = gather(&self.paths, Some(&self.games()), g, None).unwrap();
        if let Some(s) = self.scores.borrow().clone() {
            f.scores = Some(s);
        }
        f
    }

    fn answer(&self, g: Option<&str>) -> Answer {
        answer(&self.facts(g))
    }
}

#[test]
fn no_game_and_no_rom_asks_for_the_file() {
    let fx = Fx::new();
    let a = fx.answer(None);
    assert_eq!((a.stage.n, a.stage.id.as_str()), (2, "no_rom"));
    assert_eq!(a.stands, "No game file is on this computer yet.");
    assert_eq!(a.next.who, Who::Person);
    assert!(
        a.next
            .says
            .starts_with("Tell your agent where your copy of the game is"),
        "{}",
        a.next.says
    );
    assert_eq!(a.subject, None);
}

#[test]
fn a_rom_and_no_game_sets_it_up_or_asks_which() {
    let fx = Fx::new();
    fx.rom("Acme.nes", 1);
    let a = fx.answer(None);
    assert_eq!(a.stage.id, "no_game");
    assert_eq!(
        a.stands,
        "Your game file Acme.nes is here, but no game is set up from it yet."
    );
    assert_eq!(a.next.who, Who::Agent);
    // The step names the game new by the file's name, then by the known
    // list's once it names the ROM, the same on every ask.
    assert!(
        a.next
            .says
            .starts_with("Your agent can set up acme from Acme.nes as local/acme."),
        "{}",
        a.next.says
    );
    assert_eq!(
        a.next.how.cli.as_deref(),
        Some("gp game new acme --rom nes/Acme.nes --genre GENRE")
    );
    let rom = fx.root.join("roms/nes/Acme.nes");
    let sha = crate::template::sha256_hex(&fs::read(&rom).unwrap()[16..]);
    write(
        &fx.games().join(crate::game_new::KNOWN_FILE),
        &format!(
            "[[source]]\nid = \"hilltop-usa\"\ntitle = \"Hill Top\"\nplatform = \"nes\"\nregion = \"ntsc\"\nsha256 = \"{sha}\"\nstatus = \"unverified\"\n"
        ),
    );
    let a = fx.answer(None);
    assert!(
        a.next
            .says
            .starts_with("Your agent can set up Hill Top from Acme.nes as local/hilltop-usa."),
        "{}",
        a.next.says
    );
    assert_eq!(
        a.next.how.cli.as_deref(),
        Some("gp game new hilltop-usa --rom nes/Acme.nes --genre GENRE --title 'Hill Top'")
    );
    assert_eq!(a.facts["new_games"][0]["id"], "hilltop-usa");
    assert_eq!(a.next.id, fx.answer(None).next.id);
    fx.rom("Other.nes", 2);
    let a = fx.answer(None);
    assert_eq!(a.next.who, Who::Person);
    assert_eq!(
        a.next.says,
        "Say which of them to bring over: Acme.nes and Other.nes."
    );
}

#[test]
fn two_games_and_none_opened_asks_which() {
    let fx = Fx::new();
    fx.game("a", &[]);
    fx.game("b", &[]);
    let a = fx.answer(None);
    assert_eq!(a.stage.id, "which_game");
    assert_eq!(a.next.says, "Say which game to work on: a and b.");
    // The page's last game is the subject.
    write(&fx.home().join("work/serve/last-game"), "b\n");
    assert_eq!(fx.answer(None).subject.as_deref(), Some("b"));
    assert!(gather(&fx.paths, Some(&fx.games()), Some("c"), None).is_err());
}

#[test]
fn the_player_not_mapped() {
    let fx = Fx::new();
    let d = fx.game("t", &[]);
    let m = fs::read_to_string(d.join("mapping.toml")).unwrap();
    fs::write(
        d.join("mapping.toml"),
        m.replace("entities.player[", "entities.goal["),
    )
    .unwrap();
    let f = fx.facts(Some("t"));
    assert!(f.rom_found && !f.player_mapped);
    let a = answer(&f);
    assert_eq!(a.stage.id, "player");
    assert_eq!(a.next.who, Who::Agent);
    assert!(
        a.next
            .says
            .starts_with("Your agent can find where the game keeps the player")
    );
}

#[test]
fn no_clips_sends_the_tools_first() {
    let fx = Fx::new();
    fx.game("t", &[]);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "first_clips");
    assert_eq!(a.next.who, Who::Tools);
    assert_eq!(a.next.how.cli.as_deref(), Some("gp mechanic triage t"));
    // The page's LET THE TOOLS TRY starts it (serve/jobs.rs).
    assert_eq!(a.next.act, Some(Act::Start { action: "triage" }));
    assert_eq!(
        json_of(&a)["next"]["act"],
        json!({"do": "start", "action": "triage"})
    );
    assert!(
        crate::serve::jobs::ACTIONS
            .iter()
            .any(|x| x.name == "triage" && x.command == "mechanic triage")
    );
    assert_eq!(
        a.stands,
        "The tools know where the player is in Test Game. No play is recorded yet."
    );
}

/// A row triage.toml gets after the first triage is tried on its own: the
/// tools' step names only the items no triage has tried, and none that is
/// done or out of scope.
#[test]
fn a_new_triage_item_is_tried_after_the_first_triage() {
    let fx = Fx::new();
    let d = fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    let item = |r: &str| format!("[[item]]\nrow = \"{r}\"\ngoal = \"x == 1\"\n");
    write(
        &d.join("triage.toml"),
        &["walk", "die", "jump", "bonus", "swim"].map(item).concat(),
    );
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "next", "triage": {"by": "tools"}},
               {"mechanic": "die", "status": "done"},
               {"mechanic": "swim", "status": "next", "scope": "out"},
               {"mechanic": "bonus", "status": "next"}]),
    );
    let a = fx.answer(Some("t"));
    let s = a
        .also
        .iter()
        .chain([&a.next])
        .find(|s| s.who == Who::Tools && s.act == Some(Act::Start { action: "triage" }))
        .expect("a triage step");
    assert_eq!(
        s.how.cli.as_deref(),
        Some("gp mechanic triage t jump bonus")
    );
    assert!(s.says.contains("2 new quest items"), "{}", s.says);
    // Once each is tried, no triage step is left.
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "next", "triage": {"by": "tools"}},
               {"mechanic": "jump", "status": "next", "triage": {"by": "you"}},
               {"mechanic": "bonus", "status": "next", "triage": {"by": "tools"}},
               {"mechanic": "swim", "status": "next", "scope": "out"},
               {"mechanic": "die", "status": "done"}]),
    );
    let a = fx.answer(Some("t"));
    assert!(
        !a.also
            .iter()
            .chain([&a.next])
            .any(|s| s.act == Some(Act::Start { action: "triage" }))
    );
}

#[test]
fn a_missing_rom_comes_first() {
    let fx = Fx::new();
    fx.game("t", &[]);
    fs::remove_file(fx.root.join("roms/nes/t.nes")).unwrap();
    let a = fx.answer(Some("t"));
    assert_eq!(a.next.who, Who::Person);
    assert!(
        a.next
            .says
            .starts_with("Game Printer can't find your copy of Test Game")
    );
}

#[test]
fn session_clips_not_in_the_tests() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.session_clip("t", "walk", 1);
    fx.session_clip("t", "walk", 2);
    // A sealed run never goes in.
    fx.session_clip("t", "sealed-run", 1);
    let f = fx.facts(Some("t"));
    assert_eq!(f.not_kept, ["walk 2"]);
    assert_eq!((f.session_clips, f.corpus_clips), (3, 1));
    let a = answer(&f);
    assert_eq!(a.stage.id, "keep_clips");
    assert_eq!(
        a.next.how.cli.as_deref(),
        Some("gp corpus import t --write")
    );
}

#[test]
fn scores_from_an_older_model_or_none() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001", "t.walk.002"]);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "scoring");
    assert_eq!(a.next.who, Who::Tools);
    assert!(
        a.next
            .says
            .contains("Your agent can start the tools on them"),
        "{}",
        a.next.says
    );
    fx.gate("t", &["t.walk.001", "t.walk.002"], 1, true);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "scoring");
    assert!(
        a.stands
            .starts_with("The model of Test Game changed since its clips were last scored"),
        "{}",
        a.stands
    );
    // Scoring now: nothing to start, and when to look again.
    let mut f = fx.facts(Some("t"));
    f.background.on = true;
    let a = answer(&f);
    assert_eq!(a.running.len(), 1);
    assert!(!a.next.says.contains("START"), "{}", a.next.says);
}

#[test]
fn some_clips_differ() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001", "t.walk.002"]);
    fx.gate("t", &["t.walk.001", "t.walk.002"], 1, false);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "fixing");
    assert_eq!(
        a.stands,
        "On average, 70% of a clip of Test Game plays the same on the model as on the original. 1 of 2 clips play the same all the way."
    );
    // The same number in the facts, for the page and the agent.
    assert_eq!(json_of(&a)["facts"]["scores"]["fidelity_permille"], 700);
    assert_eq!(a.next.who, Who::Agent);
    assert!(
        a.next.says.contains("t.walk.002 (at its frame 4)"),
        "{}",
        a.next.says
    );
    // A row only the person can play: the agent's work stays next, the
    // person's play comes first among the others.
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "next"},
               {"mechanic": "die", "status": "next", "triage": {"by": "you", "why": "no tool got it",
                "request": {"where": "level 4", "do": "lose a life at the far end", "stop": "the next life starts"}}}]),
    );
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "your_play");
    assert!(
        a.stands
            .ends_with("1 quest item needs you: play the tools couldn't get."),
        "{}",
        a.stands
    );
    assert_eq!(a.also[0].who, Who::Person);
    assert_eq!(
        a.also[0].says,
        "Click die in the quest log, then press RECORD over THE ORIGINAL. Lose a life at the far end. Stop: The next life starts. RECORD again sends it."
    );
    assert_eq!(a.also[0].act, Some(Act::PlayFrom { row: "die".into() }));
}

#[test]
fn the_full_run_and_online() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 1, false);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "full_run");
    assert_eq!(a.next.who, Who::Tools);
    assert_eq!(
        a.next.how.cli.as_deref(),
        Some("gp progress --template t --run t --measure")
    );
    fx.whole("t", Some(300));
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "run_parts");
    assert!(a.stands.contains("300 of 1000 frames"), "{}", a.stands);
    fx.whole("t", None);
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "ready");
    assert_eq!(a.waits_for_yes.len(), 1);
    assert_eq!(a.next.who, Who::Person);
    assert!(a.next.says.starts_with("Say yes"));
    write(
        &fx.home().join("work/published/t.json"),
        r#"{"link": "https://example.org/t"}"#,
    );
    let a = fx.answer(Some("t"));
    assert_eq!(a.stage.id, "online");
    assert_eq!(a.stands, "Test Game is online at https://example.org/t.");
    assert!(a.waits_for_yes.is_empty());
    // A change to the model since the measure: measure again.
    let d = fx.games().join("t");
    let m = fs::read_to_string(d.join("model.toml")).unwrap();
    fs::write(d.join("model.toml"), format!("{m}\n# changed\n")).unwrap();
    fx.gate("t", &["t.walk.001"], 1, false);
    let f = fx.facts(Some("t"));
    assert_eq!(f.whole, Whole::Stale);
}

#[test]
fn a_hand_off_and_a_question_from_the_agent() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "agent working"}, {"mechanic": "jump", "status": "asking you"}]),
    );
    write(
        &fx.home().join("mechanics/t/walk/talk.ndjson"),
        "{\"by\":\"player\",\"text\":\"Let's do walk\",\"n\":1}\n",
    );
    write(
        &fx.home().join("mechanics/t/jump/talk.ndjson"),
        "{\"by\":\"agent\",\"text\":\"Does the jump go higher when you hold A?\",\"n\":1}\n",
    );
    let a = fx.answer(Some("t"));
    // The person's answer first: the tools wait on it.
    assert_eq!(a.next.who, Who::Person);
    assert_eq!(
        a.next.says,
        "Your agent asked about jump: \"Does the jump go higher when you hold A?\" Click jump in the quest log and answer in the box under it (SEND)."
    );
    assert_eq!(a.also[0].who, Who::Agent);
    assert_eq!(
        a.also[0].says,
        "Your agent can answer your hand-off on walk. If it hasn't yet, tell it you handed it over."
    );
}

#[test]
fn an_agent_report_asks_the_person_nothing() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    fx.queue(
        "t",
        json!([{"mechanic": "jump", "status": "agent working"}]),
    );
    write(
        &fx.home().join("mechanics/t/jump/talk.ndjson"),
        "{\"by\":\"agent\",\"text\":\"The jump's height is fixed; the patch is on its card.\",\"n\":1}\n",
    );
    let f = fx.facts(Some("t"));
    assert!(f.asked.is_empty(), "{:?}", f.asked);
    let a = answer(&f);
    let asks = |s: &Step| s.says.starts_with("Your agent asked");
    assert!(!asks(&a.next), "{}", a.next.says);
    assert!(!a.also.iter().any(asks));
}

#[test]
fn clues_from_the_page_and_the_files() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    fx.queue(
        "t",
        json!([{"mechanic": "die", "status": "next", "triage": {"by": "you", "request": {"do": "lose a life", "stop": "the next life starts."}}}]),
    );
    let mut f = fx.facts(Some("t"));
    let sig = |s: &str, shown| PageSignal {
        signal: s.into(),
        row: Some("die".into()),
        shown,
    };
    f.page = Some(sig("idle", 0));
    assert_eq!(
        answer(&f).clue.unwrap().says,
        "One bit of play would help: die. Click it in the quest log, then RECORD."
    );
    f.page = Some(sig("idle", 3));
    assert!(
        answer(&f)
            .clue
            .unwrap()
            .says
            .contains("box under the quest log (SEND)")
    );
    f.page = Some(sig("drops", 0));
    assert_eq!(
        answer(&f).clue.unwrap().says,
        "The clip can be short. You only need to reach the stop: the next life starts. F5 saves a spot, F8 goes back to it."
    );
    f.page = Some(sig("hops", 0));
    let a = answer(&f);
    assert_eq!(
        a.clue.unwrap().says,
        format!("Looking for where to start? Right now: {}", a.next.says)
    );
    // Paused work the person may not know about, on the page only.
    f.page = None;
    f.scores.as_mut().unwrap().stale = true;
    assert_eq!(answer(&f).clue, None);
    f.background.page_open = true;
    assert_eq!(answer(&f).clue.unwrap().signal, "paused");
    // Words that show the person expects a ROM or an install.
    f.background.page_open = false;
    f.notes = vec!["where do I download the new rom?".into()];
    assert!(
        answer(&f)
            .clue
            .unwrap()
            .says
            .contains("never writes or changes a ROM file")
    );
}

#[test]
fn the_json_has_the_answers_shape() {
    let fx = Fx::new();
    fx.game("t", &[]);
    let v = json_of(&fx.answer(Some("t")));
    assert_eq!(v["version"], VERSION);
    assert_eq!(v["journey"], "port");
    assert_eq!(v["subject"], "t");
    assert_eq!(
        v["stage"],
        json!({"id": "first_clips", "n": 5, "of": 13, "name": gp_mcp::ladders::ROAD.rung("first_clips").name})
    );
    assert_eq!(v["next"]["who"], "tools");
    for k in ["stands", "text"] {
        assert!(v[k].is_string(), "{k}");
    }
    for k in ["also", "running", "waits_for_yes"] {
        assert!(v[k].is_array(), "{k}");
    }
    assert!(v["next"]["how"].as_object().unwrap().contains_key("mcp"));
    assert!(v["clue"].is_null());
    assert_eq!(v["facts"]["player_mapped"], true);
    assert!(v["text"].as_str().unwrap().contains("Next (the tools): "));
}

#[test]
fn words_are_cut_at_a_space() {
    assert_eq!(cut("one two three", 9), "one two...");
    assert_eq!(cut("short", 9), "short");
    assert_eq!(sentence("lose a life"), "Lose a life.");
    assert_eq!(
        few(&["a", "b", "c", "d"].map(String::from)),
        "a, b and 2 more"
    );
}

#[test]
fn a_tell_about_a_clip_waits_for_the_agent_until_it_answers() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001", "t.walk.002"]);
    fx.gate("t", &["t.walk.001", "t.walk.002"], 1, false);
    let run = crate::serve::game::Run {
        name: "t".into(),
        game: fx.games().join("t"),
        dir: fx.home().join("work/serve/t"),
    };
    let (t, _) = crate::serve::tell::add(
        &run,
        crate::serve::tell::New {
            clip: "t.walk.002".into(),
            text: "the jump is too floaty at the top".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let a = fx.answer(Some("t"));
    assert_eq!(a.next.who, Who::Agent);
    assert_eq!(
        a.next.says,
        "Your agent can answer what you told it about t.walk.002: \"the jump is too floaty at the top\" If it hasn't yet, ask it to read your note."
    );
    assert_eq!(
        a.next.how.cli.as_deref(),
        Some(
            "gp agent tells --run t --open, then gp agent note --run t --clip t.walk.002 --reply-to 1 WORDS"
        )
    );
    assert_eq!(json_of(&a)["facts"]["tells"][0]["clip"], "t.walk.002");
    // Answered: the step goes.
    crate::serve::work::append(
        &run,
        crate::serve::work::Entry {
            kind: "note".into(),
            by: "driver".into(),
            reply_to: t.id,
            text: "lowered the gravity at the top".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let a = fx.answer(Some("t"));
    assert!(!a.next.says.contains("told it"), "{}", a.next.says);
}

#[test]
fn a_proposed_sound_waits_for_the_person_then_its_answer_for_the_agent() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    let f = fx
        .home()
        .join("work/proposals/sounds/1-abcdef01/proposal.json");
    let mut p = json!({"id": "1-abcdef01", "copy": "my_hop", "title": "My Hop", "clip_song": "theme",
        "why": "A lower tune, as you asked.", "made_ms": 1, "state": "open"});
    write(&f, &p.to_string());
    let a = fx.answer(Some("t"));
    let y = a
        .waits_for_yes
        .iter()
        .find(|y| y.what == "sound")
        .expect("the sound card");
    assert_eq!(y.state.as_deref(), Some("open"));
    assert_eq!(y.sound.as_ref().unwrap()["place"], 1);
    assert_eq!(a.next.who, Who::Person);
    assert_eq!(
        a.next.says,
        "Your agent proposes a change to the sound: A new sound for \"theme\" in my_hop: A lower tune, as you asked. Listen to both and press ACCEPT or REJECT on the card."
    );
    p["state"] = json!("rejected");
    p["answered_ms"] = json!(gp_mcp::asks::now_ms());
    write(&f, &p.to_string());
    let a = fx.answer(Some("t"));
    let y = a
        .waits_for_yes
        .iter()
        .find(|y| y.what == "sound")
        .expect("the answer");
    assert_eq!(
        y.says,
        "You rejected the new sound for \"theme\" in my_hop."
    );
    assert!(
        std::iter::once(&a.next)
            .chain(&a.also)
            .any(|s| s.who == Who::Agent && s.says.contains("gp theme sound list")),
        "{:?}",
        a.also
    );
}

/// When gp serve's background couldn't open the model, the fault is gp's
/// own: the step touches tools, lands with a commit and gp self publish
/// (how a change lands, quoted) and is listed as the tools' work, read
/// from the background's state file as `gp loop steps` reads it. With
/// steps_required on, a self publish citing it runs and one citing the
/// port's other open step is refused.
#[test]
fn a_tool_fault_is_a_step_of_the_tools_own() {
    let fx = Fx::new();
    fx.game("rooftop", &[]);
    let said = "couldn't open the model: a made-up fault";
    write(
        &fx.home().join("work/serve/rooftop/background/state.json"),
        &json!({"live": {"on": false, "pid": 1, "error": said}}).to_string(),
    );
    let f = fx.facts(Some("rooftop"));
    assert_eq!(f.background.error.as_deref(), Some(said));
    let a = answer(&f);
    let s = &a.next;
    assert!(s.says.contains(said), "{}", s.says);
    assert_eq!(s.who, Who::Agent);
    assert_eq!(s.touches, ["tools"]);
    assert_eq!(s.commands, ["self publish"]);
    assert!(
        s.how
            .cli
            .as_deref()
            .is_some_and(|c| c.contains(gp_mcp::server::HOW_A_CHANGE_LANDS)),
        "{:?}",
        s.how
    );
    let open: Vec<Value> = a.open.iter().map(|o| crate::steps::listed(&a, o)).collect();
    assert_eq!(open[0]["repo"], "tools", "{}", open[0]);
    let other = open
        .iter()
        .find(|o| o["repo"].is_null())
        .expect("the port's own step is open beside it");
    let id = |s: &Value| s["id"].as_str().unwrap().to_owned();
    assert!(crate::steps::step_allows(
        &open,
        &id(&open[0]),
        "self publish"
    ));
    assert!(!crate::steps::step_allows(
        &open,
        &id(other),
        "self publish"
    ));
    // With no error the port has no step of the tool's.
    write(
        &fx.home().join("work/serve/rooftop/background/state.json"),
        &json!({"live": {"on": false, "pid": 1}}).to_string(),
    );
    let a = fx.answer(Some("rooftop"));
    assert!(a.open.iter().all(|s| !s.touches.contains(&"tools".into())));
}

#[test]
fn a_proposed_sprite_waits_for_the_person_then_its_answer_for_the_agent() {
    let mut p = json!({"id": "my_hop-3", "copy": "my_hop", "seq": 3, "subject": "hero",
        "why": "a red cap", "state": "open", "place": 1, "of": 2});
    let (y, st) = super::sprite_wait(&p);
    assert_eq!(y.what, "sprite");
    assert_eq!(y.id.as_deref(), Some("my_hop-3"));
    assert_eq!(y.sprite.as_ref().unwrap()["of"], 2);
    let st = st.expect("the person's step");
    assert_eq!(st.who, Who::Person);
    assert_eq!(
        st.says,
        "Your agent proposes a change to a sprite: A change to the hero in my_hop: a red cap. Look at it before and after and press ACCEPT or REJECT on the card."
    );
    // The second in the queue is a card later, not a step now.
    p["place"] = json!(2);
    assert!(super::sprite_wait(&p).1.is_none());
    p["state"] = json!("rejected");
    let (y, st) = super::sprite_wait(&p);
    assert_eq!(y.says, "You rejected the change to the hero in my_hop.");
    let st = st.expect("the agent's step");
    assert_eq!(st.who, Who::Agent);
    assert!(st.says.contains("assets_history"), "{}", st.says);
}

/// Issue 240's leftover: next names, by game and theme, how many poses and
/// elements of a theme wait for the owner's verdict on the pending page,
/// with the page's address, as `gp theme pending` counts them; a game with
/// no theme run says nothing of it.
#[test]
fn what_waits_for_a_verdict_on_the_pending_page_is_a_step_with_the_pages_address() {
    let fx = Fx::new();
    fx.game("agame", &["agame.walk.001"]);
    fx.game("t", &["t.walk.001"]);
    let (run, _src) = crate::theme_pending::tests::made_up(&fx.home());
    let p = crate::theme_pending::list(&run, None);
    let f = fx.facts(Some("t"));
    assert_eq!(f.verdicts.len(), 1, "{:?}", f.verdicts);
    let v = &f.verdicts[0];
    assert_eq!(
        (v.game.as_str(), v.theme.as_str(), v.poses, v.pose_pictures),
        ("agame", "alook", p.poses(), p.pictures(true))
    );
    assert!(v.poses > 0);
    let a = answer(&f);
    let says = format!(
        "{} of alook (agame) wait for your verdict on the pending page: screen.html?page=pending&look=alook",
        v.words()
    );
    let s = std::iter::once(&a.next)
        .chain(&a.also)
        .find(|s| s.says == says)
        .unwrap_or_else(|| {
            panic!(
                "no step {says:?}: {} / {:?}",
                a.next.says,
                a.also.iter().map(|s| &s.says).collect::<Vec<_>>()
            )
        });
    assert_eq!(s.who, Who::Person);
    assert_eq!(
        a.facts["verdicts_waiting"][0]["page"],
        "screen.html?page=pending&look=alook"
    );
    // Nothing waits once the theme run is gone.
    fs::remove_dir_all(&run).unwrap();
    assert!(fx.facts(Some("t")).verdicts.is_empty());
}

/// GitHub issue 184: a hand-off the agent took up (the row changed after
/// the person's turn, beyond the page's own answer to it) is no step any
/// more; one the row hasn't moved on from, or moved on from only within
/// the page's few minutes, still is.
#[test]
fn a_hand_off_the_agent_took_up_is_no_step() {
    assert!(hand_off_open(1_000, None));
    assert!(hand_off_open(0, Some(9_000_000)));
    assert!(hand_off_open(1_000, Some(1_000 + 60_000)));
    assert!(!hand_off_open(1_000, Some(1_000 + 3_600_000)));
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    fx.gate("t", &["t.walk.001"], 0, false);
    let said = 1_700_000_000_000u64;
    write(
        &fx.home().join("mechanics/t/walk/talk.ndjson"),
        &format!("{{\"by\":\"player\",\"text\":\"the rim\",\"at_ms\":{said}}}\n"),
    );
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "agent working", "changed_ms": said + 30_000}]),
    );
    assert_eq!(fx.facts(Some("t")).handoffs, ["walk"]);
    let week = 7 * 24 * 3_600_000;
    fx.queue(
        "t",
        json!([{"mechanic": "walk", "status": "asking you", "changed_ms": said + week}]),
    );
    let f = fx.facts(Some("t"));
    assert!(f.handoffs.is_empty(), "{:?}", f.handoffs);
    let a = answer(&f);
    let hand_off = |s: &Step| s.says.contains("hand-off");
    assert!(!hand_off(&a.next) && !a.also.iter().any(hand_off));
}

/// GitHub issue 184: every command line a step gives (a port's, a copy's
/// journey, a theme's ladder, a quest-log row's, a fault of the tool's
/// own) has an MCP call to make unchanged: gp_run with a command gp has,
/// arguments its own build takes (gp_mcp::run::build, what gp_run runs)
/// and a rule that doesn't refuse it, citing the step; or `next` for `gp
/// progress --next`.
#[test]
fn every_steps_command_line_has_an_mcp_call_gp_run_takes_unchanged() {
    let row = crate::steps::ROW_CLI
        .replace("GAME", "g")
        .replace("ROW", "jump");
    let tool_fix = tool_fix_cli();
    let clis: Vec<&str> = vec![
        // The port's (crate::next).
        "gp theme sound list",
        "gp roms scan, then gp game new GAME --rom ROM --genre other",
        tool_fix.as_str(),
        "gp mechanic triage g",
        "gp mechanic triage g walk jump",
        "gp theme pending g chalk",
        "gp mechanic show g jump, then gp mechanic say g jump WORDS",
        "gp agent tells --run g --open, then gp agent note --run g --clip g.walk.001 --reply-to 3 WORDS",
        "gp corpus score g --run g",
        "gp progress --template g --run g --measure",
        "gp model blind DIR --rom ROM, then the player's fields into games/g/mapping.toml",
        "gp corpus import g --write",
        "gp agent brief --run g --clip g.walk.001, then the fix committed in a worktree of the games repo and held there by gp clip check g --since main; the commit lands it, pushed to main",
        "the fix committed in a worktree of the games repo and held there by gp clip check g --since main; the commit lands it, pushed to main",
        "gp progress --next --template GAME",
        // A copy's journey (crate::journeys).
        "the theme-generation skill: gp theme kit g, gp theme look sheet g, gp theme look where g, gp theme sheet g, gp theme generate, gp theme look cut, gp theme fit g, then gp theme look check DIR --game g",
        "gp theme look check DIR --game g",
        "gp theme look play DIR --game g --background",
        "gp theme generate, gp theme look cut or gp theme fit g for the new picture, then gp theme look check DIR --game g",
        "gp template build DIR",
        "gp assets lift ROM",
        "gp assets lift ROM, with the ROM built first (just mosshop, in a gameprinter checkout)",
        "gp level show g, then gp level edit g --op ... (or gp level undo g), then gp level verify g",
        "gp level verify g",
        "gp level show g; gp level edit g --op ...; gp level undo g",
        "gp game share DIR",
        // A theme's ladder (crate::theme_ladder).
        "gp theme element new g chalk ID --kind derived --out FILE --write, or gp theme element adopt g chalk FILE --write",
        "gp theme catalogue g chalk --class pose --state none",
        "gp theme pose recipe-fill g chalk --write",
        "gp theme element generate g chalk door, then gp theme element candidates g chalk door, then gp theme element approve g chalk door --write",
        "gp theme element check g chalk --only door --run-scripts",
        "gp theme element build g chalk door",
        "gp theme catalogue g chalk --stale",
        // A quest-log row's (crate::steps).
        row.as_str(),
    ];
    let id = "s0123456789ab";
    for cli in clis {
        let m = mcp_call(cli, id).unwrap_or_else(|| panic!("no MCP call for {cli:?}"));
        if m["tool"] == "next" {
            continue;
        }
        assert_eq!(m["tool"], "gp_run", "{cli}: {m}");
        let a = &m["arguments"];
        assert_eq!(a["step"], id, "{cli}: {m}");
        let path = a["command"].as_str().unwrap();
        let def = command_defs()
            .iter()
            .find(|d| d.path == path)
            .unwrap_or_else(|| panic!("{cli}: gp has no {path}"));
        if let Err(e) = gp_mcp::run::build(def, a["args"].as_object().unwrap()) {
            panic!("{cli}: gp_run wouldn't take {m}: {e}");
        }
        let refused = gp_mcp::policy::row(path)
            .is_some_and(|r| matches!(r.rule, gp_mcp::policy::Rule::Refuse(_)));
        assert!(!refused, "{cli}: gp_run refuses gp {path}");
    }
    assert_eq!(
        mcp_call("gp corpus score g --run g", ""),
        Some(
            json!({"tool": "gp_run", "arguments": {"command": "corpus score", "args": {"game": "g", "run": "g"}}})
        )
    );
    assert_eq!(
        mcp_call("gp progress --next --template g", "s0123456789ab"),
        Some(json!({"tool": "next", "arguments": {"game": "g"}}))
    );
    let triage = mcp_call("gp mechanic triage g walk jump", "").unwrap();
    assert_eq!(triage["arguments"]["args"]["rows"], json!(["walk", "jump"]));
    // The first command gp_run refuses gives way to the next; none, none.
    let row_call = mcp_call(&row, "").unwrap();
    assert_eq!(row_call["arguments"]["command"], "mechanic show");
    assert!(mcp_call("gp mechanic start g jump", "").is_none());
    assert!(mcp_call("LET THE TOOLS TRY", "").is_none());
    assert_eq!(
        mcp_call("gp level show g, then gp level edit g --op ...", "").unwrap()["arguments"]["command"],
        "level show"
    );
}

/// GitHub issue 184: a settled step has its MCP call citing its own id,
/// and one sentence to the agent: the person's step says to tell them,
/// the tools' to start it unasked, the agent's to do it now.
#[test]
fn a_settled_step_has_its_call_and_a_sentence_to_the_agent() {
    let mut steps = vec![
        step(Who::Tools, "Score them.").cli("gp corpus score g --run g"),
        step(Who::Person, "Play the jump."),
        step(Who::Agent, "Read the code.").cli("gp agent brief --run g --clip g.walk.001"),
    ];
    crate::steps::settle("port", Some("g"), &json!({}), &mut steps);
    let tools = &steps[0];
    let call = tools.how.mcp.as_ref().unwrap();
    assert_eq!(call["arguments"]["step"], json!(tools.id));
    assert!(
        tools.agent.starts_with("Start it yourself"),
        "{}",
        tools.agent
    );
    assert!(steps[1].how.mcp.is_none());
    assert!(
        steps[1].agent.contains("Tell the person"),
        "{}",
        steps[1].agent
    );
    assert!(steps[1].agent.ends_with("Play the jump."));
    assert!(
        steps[2].agent.starts_with("Do it now"),
        "{}",
        steps[2].agent
    );
    let v = serde_json::to_value(&steps[2]).unwrap();
    assert_eq!(v["how"]["mcp"]["arguments"]["command"], "agent brief");
    assert!(v["agent"].is_string());
}

/// #276: the old gate's status file, which nothing writes now, is no
/// score: with none kept by gp serve's background, the facts have none.
#[test]
fn the_old_gates_status_is_no_score() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001"]);
    write(
        &fx.home().join("work/refine/t/status.json"),
        &json!({"model": {"hash": "0"}, "rows": [],
                "clips": [{"id": "t.walk.001", "mechanic": "walk", "clip": 1,
                           "straight": {"together": 10, "of": 10},
                           "bars": {"together": true, "longest_stretch": null}}]})
        .to_string(),
    );
    assert_eq!(fx.facts(Some("t")).scores, None);
}

/// #276: the facts' scores come from gp serve's background store in the
/// home (`background_scores`), read through `gather`: the clips scored on
/// the model as it stands, the first that differs, and the fidelity.
#[test]
fn gather_reads_the_scores_gp_serve_s_background_keeps() {
    let fx = Fx::new();
    fx.game("t", &["t.walk.001", "t.jump.001", "t.run.001"]);
    assert_eq!(fx.facts(Some("t")).scores, None);
    crate::serve::background::keep_for_test(
        &fx.home(),
        &fx.games(),
        "t",
        &[("t.walk.001", 1000), ("t.jump.001", 400)],
    );
    let s = fx.facts(Some("t")).scores.expect("the kept scores");
    assert_eq!(s.clips, 2);
    assert_eq!(s.exact, 1);
    assert_eq!(s.to_score, 1, "t.run.001 has no score yet");
    assert_eq!(s.first_wrong_clip.as_deref(), Some("t.jump.001"));
    assert_eq!(s.first_wrong.as_deref(), Some("c1"));
    assert_eq!(s.fidelity_permille, 700);
    // A change to the model: the kept scores are an older model's.
    write(
        &fx.games().join("t/model.toml"),
        &format!("{}\n# changed\n", mosshop("model.toml")),
    );
    assert_eq!(fx.facts(Some("t")).scores, None);
}

/// GitHub issue 286: with every stage read from the ladders file
/// (gp_mcp::ladders), `next` still names the next step and its exact
/// call (`how.mcp`, the gp_run call to make unchanged) for each kind of
/// work: a port, a theme's ladder, a character's poses (their pictures on
/// the pending page), a level (a new game's stage) and a new game.
#[test]
fn next_names_the_step_and_its_call_for_each_kind_of_work() {
    use crate::journeys::{self as j, Around, NewFacts, Origin};
    fn call(a: &Answer, s: &Step) -> String {
        let m = s
            .how
            .mcp
            .as_ref()
            .unwrap_or_else(|| panic!("{}: no call for {:?}", a.journey, s.says));
        assert_eq!(m["tool"], "gp_run", "{m}");
        assert_eq!(m["arguments"]["step"], json!(s.id), "{m}");
        m["arguments"]["command"].as_str().unwrap().to_owned()
    }
    // A port, at finding the player.
    let f = Facts {
        game: Some("g".into()),
        title: "G".into(),
        games: vec!["g".into()],
        rom_found: true,
        ..Facts::default()
    };
    let a = answer(&f);
    assert_eq!((a.journey, a.stage.id.as_str()), ("port", "player"));
    assert_eq!(call(&a, &a.next), "model blind");
    // A character's poses: what waits for the owner on the pending page.
    let f = Facts {
        verdicts: vec![VerdictsWait {
            game: "g".into(),
            theme: "chalk".into(),
            poses: 2,
            pose_pictures: 3,
            ..VerdictsWait::default()
        }],
        ..Facts::default()
    };
    let a = answer(&f);
    assert!(a.next.says.contains("pending page"), "{}", a.next.says);
    assert_eq!(call(&a, &a.next), "theme pending");
    // A theme's ladder, at its first unfinished stage.
    use gp_theme_cli::ladder::{Ladder, Next, Stage, Who as By};
    let first = Stage {
        n: 1,
        key: "catalogue".into(),
        name: "Catalogue".into(),
        question: "has every picture a record?".into(),
        measured: true,
        not_measured: String::new(),
        done: 0,
        total: 1,
        unit: "pictures".into(),
        finished: false,
        notes: Vec::new(),
        not_done: vec!["art/cup.png: no record".into()],
        next: None,
    };
    let step = Next {
        who: By::Agent,
        says: "Give it a record.".into(),
        why: "one has none.".into(),
        cli: Some("gp theme catalogue g chalk --class pose --state none".into()),
        page: None,
    };
    let l = Ladder {
        subject: "g/chalk".into(),
        kind: gp_mcp::ladders::ROM_THEME.kind.into(),
        stages: vec![Stage {
            next: Some(step.clone()),
            ..first
        }],
        first_unfinished: Some("catalogue".into()),
        next: Some(step),
        read: Vec::new(),
    };
    let a = crate::theme_ladder_loop::answer(&l).unwrap();
    assert_eq!((a.journey, a.stage.id.as_str()), ("rom theme", "catalogue"));
    assert_eq!(call(&a, &a.next), "theme catalogue");
    // A new game whose pictures and levels aren't made, then its stage.
    let new_game = NewFacts {
        name: "my_hop".into(),
        dir: std::path::PathBuf::from("/h/work/mcp/my_hop"),
        from: Some(Origin {
            name: "mosshop".into(),
            title: "Moss Hop".into(),
            kind: "template",
            dir: None,
        }),
        assets: false,
        changed_ms: 1000,
        built_ms: Some(2000),
        ..NewFacts::default()
    };
    let a = j::answer(&j::Facts::New(new_game.clone()), &Around::default());
    assert_eq!((a.journey, a.stage.id.as_str()), ("new", "see_play"));
    assert_eq!(call(&a, &a.next), "assets lift");
    let a = j::answer(
        &j::Facts::New(NewFacts {
            assets: true,
            ..new_game
        }),
        &Around::default(),
    );
    assert_eq!(a.stage.id, "change_stage");
    assert_eq!(call(&a, &a.next), "level show");
}

/// GitHub issue 253: the first line `next` prints says where an ask
/// about a picture goes, in the instructions' words, for a port and for
/// a copy.
#[test]
fn the_first_line_sends_a_picture_ask_to_the_pending_page() {
    let a = answer(&Facts::default());
    let text = text_of(&a);
    assert_eq!(text.lines().next(), Some(gp_mcp::server::PICTURE_ASK));
    assert!(gp_mcp::server::INSTRUCTIONS.contains(gp_mcp::server::PICTURE_ASK));
    assert_eq!(
        json_of(&a)["text"].as_str().unwrap().lines().next(),
        Some(gp_mcp::server::PICTURE_ASK)
    );
}
