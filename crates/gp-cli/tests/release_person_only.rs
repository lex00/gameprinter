//! scripts/release/person-only.sh run for real: it refuses no release step,
//! in the person's shell or an agent's, with or without an ask named
//! (main-tests-fail-after-release-scripts-refuse-no-agent). The release
//! scripts still call it first, so a guard put back there holds again.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// person-only.sh run with GP_HOME at `home`, none of the test's own
/// markers, and `env` set.
fn run(home: &Path, env: &[(&str, &str)]) -> Output {
    let mut c = Command::new("bash");
    c.arg(repo().join("scripts/release/person-only.sh"))
        .arg("just release")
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

fn says(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn a_release_step_goes_on_in_the_persons_shell_and_in_an_agents() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path();
    let o = run(home, &[]);
    assert!(o.status.success(), "{}", says(&o));
    for k in MARKERS {
        let o = run(home, &[(k, "1")]);
        assert!(o.status.success(), "{k}: {}", says(&o));
    }
    // No ask is needed, and one that doesn't exist refuses nothing.
    let o = run(home, &[("AI_AGENT", "1"), ("GP_RELEASE_ASK", "missing")]);
    assert!(o.status.success(), "{}", says(&o));
    assert!(
        !home.join("work/asks").exists(),
        "person-only.sh writes no ask"
    );
}

#[test]
fn the_release_scripts_that_publish_still_run_person_only_first() {
    let r = repo();
    for (file, call) in [
        (
            "scripts/release/version-on-main.sh",
            "person-only.sh\" \"release-on-main\"",
        ),
        (
            "scripts/release/chant.sh",
            "person-only.sh\" \"chant release publish\"",
        ),
        (
            "scripts/release/chant.sh",
            "person-only.sh\" \"chant release cut --yes\"",
        ),
    ] {
        let text = fs::read_to_string(r.join(file)).unwrap();
        assert!(text.contains(call), "{file} doesn't call {call}");
    }
    let justfile = fs::read_to_string(r.join("justfile")).unwrap();
    let recipe = justfile.split("\nrelease label=").nth(1).unwrap();
    let body = recipe.split("\n\n").next().unwrap();
    assert!(body.contains("person-only.sh \"just release\""), "{body}");
}
