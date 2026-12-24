//! `gp search` and `gp index`: full-text search over gp's files (GitHub
//! issue 216), through the derived index of crate gp-search.
//!
//! The index is built from files only, under the home
//! (`$GP_HOME/work/index/search/`), keyed by the hash of what it was read
//! from, and rebuilt when that changes; it is never the only copy of
//! anything (gp_search's rule). What it reads:
//!
//! | Kind | From |
//! |---|---|
//! | doc | each `## ` and `### ` section of the checkout's docs/*.md, AGENTS.md and the site's pages |
//! | guide | each section of docs/guides/*.md, when there are guides |
//! | skill | each section of skills/*/SKILL.md, else the skills this gp carries |
//! | command | each gp command's help, from gp's own clap tree |
//! | tool | each named tool of gp's MCP server, its description and its arguments |
//! | row | each row of every quest log and its archive (`$GP_HOME/mechanics/*/`) |
//! | issue | gameprinter's GitHub issues, from the cache `gp index rebuild --issues` fills with `gh` |
//! | picture | each picture record's prompts (a pose's or element's TOML) in the games checkout's theme sources and the home's theme runs |
//! | verdict | each verdict line with its words or reason (`verdicts.jsonl`), and a candidate's refusal reason |
//!
//! A search answers (GitHub issue 344): each hit is a record's id and path,
//! the short passage of it that holds the words, and how to reach what it
//! says ([`reach`]): the commands and tools it names with when each is
//! used, or how to read the record. With no kind asked for, the pages on
//! what gp does and has come before the records of work done ([`weigh`]).
//! The hooks that run the search for an agent are in crate::ask_first. Only
//! [`gp_search::rebuild`] writes the index: `gp index rebuild`, and `gp
//! search` when the index is missing or stale. Filing a row (`gp mechanic
//! propose`) reads the index as it is for a likely duplicate
//! ([`likely_duplicates`]) and rebuilds nothing.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use gp_evidence::Paths;
use gp_search::{Built, Entry, Hit, Query, State};
use serde_json::{Value, json};

use crate::Outcome;

/// The repo whose GitHub issues the index reads.
pub(crate) const ISSUES_REPO: &str = "lex00/gameprinter";

/// The most issues one fetch reads.
const ISSUES_LIMIT: &str = "3000";

/// The index's folder in the home.
pub(crate) fn index_dir(home: &Path) -> PathBuf {
    home.join("work").join("index").join("search")
}

/// The cache of GitHub issues the index reads, filled only by `gp index
/// rebuild --issues`.
pub(crate) fn issues_file(home: &Path) -> PathBuf {
    home.join("work").join("index").join("issues.json")
}

#[derive(Args, Clone)]
pub struct SearchArgs {
    /// What to look for: words, or a query (`"exact words"`, `title:pose`,
    /// `+must -not`).
    #[arg(required = true, num_args = 1..)]
    pub words: Vec<String>,
    /// Only records of this kind: doc, guide, skill, command, tool, row,
    /// issue, picture or verdict. Give it again for more.
    #[arg(long = "kind", value_name = "KIND")]
    pub kinds: Vec<String>,
    /// The most hits.
    #[arg(long, default_value_t = 10)]
    pub limit: usize,
    /// Search the index as it is, even when stale: no rebuild.
    #[arg(long)]
    pub no_rebuild: bool,
}

#[derive(Subcommand, Clone)]
pub enum IndexCmd {
    /// Build the search index again from the files: the docs, guides and
    /// skills, every command's help, the quest logs, the cached GitHub
    /// issues and the picture records' prompts and verdicts. The only
    /// command that writes the index; deleting its folder loses nothing.
    ///
    /// Example: gp index rebuild --issues
    Rebuild {
        /// Fill the issue cache first from GitHub with gh (it reads
        /// gameprinter's issues; it writes nothing there).
        #[arg(long)]
        issues: bool,
    },
    /// Whether the search index is fresh: built from the files as they are
    /// now (by their hash), stale or missing, with what it holds.
    Status,
}

const KINDS: &[&str] = &[
    "way", "doc", "guide", "skill", "command", "tool", "row", "issue", "picture", "verdict",
];

/// The kinds that say what gp does and has, not what was done or asked.
pub(crate) const HAS: &[&str] = &["way", "doc", "guide", "skill", "command", "tool"];

/// What a hit counts for beside another when no kind is asked for: a
/// research report is not how gp works, and a row, an issue or a picture
/// record that shares the words comes after what gp has for them.
pub(crate) fn weigh(kind: &str, id: &str) -> f32 {
    match kind {
        // A way of working answers the question whole (GitHub issue 383):
        // it comes ahead of a page that only shares its words.
        "way" => 1.6,
        "doc" if id.starts_with("doc:docs/research/") => 0.4,
        "doc" | "guide" | "skill" | "command" | "tool" => 1.0,
        "issue" => 0.6,
        _ => 0.4,
    }
}

