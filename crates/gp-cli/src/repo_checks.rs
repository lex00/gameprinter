//! Tests that hold the repo's checks together: the justfile's tests
//! lane, check.yml's sorting of a push, the doc readers' list, the name
//! check and the tests' runner (scripts/check/). They lived in the tool
//! gate's tests until the tool gate was deleted (GitHub issue 202); they
//! hold what `just check` and GitHub's check run, not the gate.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::loop_cmd::docs_only;

/// The tests' runner, as `just test` runs it.
const TEST_BINARIES: &str = include_str!("../../../scripts/check/test-binaries.py");
/// The test binaries that never run beside each other.
const SERIAL_TESTS: &str = "scripts/check/serial-tests.txt";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn git_in(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {o:?}");
}

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    gp_mcp::proc::make_executable(path).unwrap();
}

/// A FAIL line names the tests cargo says failed.
#[test]
fn the_failed_tests_are_read_from_cargos_output() {
    let out = "running 3 tests\ntest a::b ... ok\ntest serve::agent::tests::slow ... FAILED\ntest c ... FAILED\n\nfailures:\n";
    assert_eq!(
        crate::tool_preflight::failed_tests(out),
        ["serve::agent::tests::slow", "c"]
    );
    // A quiet run's words, as cargo test -q gives them, with the name once
    // though the failures list has it again.
    let quiet = "running 2 tests\n. 1/2\nshelf::tests::holds_a_jar --- FAILED\n\nfailures:\n\n---- shelf::tests::holds_a_jar stdout ----\n\nfailures:\n    shelf::tests::holds_a_jar\n\ntest result: FAILED. 1 passed; 1 failed\n";
    assert_eq!(
        crate::tool_preflight::failed_tests(quiet),
        ["shelf::tests::holds_a_jar"]
    );
}

/// `just test`, which `just check` runs, unsets GP_GAMES_DIR and points
/// GP_ROM_DIR at an empty folder before the tests' runner (with the
/// tree's serial list), and
/// fails when that folder holds a file (row tests-run-without-roms).
#[test]
fn just_test_runs_with_no_roms_and_no_games() {
    let justfile = include_str!("../../../justfile");
    let recipe: Vec<&str> = justfile
        .lines()
        .skip_while(|l| *l != "test SHARD=\"\":")
        .skip(1)
        .take_while(|l| l.starts_with("    ") || l.is_empty())
        .collect();
    let at = |needle: &str| {
        recipe
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("just test has no line with {needle}"))
    };
    let first_cargo = at("scripts/check/test-binaries.py");
    assert!(recipe[first_cargo].contains(&format!("--serial {SERIAL_TESTS}")));
    for needle in [
        "unset GP_GAMES_DIR",
        "export GP_ROM_DIR=",
        "ls -A \"$GP_ROM_DIR\"",
    ] {
        assert!(
            at(needle) < first_cargo,
            "{needle} after the first cargo test"
        );
    }
    assert!(recipe[at("export GP_ROM_DIR=")].contains("no-roms"));
}

/// `just test` puts every crate the lock names in cargo's cache before
/// any test runs: gp-kit's make runs cargo
/// metadata --offline, which reads them all, and GitHub's tests job,
/// whose cache held only what its build compiled, failed on a crate of
/// another platform (trouble-github-s-check-of-gameprinter-fails-on-c77ece).
#[test]
fn the_tests_lane_fetches_every_locked_crate_before_the_tests() {
    let justfile = include_str!("../../../justfile");
    let recipe: Vec<&str> = justfile
        .lines()
        .skip_while(|l| *l != "test SHARD=\"\":")
        .skip(1)
        .take_while(|l| l.starts_with("    ") || l.is_empty())
        .map(str::trim)
        .collect();
    let fetch = recipe
        .iter()
        .position(|l| *l == "cargo fetch --locked || exit")
        .unwrap_or_else(|| panic!("just test fetches no crates:\n{}", recipe.join("\n")));
    let tests = recipe
        .iter()
        .position(|l| l.contains("scripts/check/test-binaries.py"))
        .expect("just test runs the test binaries");
    assert!(fetch < tests, "the fetch is after the tests start");
    // The tests lane GitHub runs is that recipe.
    let check_tests: Vec<&str> = justfile
        .lines()
        .skip_while(|l| *l != "_check-tests SHARD=\"\":")
        .take_while(|l| !l.is_empty())
        .collect();
    assert!(
        check_tests
            .iter()
            .any(|l| l.contains("exec scripts/check/step.sh test just --no-deps test")),
        "{check_tests:?}"
    );
}

