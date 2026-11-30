//! scripts/release/person-only.sh run for real (release-refuses-an-agent):
//! a release step in an agent's shell is refused unless the person's yes is
//! named, and the release scripts that publish run it first.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const MARKERS: [&str; 5] = [
    "GP_CALLER",
    "AI_AGENT",
    "CLAUDECODE",
    "GP_STEP",
    "GP_WORKER",
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A script of scripts/release run with GP_HOME at `home`, none of the
/// test's own markers, and `env` set.
fn run(script: &str, args: &[&str], home: &Path, env: &[(&str, &str)]) -> Output {
    let mut c = Command::new("bash");
    c.arg(repo().join("scripts/release").join(script))
        .args(args)
        .current_dir(home)
        .env("GP_HOME", home)
        .env_remove("GP_RELEASE_ASK");
    for k in MARKERS {
        c.env_remove(k);
    }
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn ask(home: &Path, id: &str, v: Value) {
    let d = home.join("work/asks");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join(format!("{id}.json")), v.to_string()).unwrap();
}

fn read_ask(home: &Path, id: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(home.join(format!("work/asks/{id}.json"))).unwrap())
        .unwrap()
}

fn says(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_release_step_runs_in_the_persons_shell_and_is_refused_in_an_agents() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    let o = run("person-only.sh", &["just release"], home, &[]);
    assert!(o.status.success(), "{}", says(&o));
    // Empty or 0 is no marker.
    let o = run(
        "person-only.sh",
        &["just release"],
        home,
        &[("CLAUDECODE", ""), ("AI_AGENT", "0")],
    );
    assert!(o.status.success(), "{}", says(&o));
    for k in MARKERS {
        let o = run("person-only.sh", &["just release"], home, &[(k, "1")]);
        assert_eq!(o.status.code(), Some(1), "{k}: {}", says(&o));
        assert!(
            says(&o).contains(k) && says(&o).contains("GP_RELEASE_ASK"),
            "{}",
            says(&o)
        );
    }
}

#[test]
fn the_persons_fresh_yes_to_a_release_lets_an_agent_run_it() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    let now = now_ms();
    let agent = |id: &str| {
        run(
            "person-only.sh",
            &["just release"],
            home,
            &[("GP_CALLER", "agent"), ("GP_RELEASE_ASK", id)],
        )
    };

    ask(
        home,
        "a-yes",
        json!({"id": "a-yes", "command": "release", "state": "yes", "answered_ms": now}),
    );
    let o = agent("a-yes");
    assert!(o.status.success(), "{}", says(&o));
    let v = read_ask(home, "a-yes");
    assert_eq!(v["state"], "used");
    assert_eq!(v["used_for"], "just release");
    // The same ask carries the rest of that release (the version on main).
    let o = agent("a-yes");
    assert!(o.status.success(), "{}", says(&o));

    // gp tool release's own ask (release-ask-has-no-card), and the same
    // while the loop's runner runs it: left running for the runner to end.
    ask(
        home,
        "a-card",
        json!({"command": "tool release", "state": "yes", "answered_ms": now}),
    );
    let o = agent("a-card");
    assert!(o.status.success(), "{}", says(&o));
    assert_eq!(read_ask(home, "a-card")["state"], "used");
    let running = json!({"command": "tool release", "state": "running",
        "ran": {"by": "runner", "state": "running", "at_ms": now}});
    ask(home, "a-run", running.clone());
    let o = agent("a-run");
    assert!(o.status.success(), "{}", says(&o));
    assert_eq!(read_ask(home, "a-run"), running, "the runner's to end");

    let refused = [
        (
            "long-run",
            json!({"command": "tool release", "state": "running",
                "ran": {"by": "runner", "state": "running", "at_ms": now - 7 * 3600 * 1000}}),
            "6 hours",
        ),
        (
            "not-runner",
            json!({"command": "tool release", "state": "running", "ran": {"at_ms": now}}),
            "not a yes",
        ),
        (
            "other",
            json!({"command": "tool gate", "state": "yes", "answered_ms": now}),
            "not release",
        ),
        (
            "a-no",
            json!({"command": "release", "state": "no", "answered_ms": now}),
            "not a yes",
        ),
        (
            "open",
            json!({"command": "release", "state": "open"}),
            "not a yes",
        ),
        (
            "old",
            json!({"command": "release", "state": "yes", "answered_ms": now - 31 * 60 * 1000}),
            "30 minutes",
        ),
        (
            "spent",
            json!({"command": "release", "state": "used", "used_ms": now - 7 * 3600 * 1000}),
            "6 hours",
        ),
    ];
    for (id, v, why) in refused {
        ask(home, id, v);
        let o = agent(id);
        assert_eq!(o.status.code(), Some(1), "{id}: {}", says(&o));
        assert!(says(&o).contains(why), "{id}: {}", says(&o));
    }
    assert_eq!(
        read_ask(home, "old")["state"],
        "yes",
        "a refused yes isn't taken"
    );
    for id in ["missing", "../a-yes"] {
        let o = agent(id);
        assert_eq!(o.status.code(), Some(1), "{id}: {}", says(&o));
    }
}

#[test]
fn the_release_scripts_that_publish_refuse_an_agent_before_they_start() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    let agent = [("AI_AGENT", "1")];
    for (script, args) in [
        ("version-on-main.sh", &["latest"][..]),
        ("chant.sh", &["release", "publish", "0.0.1", "--yes"][..]),
        ("chant.sh", &["release", "cut", "0.0.1", "--yes"][..]),
    ] {
        let o = run(script, args, home, &agent);
        assert_eq!(o.status.code(), Some(1), "{script} {args:?}: {}", says(&o));
        assert!(
            says(&o).contains("person's to run"),
            "{script}: {}",
            says(&o)
        );
    }
    let justfile = fs::read_to_string(repo().join("justfile")).unwrap();
    let recipe = justfile.split("\nrelease label=").nth(1).unwrap();
    let body = recipe.split("\n\n").next().unwrap();
    assert!(body.contains("person-only.sh \"just release\""), "{body}");
}