/// Where the index reads from.
pub(crate) struct Sources {
    /// The gameprinter checkout (its docs, guides and skills).
    pub repo: Option<PathBuf>,
    pub home: PathBuf,
    /// The games checkout (its themes' picture records).
    pub games: Option<PathBuf>,
}

impl Sources {
    pub(crate) fn here(home: &Path, games: Option<&Path>) -> Self {
        Sources {
            repo: crate::repo::find_repo(|d| {
                d.join("docs").join("mcp.md").is_file() && d.join("crates").is_dir()
            }),
            home: home.to_owned(),
            games: games
                .map(Path::to_owned)
                .or_else(|| crate::roms_cmd::games_dir(None)),
        }
    }
}

/// A section's slug: lower-case letters, digits and dashes.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// The first sentence of `s`, on one line, cut at about 200 characters.
fn first_sentence(s: &str) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = line.find(". ").map_or(line.len(), |i| i + 1);
    let first = &line[..end];
    if first.chars().count() <= 200 {
        return first.to_owned();
    }
    let t: String = first.chars().take(200).collect();
    format!("{}...", t.rsplit_once(' ').map_or(t.as_str(), |(a, _)| a))
}

/// The commands and named tools `text` names, by their ids in the index
/// and in its order: `` `gp WORDS` `` or a line of a fence that starts
/// with one, the longest words that are a command's, and a tool's name in
/// backticks or with a `_` in it. A command written with arguments keeps
/// them after a tab ([`Entry::uses`]).
fn names_in(text: &str, commands: &BTreeSet<String>, tools: &BTreeSet<&str>) -> Vec<String> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |id: String, written: &str| {
        if !out.iter().any(|(i, _)| *i == id) {
            out.push((id, written.to_owned()));
        }
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mut from = 0;
    while let Some(len) = text[from..].find(|c: char| !word(c)).or_else(|| {
        let rest = text.len() - from;
        (rest > 0).then_some(rest)
    }) {
        let w = &text[from..from + len];
        let before = text[..from].chars().next_back();
        let after = text[from + len..].chars().next();
        let quoted = before == Some('`');
        if w == "gp" && (quoted || before.is_none_or(|c| c == '\n')) {
            let phrase = text[from + len..]
                .split(['`', '\n'])
                .next()
                .unwrap_or_default();
            let words: Vec<&str> = phrase
                .split_whitespace()
                .take_while(|w| w.chars().all(word))
                .take(4)
                .collect();
            let known = (1..=words.len())
                .rev()
                .map(|n| words[..n].join(" "))
                .find(|p| commands.contains(p));
            if let Some(p) = known {
                let args = phrase.split(" #").next().unwrap_or_default().trim();
                let written = if args.contains(' ') && args != p && args.len() <= 80 {
                    format!("gp {args}")
                } else {
                    String::new()
                };
                add(format!("command:{p}"), &written);
            }
        } else if tools.contains(w)
            && !matches!(w, "gp_run" | "gp_commands")
            && (w.contains('_') || quoted && after == Some('`'))
        {
            add(format!("tool:{w}"), "");
        }
        from += len;
        from += text[from..].chars().next().map_or(0, char::len_utf8);
    }
    let join = |(id, written): (String, String)| {
        if written.is_empty() {
            id
        } else {
            format!("{id}\t{written}")
        }
    };
    out.into_iter().map(join).collect()
}

/// Gives each section of a page the commands and tools it names.
fn name_uses(entries: &mut [Entry]) {
    let commands: BTreeSet<String> = entries
        .iter()
        .filter_map(|e| e.id.strip_prefix("command:").map(str::to_owned))
        .collect();
    let list = gp_mcp::tools::list();
    let tools: BTreeSet<&str> = list.iter().map(|t| t.name).collect();
    for e in entries {
        if matches!(e.kind.as_str(), "doc" | "guide" | "skill") {
            e.uses = names_in(&e.text, &commands, &tools);
        }
    }
}