#[test]
fn words_only_is_markdown_and_the_sites_pages_never_cli_md_or_code() {
    assert!(docs_only(
        "README.md\nsite/src/content/docs/themes.md\ndocs/landing.md"
    ));
    assert!(docs_only("site/public/logo.svg"));
    assert!(!docs_only("CLI.md"));
    assert!(!docs_only("docs/landing.md\ncrates/gp-cli/src/main.rs"));
    assert!(!docs_only("site/src/components/Landing.astro"));
    assert!(!docs_only("justfile"));
}

/// check.yml's sorting of a push (scripts/check/what-changed.sh) keeps
/// the rule for words alone (crate::loop_cmd::docs_only), and calls a
/// change of the version
/// lines alone a version push.
#[test]
fn check_yml_sorts_a_push_by_the_rule_for_words() {
    let script = repo_root().join("scripts/check/what-changed.sh");
    let kind = |files: &str| {
        let mut c = Command::new("bash")
            .arg(&script)
            .arg("--files")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(files.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        assert!(o.status.success());
        String::from_utf8(o.stdout).unwrap().trim().to_owned()
    };
    for files in [
        "README.md\nsite/src/content/docs/themes.md",
        "site/public/logo.svg",
        "CLI.md",
        "CHANGELOG.md\ncrates/gp-cli/src/main.rs",
        "site/src/components/Landing.astro",
        "justfile",
        "plugin/skills/x/SKILL.md",
    ] {
        let want = if docs_only(files) { "docs" } else { "full" };
        assert_eq!(kind(&format!("{files}\n")), want, "{files}");
    }
    // A made-up checkout: the stamp commit's lines alone are a version
    // push; any other line in the same files is a full one.
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    let g = |args: &[&str]| {
        let o = Command::new("git")
            .current_dir(r)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?}");
        String::from_utf8(o.stdout).unwrap().trim().to_owned()
    };
    let put = |f: &str, t: &str| {
        let p = r.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    };
    let toml = |v: &str, edition: &str| {
        format!("[package]\nname = \"gp-cli\"\nversion = \"{v}\"\nedition = \"{edition}\"\n")
    };
    let json =
        |v: &str| format!("{{\n  \"name\": \"gp\",\n  \"version\": \"{v}\",\n  \"x\": 1\n}}\n");
    g(&["init", "-q", "-b", "main"]);
    put("crates/gp-cli/Cargo.toml", &toml("0.1.9", "2024"));
    put("plugin/.claude-plugin/plugin.json", &json("0.1.9"));
    put("docs/a.md", "words\n");
    g(&["add", "-A"]);
    g(&["commit", "-q", "-m", "start"]);
    let base = g(&["rev-parse", "HEAD"]);
    let sort = |base: &str| {
        let o = Command::new("bash")
            .current_dir(r)
            .arg(&script)
            .arg(base)
            .output()
            .unwrap();
        assert!(o.status.success());
        String::from_utf8(o.stdout).unwrap().trim().to_owned()
    };
    put("crates/gp-cli/Cargo.toml", &toml("0.1.10", "2024"));
    put("plugin/.claude-plugin/plugin.json", &json("0.1.10"));
    g(&["commit", "-q", "-am", "stamp"]);
    assert_eq!(sort(&base), "version");
    let stamp = g(&["rev-parse", "HEAD"]);
    put("crates/gp-cli/Cargo.toml", &toml("0.1.10", "2021"));
    g(&["commit", "-q", "-am", "edition"]);
    assert_eq!(sort(&stamp), "full");
    assert_eq!(sort(&base), "full");
    let edition = g(&["rev-parse", "HEAD"]);
    put("docs/a.md", "other words\n");
    g(&["commit", "-q", "-am", "words"]);
    assert_eq!(sort(&edition), "docs");
    // A first push's zeros, or a commit that isn't here: the whole check.
    assert_eq!(sort("0000000000000000000000000000000000000000"), "full");
    assert_eq!(sort("not-a-commit"), "full");
}

