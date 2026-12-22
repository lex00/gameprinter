//! What gp has, put in front of an agent before it asks (GitHub issue 344):
//! the two hooks of `gp loop hook` that run the search (crate::index_cmd).
//!
//! - On each of the person's prompts ([`prompt`]): the two or three pages,
//!   commands, tools or skills that hold the words of one of its sentences,
//!   each with the passage that says so. Nothing when none does. It reads
//!   the index as it is and builds it only when there is none, so it adds
//!   no wait; the session's start brings the index up to date.
//! - Before an issue is filed on gp's own repo ([`issue`]): what gp has for
//!   the title, and the open and closed issues near it. The first try is
//!   refused with them; the same title in the same session then goes.
//!
//! The answers are written as each agent reads them ([`Agent`]): Claude
//! Code through the plugin, the others through the hooks `gp mcp setup`
//! writes (crate::mcp_setup, docs/mcp.md).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use clap::ValueEnum;
use gp_search::{Hit, Query};
use serde_json::{Value, json};

use crate::index_cmd::{self, HAS, ISSUES_REPO, Sources};

/// The agent a hook answers, each with its own form of input and answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Agent {
    #[default]
    Claude,
    /// Codex takes Claude Code's form.
    Codex,
    Gemini,
    Cursor,
    /// Copilot's agent in VS Code.
    Vscode,
}

impl Agent {
    /// The answer that adds `text` to what the agent reads with the prompt.
    fn context(self, text: &str) -> Value {
        let event = match self {
            Agent::Gemini => "BeforeAgent",
            _ => "UserPromptSubmit",
        };
        json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": text}})
    }

    /// The answer that refuses a call, `why` said to the agent.
    fn refuse(self, why: &str) -> Value {
        match self {
            Agent::Claude | Agent::Codex => json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": why,
            }}),
            Agent::Gemini => json!({"decision": "deny", "reason": why}),
            Agent::Cursor => json!({
                "permission": "deny",
                "user_message": "gp showed the agent what it has for this issue's title first.",
                "agent_message": why,
            }),
            // Copilot reads the decision at the top, and VS Code's own
            // harness where Claude Code does.
            Agent::Vscode => {
                let mut v = Agent::Claude.refuse(why);
                v["permissionDecision"] = json!("deny");
                v["permissionDecisionReason"] = json!(why);
                v
            }
        }
    }

    /// The answer that has nothing to say: none for Claude Code and Codex,
    /// `{}` for the two that read JSON always. Cursor needs a decision on a
    /// call, and "ask" leaves it to the person.
    pub(crate) fn pass(self) -> Option<Value> {
        match self {
            Agent::Claude | Agent::Codex => None,
            Agent::Gemini | Agent::Vscode => Some(json!({})),
            Agent::Cursor => Some(json!({"permission": "ask"})),
        }
    }
}

/// The most hits a hook gives of one kind of answer.
const MOST: usize = 3;
/// The most sentences of a prompt that are searched.
const SENTENCES: usize = 8;
/// How long the cached issues are taken as they are before one is filed.
const ISSUES_FRESH_MS: u64 = 60 * 60 * 1000;
/// How long a title that was shown its hits may be filed.
const SHOWN_MS: u64 = 24 * 60 * 60 * 1000;

/// The sentences of a prompt, without fenced code.
fn sentences(prompt: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (i, part) in prompt.split("```").enumerate() {
        if i % 2 == 1 {
            continue;
        }
        for line in part.lines() {
            out.extend(line.split_inclusive(['.', '?', '!', ';']));
        }
    }
    out.into_iter()
        .map(str::trim)
        .filter(|s| s.len() > 2)
        .take(SENTENCES)
        .collect()
}

/// Whether a sentence names gp.
fn names_gp(s: &str) -> bool {
    let low = s.to_lowercase();
    low.contains("game printer")
        || low.contains("gameprinter")
        || low.split(|c: char| !c.is_alphanumeric()).any(|w| w == "gp")
}