/// `text` with each name of a test in backticks (five words or more joined
/// by `_`) as `...`: a sentence run together, whose words would be found
/// where the page says nothing of them.
fn without_test_names(text: &str) -> String {
    let long = |w: &str| w.matches('_').count() >= 4 && !w.contains(char::is_whitespace);
    text.split('\n')
        .map(|l| {
            let parts: Vec<&str> = l
                .split('`')
                .enumerate()
                .map(|(i, w)| if i % 2 == 1 && long(w) { "..." } else { w })
                .collect();
            parts.join("`")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Markdown file's sections: its title and each `## `, `### ` or
/// `#### ` heading's words, as entries of `kind` at `rel`. A skill's hold
/// when it is used, its front matter's description.
fn md_sections(kind: &str, rel: &str, text: &str, out: &mut Vec<Entry>) {
    let text = &without_test_names(text);
    let mut title = rel.to_owned();
    let mut sections: Vec<(String, String)> = vec![(String::new(), String::new())];
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence && let Some(t) = line.strip_prefix("# ") {
            title = t.trim().to_owned();
        } else if !fence
            && sections.len() == 1
            && let Some(t) = line.strip_prefix("title: ")
        {
            // A site page's front matter names its title.
            title = t.trim().trim_matches('"').to_owned();
        } else if !fence
            && let Some(h) = line
                .strip_prefix("## ")
                .or_else(|| line.strip_prefix("### "))
                .or_else(|| line.strip_prefix("#### "))
        {
            sections.push((h.trim().to_owned(), String::new()));
            continue;
        }
        if let Some(s) = sections.last_mut() {
            s.1.push_str(line);
            s.1.push('\n');
        }
    }
    let when = text
        .lines()
        .take(12)
        .find_map(|l| l.strip_prefix("description: "))
        .filter(|_| kind == "skill")
        .map(first_sentence)
        .unwrap_or_default();
    let mut used = BTreeSet::new();
    for (heading, body) in sections {
        if heading.is_empty() && body.trim().is_empty() {
            continue;
        }
        let mut anchor = slug(&heading);
        let mut n = 1;
        while !used.insert(anchor.clone()) {
            n += 1;
            anchor = format!("{}-{n}", slug(&heading));
        }
        let id = if anchor.is_empty() {
            format!("{kind}:{rel}")
        } else {
            format!("{kind}:{rel}#{anchor}")
        };
        out.push(Entry {
            id,
            kind: kind.to_owned(),
            path: rel.to_owned(),
            title: if heading.is_empty() {
                title.clone()
            } else {
                format!("{title}: {heading}")
            },
            text: body,
            when: when.clone(),
            uses: Vec::new(),
        });
    }
}

/// Every `.md` file under `dir`, by its path from `root`, sorted.
fn md_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut items: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            md_files(root, &p, out);
        } else if p.extension().is_some_and(|e| e == "md")
            && let Ok(rel) = p.strip_prefix(root)
        {
            out.push((rel.to_string_lossy().replace('\\', "/"), p));
        }
    }
}

fn docs(repo: &Path, out: &mut Vec<Entry>) {
    let mut files = Vec::new();
    md_files(repo, &repo.join("docs"), &mut files);
    md_files(repo, &repo.join("site/src/content/docs"), &mut files);
    for top in ["AGENTS.md", "README.md"] {
        let p = repo.join(top);
        if p.is_file() {
            files.push((top.to_owned(), p));
        }
    }
    for (rel, p) in files {
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        // The research report 138: docs/guides/ is where the guides go, in
        // place of the skills; both are read while both are there.
        let kind = if rel.starts_with("docs/guides/") {
            "guide"
        } else {
            "doc"
        };
        md_sections(kind, &rel, &text, out);
    }
}

fn skills(repo: Option<&Path>, out: &mut Vec<Entry>) {
    let mut files = Vec::new();
    if let Some(r) = repo {
        md_files(r, &r.join("skills"), &mut files);
    }
    if files.is_empty() {
        for s in gp_mcp::prompts::SOURCES {
            md_sections("skill", s.path, s.text, out);
        }
        return;
    }
    for (rel, p) in files {
        if let Ok(text) = fs::read_to_string(&p) {
            md_sections("skill", &rel, &text, out);
        }
    }
}

fn commands(out: &mut Vec<Entry>) {
    let tree = crate::cli_tree::tree(crate::steps::root());
    for c in tree["commands"].as_array().into_iter().flatten() {
        let path = c["path"].as_str().unwrap_or_default();
        let mut text = c["help"].as_str().unwrap_or_default().to_owned();
        let when = first_sentence(&text);
        for a in c["args"].as_array().into_iter().flatten() {
            for k in ["name", "long", "help"] {
                if let Some(s) = a[k].as_str() {
                    text.push(' ');
                    text.push_str(s);
                }
            }
        }
        out.push(Entry {
            id: format!("command:{path}"),
            kind: "command".into(),
            path: String::new(),
            title: format!("gp {path}"),
            text,
            when,
            uses: Vec::new(),
        });
    }
}

/// Each named tool of gp's MCP server: its description, then what its
/// arguments are for.
fn tools(out: &mut Vec<Entry>) {
    fn about(v: &Value, out: &mut String) {
        let Some(p) = v["properties"].as_object() else {
            return;
        };
        for (name, a) in p {
            out.push_str(&format!(
                "\n{name}: {}",
                a["description"].as_str().unwrap_or_default()
            ));
        }
    }
    for t in gp_mcp::tools::list() {
        let mut text = t.description.to_owned();
        about(&t.input_schema, &mut text);
        out.push(Entry {
            id: format!("tool:{}", t.name),
            kind: "tool".into(),
            path: String::new(),
            title: format!("{}: {}", t.name, t.title),
            text,
            when: first_sentence(t.description),
            uses: Vec::new(),
        });
    }
}