/// Whether a source line reads a Markdown file of the repo, by
/// scripts/check/doc-readers.txt's rule: an include_str! of a .md file,
/// a string naming a .md file under docs/ (after any ../), CHANGELOG.md
/// or SKILL.md anywhere, or one of three top files named as a string.
fn doc_reader(line: &str) -> bool {
    if line.contains("CHANGELOG.md") || line.contains("SKILL.md") {
        return true;
    }
    if ["AGENTS", "ARCHITECTURE", "README"]
        .iter()
        .any(|n| line.contains(&format!("\"{n}.md\"")))
    {
        return true;
    }
    let quoted = |rest: &str| {
        rest.split('"')
            .next()
            .filter(|s| s.ends_with(".md"))
            .is_some()
    };
    let mut at = 0;
    while let Some(i) = line[at..].find("include_str!(\"") {
        let rest = &line[at + i + "include_str!(\"".len()..];
        if let Some(end) = rest.find('"')
            && rest[..end].ends_with(".md")
            && rest[end..].starts_with("\")")
        {
            return true;
        }
        at += i + 1;
    }
    for (i, _) in line.match_indices('"') {
        let mut rest = &line[i + 1..];
        while let Some(r) = rest.strip_prefix("../") {
            rest = r;
        }
        if rest.starts_with("docs/") && rest.contains('"') && quoted(rest) {
            return true;
        }
    }
    false
}

