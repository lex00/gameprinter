//! The release's builds (row release-has-no-intel-mac-build): the owner
//! dropped the Intel Mac build on 2026-11-22 and again on 2026-11-28, since
//! it was the release's longest job and the release waits for every build;
//! a later patch had put it back. chant.config.ts names no Intel Mac build,
//! the release.yml chant renders from it has no such job, the Homebrew
//! formula is Apple silicon only on a Mac, and the install page offers no
//! Intel Mac archive.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The build names chant.config.ts gives its `builds` list, in order.
fn config_builds(config: &str) -> Vec<String> {
    let start = config
        .find("const builds = [")
        .expect("chant.config.ts has const builds = [");
    let end = start
        + config[start..]
            .find("].map(")
            .expect("chant.config.ts's builds list ends with ].map(");
    config[start..end]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter_map(|l| {
            let at = l.find("name: \"")? + "name: \"".len();
            let len = l[at..].find('"')?;
            Some(l[at..at + len].to_string())
        })
        .collect()
}

/// The build jobs release.yml has, `build-NAME:` at the jobs' indent.
fn workflow_builds(workflow: &str) -> Vec<String> {
    workflow
        .lines()
        .filter_map(|l| l.strip_prefix("  build-")?.strip_suffix(':'))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_release_has_no_intel_mac_build() {
    let mut wrong = Vec::new();

    let config = read("chant.config.ts");
    let builds = config_builds(&config);
    assert!(
        builds.contains(&"darwin-arm64".to_string()) && builds.len() >= 3,
        "chant.config.ts's builds, as read: {builds:?}"
    );
    for b in &builds {
        if b.starts_with("darwin-") && b != "darwin-arm64" {
            wrong.push(format!("chant.config.ts builds {b}"));
        }
    }
    let code: String = config
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    if code.contains("x86_64-apple-darwin") {
        wrong.push("chant.config.ts builds x86_64-apple-darwin".into());
    }

    // release.yml is chant's render of the config: the same build jobs, so a
    // hand edit or a render left out shows here.
    let workflow = read(".github/workflows/release.yml");
    let jobs = workflow_builds(&workflow);
    if jobs != builds {
        wrong.push(format!(
            "release.yml's build jobs {jobs:?} aren't chant.config.ts's {builds:?}: render it again (just release-workflow)"
        ));
    }
    for word in ["darwin-amd64", "x86_64-apple-darwin"] {
        if workflow.contains(word) {
            wrong.push(format!("release.yml names {word}"));
        }
    }

    let formula = read("scripts/release/homebrew/gp.rb");
    if formula.contains("x86_64-apple-darwin") {
        wrong.push("the Homebrew formula has an Intel Mac archive".into());
    }
    let mac = formula
        .split("on_macos do")
        .nth(1)
        .and_then(|s| s.split("on_linux do").next())
        .unwrap_or("");
    if !mac.contains("depends_on arch: :arm64") {
        wrong.push("the Homebrew formula doesn't hold a Mac to Apple silicon".into());
    }

    let page = read("site/src/content/docs/install.md");
    if page.contains("x86_64-apple-darwin") {
        wrong.push("the install page offers an Intel Mac archive".into());
    }
    if page.contains("`/usr/local/bin/gp` on an Intel") {
        wrong.push("the install page gives Homebrew's Intel Mac path".into());
    }

    let doc = read("docs/release.md");
    if doc.contains("build-darwin-amd64") {
        wrong.push("docs/release.md names a build-darwin-amd64 job".into());
    }
    let n = ["no", "one", "two", "three", "four", "five", "six"]
        .get(builds.len())
        .copied()
        .unwrap_or("many");
    if !doc.contains(&format!("records the {n} archives")) {
        wrong.push(format!(
            "docs/release.md's cut row doesn't say it records the {n} archives"
        ));
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_build_lists_are_read_as_chant_and_the_workflow_give_them() {
    let config = r#"
const builds = [
  { name: "darwin-arm64", runner: "macos-15", target: "aarch64-apple-darwin" },
  // { name: "darwin-amd64", runner: "macos-15", target: "x86_64-apple-darwin" },
  { name: "linux-amd64", runner: "ubuntu-24.04", target: "x86_64-unknown-linux-gnu" },
].map(({ name }) => ({ name }));
const other = [{ name: "not-a-build" }];
"#;
    assert_eq!(config_builds(config), ["darwin-arm64", "linux-amd64"]);
    let workflow = "jobs:\n  gate:\n  build-darwin-arm64:\n    needs: gate\n  build-linux-amd64:\n    needs: [gate, build-darwin-arm64]\n  cut:\n";
    assert_eq!(workflow_builds(workflow), ["darwin-arm64", "linux-amd64"]);
}