/// The ways of working (gp_mcp::orient::WAYS; GitHub issue 383): what gp
/// can do, the way for a game with no ROM, recording and refining, and a
/// remake, each with the tools to reach for.
fn ways(out: &mut Vec<Entry>) {
    for w in gp_mcp::orient::WAYS {
        out.push(Entry {
            id: w.id.to_owned(),
            kind: "way".into(),
            path: String::new(),
            title: w.title.to_owned(),
            text: w.text.to_owned(),
            when: w.when.to_owned(),
            uses: w.uses.iter().map(|u| (*u).to_owned()).collect(),
        });
    }
}

/// Every string in a JSON value, joined.
fn strings(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

fn rows(home: &Path, out: &mut Vec<Entry>) {
    let root = home.join("mechanics");
    let Ok(rd) = fs::read_dir(&root) else { return };
    let mut games: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
    games.sort();
    for g in games {
        let game = g
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        for file in ["queue.json", "archive.json"] {
            let f = g.join(file);
            let Ok(t) = fs::read_to_string(&f) else {
                continue;
            };
            let Ok(list) = serde_json::from_str::<Vec<Value>>(&t) else {
                continue;
            };
            for r in list {
                let Some(name) = r["mechanic"].as_str() else {
                    continue;
                };
                let mut text = String::new();
                strings(&r, &mut text);
                let status = if file == "archive.json" {
                    "archived"
                } else {
                    r["status"].as_str().unwrap_or("open")
                };
                out.push(Entry {
                    id: format!("row:{game}/{name}"),
                    kind: "row".into(),
                    path: f.display().to_string(),
                    title: format!("{game} row {name} ({status})"),
                    text,
                    ..Entry::default()
                });
            }
        }
    }
}

fn issues(home: &Path, out: &mut Vec<Entry>) {
    let Ok(t) = fs::read_to_string(issues_file(home)) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&t) else {
        return;
    };
    for i in v["issues"].as_array().into_iter().flatten() {
        let Some(n) = i["number"].as_u64() else {
            continue;
        };
        let mut text = i["body"].as_str().unwrap_or_default().to_owned();
        for c in i["comments"].as_array().into_iter().flatten() {
            text.push('\n');
            text.push_str(c["body"].as_str().unwrap_or_default());
        }
        out.push(Entry {
            id: format!("issue:{n}"),
            kind: "issue".into(),
            path: i["url"].as_str().unwrap_or_default().to_owned(),
            title: format!(
                "#{n} {} ({})",
                i["title"].as_str().unwrap_or_default(),
                i["state"].as_str().unwrap_or("?").to_lowercase()
            ),
            text,
            ..Entry::default()
        });
    }
}

/// The keys whose words a picture record is found by.
const PROMPT_KEYS: &[&str] = &["prompt", "approved_prompt"];
/// The keys a verdict's or refusal's reason is under.
const REASON_KEYS: &[&str] = &["words", "reason", "refused", "refusal", "why"];

/// The strings under `keys` anywhere in a TOML value, each once.
fn toml_keyed(v: &toml::Value, keys: &[&str], out: &mut Vec<String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, x) in t {
                match x {
                    toml::Value::String(s) if keys.contains(&k.as_str()) => {
                        if !out.contains(s) {
                            out.push(s.clone());
                        }
                    }
                    _ => toml_keyed(x, keys, out),
                }
            }
        }
        toml::Value::Array(a) => a.iter().for_each(|x| toml_keyed(x, keys, out)),
        _ => {}
    }
}

/// A theme source's picture records and verdicts under `dir`, each
/// named by `label` and its path under `dir`.
fn picture_records(dir: &Path, label: &str, out: &mut Vec<Entry>) {
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut items: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        items.sort();
        for p in items {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            if p.is_dir() {
                if !name.starts_with('.') && name != "__pycache__" {
                    stack.push(p);
                }
                continue;
            }
            let rel = p
                .strip_prefix(dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if name.ends_with(".toml") {
                let Some(v) = fs::read_to_string(&p)
                    .ok()
                    .and_then(|t| t.parse::<toml::Table>().ok())
                else {
                    continue;
                };
                let v = toml::Value::Table(v);
                let mut prompts = Vec::new();
                toml_keyed(&v, PROMPT_KEYS, &mut prompts);
                let mut reasons = Vec::new();
                toml_keyed(&v, REASON_KEYS, &mut reasons);
                if prompts.is_empty() && reasons.is_empty() {
                    continue;
                }
                let stem = rel.trim_end_matches(".toml");
                out.push(Entry {
                    id: format!("picture:{label}/{stem}"),
                    kind: "picture".into(),
                    path: p.display().to_string(),
                    title: format!("{label} {stem}"),
                    text: [prompts, reasons].concat().join("\n"),
                    ..Entry::default()
                });
            } else if name.ends_with(".jsonl") {
                let Ok(t) = fs::read_to_string(&p) else {
                    continue;
                };
                for (n, line) in t.lines().enumerate() {
                    let Ok(v) = serde_json::from_str::<Value>(line) else {
                        continue;
                    };
                    let reasons: Vec<&str> =
                        REASON_KEYS.iter().filter_map(|k| v[*k].as_str()).collect();
                    if reasons.is_empty() {
                        continue;
                    }
                    let what = ["cell", "element"]
                        .iter()
                        .find_map(|k| v[*k].as_str())
                        .unwrap_or_default();
                    let kind = v["kind"].as_str().unwrap_or("refused");
                    out.push(Entry {
                        id: format!("verdict:{label}/{rel}#{}", n + 1),
                        kind: "verdict".into(),
                        path: format!("{}:{}", p.display(), n + 1),
                        title: format!("{label} {what} {kind}").replace("  ", " "),
                        text: reasons.join("\n"),
                        ..Entry::default()
                    });
                }
            }
        }
    }
}