/// Every source file in crates/ that reads the repo's words is in the
/// list scripts/check/doc-tests.sh runs on a push of words alone, and
/// the list holds no other.
#[test]
fn the_doc_readers_list_is_every_reader_of_the_repo_s_words() {
    let root = repo_root();
    let mut found = BTreeSet::new();
    let mut stack = vec![root.join("crates")];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "target") {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "rs")
                && fs::read_to_string(&p).is_ok_and(|t| t.lines().any(doc_reader))
            {
                let rel = p
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                found.insert(rel);
            }
        }
    }
    let listed: BTreeSet<String> = fs::read_to_string(root.join("scripts/check/doc-readers.txt"))
        .unwrap()
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    let missing: Vec<&String> = found.difference(&listed).collect();
    let extra: Vec<&String> = listed.difference(&found).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "scripts/check/doc-readers.txt: add {missing:?}, remove {extra:?}"
    );
    assert!(doc_reader(r#"let d = include_str!("../../../docs/x.md");"#));
    assert!(doc_reader(r#"root.join("docs/workers.md")"#));
    assert!(!doc_reader(r#"root.join("notes.md")"#));
}

/// The tool's recipes and check scripts read no game's own files (row
/// game-checks-out-of-tools): the checks that ran on each game of the
/// games checkout live in the games repo, calling an installed gp. Fails
/// while the justfile or scripts/check names one of those files, defines
/// one of the recipes that read them, or a doc tells you to run one.
#[test]
fn the_tools_checks_read_no_games_files() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let mut left = Vec::new();
    let mut scripts = vec![repo.join("justfile")];
    if let Ok(dir) = std::fs::read_dir(repo.join("scripts/check")) {
        scripts.extend(dir.flatten().map(|e| e.path()));
    }
    for f in &scripts {
        let text = read(f).to_lowercase();
        for file in ["corpus.toml", "mame-captures", "checks.toml", "bench.toml"] {
            if text.contains(file) {
                left.push(format!("{} names {file}", f.display()));
            }
        }
    }
    let gone = [
        "check-all",
        "play-web-arcade",
        "check-roms",
        "check-profiles-roms",
        "check-clip-agree-roms",
        "_game-module",
        "_rom-tier",
        "web-parity-arcade",
    ];
    let justfile = read(&repo.join("justfile"));
    for line in justfile.lines() {
        for r in gone {
            if line
                .strip_prefix(r)
                .is_some_and(|rest| rest.starts_with([' ', ':']))
            {
                left.push(format!("the justfile defines {r}"));
            }
        }
    }
    let mut docs = vec![repo.join("README.md"), repo.join("ARCHITECTURE.md")];
    let mut dirs = vec![repo.join("docs")];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "md") {
                docs.push(p);
            }
        }
    }
    for doc in &docs {
        let text = read(doc);
        for r in gone {
            let said = format!("just {r}");
            let named = text.match_indices(&said).any(|(i, _)| {
                !text[i + said.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
            });
            if named {
                left.push(format!("{} names {said}", doc.display()));
            }
        }
    }
    assert!(left.is_empty(), "left in the tool:\n{}", left.join("\n"));
}

/// The real name check (scripts/check/no-game-names.sh) fails on an old
/// game's disassembly name and on its hooks' prefix, which aren't a
/// ported game's folder, and passes a file with neither (row
/// old-disassembly-names-in-tests). The words are built here from parts,
/// so this file doesn't trip the check itself.
#[test]
fn the_name_check_finds_old_disassembly_names() {
    let old = concat!("sm", "b");
    let check = |body: &str| -> (i32, String) {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("scripts/check/no-game-names.sh");
        script(&at, include_str!("../../../scripts/check/no-game-names.sh"));
        fs::create_dir_all(dir.path().join("crates/gp-x/src")).unwrap();
        fs::write(dir.path().join("crates/gp-x/src/lib.rs"), body).unwrap();
        git_in(dir.path(), &["init", "-q", "-b", "main"]);
        let o = Command::new("bash")
            .arg(&at)
            .env_remove("GP_GAMES_DIR")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), text)
    };
    for body in [
        format!("// Cited as {old}dis@7e8e9777.\n"),
        format!("// At {}DIS.ASM:12.\n", old.to_uppercase()),
        format!("// The hook {old}_crow keeps it.\n"),
    ] {
        let (rc, text) = check(&body);
        assert_eq!(rc, 1, "{body}: {text}");
        assert!(text.contains("crates/gp-x/src/lib.rs:1:"), "{text}");
    }
    let (rc, text) = check("// Cited as rooftopdis@7e8e9777, hook rooftop_crow.\n");
    assert_eq!(rc, 0, "{text}");
}

/// The real name check scans the justfile and .github/workflows/ too
/// (GitHub issue 85: neither was scanned, and both are code every
/// check and every push reads). A recipe or a workflow line that names
/// an old game fails with its file and line, by git's search and by
/// plain grep's (a tree that is no git repository); made-up names
/// pass. The words are built here from parts, so this file doesn't
/// trip the check itself.
#[test]
fn the_name_check_scans_the_justfile_and_the_workflows() {
    let old = concat!("sm", "b1");
    let check = |file: &str, body: &str, in_git: bool| -> (i32, String) {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("scripts/check/no-game-names.sh");
        script(&at, include_str!("../../../scripts/check/no-game-names.sh"));
        let f = dir.path().join(file);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, body).unwrap();
        if in_git {
            git_in(dir.path(), &["init", "-q", "-b", "main"]);
        }
        let o = Command::new("bash")
            .arg(&at)
            .env_remove("GP_GAMES_DIR")
            // Outside git's reach, so the plain grep is what runs.
            .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        (o.status.code().unwrap_or(-1), text)
    };
    for in_git in [true, false] {
        for file in ["justfile", ".github/workflows/check.yml"] {
            let (rc, text) = check(file, &format!("# first\n# as {old} did it\n"), in_git);
            assert_eq!(rc, 1, "{file} (git {in_git}): {text}");
            assert!(text.contains(&format!("{file}:2:")), "{text}");
            let (rc, text) = check(file, "# as rooftop did it\n", in_git);
            assert_eq!(rc, 0, "{file} (git {in_git}): {text}");
            assert!(
                text.contains("the justfile and .github/workflows/"),
                "{text}"
            );
        }
    }
}

