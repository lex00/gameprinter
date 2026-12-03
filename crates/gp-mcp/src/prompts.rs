//! The words every agent reads, as MCP prompts and resources (docs/mcp.md,
//! "Prompts and resources"): `/gp:port`'s text as the prompt `port`, the
//! porter's brief as `porter`, and each skill as a prompt of its name and a
//! resource `gp://skills/NAME`. They are the gp plugin's own files, built
//! into the server, so Codex, Cursor, Gemini CLI and VS Code get the same
//! text Claude Code gets from the plugin; gp-cli's
//! `mcp_keeps_up::tests::the_prompts_are_the_plugins_files` fails when a
//! file in plugin/ has no prompt or a prompt names no file.

use serde_json::{Value, json};

/// What a prompt's argument is.
pub struct Arg {
    pub name: &'static str,
    pub description: &'static str,
}

/// One prompt and resource: a file of the plugin's.
pub struct Source {
    /// The prompt's name.
    pub name: &'static str,
    pub title: &'static str,
    /// The file, from the repo's root, as the plugin has it.
    pub path: &'static str,
    /// The file's text.
    pub text: &'static str,
    /// The resource's URI.
    pub uri: &'static str,
    /// The prompt's arguments, all optional.
    pub args: &'static [Arg],
}

/// Every prompt, in the order a client lists them.
pub const SOURCES: &[Source] = &[
    Source {
        name: "port",
        title: "Port a game from a ROM you own",
        path: "plugin/commands/port.md",
        text: include_str!("../../../plugin/commands/port.md"),
        uri: "gp://commands/port",
        args: &[Arg {
            name: "target",
            description: "The game's name, or the path of the ROM file to port",
        }],
    },
    Source {
        name: "porter",
        title: "The porter's brief: one step of a port",
        path: "plugin/agents/porter.md",
        text: include_str!("../../../plugin/agents/porter.md"),
        uri: "gp://agents/porter",
        args: &[
            Arg {
                name: "game",
                description: "The game the step is for",
            },
            Arg {
                name: "row",
                description: "The quest-log row the step works on",
            },
            Arg {
                name: "step",
                description: "The step's id, from next (s and 12 hex digits)",
            },
        ],
    },
    Source {
        name: "element-extraction",
        title: "Skill: extract one element, code first",
        path: "plugin/skills/element-extraction/SKILL.md",
        text: include_str!("../../../skills/element-extraction/SKILL.md"),
        uri: "gp://skills/element-extraction",
        args: &[],
    },
    Source {
        name: "level-design",
        title: "Skill: design a stage from a game's level kit",
        path: "plugin/skills/level-design/SKILL.md",
        text: include_str!("../../../skills/level-design/SKILL.md"),
        uri: "gp://skills/level-design",
        args: &[],
    },
    Source {
        name: "theme-generation",
        title: "Skill: make a theme of your own for a game",
        path: "plugin/skills/theme-generation/SKILL.md",
        text: include_str!("../../../skills/theme-generation/SKILL.md"),
        uri: "gp://skills/theme-generation",
        args: &[],
    },
    Source {
        name: "character-poses",
        title: "Skill: make a new character's poses for a theme",
        path: "plugin/skills/character-poses/SKILL.md",
        text: include_str!("../../../skills/character-poses/SKILL.md"),
        uri: "gp://skills/character-poses",
        args: &[],
    },
];

/// A file's front matter (between the first two `---` lines) and the body
/// after it.
fn split(text: &str) -> (&str, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return ("", text);
    };
    match rest.find("\n---\n") {
        Some(i) => (&rest[..i], rest[i + 5..].trim_start_matches('\n')),
        None => ("", text),
    }
}

/// The front matter's `description:`, unquoted.
pub fn description(s: &Source) -> String {
    let (front, _) = split(s.text);
    front
        .lines()
        .find_map(|l| l.strip_prefix("description:"))
        .map(|d| d.trim().trim_matches('"').to_owned())
        .unwrap_or_default()
}

/// The text without its front matter.
pub fn body(s: &Source) -> &'static str {
    split(s.text).1
}

pub fn find(name: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|s| s.name == name)
}

/// `prompts/list`'s result.
pub fn list() -> Value {
    let prompts: Vec<Value> = SOURCES
        .iter()
        .map(|s| {
            let args: Vec<Value> = s
                .args
                .iter()
                .map(|a| json!({"name": a.name, "description": a.description, "required": false}))
                .collect();
            json!({
                "name": s.name,
                "title": s.title,
                "description": description(s),
                "arguments": args,
            })
        })
        .collect();
    json!({ "prompts": prompts })
}