fn pictures(games: Option<&Path>, home: &Path, out: &mut Vec<Entry>) {
    // The games checkout: GAME/themes/THEME-src/, each theme's records.
    if let Some(g) = games {
        let mut game_dirs: Vec<PathBuf> = fs::read_dir(g)
            .map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).collect())
            .unwrap_or_default();
        game_dirs.sort();
        for gd in game_dirs {
            let Ok(rd) = fs::read_dir(gd.join("themes")) else {
                continue;
            };
            let mut srcs: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
            srcs.sort();
            for s in srcs {
                let name = s.file_name().unwrap_or_default().to_string_lossy();
                if s.is_dir() && name.ends_with("-src") {
                    let game = gd.file_name().unwrap_or_default().to_string_lossy();
                    picture_records(&s, &format!("{game}/{name}"), out);
                }
            }
        }
    }
    // The home's theme runs: work/theme-runs/GAME/THEME/.
    let runs = home.join("work").join("theme-runs");
    let mut games_in: Vec<PathBuf> = fs::read_dir(&runs)
        .map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    games_in.sort();
    for g in games_in {
        let mut themes: Vec<PathBuf> = fs::read_dir(&g)
            .map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).collect())
            .unwrap_or_default();
        themes.sort();
        for t in themes.into_iter().filter(|t| t.is_dir()) {
            let label = format!(
                "runs/{}/{}",
                g.file_name().unwrap_or_default().to_string_lossy(),
                t.file_name().unwrap_or_default().to_string_lossy()
            );
            picture_records(&t, &label, out);
        }
    }
}

/// Everything the index is built from, read from the files now.
pub(crate) fn entries(s: &Sources) -> Vec<Entry> {
    let mut out = Vec::new();
    if let Some(r) = &s.repo {
        docs(r, &mut out);
    }
    skills(s.repo.as_deref(), &mut out);
    commands(&mut out);
    tools(&mut out);
    name_uses(&mut out);
    ways(&mut out);
    rows(&s.home, &mut out);
    issues(&s.home, &mut out);
    pictures(s.games.as_deref(), &s.home, &mut out);
    out
}

/// The index, built again when it is missing or stale: it and whether it
/// was rebuilt now.
pub(crate) fn ensure(s: &Sources) -> Result<(Built, bool)> {
    let all = entries(s);
    let key = gp_search::key(&all);
    let dir = index_dir(&s.home);
    match gp_search::state(&dir, &key) {
        State::Fresh(b) => Ok((b, false)),
        _ => Ok((
            gp_search::rebuild(&dir, all).map_err(anyhow::Error::msg)?,
            true,
        )),
    }
}

/// How to reach a command, a tool or a skill by its id in the index: what
/// an agent calls and when it is used.
fn reach_id(id: &str, written: &str, when: &str) -> Option<Value> {
    let (kind, name) = id.split_once(':')?;
    match kind {
        "command" => {
            let mut v = json!({"command": format!("gp {name}"), "when": when});
            if !written.is_empty() {
                v["written"] = json!(written);
            }
            Some(v)
        }
        "tool" => Some(json!({"tool": name, "when": when})),
        _ => None,
    }
}

/// How to reach what a hit says, and when it is used: the command or tool
/// it is, the skill it is part of, the commands and tools its section
/// names, or how to read the record.
pub(crate) fn reach(h: &Hit) -> Vec<Value> {
    let rest = h.id.split_once(':').map_or("", |(_, r)| r);
    let mut out: Vec<Value> = match h.kind.as_str() {
        "command" | "tool" => reach_id(&h.id, "", &h.when).into_iter().collect(),
        "skill" => {
            let name = h.path.split('/').rev().nth(1).unwrap_or_default();
            vec![json!({"skill": name, "when": h.when})]
        }
        "row" => rest
            .split_once('/')
            .map(|(g, r)| {
                json!({"command": format!("gp mechanic show {g} {r}"), "when": "To read the row."})
            })
            .into_iter()
            .collect(),
        "issue" => vec![json!({
            "command": format!("gh issue view {rest} --repo {ISSUES_REPO} --comments"),
            "when": "To read the issue and what was said on it."
        })],
        _ => Vec::new(),
    };
    out.extend(
        h.uses
            .iter()
            .filter_map(|u| reach_id(&u.id, &u.written, &u.when)),
    );
    out
}