/// The name check knows the games the tools were first written for
/// (row no-old-game-names): it passes on this repo, and fails on a tree
/// whose crates/ names one of them, the short name as a word of its
/// own, but not on a longer word that only starts with its letters.
/// The names are put together here so this file names none.
#[test]
fn no_old_game_names_in_crates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let run = |tree: &Path| {
        std::process::Command::new("bash")
            .arg(tree.join("scripts/check/no-game-names.sh"))
            .env_remove("GP_GAMES_DIR")
            .output()
            .unwrap()
    };
    let o = run(&root);
    assert!(
        o.status.success(),
        "the repo names an old game:\n{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let check = fs::read_to_string(root.join("scripts/check/no-game-names.sh")).unwrap();
    for (line, named) in [
        (concat!("// as sm", "b1 did it"), true),
        (concat!("// the SM", "B way"), true),
        (concat!("// a sm", "b-music list"), true),
        (concat!("// m", "m2 spawns"), true),
        (concat!("// the sm", "bdis labels"), true),
        ("// as rooftop did it", false),
    ] {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("scripts/check")).unwrap();
        fs::create_dir_all(t.path().join("crates/gp-x/src")).unwrap();
        fs::write(t.path().join("scripts/check/no-game-names.sh"), &check).unwrap();
        fs::write(t.path().join("crates/gp-x/src/lib.rs"), format!("{line}\n")).unwrap();
        let o = run(t.path());
        assert_eq!(
            o.status.code(),
            Some(if named { 1 } else { 0 }),
            "{line}:\n{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }
}

/// The runner's cut of a binary's tests into parts by the starts of
/// their names is every name once, whatever the prefixes: a name goes
/// to the first prefix that fits and else to the last part.
#[test]
fn the_parts_of_a_binary_are_its_tests_each_in_exactly_one() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("test-binaries.py");
    fs::write(&script, TEST_BINARIES).unwrap();
    let check = r#"
import importlib.util, itertools, sys
spec = importlib.util.spec_from_file_location("tb", sys.argv[1])
tb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tb)
names = ["a::one", "a::two", "ab::one", "b::one", "b::c::two", "one", "zz"]
prefixes = ["a::", "a", "b::", "b::c::", "one", "q::", ""]
for n in range(0, 4):
    for chosen in itertools.permutations(prefixes, n):
        parts = tb.cut(names, list(chosen))
        assert len(parts) == n + 1, (chosen, parts)
        assert tb.held(parts, names), (chosen, parts)
        for i, part in enumerate(parts[:-1]):
            for name in part:
                assert name.startswith(chosen[i]), (chosen, parts)
                assert not any(name.startswith(p) for p in chosen[:i]), (chosen, parts)
        assert not any(name.startswith(p) for name in parts[-1] for p in chosen), (chosen, parts)
assert tb.cut(names, ["a::", "b::"]) == [["a::one", "a::two"], ["b::one", "b::c::two"], ["ab::one", "one", "zz"]]
print("held")
"#;
    let o = Command::new("python3")
        .args(["-I", "-B", "-c", check])
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "held",
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// The runner's own cut of names into parts (`--split N`, no cargo):
/// each line `I<tab>NAME` as a part's number and the name.
fn split_names(
    names: &[String],
    n: usize,
    times: Option<&Path>,
) -> std::result::Result<Vec<(usize, String)>, String> {
    let dir = tempfile::tempdir().unwrap();
    let runner = dir.path().join("test-binaries.py");
    fs::write(&runner, TEST_BINARIES).unwrap();
    let mut cmd = Command::new("python3");
    cmd.args(["-I", "-B"])
        .arg(&runner)
        .args(["--split", &n.to_string()]);
    if let Some(t) = times {
        cmd.arg("--times").arg(t);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let text: String = names.iter().map(|n| format!("{n}\n")).collect();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).into_owned());
    }
    Ok(String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(|l| {
            let (i, name) = l.split_once('\t').unwrap_or_else(|| panic!("{l}"));
            (i.parse().unwrap(), name.to_owned())
        })
        .collect())
}

