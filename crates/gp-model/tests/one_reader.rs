//! One reader and one writer of a model folder (GitHub issue 302). A
//! model is `model.toml` and its parts `model/NAME.toml`, so a file that
//! joins `model.toml` to a folder reads or writes only part of it. No Rust
//! file outside `gp_model::parts` does; tests' own fixtures apart (a
//! `#[cfg(test)]` module and the files under a crate's `tests` folder).

use std::path::{Path, PathBuf};

/// The ways of joining the file to a folder, built so this file doesn't
/// hold them whole.
fn joins() -> Vec<String> {
    let file = format!("\"model.{}\"", "toml");
    [
        "MODEL_FILE",
        "gp_model::MODEL_FILE",
        "crate::MODEL_FILE",
        file.as_str(),
    ]
    .iter()
    .map(|f| format!("join({f})"))
    .collect()
}

/// The lines of `text` before its test module that join the file.
fn joined(text: &str) -> Vec<String> {
    let joins = joins();
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        let t = line.trim();
        if (t == "#[cfg(test)]" || t.starts_with("#[cfg(any(test,"))
            && lines
                .clone()
                .map(|(_, l)| l.trim_start())
                .find(|l| !l.starts_with("#["))
                .is_some_and(|l| {
                    l.trim_start_matches("pub(crate) ")
                        .trim_start_matches("pub ")
                        .starts_with("mod ")
                })
        {
            break;
        }
        let code = line.split("//").next().unwrap_or("");
        let squeezed: String = code.split_whitespace().collect();
        if joins.iter().any(|j| squeezed.contains(j.as_str())) {
            out.push(format!("{}: {}", i + 1, line.trim()));
        }
    }
    out
}

/// A file that is a test module of its own: `tests.rs`, `NAME_tests.rs`
/// or a file in a `tests` folder.
fn test_only(f: &Path) -> bool {
    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || f.components().any(|c| c.as_os_str() == "tests")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn no_file_but_the_reader_joins_the_model_file_to_a_folder() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for c in std::fs::read_dir(&crates).unwrap().flatten() {
        rust_files(&c.path().join("src"), &mut files);
    }
    assert!(files.len() > 100, "{} files", files.len());
    let reader = crates.join("gp-model/src/parts.rs");
    let mut found = Vec::new();
    for f in files.iter().filter(|f| **f != reader && !test_only(f)) {
        let text = std::fs::read_to_string(f).unwrap();
        for at in joined(&text) {
            found.push(format!(
                "{}:{at}",
                f.strip_prefix(&crates).unwrap_or(f).display()
            ));
        }
    }
    assert!(
        found.is_empty(),
        "read or write a model through gp_model::parts, not by joining model.toml to a folder:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_scan_finds_a_join_and_skips_a_test_module() {
    let file = format!("model.{}", "toml");
    let text = format!(
        "let a = dir.join(\"{file}\");\nlet b = dir.join( gp_model::MODEL_FILE );\n#[cfg(test)]\nmod tests {{\n    let c = d.join(\"{file}\");\n}}\n"
    );
    let found = joined(&text);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("1:") && found[1].starts_with("2:"));
}