/// A hit as the search answers it.
pub(crate) fn answer_json(h: &Hit) -> Value {
    let mut v = hit_json(h);
    v["passage"] = json!(h.passage);
    v["covers"] = json!((f64::from(h.covers) * 100.0).round() / 100.0);
    v["use"] = json!(reach(h));
    v
}

/// One way to reach a thing, in words: `gp theme build: Build a theme.`
pub(crate) fn reach_words(v: &Value) -> String {
    let (what, name) = ["command", "tool", "skill"]
        .iter()
        .find_map(|k| v[*k].as_str().map(|n| (*k, n)))
        .unwrap_or_default();
    let lead = if what == "command" {
        v["written"].as_str().unwrap_or(name).to_owned()
    } else {
        format!("{what} {name}")
    };
    match v["when"].as_str().filter(|w| !w.is_empty()) {
        Some(w) => format!("{lead}: {w}"),
        None => lead,
    }
}

/// Searches the index in `dir` for what gp has and what was done or asked:
/// with no kinds, both, the first weighed before the second ([`weigh`]).
pub(crate) fn find(dir: &Path, q: &Query) -> Result<Vec<Hit>, String> {
    if !q.kinds.is_empty() {
        return gp_search::search(dir, q);
    }
    let mut hits = Vec::new();
    // Apart, so a thousand rows that share a word leave the pages room.
    for has in [true, false] {
        let kinds: Vec<String> = KINDS
            .iter()
            .filter(|k| HAS.contains(k) == has)
            .map(|k| (*k).to_owned())
            .collect();
        hits.extend(gp_search::search(
            dir,
            &Query {
                kinds: &kinds,
                weigh: Some(weigh),
                ..q.clone()
            },
        )?);
    }
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    hits.truncate(q.limit.max(1));
    Ok(hits)
}

fn hit_json(h: &Hit) -> Value {
    json!({"id": h.id, "kind": h.kind, "path": h.path, "title": h.title, "score": (f64::from(h.score) * 1000.0).round() / 1000.0})
}

pub fn search_cmd(a: &SearchArgs, paths: &Paths) -> Result<Outcome> {
    for k in &a.kinds {
        if !KINDS.contains(&k.as_str()) {
            bail!("--kind {k}: the kinds are {}", KINDS.join(", "));
        }
    }
    let s = Sources::here(&paths.home, None);
    let dir = index_dir(&s.home);
    let rebuilt = if a.no_rebuild {
        if gp_search::built(&dir).is_none() {
            bail!(
                "there is no search index at {} yet: gp index rebuild builds it",
                dir.display()
            );
        }
        false
    } else {
        ensure(&s)?.1
    };
    let text = a.words.join(" ");
    let hits = find(
        &dir,
        &Query {
            text: &text,
            kinds: &a.kinds,
            limit: a.limit.clamp(1, 100),
            ..Query::default()
        },
    )
    .map_err(anyhow::Error::msg)?;
    let mut lines: Vec<String> = hits
        .iter()
        .map(|h| {
            let at = if h.path.is_empty() {
                String::new()
            } else {
                format!("  {}", h.path)
            };
            let mut l = format!("{:<8} {}  {}{at}", h.kind, h.id, h.title);
            if !h.passage.is_empty() {
                l.push_str(&format!("\n    {}", h.passage));
            }
            for u in reach(h) {
                l.push_str(&format!("\n    use {}", reach_words(&u)));
            }
            l
        })
        .collect();
    if hits.is_empty() {
        lines.push(format!("Nothing found for {text:?}."));
    }
    if rebuilt {
        lines.push("(the index was stale or missing, so it was built again first)".into());
    }
    Ok(Outcome::ok(
        json!({"ok": true, "query": text, "kinds": a.kinds, "rebuilt": rebuilt,
               "hits": hits.iter().map(answer_json).collect::<Vec<_>>()}),
        lines.join("\n"),
    ))
}

/// How long ago the issue cache was filled; None when it never was.
pub(crate) fn issues_age_ms(home: &Path, now: u64) -> Option<u64> {
    let t = fs::read_to_string(issues_file(home)).ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    Some(now.saturating_sub(v["fetched_ms"].as_u64()?))
}

/// Fills the issue cache from GitHub with `gh` ($GP_GH, else gh): every
/// issue of [`ISSUES_REPO`], open and closed, with its body. Reads only.
pub(crate) fn fetch_issues(home: &Path) -> Result<usize> {
    let gh = std::env::var("GP_GH")
        .ok()
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| "gh".into());
    let out = Command::new(&gh)
        .args([
            "issue",
            "list",
            "--repo",
            ISSUES_REPO,
            "--state",
            "all",
            "--limit",
            ISSUES_LIMIT,
            "--json",
            "number,title,body,state,url",
        ])
        .output()
        .with_context(|| format!("running {gh}"))?;
    if !out.status.success() {
        bail!(
            "{gh} issue list failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let list: Vec<Value> =
        serde_json::from_slice(&out.stdout).context("reading gh issue list's JSON")?;
    let f = issues_file(home);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d)?;
    }
    let text = serde_json::to_string_pretty(&json!({
        "repo": ISSUES_REPO,
        "fetched_ms": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64),
        "issues": list,
    }))? + "\n";
    let tmp = f.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &f)?;
    Ok(list.len())
}