/// The shards of GitHub's tests lane are every run, each in exactly one
/// (GitHub issue 122): whatever the names, the kept times and the count
/// of parts, the parts the runner cuts hold each name once and nothing
/// else, the same for the names in any order, so every runner of one
/// commit cuts the same parts. Held on the names the repo's kept times
/// list (scripts/check/test-times.tsv), on those with names the file
/// has no line for, and with no times at all. With the repo's times
/// three parts are even to within the fourth-longest run, and the
/// three longest runs are in three different parts.
#[test]
fn the_shards_are_every_test_run_each_in_exactly_one() {
    let times_file = repo_root().join("scripts/check/test-times.tsv");
    let times: Vec<(String, f64)> = fs::read_to_string(&times_file)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (name, secs) = l.split_once('\t').unwrap_or_else(|| panic!("{l}"));
            (name.to_owned(), secs.parse().unwrap())
        })
        .collect();
    assert!(times.len() > 50, "{} kept times", times.len());
    assert!(times.iter().any(|(n, _)| n == "doctests"));
    let kept: Vec<String> = times.iter().map(|(n, _)| n.clone()).collect();
    let mut more = kept.clone();
    more.extend((0..7).map(|i| format!("gp-new.made_up_{i}")));
    let few: Vec<String> = vec!["gp-a".into(), "gp-b.c".into()];
    for names in [&kept, &more, &few] {
        let want: BTreeSet<&String> = names.iter().collect();
        for with_times in [true, false] {
            let t = with_times.then_some(times_file.as_path());
            for n in 1..=8 {
                let parts = split_names(names, n, t).unwrap();
                assert_eq!(parts.len(), names.len(), "{n} parts: a name twice or lost");
                let got: BTreeSet<&String> = parts.iter().map(|(_, name)| name).collect();
                assert_eq!(got, want, "{n} parts");
                assert!(parts.iter().all(|(i, _)| (1..=n).contains(i)), "{n} parts");
                let mut turned = (*names).clone();
                turned.reverse();
                let mut again = split_names(&turned, n, t).unwrap();
                let mut first = parts.clone();
                again.sort();
                first.sort();
                assert_eq!(first, again, "{n} parts, the names turned round");
            }
        }
    }
    // One part is the whole lane.
    assert!(
        split_names(&kept, 1, Some(&times_file))
            .unwrap()
            .iter()
            .all(|(i, _)| *i == 1)
    );
    // The repo's three parts.
    let secs = |name: &str| times.iter().find(|(n, _)| n == name).unwrap().1;
    let parts = split_names(&kept, 3, Some(&times_file)).unwrap();
    let load = |i: usize| -> f64 {
        parts
            .iter()
            .filter(|(p, _)| *p == i)
            .map(|(_, n)| secs(n))
            .sum()
    };
    let loads = [load(1), load(2), load(3)];
    let mut by_secs: Vec<f64> = times.iter().map(|(_, s)| *s).collect();
    by_secs.sort_by(|a, b| b.total_cmp(a));
    let (most, least) = (
        loads.iter().cloned().fold(f64::MIN, f64::max),
        loads.iter().cloned().fold(f64::MAX, f64::min),
    );
    assert!(most - least <= by_secs[3], "{loads:?}");
    let mut longest = times.clone();
    longest.sort_by(|a, b| b.1.total_cmp(&a.1));
    let of = |name: &str| parts.iter().find(|(_, n)| n == name).unwrap().0;
    let three: BTreeSet<usize> = longest[..3].iter().map(|(n, _)| of(n)).collect();
    assert_eq!(three.len(), 3, "{:?}", &longest[..3]);
    // A name twice and no parts are refused, with nothing cut.
    let twice = vec!["gp-a".to_owned(), "gp-a".to_owned()];
    let why = split_names(&twice, 2, None).unwrap_err();
    assert!(why.contains("a name is there twice"), "{why}");
    let why = split_names(&few, 0, None).unwrap_err();
    assert!(why.contains("no parts"), "{why}");
}

