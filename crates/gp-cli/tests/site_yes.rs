//! The public site's pages (site/src/content/docs) say what gp does with a
//! change an agent lands: gp_run runs it at once, and no page says a landing
//! waits for the person's yes or a card. A paid call and a publish do wait
//! (decision 12 of issue 170), and the policy's rows here say so.

use std::fs;
use std::path::{Path, PathBuf};

use gp_mcp::policy::{Decision, decide, row};

/// The words of `s`, in small letters, with no punctuation.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A page's prose: its fenced blocks (a prompt to copy, a command's output)
/// and code spans (`--yes`, `--style CARD`) left out, a blank line or a
/// table's bar kept as the end of a sentence.
fn prose(page: &str) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in page.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            fenced = !fenced;
        } else if line.is_empty() {
            out.push_str(". ");
        } else if !fenced {
            for (i, part) in line.split('`').enumerate() {
                if i % 2 == 0 {
                    out.push_str(&part.replace('|', ". "));
                }
            }
            out.push(' ');
        }
    }
    out
}

/// The sentences of a page that speak of a landing together with a yes or a
/// card, and don't say there is none.
fn promised(page: &str) -> Vec<String> {
    prose(page)
        .split(['.', ';', '?', '!'])
        .filter(|s| {
            let w = words(s);
            let has = |any: &[&str]| w.iter().any(|w| any.contains(&w.as_str()));
            let call = w.iter().any(|w| w.starts_with("land"));
            let none = w
                .windows(2)
                .any(|p| p[0] == "no" && (p[1] == "yes" || p[1] == "card"));
            call && has(&["yes", "card", "cards"]) && !none
        })
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// Every page under `dir`.
fn pages(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            pages(&p, out);
        } else if p.extension().is_some_and(|e| e == "md" || e == "mdx") {
            out.push(p);
        }
    }
}

#[test]
fn the_finder_finds_a_promised_yes_and_no_true_words() {
    for wrong in [
        "You play on the page, and every landing waits for your YES there.",
        "A landing or a paid call shows up there as a card and waits.",
        "It lands\nonly on your yes.",
    ] {
        assert_eq!(promised(wrong).len(), 1, "{wrong}");
    }
    for right in [
        "A real run pays, so it needs `--yes` and your own key.",
        "A landing runs at once, with no card.",
        "It lands at once. A paid call waits for your yes.",
        "```\nNext: land it after the person's yes\n```",
        "| `gp theme sheet --style CARD` | A style card |\n| It lands | Yes, at once |",
    ] {
        assert_eq!(promised(right), Vec::<String>::new(), "{right}");
    }
}

#[test]
fn no_page_of_the_site_promises_a_yes_gp_run_never_asks() {
    // What the pages say rests on these: a paid call and a publish wait
    // for a yes, and a plain write of the model does not.
    for path in ["registry publish", "theme generate"] {
        let call = decide(row(path).unwrap(), &|_| false, &[]);
        assert!(matches!(call, Decision::NeedsYes(_)), "{path}: {call:?}");
    }
    let edit = decide(row("model check").unwrap(), &|_| false, &[]);
    assert!(matches!(edit, Decision::Run { .. }), "{edit:?}");
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/src/content/docs");
    let mut files = Vec::new();
    pages(&docs, &mut files);
    files.sort();
    let name = |p: &Path| p.strip_prefix(&docs).unwrap().display().to_string();
    for page in ["bring.md", "install.md"] {
        assert!(files.iter().any(|f| name(f) == page), "no page {page}");
    }
    let mut wrong = Vec::new();
    for f in &files {
        // The reference pages are written from gp's own help text.
        if name(f).starts_with("reference") {
            continue;
        }
        for s in promised(&fs::read_to_string(f).unwrap()) {
            wrong.push(format!("{}: {s}", name(f)));
        }
    }
    assert!(
        wrong.is_empty(),
        "gp_run runs a landing at once, and the site says one waits for a yes:\n{}",
        wrong.join("\n")
    );
}
