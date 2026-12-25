//! GitHub issue 344: what gp has reaches an agent in one search, and
//! before it asks. The searches read this checkout's own docs, commands
//! and tools, with a home of the test's.

use super::*;
use std::sync::LazyLock;

/// This checkout's index, in a home with two made-up issues.
static HOME: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    let t = tempfile::tempdir().unwrap();
    cache_issues(t.path(), 1);
    index_cmd::ensure(&sources(t.path())).unwrap();
    t
});

fn cache_issues(home: &Path, fetched_ms: u64) {
    let f = index_cmd::issues_file(home);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let issues = json!({"fetched_ms": fetched_ms, "issues": [
        {"number": 297, "title": "Both painters draw a transform: scaled and turned draws",
         "body": "The page and the tools.", "state": "CLOSED", "url": "https://x/297"},
        {"number": 5, "title": "The music stops", "body": "", "state": "OPEN", "url": "https://x/5"},
    ]});
    std::fs::write(f, issues.to_string()).unwrap();
}

fn sources(home: &Path) -> Sources {
    Sources {
        repo: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
        home: home.to_owned(),
        games: None,
    }
}

/// `gp search TEXT`'s hits as the MCP tool gives them.
fn ask(text: &str) -> Vec<Value> {
    let q = Query {
        text,
        limit: 5,
        ..Query::default()
    };
    let hits = index_cmd::find(&index_cmd::index_dir(HOME.path()), &q).unwrap();
    hits.iter().map(index_cmd::answer_json).collect()
}

/// Asks once: the first hit is `id`, its passage says `says`, and it gives
/// `reach` with when it is used.
fn answers(text: &str, id: &str, says: &str, key: &str, reach: &str) {
    let hits = ask(text);
    let h = &hits[0];
    assert_eq!(h["id"], id, "{text}: {hits:#?}");
    let passage = h["passage"].as_str().unwrap();
    assert!(passage.contains(says), "{text}: {passage}");
    assert!(passage.chars().count() < gp_search::PASSAGE + 10);
    let uses = h["use"].as_array().unwrap();
    let u = uses.iter().find(|u| u[key] == reach);
    let u = u.unwrap_or_else(|| panic!("{text}: no {reach} in {uses:?}"));
    assert!(!u["when"].as_str().unwrap().is_empty());
}

const TRANSFORM: &str = "doc:docs/formats/format-v1.md#a-transform-turn-scale-or-flip-a-sprite";

#[test]
fn one_search_answers_whether_gp_has_a_thing_and_how_to_reach_it() {
    answers(
        "turn a sprite",
        TRANSFORM,
        "turns (rotates), scales, flips",
        "command",
        "gp theme build",
    );
    answers(
        "a value in a range on the settings screen",
        "doc:docs/settings.md#a-value-in-a-range",
        "steps one of the model's numbers",
        "tool",
        "model_edit",
    );
    answers(
        "a game with no ROM",
        "doc:docs/originals.md#start-one",
        "gp game new NAME --empty",
        "command",
        "gp game new",
    );
    // As the page writes it, with the flag that makes it.
    let u = &ask("a game with no ROM")[0]["use"][0];
    assert_eq!(u["written"], "gp game new NAME --empty");
}

#[test]
fn a_prompt_comes_with_what_gp_has_for_it() {
    let s = sources(HOME.path());
    let said = |p: &str| on_prompt(&json!({"prompt": p}), &s, Agent::Claude);
    let v = said("Can gp scale a sprite?").unwrap();
    let out = &v["hookSpecificOutput"];
    assert_eq!(out["hookEventName"], "UserPromptSubmit");
    let text = out["additionalContext"].as_str().unwrap();
    assert!(text.contains("turns (rotates), scales, flips"), "{text}");
    assert!(text.contains("use gp theme build"), "{text}");
    assert!(text.matches("\n- ").count() <= MOST, "{text}");
    // A long prompt is read by its sentences.
    let long = "Good work on that. I played it for a while.\nWhen he lands, could we turn the sprite?\n```\nlet x = 1;\n```\n";
    assert!(said(long).is_some());
    // Quiet when nothing it has is about the words, and for what is no
    // sentence of the person's.
    for quiet in [
        "yes, go ahead",
        "thanks!",
        "fix the login bug in my react app",
        "/compact turn a sprite",
        "<task-notification>turn a sprite</task-notification>",
        "",
    ] {
        assert_eq!(said(quiet), None, "{quiet}");
    }
    // Gemini CLI's event has its own name.
    let g = on_prompt(&json!({"prompt": "turn a sprite"}), &s, Agent::Gemini).unwrap();
    assert_eq!(g["hookSpecificOutput"]["hookEventName"], "BeforeAgent");
}

fn bash(command: &str) -> Value {
    json!({"tool_name": "Bash", "session_id": "s1", "cwd": "/", "tool_input": {"command": command}})
}