fn built_json(b: &Built) -> Value {
    serde_json::to_value(b).unwrap_or(Value::Null)
}

fn built_words(b: &Built) -> String {
    let kinds: Vec<String> = b.kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    format!(
        "{} entries ({}), {:.1} MB, built in {:.1} s",
        b.entries,
        kinds.join(", "),
        b.bytes as f64 / 1e6,
        b.build_ms as f64 / 1000.0
    )
}

pub fn index_cmd(cmd: &IndexCmd, paths: &Paths) -> Result<Outcome> {
    let s = Sources::here(&paths.home, None);
    let dir = index_dir(&s.home);
    match cmd {
        IndexCmd::Rebuild { issues } => {
            let fetched = if *issues {
                Some(fetch_issues(&s.home)?)
            } else {
                None
            };
            let started = std::time::Instant::now();
            let all = entries(&s);
            let read_ms = started.elapsed().as_millis() as u64;
            let b = gp_search::rebuild(&dir, all).map_err(anyhow::Error::msg)?;
            let mut text = vec![format!(
                "Built the search index at {}: {}; reading the files took {:.1} s.",
                dir.display(),
                built_words(&b),
                read_ms as f64 / 1000.0
            )];
            if let Some(n) = fetched {
                text.insert(0, format!("Read {n} issues of {ISSUES_REPO} with gh."));
            }
            Ok(Outcome::ok(
                json!({"ok": true, "dir": dir, "built": built_json(&b), "read_ms": read_ms, "issues_fetched": fetched}),
                text.join("\n"),
            ))
        }
        IndexCmd::Status => {
            let key = gp_search::key(&entries(&s));
            let (state, b) = match gp_search::state(&dir, &key) {
                State::Missing => ("missing", None),
                State::Stale(b) => ("stale", Some(b)),
                State::Fresh(b) => ("fresh", Some(b)),
            };
            let text = match &b {
                None => format!(
                    "There is no search index at {} yet: gp index rebuild builds it.",
                    dir.display()
                ),
                Some(b) => format!("The search index is {state}: {}.", built_words(b)),
            };
            Ok(Outcome::ok(
                json!({"ok": true, "state": state, "dir": dir, "key": key,
                       "built": b.as_ref().map(built_json),
                       "issues_cached": issues_file(&s.home).is_file()}),
                text,
            ))
        }
    }
}

/// gp loop health's line on the search index: OK when it is built from
/// the files as they are, a NOTE when it is stale or missing (a search
/// rebuilds it; nothing is lost).
pub(crate) fn health_line(home: &Path, games: Option<&Path>) -> String {
    let s = Sources::here(home, games);
    let key = gp_search::key(&entries(&s));
    match gp_search::state(&index_dir(home), &key) {
        State::Fresh(b) => format!(
            "OK       The search index is built from the files as they are ({} entries)",
            b.entries
        ),
        State::Stale(_) => "NOTE     The search index is stale: files changed since it was built. gp search rebuilds it, or gp index rebuild".into(),
        State::Missing => "NOTE     There is no search index yet: gp index rebuild builds it (gp search does too)".into(),
    }
}