/// Whether a hit is about what the sentence says, and not a page that
/// shares a word with it: half of it held with two of its words, a third
/// with three, or all of a question that names gp.
fn is_about(h: &Hit, sentence: &str) -> bool {
    h.held >= 2 && h.covers >= 0.5
        || h.held >= 3 && h.covers >= 0.35
        || h.covers >= 0.99 && names_gp(sentence)
}

fn search(dir: &Path, text: &str, kinds: &[&str]) -> Result<Vec<Hit>, String> {
    let kinds: Vec<String> = kinds.iter().map(|k| (*k).to_owned()).collect();
    gp_search::search(
        dir,
        &Query {
            text,
            kinds: &kinds,
            limit: 2 * MOST,
            words_only: true,
            weigh: Some(index_cmd::weigh),
        },
    )
}

/// The best of `hits`, one of a page.
fn best(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    let mut out: Vec<Hit> = Vec::new();
    for h in hits {
        let same = |o: &Hit| o.id == h.id || !h.path.is_empty() && o.path == h.path;
        if !out.iter().any(same) {
            out.push(h);
        }
        if out.len() == MOST {
            break;
        }
    }
    out
}

/// A hit as a hook says it: where it is, the passage, how to reach it.
fn line(h: &Hit) -> String {
    let at = if h.path.is_empty() || h.kind == "issue" {
        h.title.clone()
    } else {
        format!("{} ({})", h.title, h.path)
    };
    let mut l = format!("- {at}");
    if !h.passage.is_empty() {
        l.push_str(&format!("\n  \"{}\"", h.passage));
    }
    for u in index_cmd::reach(h).iter().take(2) {
        l.push_str(&format!("\n  use {}", index_cmd::reach_words(u)));
    }
    l
}

fn lines(hits: &[Hit]) -> String {
    hits.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// What gp has for the person's words, for the agent to read with them;
/// None when nothing it has is about them.
pub(crate) fn prompt(dir: &Path, words: &str) -> Option<String> {
    let words = words.trim();
    // A slash command, or a notice an agent app writes as a prompt.
    if words.starts_with(['/', '<']) {
        return None;
    }
    let mut found = Vec::new();
    for s in sentences(words) {
        let hits = search(dir, s, HAS).ok()?;
        found.extend(hits.into_iter().filter(|h| is_about(h, s)));
    }
    let hits = best(found);
    if hits.is_empty() {
        return None;
    }
    Some(format!(
        "gp search on these words found what Game Printer has. Before you say gp can't do a thing, and before you build or file one, read these; if none is it, call gp's search with other words.\n{}",
        lines(&hits)
    ))
}

/// What there is already for an issue titled `title`; None when nothing is
/// near it.
pub(crate) fn issue(dir: &Path, title: &str) -> Option<String> {
    let near = |h: &Hit| h.held >= 2 && h.covers >= 0.3;
    let of = |kinds: &[&str]| -> Vec<Hit> {
        let hits = search(dir, title, kinds).unwrap_or_default();
        best(hits.into_iter().filter(near).collect())
    };
    let has = of(HAS);
    let issues = of(&["issue"]);
    if has.is_empty() && issues.is_empty() {
        return None;
    }
    let mut out = format!(
        "Not filed yet: gp search looked for what there is already for {title:?} on {ISSUES_REPO}."
    );
    if !has.is_empty() {
        out.push_str(&format!("\nIn gp's docs and commands:\n{}", lines(&has)));
    }
    if !issues.is_empty() {
        out.push_str(&format!("\nOpen and closed issues:\n{}", lines(&issues)));
    }
    out.push_str("\nRead what is near before you file. If gp has it, don't file it; if an issue has it, say so there. If neither, run the same call again: it goes through, and the issue should say what gp has and what is missing.");
    Some(out)
}

/// The words of one shell command, from `s`'s start to its first unquoted
/// `;`, `&`, `|` or line end. A `$(...)` in double quotes is kept as it is
/// written, a heredoc in it read to its end.
fn shell_words(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut w = String::new();
    let mut any = false;
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\'' => {
                any = true;
                i += 1;
                while i < c.len() && c[i] != '\'' {
                    w.push(c[i]);
                    i += 1;
                }
            }
            '"' => {
                any = true;
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' && i + 1 < c.len() {
                        i += 1;
                    } else if c[i] == '$' && c.get(i + 1) == Some(&'(') {
                        let end = substitution_end(&c, i + 2);
                        w.extend(&c[i..end.min(c.len())]);
                        i = end;
                        continue;
                    }
                    w.push(c[i]);
                    i += 1;
                }
            }
            '\\' if c.get(i + 1) == Some(&'\n') => i += 1,
            '\\' if i + 1 < c.len() => {
                i += 1;
                w.push(c[i]);
                any = true;
            }
            ';' | '&' | '|' | '\n' => break,
            ch if ch.is_whitespace() => {
                if any {
                    out.push(std::mem::take(&mut w));
                    any = false;
                }
            }
            ch => {
                w.push(ch);
                any = true;
            }
        }
        i += 1;
    }
    if any {
        out.push(w);
    }
    out
}