/// The commit-subject rule (GitHub issue 194) runs in the hook, in `just
/// check`'s Rust lane and in GitHub's check with the push's base, and its
/// floor keeps old history out.
#[test]
fn commit_subjects_are_checked_by_the_hook_just_check_and_ci() {
    let root = repo_root();
    let hook = fs::read_to_string(root.join(".githooks/commit-msg")).unwrap();
    assert!(hook.contains("scripts/check/commit-subjects.py\" --message"));
    let justfile = fs::read_to_string(root.join("justfile")).unwrap();
    assert!(justfile.contains("python3 -I -B scripts/check/commit-subjects.py\n"));
    let ci = fs::read_to_string(root.join(".github/workflows/check.yml")).unwrap();
    assert_eq!(ci.matches("GP_COMMIT_BASE: ").count(), 2, "check.yml");
    let check = fs::read_to_string(root.join("scripts/check/commit-subjects.py")).unwrap();
    assert!(check.contains("LIMIT = 72\n"));
    assert!(check.contains("FLOOR = \""));
}

/// The files under crates/ (this one left out, which names what it looks
/// for) whose text, with every space and line break taken out, holds one
/// of `needles`, each written with no space in it.
fn crates_naming(needles: &[&str]) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != "target" {
                    walk(&p, out);
                }
            } else {
                out.push(p);
            }
        }
    }
    let crates = repo_root().join("crates");
    let me = Path::new(file!()).file_name().unwrap();
    let mut files = Vec::new();
    walk(&crates, &mut files);
    let mut hits = Vec::new();
    for f in files {
        if f.file_name() == Some(me) && f.parent().is_some_and(|d| d.ends_with("gp-cli/src")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        let flat: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if needles.iter().any(|n| flat.contains(n)) {
            hits.push(f.strip_prefix(&crates).unwrap_or(&f).display().to_string());
        }
    }
    hits.sort();
    hits
}

/// GitHub issue 213: each store nothing read is gone with the code that
/// wrote it, and no code names its path again (docs/stores.md lists the
/// stores that stay, each with its writer and reader).
#[test]
fn no_code_names_a_deleted_store() {
    let gone: &[(&str, &[&str])] = &[
        (
            "the picture proposals, $GP_HOME/work/proposals/pictures",
            &[
                "proposals/pictures",
                r#".join("proposals").join("pictures")"#,
            ],
        ),
        (
            "the hand steps' plans, $GP_HOME/work/theme-steps",
            &["work/theme-steps", r#".join("theme-steps")"#],
        ),
        (
            "a character flow's state, RUN/characters/NAME",
            &["RUN/characters/", r#"run.join("characters")"#],
        ),
        (
            "the scenery flow's state, RUN/scenery",
            &["RUN/scenery", r#"run.join("scenery")"#],
        ),
        ("the cast plan, cast.toml", &["cast.toml"]),
        (
            "the old character records, RUN/poses/characters/NAME.toml",
            &["poses/characters", r#"poses(run).join("characters")"#],
        ),
        (
            "the old publish record in the home",
            &[concat!("d", "k-publish")],
        ),
        (
            "the legacy themes index, themes/index/GAME.toml, and its mirror copy (issue 165)",
            &[
                "themes/index/",
                "index/themes/",
                "themes_index_key",
                "gp_package::index",
                "mirrors.toml",
            ],
        ),
    ];
    for (what, needles) in gone {
        let hits = crates_naming(needles);
        assert!(hits.is_empty(), "{what} is named in {hits:?}");
    }
}