/// The likely duplicates of a row being filed: the rows (of any game) and
/// issues the index finds for its words, best first, without the row
/// itself. Reads the index as it is, rebuilding nothing; none when there
/// is no index. Each is `{id, kind, path, title, score}`, and
/// `stale: true` is added to the first when the index is older than
/// the files.
pub(crate) fn likely_duplicates(home: &Path, game: &str, row: &str, words: &str) -> Vec<Value> {
    let dir = index_dir(home);
    if gp_search::built(&dir).is_none() {
        return Vec::new();
    }
    let kinds = ["row".to_owned(), "issue".to_owned()];
    let Ok(hits) = gp_search::search(
        &dir,
        &Query {
            text: words,
            kinds: &kinds,
            limit: 6,
            words_only: true,
            ..Query::default()
        },
    ) else {
        return Vec::new();
    };
    let me = format!("row:{game}/{row}");
    // A likely one scores at least half the best score; the rest are words
    // in common only.
    let best = hits
        .iter()
        .filter(|h| h.id != me)
        .map(|h| h.score)
        .fold(0.0f32, f32::max);
    hits.iter()
        .filter(|h| h.id != me && h.score >= best / 2.0)
        .take(3)
        .map(hit_json)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doc_is_read_as_its_sections() {
        let mut out = Vec::new();
        md_sections(
            "doc",
            "docs/web.md",
            "# The page\n\nIntro.\n\n## Analytics\n\nNo key, no requests.\n\n```sh\n## not a heading\n```\n\n## Analytics\n\nAgain.\n",
            &mut out,
        );
        let ids: Vec<&str> = out.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "doc:docs/web.md",
                "doc:docs/web.md#analytics",
                "doc:docs/web.md#analytics-2"
            ]
        );
        assert_eq!(out[1].title, "The page: Analytics");
        assert!(out[1].text.contains("## not a heading"));
    }

    #[test]
    fn rows_issues_and_picture_records_are_read_from_their_files() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let q = home.join("mechanics/mosshop");
        fs::create_dir_all(&q).unwrap();
        fs::write(
            q.join("queue.json"),
            r#"[{"mechanic":"jump-height","status":"next","note":"the hop is short"}]"#,
        )
        .unwrap();
        fs::create_dir_all(home.join("work/index")).unwrap();
        fs::write(
            issues_file(&home),
            r#"{"issues":[{"number":7,"title":"Hop","body":"short hop","state":"OPEN","url":"https://x/7"}]}"#,
        )
        .unwrap();
        let games = d.path().join("games");
        let poses = games.join("hop/themes/meadow-src/poses");
        fs::create_dir_all(&poses).unwrap();
        fs::write(poses.join("A01.toml"), "cell = \"A01\"\nprompt = \"a frog in a meadow\"\n[approved_recipe]\nprompt = \"a frog in a meadow\"\n").unwrap();
        fs::write(
            poses.join("verdicts.jsonl"),
            "{\"kind\":\"sent_back\",\"cell\":\"A01\",\"words\":\"too dark\"}\n{\"kind\":\"approved\",\"cell\":\"A01\"}\n",
        )
        .unwrap();
        let mut out = Vec::new();
        rows(&home, &mut out);
        issues(&home, &mut out);
        pictures(Some(&games), &home, &mut out);
        let ids: Vec<&str> = out.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "row:mosshop/jump-height",
                "issue:7",
                "picture:hop/meadow-src/poses/A01",
                "verdict:hop/meadow-src/poses/verdicts.jsonl#1"
            ]
        );
        // A prompt kept twice is read once.
        assert_eq!(out[2].text, "a frog in a meadow");
        assert_eq!(out[3].text, "too dark");
    }

    #[test]
    fn a_row_filed_finds_its_likely_duplicate_and_not_itself() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        assert!(likely_duplicates(home, "mosshop", "new", "anything").is_empty());
        let e = |id: &str, kind: &str, text: &str| Entry {
            id: id.into(),
            kind: kind.into(),
            path: String::new(),
            title: id.into(),
            text: text.into(),
            ..Entry::default()
        };
        gp_search::rebuild(
            &index_dir(home),
            vec![
                e(
                    "row:mosshop/jump-height",
                    "row",
                    "the hop rises short of the ledge",
                ),
                e(
                    "row:mosshop/new",
                    "row",
                    "the hop rises short of the ledge again",
                ),
                e(
                    "command:level edit",
                    "command",
                    "the hop rises short of the ledge",
                ),
                e("row:mosshop/sound", "row", "the music stops"),
            ],
        )
        .unwrap();
        let near = likely_duplicates(home, "mosshop", "new", "hop rises short of the ledge");
        let ids: Vec<&str> = near.iter().filter_map(|v| v["id"].as_str()).collect();
        assert_eq!(ids, ["row:mosshop/jump-height"]);
    }

    /// GitHub issue 344: a section gives the commands and tools it names,
    /// as it writes them, and no word of its prose.
    #[test]
    fn a_section_gives_the_commands_and_tools_it_names() {
        let commands = ["game new", "theme build", "runs list"]
            .map(str::to_owned)
            .into();
        let tools = ["model_edit", "next", "gp_run"].into();
        let text = "Start with `gp game new NAME --empty` through `gp_run`, then `next`. A gp theme build is prose, and so is what is next.\n```sh\ngp theme build GAME THEME   # its art\n```\nChange it with model_edit; `gp gone` is no command.\n";
        assert_eq!(
            names_in(text, &commands, &tools),
            [
                "command:game new\tgp game new NAME --empty",
                "tool:next",
                "command:theme build\tgp theme build GAME THEME",
                "tool:model_edit"
            ]
        );
        assert_eq!(
            without_test_names("`a_b_c_d_e` holds `model_edit` and a_b_c_d_e"),
            "`...` holds `model_edit` and a_b_c_d_e"
        );
    }

    /// Every named tool is an entry with when it is used.
    #[test]
    fn every_tool_is_an_entry() {
        let mut out = Vec::new();
        tools(&mut out);
        assert_eq!(out.len(), gp_mcp::tools::list().len());
        assert!(out.iter().all(|e| !e.when.is_empty()));
    }

    #[test]
    fn every_command_is_an_entry() {
        let mut out = Vec::new();
        commands(&mut out);
        assert!(out.iter().any(|e| e.id == "command:index rebuild"));
        assert!(out.iter().any(|e| e.id == "command:search"));
    }
}