/// Where the `$(` whose inside starts at `from` ends: past its `)`.
fn substitution_end(c: &[char], from: usize) -> usize {
    let text: String = c[from..].iter().collect();
    let mut skip = 0;
    if let Some(at) = text.find("<<") {
        let tag: String = text[at + 2..]
            .trim_start_matches(['-', ' ', '\'', '"'])
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let close = format!("\n{tag}\n");
        let before = &text[..at];
        if !tag.is_empty()
            && !before.contains(')')
            && let Some(end) = text.find(&close)
        {
            skip = text[..end + close.len()].chars().count();
        }
    }
    let mut depth = 1;
    let mut i = from + skip;
    while i < c.len() {
        match c[i] {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        i += 1;
        if depth == 0 {
            break;
        }
    }
    i
}

/// The value of an option given as `--long V`, `--long=V` or `-s V`.
fn option(words: &[String], long: &str, short: &str) -> Option<String> {
    let eq = format!("{long}=");
    for (i, w) in words.iter().enumerate() {
        if w == long || w == short {
            return words.get(i + 1).cloned();
        }
        if let Some(v) = w.strip_prefix(&eq) {
            return Some(v.to_owned());
        }
    }
    None
}

/// Whether a repo as gh takes it (`OWNER/NAME`, with a host, or a URL) is
/// gp's own.
fn is_gps(repo: &str) -> bool {
    let r = repo.trim_end_matches('/').trim_end_matches(".git");
    r.strip_suffix(ISSUES_REPO)
        .is_some_and(|h| h.is_empty() || h.ends_with(['/', ':']))
}

/// Whether the checkout at `dir` has gp's repo as a remote.
fn checkout_is_gps(dir: &Path) -> bool {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["remote", "-v"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    out.is_ok_and(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .any(is_gps)
    })
}

/// The shell command of a hook's input, whatever agent sent it.
fn command_of(input: &Value) -> Option<String> {
    let c = input["tool_input"]["command"]
        .as_str()
        .or_else(|| input["toolArgs"]["command"].as_str())
        .or_else(|| input["command"].as_str());
    if let Some(c) = c {
        return Some(c.to_owned());
    }
    // Copilot may give the arguments as JSON in a string.
    let args: Value = serde_json::from_str(input["toolArgs"].as_str()?).ok()?;
    args["command"].as_str().map(str::to_owned)
}

/// The title of the issue a call files on gp's own repo: `gh issue create`
/// in a shell, or a GitHub MCP server's tool. None for any other call.
pub(crate) fn filing(input: &Value) -> Option<String> {
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let ti = &input["tool_input"];
    if tool.ends_with("create_issue")
        || tool.ends_with("issue_write") && ti["method"].as_str() != Some("update")
    {
        let repo = format!("{}/{}", ti["owner"].as_str()?, ti["repo"].as_str()?);
        return is_gps(&repo)
            .then(|| ti["title"].as_str().map(str::to_owned))
            .flatten();
    }
    let command = command_of(input)?;
    if !(command.contains("gh") && command.contains("issue")) {
        return None;
    }
    let word = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    let (at, words) = command
        .match_indices("gh")
        .filter(|(i, _)| {
            !command[..*i].ends_with(word) && command[i + 2..].starts_with(char::is_whitespace)
        })
        .map(|(i, _)| (i, shell_words(&command[i..])))
        .find(|(_, w)| {
            let is = |s: &str| w.iter().position(|x| x == s);
            is("issue").is_some_and(|i| {
                i <= 3 && matches!(w.get(i + 1).map(String::as_str), Some("create" | "new"))
            })
        })?;
    let title = option(&words, "--title", "-t")?;
    let before = &command[..at];
    let gps = match option(&words, "--repo", "-R") {
        Some(r) => is_gps(&r),
        None if before.contains("GH_REPO=") => before
            .split_whitespace()
            .filter_map(|w| w.strip_prefix("GH_REPO="))
            .any(|r| is_gps(r.trim_matches(['"', '\'']))),
        None => {
            let cwd = input["cwd"].as_str().unwrap_or(".");
            let cd = before
                .rfind("cd ")
                .and_then(|i| shell_words(&before[i + 3..]).into_iter().next());
            let dir = cd.map_or_else(|| PathBuf::from(cwd), |d| Path::new(cwd).join(d));
            checkout_is_gps(&dir)
        }
    };
    gps.then_some(title)
}

/// Whether `title` was shown its hits in `session` already; noted when not.
fn shown(home: &Path, session: &str, title: &str, now: u64) -> bool {
    let f = home.join("work").join("loop").join("issue-titles.json");
    let mut had: BTreeMap<String, u64> = std::fs::read_to_string(&f)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    had.retain(|_, at| now.saturating_sub(*at) < SHOWN_MS);
    let key = format!("{session} {}", title.trim().to_lowercase());
    if had.contains_key(&key) {
        return true;
    }
    had.insert(key, now);
    let wrote = f
        .parent()
        .map(std::fs::create_dir_all)
        .is_some_and(|r| r.is_ok())
        && serde_json::to_string(&had).is_ok_and(|t| std::fs::write(&f, t).is_ok());
    // One that can't be noted would be refused for good: let it go.
    !wrote
}

/// UserPromptSubmit: what gp has for the person's words. `s` is where the
/// index is built from when there is none.
pub(crate) fn on_prompt(input: &Value, s: &Sources, agent: Agent) -> Option<Value> {
    let words = input["prompt"].as_str()?;
    let dir = index_cmd::index_dir(&s.home);
    if gp_search::built(&dir).is_none_or(|b| b.format != gp_search::FORMAT) {
        index_cmd::ensure(s).ok()?;
    }
    prompt(&dir, words).map(|t| agent.context(&t))
}

/// PreToolUse: the first try to file an issue on gp's repo, `title`, is
/// refused with what there is already. `fetch` fills the cache of issues
/// when it is an hour old; without the network the ones cached are read.
pub(crate) fn on_filing(
    title: &str,
    input: &Value,
    s: &Sources,
    agent: Agent,
    fetch: &dyn Fn(&Path) -> anyhow::Result<usize>,
) -> Option<Value> {
    let now = gp_mcp::asks::now_ms();
    let session = ["session_id", "sessionId", "conversation_id"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .unwrap_or_default();
    if shown(&s.home, session, title, now) {
        return None;
    }
    if index_cmd::issues_age_ms(&s.home, now).is_none_or(|a| a > ISSUES_FRESH_MS) {
        let _ = fetch(&s.home);
    }
    index_cmd::ensure(s).ok()?;
    issue(&index_cmd::index_dir(&s.home), title).map(|t| agent.refuse(&t))
}

#[cfg(test)]
mod tests;