/// #321 was filed for what format v1 had built. Its first title shows the
/// transform and the closed issue before it is made, once.
#[test]
fn an_issue_is_shown_what_there_is_before_it_is_filed() {
    let t = tempfile::tempdir().unwrap();
    let s = sources(t.path());
    let fetch = |home: &Path| {
        cache_issues(home, gp_mcp::asks::now_ms());
        Ok(2)
    };
    // Which of the docs on painters answers the first title moves as the
    // docs grow, so it is held only to naming them; the second is answered
    // by the transform.
    for (title, has) in [
        (
            "Research: a draw that is scaled and turned, the same in every painter",
            "painters",
        ),
        ("Turn/scale a sprite", "turns (rotates), scales, flips"),
    ] {
        let call = bash(&format!(
            "gh issue create -R lex00/gameprinter --title \"{title}\" --body x"
        ));
        assert_eq!(filing(&call).as_deref(), Some(title));
        let v = on_filing(title, &call, &s, Agent::Claude, &fetch).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        let why = v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        assert!(why.contains(has), "{why}");
        assert!(why.contains("#297") && why.contains("(closed)"), "{why}");
        assert!(why.contains("run the same call again"), "{why}");
        // The same call again goes through.
        assert_eq!(on_filing(title, &call, &s, Agent::Claude, &fetch), None);
    }
    // Nothing near it: filed at once.
    let odd = "Kubernetes ingress certificates expire";
    assert_eq!(on_filing(odd, &bash(""), &s, Agent::Claude, &fetch), None);
}

#[test]
fn only_an_issue_on_gps_own_repo_is_held() {
    let title = |c: &str| filing(&bash(c));
    let body = "gh issue create --repo lex00/gameprinter --body \"$(cat <<'EOF'\nIt says \"no\" (really\n--title x\nEOF\n)\" --title 'It is short'";
    assert_eq!(title(body).as_deref(), Some("It is short"));
    let after = "cd /tmp && gh -R https://github.com/lex00/gameprinter issue create --title=\"A \\\"b\\\"\" \\\n --label x; echo";
    assert_eq!(title(after).as_deref(), Some("A \"b\""));
    let env = "GH_REPO=lex00/gameprinter gh issue new -t 'x y'";
    assert_eq!(title(env).as_deref(), Some("x y"));
    for other in [
        "gh issue create -R lex00/gameprinter-games --title x",
        "gh issue create -R someone/else --title x",
        "gh issue view 321 --repo lex00/gameprinter",
        "gh issue list; echo --title x",
        "git commit -m 'gh issue create'",
        "cd / && gh issue create --title x",
        "ls",
    ] {
        assert_eq!(title(other), None, "{other}");
    }
    // With no repo named, the checkout's own remote says.
    let t = tempfile::tempdir().unwrap();
    for a in [
        vec!["init", "-q"],
        vec![
            "remote",
            "add",
            "origin",
            "git@github.com:lex00/gameprinter.git",
        ],
    ] {
        let st = Command::new("git").arg("-C").arg(t.path()).args(a).status();
        assert!(st.unwrap().success());
    }
    let mut here = bash("gh issue create --title 'x y'");
    here["cwd"] = json!(t.path());
    assert_eq!(filing(&here).as_deref(), Some("x y"));
    // A GitHub MCP server's tool, Cursor's and Copilot's forms.
    let mcp = json!({"tool_name": "mcp__github__create_issue",
        "tool_input": {"owner": "lex00", "repo": "gameprinter", "title": "T"}});
    assert_eq!(filing(&mcp).as_deref(), Some("T"));
    let c = "gh issue create -R lex00/gameprinter -t T";
    assert_eq!(filing(&json!({"command": c})).as_deref(), Some("T"));
    let copilot = json!({"toolName": "bash", "toolArgs": json!({"command": c}).to_string()});
    assert_eq!(filing(&copilot).as_deref(), Some("T"));
}

#[test]
fn each_agent_is_refused_in_its_own_form() {
    assert_eq!(Agent::Codex.refuse("w"), Agent::Claude.refuse("w"));
    assert_eq!(Agent::Gemini.refuse("w")["decision"], "deny");
    assert_eq!(Agent::Cursor.refuse("w")["agent_message"], "w");
    assert_eq!(Agent::Vscode.refuse("w")["permissionDecision"], "deny");
    assert_eq!(Agent::Claude.pass(), None);
    assert_eq!(Agent::Cursor.pass().unwrap()["permission"], "ask");
}

/// GitHub issue 383: the four messages that opened a bad session, and
/// others like them, are each answered first by the way of working they
/// ask about, whole, with the tool to reach for.
#[test]
fn the_questions_that_matter_most_find_the_way_of_working() {
    for (text, id, says, tool) in [
        (
            "study gp mcp and read the docs to understand the capabilities",
            "way:what-gp-can-do",
            "call orient",
            "orient",
        ),
        (
            "what can gp do overview",
            "way:what-gp-can-do",
            "call orient",
            "orient",
        ),
        (
            "learn what gp is able to do",
            "way:what-gp-can-do",
            "call orient",
            "orient",
        ),
        (
            "we use the runner because it follows the gp workflow",
            "way:a-game-made-here",
            "Tuning it by playing",
            "model_edit",
        ),
        (
            "should workers and quest-log rows build my original game",
            "way:a-game-made-here",
            "runner and its quest-log rows are not part of it",
            "model_edit",
        ),
        (
            "record some gameplay and use gp tools to refine it",
            "way:record-and-refine",
            "gp model refine",
            "model_refine",
        ),
        (
            "rebuild my old game as a new gp game",
            "way:a-remake",
            "play it through gp before you plan or write anything",
            "orient",
        ),
        (
            "rewrite this game properly in gp",
            "way:a-remake",
            "Offer the small repair first",
            "orient",
        ),
    ] {
        let hits = ask(text);
        let h = &hits[0];
        assert_eq!(h["id"], id, "{text}: {hits:#?}");
        let passage = h["passage"].as_str().unwrap();
        assert!(passage.contains(says), "{text}: {passage}");
        let uses = h["use"].as_array().unwrap();
        assert!(uses.iter().any(|u| u["tool"] == tool), "{text}: {uses:?}");
    }
    // A question about something else still finds its page.
    assert_eq!(ask("turn a sprite")[0]["id"], TRANSFORM);
}