/// The prompt's text with its arguments: `/gp:port`'s `$ARGUMENTS` is the
/// `target`; the porter's step is named in a last line.
pub fn text(s: &Source, args: &serde_json::Map<String, Value>) -> String {
    let arg = |n: &str| {
        args.get(n)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let mut t = body(s).to_owned();
    if t.contains("$ARGUMENTS") {
        t = t.replace(
            "$ARGUMENTS",
            arg("target").unwrap_or("the game the person names"),
        );
    }
    if s.name == "porter" {
        let named: Vec<String> = ["game", "row", "step"]
            .iter()
            .filter_map(|n| arg(n).map(|v| format!("{n} {v}")))
            .collect();
        if !named.is_empty() {
            t.push_str(&format!("\nYou were handed: {}.\n", named.join(", ")));
        }
    }
    t
}

/// `prompts/get`'s result, or None for no such prompt.
pub fn get(name: &str, args: &serde_json::Map<String, Value>) -> Option<Value> {
    let s = find(name)?;
    Some(json!({
        "description": description(s),
        "messages": [{"role": "user", "content": {"type": "text", "text": text(s, args)}}],
    }))
}

/// `resources/list`'s result.
pub fn resources() -> Value {
    let r: Vec<Value> = SOURCES
        .iter()
        .map(|s| {
            json!({
                "uri": s.uri,
                "name": s.name,
                "title": s.title,
                "description": description(s),
                "mimeType": "text/markdown",
            })
        })
        .collect();
    json!({ "resources": r })
}

/// `resources/read`'s result, or None for no such resource.
pub fn read(uri: &str) -> Option<Value> {
    let s = SOURCES.iter().find(|s| s.uri == uri)?;
    Some(json!({
        "contents": [{"uri": s.uri, "mimeType": "text/markdown", "text": s.text}],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_is_its_file_without_the_front_matter() {
        for s in SOURCES {
            assert!(!description(s).is_empty(), "{}: no description", s.path);
            assert!(!body(s).starts_with("---"), "{}", s.path);
            assert!(read(s.uri).is_some());
        }
        let none = serde_json::Map::new();
        let port = find("port").unwrap();
        assert!(!text(port, &none).contains("$ARGUMENTS"));
        let mut a = serde_json::Map::new();
        a.insert("target".into(), json!("~/roms/x.nes"));
        assert!(text(port, &a).contains("~/roms/x.nes"));
        let mut a = serde_json::Map::new();
        a.insert("game".into(), json!("rooftop"));
        a.insert("step".into(), json!("s0123456789ab"));
        let t = text(find("porter").unwrap(), &a);
        assert!(
            t.ends_with("You were handed: game rooftop, step s0123456789ab.\n"),
            "{t}"
        );
        assert!(get("nope", &none).is_none());
        assert_eq!(list()["prompts"].as_array().unwrap().len(), SOURCES.len());
    }

    /// Row theme-skill-step-9-ship-check: the theme skill's step 9 has the
    /// maker name the tools in theme/made-from.txt (`made-with TOOL...` or
    /// `made-with none`), and is done when `gp theme look check ... --ship`
    /// finds no problem, the check gp registry publish runs on a theme.
    #[test]
    fn the_theme_skills_step_9_is_done_by_the_ship_check() {
        let skill = body(find("theme-generation").unwrap());
        let start = skill.find("## 9. ").expect("no step 9");
        let rest = &skill[start..];
        let step9 = &rest[..rest[1..].find("\n## ").map_or(rest.len(), |i| i + 1)];
        assert!(
            step9.contains("theme/made-from.txt")
                && step9.contains("made-with TOOL")
                && step9.contains("made-with none"),
            "step 9 doesn't have the maker name the tools in theme/made-from.txt: {step9}"
        );
        let done = step9
            .lines()
            .find(|l| l.starts_with("Done when") || l.starts_with("- Done when"))
            .unwrap_or_else(|| panic!("step 9 has no Done when line: {step9}"));
        assert!(
            done.contains("gp theme look check") && done.contains("--ship"),
            "step 9's Done when isn't the ship check: {done}"
        );
        assert!(
            step9.contains("gp registry publish") && step9.contains("same check"),
            "step 9 doesn't say gp registry publish runs the same check: {step9}"
        );
    }

    /// Row theme-skill-deny-only-made-here: a ported game's words file has no
    /// deny list (gp refuses one), so the theme skill gives one only to an
    /// original game, in its owner's rules and in step 4.
    #[test]
    fn the_theme_skill_keeps_a_deny_list_only_for_an_original_game() {
        let skill = body(find("theme-generation").unwrap());
        let section = |head: &str| -> &'static str {
            let start = skill.find(head).unwrap_or_else(|| panic!("no {head}"));
            let rest = &skill[start + head.len()..];
            &rest[..rest.find("\n## ").unwrap_or(rest.len())]
        };
        fn deny_lines(text: &str) -> Vec<&str> {
            text.lines().filter(|l| l.contains("deny")).collect()
        }
        for l in deny_lines(skill) {
            assert!(
                l.contains("original game"),
                "a line on the deny list doesn't keep it to an original game: {l}"
            );
        }
        let rules = deny_lines(section("## The owner's rules"));
        assert!(
            rules
                .iter()
                .any(|l| l.contains("ported game") && l.contains("no `deny` list")),
            "the owner's rules don't say a ported game's words file has no deny list: {rules:?}"
        );
        let step4 = deny_lines(section("## 4. "));
        assert!(
            step4
                .iter()
                .any(|l| l.contains("original game") && l.contains("ported game's has none")),
            "step 4 doesn't keep the deny list to an original game: {step4:?}"
        );
    }

    /// Row stale-theme-prose: what may go to an image model differs by
    /// game. An original game's theme sends only our own files; a ported
    /// game's (played from the player's own ROM) may send a small piece of
    /// the original's sprites, as `gp theme generate --enhance` does, and
    /// its characters are enhanced from those pieces with no style board
    /// first, on the enhance model's default and unturned. The skill and
    /// docs/theme-kit.md say each by game, not "never" for both.
    #[test]
    fn the_theme_prose_splits_what_goes_to_a_model_by_original_and_ported_game() {
        let skill = body(find("theme-generation").unwrap());
        let section = |head: &str| -> &'static str {
            let start = skill.find(head).unwrap_or_else(|| panic!("no {head}"));
            let rest = &skill[start + head.len()..];
            &rest[..rest.find("\n## ").unwrap_or(rest.len())]
        };
        let sent = section("## The owner's rules")
            .lines()
            .find(|l| l.contains("image model"))
            .expect("the owner's rules say nothing of what goes to an image model");
        for want in ["original game", "ported game", "small piece", "--enhance"] {
            assert!(
                sent.contains(want),
                "the rule on what is sent lacks `{want}`: {sent}"
            );
        }
        let step6 = section("## 6. ");
        let para = |key: &str| -> &str {
            step6
                .split("\n\n")
                .find(|p| p.contains(key))
                .unwrap_or_else(|| panic!("step 6 has no paragraph on {key}:\n{step6}"))
        };
        assert!(para("style board").starts_with("Order for an original game"));
        let ported = para("ported game (one with a `roms.toml`)");
        for want in [
            "--enhance",
            "--character",
            "seedream5.5 by default",
            "`--rotate` stays 0",
        ] {
            assert!(
                ported.contains(want),
                "step 6's ported game lacks `{want}`:\n{ported}"
            );
        }
        for l in step6.lines().filter(|l| l.contains("gen4_image_turbo")) {
            assert!(
                l.contains("original game"),
                "turbo isn't kept to an original game: {l}"
            );
        }

        const KIT: &str = include_str!("../../../docs/theme-kit.md");
        assert!(
            !KIT.contains("never an image reference for new art"),
            "docs/theme-kit.md still says the local part is never sent, for every game"
        );
        let local = KIT
            .lines()
            .find(|l| l.starts_with("| The local part |"))
            .unwrap();
        let what_is_sent = &KIT[KIT.find("### What is sent").unwrap()..];
        let what_is_sent = &what_is_sent[..what_is_sent.find("\n### Tests").unwrap()];
        for (what, text) in [("the local part", local), ("What is sent", what_is_sent)] {
            for want in ["original game", "ported game", "256"] {
                assert!(text.contains(want), "{what} lacks `{want}`: {text}");
            }
        }
    }

    /// The audit of what the skills, the prompts, the worker's brief and
    /// the session notes ask of an agent (GitHub issue 87; the owner's
    /// rule of 2026-11-29): a rule only words hold works only while an
    /// agent reads and follows them, so each is tied to the code that
    /// holds it, to a GitHub issue that will, or is marked not held. The
    /// first audit tied a rule to a quest-log row; tools work moved to
    /// GitHub issues on 2026-12-01, so the document names issues, and
    /// the test below keeps "or_a_row" in its name for history.
    const AUDIT: &str = include_str!("../../../docs/research/skills-memory-audit.md");

    /// The head of each of the audit's rule tables.
    const AUDIT_HEAD: &str = "| ID | Rule | Said in | Held by |";

    /// One row of the audit's tables.
    struct AuditRule {
        id: String,
        rule: String,
        said: String,
        held: String,
    }

    /// The `code` spans of a cell.
    fn spans(cell: &str) -> Vec<&str> {
        cell.split('`').skip(1).step_by(2).collect()
    }

    /// The rows of every rule table in `text`, and a fault for each line of
    /// such a table that is not four cells.
    fn audit_rules(text: &str) -> (Vec<AuditRule>, Vec<String>) {
        let (mut rules, mut faults) = (Vec::new(), Vec::new());
        let mut in_table = false;
        for l in text.lines() {
            let l = l.trim();
            if l == AUDIT_HEAD {
                in_table = true;
                continue;
            }
            if !l.starts_with('|') {
                in_table = false;
                continue;
            }
            if !in_table || l.starts_with("|--") {
                continue;
            }
            let cells: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
            match cells[..] {
                [id, rule, said, held] => rules.push(AuditRule {
                    id: id.to_owned(),
                    rule: rule.to_owned(),
                    said: said.to_owned(),
                    held: held.to_owned(),
                }),
                _ => faults.push(format!("a table line hasn't four cells: {l}")),
            }
        }
        (rules, faults)
    }

    /// What is wrong with a span naming a file of the repo, `FILE` or
    /// `FILE::NAME`: the file is gone, or NAME is not in it.
    fn span_fault(root: &std::path::Path, span: &str) -> Option<String> {
        let (path, name) = match span.split_once("::") {
            Some((p, n)) => (p, Some(n)),
            None => (span, None),
        };
        let file = root.join(path);
        if path.is_empty() || path.starts_with('/') || path.contains("..") || !file.exists() {
            return Some(format!("no file {path} in the repo"));
        }
        let name = name?;
        match std::fs::read_to_string(&file) {
            Ok(t) if !name.is_empty() && t.contains(name) => None,
            _ => Some(format!("{path} has no {name}")),
        }
    }

    /// Everything wrong with the audit `text`, read against the repo at
    /// `root`: a row with no id, rule, place or holder, an id used twice, a
    /// file or a name that is gone, a holder that is none of the three
    /// forms, and a skill or prompt with no row.
    fn audit_faults(text: &str, root: &std::path::Path) -> Vec<String> {
        let (rules, mut faults) = audit_rules(text);
        let mut ids = std::collections::BTreeSet::new();
        for r in &rules {
            let id = &r.id;
            let mut chars = id.chars();
            let lettered = chars.next().is_some_and(|c| c.is_ascii_uppercase())
                && id.len() > 1
                && chars.all(|c| c.is_ascii_digit());
            if !lettered {
                faults.push(format!("`{id}` is not an id (a letter and a number)"));
            }
            if !ids.insert(id.clone()) {
                faults.push(format!("rule {id} is listed twice"));
            }
            if r.rule.is_empty() {
                faults.push(format!("rule {id} says nothing"));
            }
            match spans(&r.said).first() {
                Some(f) if root.join(f).is_file() => {}
                Some(f) => faults.push(format!("rule {id} is said in {f}, which is no file")),
                None => faults.push(format!("rule {id} names no file that says it")),
            }
            let held = r.held.as_str();
            let named = spans(held);
            if let Some(why) = held.strip_prefix("not held:") {
                if why.trim().is_empty() {
                    faults.push(format!("rule {id} is not held, with no word on what would"));
                }
            } else if let Some(n) = held.strip_prefix("issue ") {
                let digits: String = n.chars().take_while(char::is_ascii_digit).collect();
                if !digits.parse::<u32>().is_ok_and(|n| n > 0) {
                    faults.push(format!("rule {id} names no issue's number: {held}"));
                }
            } else if !held.starts_with('`') || named.is_empty() {
                faults.push(format!(
                    "rule {id} is held by no file, no issue and no `not held:` line: {held}"
                ));
            }
            for s in named {
                if let Some(why) = span_fault(root, s) {
                    faults.push(format!("rule {id}: {why}"));
                }
            }
        }
        let said_in = |file: &str| rules.iter().any(|r| spans(&r.said).contains(&file));
        for s in SOURCES {
            // A skill is the file under skills/, which plugin/skills links to.
            let file = if s.path.starts_with("plugin/skills/") {
                s.path.trim_start_matches("plugin/")
            } else {
                s.path
            };
            if !said_in(file) {
                faults.push(format!("the prompt {} ({file}) has no rule", s.name));
            }
        }
        let mut skills: Vec<String> = std::fs::read_dir(root.join("skills"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join("SKILL.md").is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        skills.sort();
        if skills.is_empty() {
            faults.push("no skill found under skills/".to_owned());
        }
        for name in skills {
            if !said_in(&format!("skills/{name}/SKILL.md")) {
                faults.push(format!("the skill {name} has no rule"));
            }
        }
        faults
    }

    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// GitHub issue 87. The name's "a_row" is from the first audit, when
    /// the work that would hold a rule was a quest-log row; it is a GitHub
    /// issue now.
    #[test]
    fn every_skill_rule_is_held_by_code_or_a_row() {
        let faults = audit_faults(AUDIT, &repo_root());
        assert!(
            faults.is_empty(),
            "docs/research/skills-memory-audit.md:\n{}",
            faults.join("\n")
        );
        let (rules, _) = audit_rules(AUDIT);
        assert!(rules.len() >= 50, "the audit has {} rules", rules.len());
        // The session notes' rules are in it, each said in a document of
        // the repo and not only in a note.
        let notes: Vec<&AuditRule> = rules.iter().filter(|r| r.id.starts_with('M')).collect();
        assert!(notes.len() >= 10, "{} session-note rules", notes.len());
        for r in notes {
            assert!(
                spans(&r.said)
                    .first()
                    .is_some_and(|f| f.starts_with("docs/")),
                "rule {} is not said in a document under docs/: {}",
                r.id,
                r.said
            );
        }
    }

    /// The audit's check fails when a file it names is renamed away, a
    /// name is gone from its file, or a holder is none of the three forms.
    #[test]
    fn the_audits_check_names_a_holder_that_is_gone() {
        let root = repo_root();
        // The real sources' rows, so only the row under test is at fault.
        let (real, _) = audit_rules(AUDIT);
        let base: String = real
            .iter()
            .map(|r| format!("| {} | {} | {} | {} |\n", r.id, r.rule, r.said, r.held))
            .collect();
        let faults_of = |held: &str| {
            let text = format!(
                "{AUDIT_HEAD}\n|----|\n{base}| Z1 | A made-up rule. | `AGENTS.md`, nowhere | {held} |\n"
            );
            audit_faults(&text, &root)
        };
        for good in [
            "`crates/gp-mcp/src/prompts.rs`",
            "`crates/gp-mcp/src/prompts.rs::audit_faults`. A note",
            "issue 87",
            "issue 87: one of its pieces",
            "not held: a check would hold it",
            "not held: `crates/gp-mcp/src/prompts.rs::SOURCES` holds a part",
        ] {
            assert_eq!(faults_of(good), Vec::<String>::new(), "{good}");
        }
        // A name this file doesn't hold, put together here so that it doesn't.
        let gone_name = format!("`crates/gp-mcp/src/prompts.rs::no_such_{}`", "name_here");
        for (bad, why) in [
            ("`crates/gp-mcp/src/renamed_away.rs`", "no file"),
            (
                "`crates/gp-mcp/src/renamed_away.rs::audit_faults`",
                "no file",
            ),
            (gone_name.as_str(), "has no"),
            (
                "not held: `crates/gp-mcp/src/renamed_away.rs` helps",
                "no file",
            ),
            ("`../outside.rs`", "no file"),
            ("", "held by no file"),
            ("somewhere in the code", "held by no file"),
            ("issue", "held by no file"),
            ("issue soon", "no issue's number"),
            ("not held:", "no word on what would"),
        ] {
            let faults = faults_of(bad);
            assert!(
                faults.len() == 1 && faults[0].contains(why),
                "`{bad}` should fail with `{why}`: {faults:?}"
            );
        }
        // An id used twice, a row said nowhere, and a skill with no row.
        let twice = format!("{AUDIT_HEAD}\n{base}{base}");
        assert!(
            audit_faults(&twice, &root)
                .iter()
                .any(|f| f.contains("listed twice"))
        );
        let nowhere = format!("{AUDIT_HEAD}\n{base}| Z1 | A rule. | nowhere | issue 87 |\n");
        assert!(
            audit_faults(&nowhere, &root)
                .iter()
                .any(|f| f.contains("names no file that says it"))
        );
        let one = format!("{AUDIT_HEAD}\n| Z1 | A rule. | `AGENTS.md` | issue 87 |\n");
        let faults = audit_faults(&one, &root);
        for s in SOURCES {
            assert!(
                faults.iter().any(|f| f.contains(s.name)),
                "{}: {faults:?}",
                s.name
            );
        }
    }
}
