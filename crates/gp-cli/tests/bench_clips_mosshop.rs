//! `gp bench clips` on the test game, Moss Hop (docs/benchmarks.md): its
//! bench file in games/mosshop lays its corpus (the baselines' presses as
//! clips) over a copy of the template, and the bench runs to its end with
//! a few mutants, once stopping each pass at its first worse clip and once
//! scoring every clip (`[bench] catches = true`). Both catch the same
//! mutants. About a minute in a dev build, so it runs in `just test`'s
//! slow lane (GP_SLOW_TESTS=1).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn repo() -> PathBuf {
    fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

/// The mutants a report caught: the ones scored (each has a pass) less
/// the uncaught.
fn caught(v: &Value) -> BTreeSet<String> {
    let name = |x: &Value| x["mutant"].as_str().unwrap_or("").to_owned();
    let uncaught: BTreeSet<String> = v["mutants"]["uncaught"]
        .as_array()
        .unwrap()
        .iter()
        .map(name)
        .collect();
    v["pass_seconds"]
        .as_array()
        .unwrap()
        .iter()
        .map(name)
        .filter(|m| !uncaught.contains(m))
        .collect()
}

#[test]
fn the_clips_bench_runs_on_moss_hop_and_stopping_early_catches_the_same() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let repo = repo();
    let tmp = tempfile::tempdir().unwrap();
    let built = tmp.path().join("built");
    let out = Command::new(repo.join("scripts/mosshop/build.sh"))
        .arg(&built)
        .output()
        .expect("running scripts/mosshop/build.sh");
    assert!(
        out.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rom = built.join("mosshop.nes");
    let bench = repo.join("games/mosshop/bench.toml");
    // The same bench, keeping every pass whole.
    let whole = tmp.path().join("mosshop-catches.toml");
    let text = fs::read_to_string(&bench).unwrap();
    assert!(text.contains("\n[bench]\n"), "{}", bench.display());
    fs::write(
        &whole,
        text.replacen("\n[bench]\n", "\n[bench]\ncatches = true\n", 1),
    )
    .unwrap();

    let run = |file: &Path, name: &str| -> Value {
        let home = tmp.path().join(format!("home-{name}"));
        let out = Command::new(env!("CARGO_BIN_EXE_gp"))
            .env("GP_HOME", &home)
            .env("GP_ROM_DIR", home.join("roms"))
            .env_remove("GP_STORE")
            .env_remove("GP_GAMES_DIR")
            .env_remove("GP_STEP")
            .env_remove("GP_WORKER")
            .current_dir(&repo)
            .args(["--json", "bench", "clips"])
            .arg(file)
            .arg("--root")
            .arg(&repo)
            .arg("--rom")
            .arg(&rom)
            .arg("--work")
            .arg(tmp.path().join(format!("work-{name}")))
            .args(["--mutants", "6"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "gp bench clips ({name}) failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let stop = run(&bench, "stop");
    let all = run(&whole, "catches");

    for v in [&stop, &all] {
        assert_eq!(v["corpus"]["clips"], 8, "{}", v["corpus"]);
        assert_eq!(v["corpus"]["exact"], 8, "{}", v["corpus"]);
        let m = &v["mutants"];
        assert_eq!(m["chosen"], 6, "{m}");
        assert_eq!(m["scored"], 6, "{m}");
        assert!(m["invalid"].as_array().unwrap().is_empty(), "{m}");
        assert!(m["made"].as_u64().unwrap() > 6, "{m}");
        assert!(m["estimate"]["share"].is_number(), "{m}");
    }
    assert_eq!(stop["mutants"]["stop_at_worse"], true);
    assert_eq!(all["mutants"]["stop_at_worse"], false);
    assert!(all["mutants"]["catches_by_clip"].is_object());
    // The wrong model (a lower gravity) is caught.
    assert!(
        !stop["stability"]["wrong_model"]["worse_on"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // Stopping at the first worse clip catches the same mutants.
    let (a, b) = (caught(&stop), caught(&all));
    assert!(!a.is_empty(), "no mutant caught");
    assert_eq!(a, b);
    assert_eq!(stop["mutants"]["caught"], all["mutants"]["caught"]);
}
