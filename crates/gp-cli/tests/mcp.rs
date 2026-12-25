//! `gp mcp` driven over stdio as an MCP client would (docs/mcp.md): fork
//! Moss Hop into a scratch working copy, describe it, lower the jump's
//! gravity, preview the jump, see validation fail the jump check, put the
//! gravity back and see it pass.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gp(home: &Path) -> Command {
    gp_at(Path::new(env!("CARGO_BIN_EXE_gp")), home)
}

/// [`gp`] run from the file `bin`.
fn gp_at(bin: &Path, home: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env("GP_HOME", home)
        .env_remove("GP_STORE")
        .env_remove("GP_ROM_DIR")
        .env_remove("GP_LOG")
        .env_remove("GP_RUN_GROUP")
        // A gate a loop worker runs has the worker's step set; the test's
        // server would cite it and be refused.
        .env_remove("GP_STEP")
        .env_remove("GP_WORKER")
        .current_dir(repo());
    cmd
}

/// Builds Moss Hop and lifts its assets into `dir/lifted`; returns the ROM.
fn build_mosshop(dir: &Path, home: &Path) -> PathBuf {
    let out = Command::new(repo().join("scripts/mosshop/build.sh"))
        .arg(dir)
        .output()
        .expect("running scripts/mosshop/build.sh");
    assert!(
        out.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rom = dir.join("mosshop.nes");
    let status = gp(home)
        .args(["assets", "lift"])
        .arg(&rom)
        .arg("-o")
        .arg(dir.join("lifted"))
        .args(["--map", "assets/mosshop.toml"])
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    rom
}

/// Starts `gp mcp` for `home`, with no ROM or assets, and initializes it.
fn connect_bare(home: &Path, work: &Path) -> Client {
    connect_cmd(gp(home), work)
}

/// [`connect_bare`] with the command to start from.
fn connect_cmd(cmd: Command, work: &Path) -> Client {
    connect_caps(cmd, work, json!({}))
}

/// Starts `gp mcp` from `cmd`, with nothing sent yet.
fn spawn_mcp(mut cmd: Command, work: &Path) -> Client {
    let mut child = cmd
        .arg("mcp")
        .arg("--repo")
        .arg(repo())
        .arg("--work")
        .arg(work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    Client {
        child,
        stdin,
        stdout,
        next: 0,
        transcript: Vec::new(),
        progress: Vec::new(),
        forms: Vec::new(),
        answer: None,
    }
}

/// [`connect_cmd`] for a client with these capabilities.
fn connect_caps(cmd: Command, work: &Path, capabilities: Value) -> Client {
    let mut c = spawn_mcp(cmd, work);
    let init = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": capabilities,
            "clientInfo": { "name": "gp-cli test", "version": "0" },
        }),
    );
    assert_eq!(
        init["result"]["serverInfo"]["name"], "game-printer",
        "{init}"
    );
    // gp's own version, which a plugin pins, not gp-mcp's.
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION"),
        "{init}"
    );
    assert!(
        init["result"]["instructions"]
            .as_str()
            .is_some_and(|i| i.contains(gp_mcp::server::START)),
        "{init}"
    );
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    c
}

/// A minimal MCP client: newline-delimited JSON-RPC on the child's stdio.
struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next: u64,
    /// Each call and a one-line summary of its reply, for failure messages.
    transcript: Vec<String>,
    /// Progress notifications received.
    progress: Vec<Value>,
    /// The forms the server asked the person (elicitation/create params).
    forms: Vec<Value>,
    /// What the person answers each form (an ElicitResult); none closes it.
    answer: Option<Value>,
}

impl Client {
    fn send(&mut self, msg: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            let n = self.stdout.read_line(&mut line).unwrap();
            assert!(
                n > 0,
                "the server closed stdout; so far:\n{}",
                self.transcript.join("\n")
            );
            let msg: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("not JSON-RPC ({e}): {line}"));
            // The server's own request: a form for the person.
            if msg["method"] == "elicitation/create" {
                self.forms.push(msg["params"].clone());
                let result = self
                    .answer
                    .clone()
                    .unwrap_or_else(|| json!({"action": "cancel"}));
                self.send(&json!({ "jsonrpc": "2.0", "id": msg["id"], "result": result }));
                continue;
            }
            if msg.get("method").is_none() && msg["id"] == id {
                return msg;
            }
            if msg["method"] == "notifications/progress" {
                self.progress.push(msg["params"].clone());
            }
        }
    }

    /// Calls a tool and returns its structured content and isError.
    fn call(&mut self, name: &str, args: Value) -> (Value, bool) {
        let msg = self.request("tools/call", json!({ "name": name, "arguments": args }));
        let result = &msg["result"];
        assert!(result.is_object(), "{name}: {msg}");
        let content = result["structuredContent"].clone();
        let is_error = result["isError"] == true;
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, content, "the text content is the structured content");
        // Every named tool's reply carries the next step (docs/mcp.md,
        // "Keeping up"): its id, or null with why there is none, and when
        // there is one the reply's last text says it.
        let step = &content["next_step"];
        assert!(
            step.get("id").is_some(),
            "{name}'s reply has no next_step: {content}"
        );
        if let Some(id) = step["id"].as_str() {
            let items = result["content"].as_array().unwrap();
            let last = items.last().and_then(|i| i["text"].as_str()).unwrap_or("");
            assert!(
                last.starts_with(&format!("NEXT STEP {id} ")),
                "{name}'s last text item is its next step: {last}"
            );
        }
        // A reply that says it has a picture carries it as an image.
        if content["picture"].is_object() {
            let items = result["content"].as_array().unwrap();
            assert!(
                items.iter().any(|i| i["type"] == "image"),
                "{name}'s picture is not in its content"
            );
        }
        let mut summary = content.to_string();
        summary.truncate(160);
        self.transcript
            .push(format!("{name} {args} -> isError={is_error} {summary}"));
        (content, is_error)
    }
}

fn names(checks: &Value) -> Vec<String> {
    checks
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            format!(
                "{} {} {}",
                c["part"].as_str().unwrap(),
                c["quantity"].as_str().unwrap(),
                c["against"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn an_agent_edits_previews_and_validates_moss_hop() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let work = tmp.path().join("work");
    let template = std::fs::read_to_string(repo().join("templates/mosshop/model.toml")).unwrap();

    let mut child = gp(home.path())
        .arg("mcp")
        .arg("--repo")
        .arg(repo())
        .arg("--work")
        .arg(&work)
        .arg("--rom")
        .arg(&rom)
        .arg("--assets")
        .arg(tmp.path().join("lifted"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut c = Client {
        child,
        stdin,
        stdout,
        next: 0,
        transcript: Vec::new(),
        progress: Vec::new(),
        forms: Vec::new(),
        answer: None,
    };

    let init = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "gp-cli test", "version": "0" },
        }),
    );
    assert_eq!(
        init["result"]["serverInfo"]["name"], "game-printer",
        "{init}"
    );
    // gp's own version, which a plugin pins, not gp-mcp's.
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION"),
        "{init}"
    );
    assert!(
        init["result"]["instructions"]
            .as_str()
            .is_some_and(|i| i.contains(gp_mcp::server::START)),
        "{init}"
    );
    assert!(
        init["result"]["capabilities"]["tools"].is_object(),
        "{init}"
    );
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let tools = c.request("tools/list", json!({}));
    let listed: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        listed,
        [
            "orient",
            "next",
            "host_your_own",
            "registry_search",
            "template_fork",
            "surface_describe",
            "model_edit",
            "contract_edit",
            "assets_generate",
            "assets_place",
            "assets_edit",
            "assets_history",
            "assets_export",
            "sound_banks",
            "sound_describe",
            "sound_edit",
            "sound_preview",
            "run_preview",
            "validate",
            "model_refine",
            "model_questions",
            "game_compare",
            "build_publish",
            "moments",
            "watch_start",
            "watch_events",
            "watch_watch",
            "watch_hook",
            "watch_detail",
            "watch_explore",
            "watch_point",
            "view_now",
            "screen_show",
            "actor_sheet",
            "actor_make",
            "picture_show",
            "pose_show",
            "candidate_show",
            "picture_edit",
            "candidate_propose",
            "candidate_review",
            "picture_approve",
            "pose_approve",
            "search",
            "gp_commands",
            "gp_run",
            "scene_find",
            "scene_check"
        ]
    );
    let missing = c.request(
        "tools/call",
        json!({ "name": "no_such_tool", "arguments": {} }),
    );
    assert_eq!(missing["error"]["code"], -32602, "{missing}");

    let (fork, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "hop" }),
    );
    assert!(!err, "{fork}");
    let copy = work.join("hop/model.toml");

    // Describe: the jump's gravity, its level and evidence.
    let (d, err) = c.call("surface_describe", json!({ "copy": "hop" }));
    assert!(!err, "{d}");
    let gravity = d["facts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "entities.player.jump.gravity")
        .cloned()
        .unwrap();
    assert_eq!(
        (&gravity["value"], &gravity["level"]),
        (&json!("0.25"), &json!("metric"))
    );

    // A contract rule whose condition doesn't parse is refused by gp model
    // check, and the contract is left as it was.
    let contract = std::fs::read_to_string(work.join("hop/fidelity.toml")).unwrap();
    let (r, err) = c.call(
        "contract_edit",
        json!({ "copy": "hop", "ops": [{ "op": "add", "rule": { "path": "entities.player.jump", "level": "free", "when": "level ==" } }] }),
    );
    assert!(err && r["written"] == false, "{r}");
    assert!(!r["problems"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(
        std::fs::read_to_string(work.join("hop/fidelity.toml")).unwrap(),
        contract
    );

    // A float is refused and nothing is written.
    let (r, err) = c.call(
        "model_edit",
        json!({ "copy": "hop", "edits": [{ "path": "entities.player.jump.gravity", "value": 0.1875 }] }),
    );
    assert!(err, "{r}");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), template);

    // Lower gravity: one fact changes, on one line.
    let (r, err) = c.call(
        "model_edit",
        json!({ "copy": "hop", "edits": [{ "path": "entities.player.jump.gravity", "value": "0.1875" }] }),
    );
    assert!(!err, "{r}");
    assert_eq!(
        r["changes"],
        json!([{ "change": "changed", "path": "entities.player.jump.gravity", "old": "0.25", "new": "0.1875" }])
    );
    let edited = std::fs::read_to_string(&copy).unwrap();
    let differing: Vec<_> = template
        .lines()
        .zip(edited.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(differing, [("gravity = \"0.25\"", "gravity = \"0.1875\"")]);

    // Preview the jump: the peak is the model's own number, 64.1875 pixels
    // above the start at 176, where validation says the original's 47.5.
    let frames: Vec<u64> = (50..=120).collect();
    let (p, err) = c.call(
        "run_preview",
        json!({ "copy": "hop", "frames": 120, "holds": ["a@50-60"], "paths": ["entities.player[0].y"], "at": frames, "picture": true }),
    );
    assert!(!err, "{p}");
    let ys: Vec<String> = p["samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            s["state"]["entities.player[0].y"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    let peak = ys
        .iter()
        .map(|y| y.parse::<f64>().unwrap())
        .fold(f64::INFINITY, f64::min);
    assert_eq!(peak, 176.0 - 64.1875, "{ys:?}");
    assert_eq!(ys.last().unwrap(), "176", "landed again by frame 120");
    // With picture, the last frame as the interpreter preview draws it
    // (GitHub issue 182): Moss Hop's whole screen.
    assert_eq!(
        p["picture"],
        json!({ "frame": 120, "width": 256, "height": 240 }),
        "{p}"
    );
    assert!(p["picture_note"].is_null(), "{p}");
    let (r, err) = c.call(
        "run_preview",
        json!({ "copy": "hop", "frames": 10, "at": [11] }),
    );
    assert!(
        err && r["error"].as_str().unwrap().contains("past the run"),
        "{r}"
    );
    let (r, err) = c.call(
        "run_preview",
        json!({ "copy": "hop", "frames": 100_000_000_000u64 }),
    );
    assert!(
        err && r["error"].as_str().unwrap().contains("at most"),
        "{r}"
    );

    // Validation fails the jump's height and airtime against the model's
    // numbers, and nothing else there. Against the original the jump fails
    // too, and so do parts the higher jump knocks on: in finish-level the
    // player now dies, so the state, the counters and the level graph part
    // from the original's. The copy is a person's (in no git work tree), so
    // the check for a changed game decides, and the higher jump passes it:
    // the model is well formed and its stage is still reached and finished.
    let (v, err) = c.call("validate", json!({ "copy": "hop" }));
    assert!(!err, "a failed check is a result, not a tool error: {v}");
    assert_eq!(v["decided_by"], "changed", "{v}");
    assert_eq!(v["contract"]["ok"], false, "{v}");
    assert_eq!(
        v["contract"]["says"], "differs from the original, as you changed it",
        "{v}"
    );
    assert_eq!(
        (&v["ok"], &v["changed"]["ok"]),
        (&json!(true), &json!(true)),
        "{v}"
    );
    let failing = names(&v["failing"]);
    let against_model: Vec<&String> = failing.iter().filter(|f| f.ends_with(" model")).collect();
    assert_eq!(
        against_model,
        [
            "entities.player.jump height model",
            "entities.player.jump airtime model"
        ],
        "{v}"
    );
    for f in [
        "entities.player.jump height original",
        "entities.player.jump airtime original",
    ] {
        assert!(failing.iter().any(|g| g == f), "{f}: {failing:?}");
    }

    // Put it back: the copy is the template again, byte for byte, and
    // every check passes.
    let (r, err) = c.call(
        "model_edit",
        json!({ "copy": "hop", "edits": [{ "path": "entities.player.jump.gravity", "value": "0.25" }] }),
    );
    assert!(!err, "{r}");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), template);
    let (v, err) = c.call("validate", json!({ "copy": "hop" }));
    assert!(!err, "{v}");
    // Every check is exercised, the coins against the model's own events
    // too (crates/gp-cli/tests/validate.rs).
    assert_eq!(
        (&v["ok"], &v["failed"], &v["unexercised"]),
        (&json!(true), &json!(0), &json!(0)),
        "{v}"
    );
    assert!(v["passed"].as_u64().unwrap() >= 18, "{v}");

    // The committed template never changed.
    assert_eq!(
        std::fs::read_to_string(repo().join("templates/mosshop/model.toml")).unwrap(),
        template
    );

    // Closing stdin ends the session cleanly, with nothing more on stdout.
    drop(c.stdin.take());
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut c.stdout, &mut rest).unwrap();
    assert_eq!(rest, "");
    let status = c.child.wait().unwrap();
    assert!(status.success(), "{status}\n{}", c.transcript.join("\n"));
    eprintln!("{}", c.transcript.join("\n"));
}

#[test]
fn mcp_takes_no_json_flag_and_no_work_dir_in_the_repo() {
    let home = tempfile::tempdir().unwrap();
    // --json would print gp's report on stdout, the MCP channel.
    let out = gp(home.path())
        .args(["--json", "mcp"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    // A work directory inside the repo is refused before it's created.
    let inside = repo().join("target/mcp-work-refused/copies");
    let out = gp(home.path())
        .arg("mcp")
        .arg("--work")
        .arg(&inside)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("inside the git work tree"));
    assert!(!inside.exists());
}

/// The names of the agents a home has recorded ($GP_HOME/agents.json).
fn agents_of(home: &Path) -> Vec<String> {
    let v: Value = fs::read_to_string(home.join("agents.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let mut names: Vec<String> = v["clients"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// gp knows an agent connected, whether it starts with initialize or, on
/// protocol 2026-07-28, sends its requests with no initialize (its
/// clientInfo in each request's _meta): the loop's workers and a person's
/// sessions used gp mcp all day while the page said none had connected.
#[test]
fn an_agent_is_recorded_with_or_without_initialize() {
    let d = tempfile::tempdir().unwrap();
    let (home, work) = (d.path().join("home"), d.path().join("work"));
    let c = connect_bare(&home, &work);
    assert_eq!(agents_of(&home), vec!["gp-cli test"]);
    finish(c);

    let home = d.path().join("home-2026");
    let mut c = spawn_mcp(gp(&home), &work);
    let listed = c.request(
        "tools/list",
        json!({"_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": {"name": "an agent of 2026", "version": "9"},
        }}),
    );
    assert!(
        listed["result"]["tools"]
            .as_array()
            .is_some_and(|t| !t.is_empty()),
        "{listed}"
    );
    assert_eq!(agents_of(&home), vec!["an agent of 2026"]);
    let a: Value =
        serde_json::from_str(&fs::read_to_string(home.join("agents.json")).unwrap()).unwrap();
    assert_eq!(a["clients"]["an agent of 2026"]["version"], "9", "{a}");
    finish(c);
}

/// The tool `next` before any game (it asks for the game's file), then on
/// A session is shown what gp can do without asking (GitHub issue 381):
/// its first call, whichever tool, carries the jobs, the way of working
/// for the game in its folder and that game played; a later call carries
/// nothing, and `next` a short form. The game has no ROM.
#[test]
fn a_sessions_first_call_shows_what_gp_can_do_once() {
    const KEY: &str = "0_read_this_first";
    let d = tempfile::tempdir().unwrap();
    let (home, work, here) = (
        d.path().join("home"),
        d.path().join("work"),
        d.path().join("here"),
    );
    let game = here.join("desk");
    fs::create_dir_all(&game).unwrap();
    let from = repo().join("templates/badge-in");
    for f in [
        "model.toml",
        "authored.toml",
        "template.toml",
        "profiles.toml",
    ] {
        fs::copy(from.join(f), game.join(f)).unwrap();
    }
    fs::create_dir_all(game.join("baselines")).unwrap();
    for e in fs::read_dir(from.join("baselines")).unwrap().flatten() {
        fs::copy(e.path(), game.join("baselines").join(e.file_name())).unwrap();
    }
    let mut cmd = gp(&home);
    cmd.current_dir(&here);
    let mut c = connect_cmd(cmd, &work);

    let (v, err) = c.call("registry_search", json!({}));
    assert!(!err, "{v}");
    let first = v[KEY]
        .as_str()
        .unwrap_or_else(|| panic!("the first call carries it: {v}"));
    for want in [
        "What gp can do, by job",
        "run_preview",
        "game_compare",
        "desk, made here",
        "docs/originals.md",
        "desk was played just now on its baseline",
        "counters.",
        "gp interp run",
    ] {
        assert!(
            first.contains(want),
            "the first call says {want:?}: {first}"
        );
    }
    assert!(!first.contains("was not played"), "{first}");

    let (v, err) = c.call("registry_search", json!({}));
    assert!(!err, "{v}");
    assert!(v.get(KEY).is_none(), "the second call carries nothing: {v}");
    let (v, err) = c.call("gp_commands", json!({}));
    assert!(!err, "{v}");
    assert!(v.get(KEY).is_none(), "{v}");

    let (v, _) = c.call("next", json!({}));
    let short = v[KEY]
        .as_str()
        .unwrap_or_else(|| panic!("next carries the short form: {v}"));
    assert!(short.len() < first.len() / 2, "{short}");
    assert!(
        short.contains("orient") && short.contains("run_preview"),
        "{short}"
    );

    // By a copy's name it answers too, with the picture of the game played:
    // the picture is run_preview's, which takes the copy's lock itself.
    let copy = work.join("desk");
    fs::create_dir_all(copy.join("baselines")).unwrap();
    for f in [
        "model.toml",
        "authored.toml",
        "template.toml",
        "profiles.toml",
    ] {
        fs::copy(game.join(f), copy.join(f)).unwrap();
    }
    for e in fs::read_dir(game.join("baselines")).unwrap().flatten() {
        fs::copy(e.path(), copy.join("baselines").join(e.file_name())).unwrap();
    }
    let (v, err) = c.call("orient", json!({"copy": "desk"}));
    assert!(!err, "{v}");
    assert!(
        v["text"]
            .as_str()
            .unwrap()
            .contains("desk was played just now"),
        "{v}"
    );
    assert_eq!(v["page"]["linked"], true, "{v}");

    // Asked for, it answers itself and is not carried a second time.
    let (v, err) = c.call("orient", json!({"play": false}));
    assert!(!err, "{v}");
    assert!(v.get(KEY).is_none(), "{v}");
    assert!(
        v["text"]
            .as_str()
            .unwrap()
            .contains("What gp can do, by job"),
        "{v}"
    );
    finish(c);
}

/// a game, where a hand-off the person makes while it waits wakes it.
#[test]
fn an_agent_asks_next_and_hears_a_hand_off() {
    let d = tempfile::tempdir().unwrap();
    let (home, work, games) = (
        d.path().join("home"),
        d.path().join("work"),
        d.path().join("games"),
    );
    fs::create_dir_all(&games).unwrap();
    let mut cmd = gp(&home);
    cmd.env("GP_GAMES_DIR", &games);
    let mut c = connect_cmd(cmd, &work);
    let (v, err) = c.call("next", json!({}));
    assert!(!err, "{v}");
    assert_eq!(v["stage"]["id"], "no_rom", "{v}");
    assert_eq!(v["stands"], "No game file is on this computer yet.");
    assert_eq!(v["next"]["who"], "person");
    assert!(v["text"].as_str().unwrap().contains("Next (you): "), "{v}");
    let (v, err) = c.call("next", json!({"game": "nope"}));
    assert!(err, "{v}");
    finish(c);

    // A game with Moss Hop's model, its player mapped, and a quest log.
    let g = games.join("hop");
    fs::create_dir_all(&g).unwrap();
    fs::write(g.join("package.toml"), "").unwrap();
    fs::write(g.join("template.toml"), "[template]\ntitle = \"Hop\"\n").unwrap();
    for f in ["model.toml", "mapping.toml"] {
        fs::copy(repo().join("templates/mosshop").join(f), g.join(f)).unwrap();
    }
    let m = home.join("mechanics/hop");
    fs::create_dir_all(m.join("walk/clips")).unwrap();
    fs::write(m.join("walk/clips/001.toml"), "start = 0\nframes = 10\n").unwrap();
    fs::write(
        m.join("queue.json"),
        r#"[{"mechanic": "walk", "status": "next"}]"#,
    )
    .unwrap();
    let mut cmd = gp(&home);
    cmd.env("GP_GAMES_DIR", &games);
    let mut c = connect_cmd(cmd, &work);
    let talk = m.join("walk/talk.ndjson");
    let hand = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(2500));
        fs::write(
            &talk,
            "{\"by\":\"player\",\"text\":\"Let's do walk\",\"n\":1}\n",
        )
        .unwrap();
    });
    let t = std::time::Instant::now();
    let (v, err) = c.call("next", json!({"game": "hop", "wait_s": 20}));
    hand.join().unwrap();
    assert!(!err, "{v}");
    assert_eq!(v["changed"], true, "{v}");
    assert!(
        t.elapsed() < std::time::Duration::from_secs(15),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(v["facts"]["handoffs"], json!(["walk"]), "{v}");
    finish(c);
}

/// GitHub issue 253: the tool `next` on a theme (a GAME/THEME subject)
/// answers with the line that sends a picture ask to the pending page
/// first, as it does on a port.
#[test]
fn next_on_a_theme_sends_a_picture_ask_to_the_pending_page_first() {
    let m = gp_theme_cli::theme_ladder::tests::made();
    let work = m.paths.home.join("../work");
    let mut cmd = gp(&m.paths.home);
    cmd.env("GP_GAMES_DIR", &m.games);
    let mut c = connect_cmd(cmd, &work);
    let theme = format!(
        "{}/{}",
        gp_theme_cli::theme_ladder::tests::G,
        gp_theme_cli::theme_ladder::tests::T
    );
    let (v, err) = c.call("next", json!({"theme": theme}));
    assert!(!err, "{v}");
    assert_eq!(
        v["text"].as_str().unwrap().lines().next(),
        Some(gp_mcp::server::PICTURE_ASK),
        "{v}"
    );
    finish(c);
}

/// gp_commands and gp_run reach any gp command: the list comes from this
/// gp's own tree, a read runs for real, a release's dry run runs, a paid
/// command runs at once with no yes, and a wrong flag is refused with the
/// nearest name before anything runs.
#[test]
fn an_agent_lists_and_runs_any_command() {
    let d = tempfile::tempdir().unwrap();
    let (home, work, games) = (
        d.path().join("home"),
        d.path().join("work"),
        d.path().join("games"),
    );
    fs::create_dir_all(&games).unwrap();
    let mut cmd = gp(&home);
    cmd.env("GP_GAMES_DIR", &games);
    let mut c = connect_cmd(cmd, &work);

    let (v, err) = c.call("gp_commands", json!({}));
    assert!(!err, "{v}");
    assert!(v["commands"].as_u64().unwrap() > 200, "{v}");
    let groups = v["groups"].as_array().unwrap();
    assert_eq!(groups[0]["road"], "journey", "{v}");
    assert_eq!(groups.last().unwrap()["road"], "developer", "{v}");
    assert!(v["rules"]["ask"]["means"].is_string(), "{v}");

    let (v, err) = c.call("gp_commands", json!({"path": "corpus score"}));
    assert!(!err, "{v}");
    assert_eq!(v["args"]["required"], json!(["game", "run"]), "{v}");

    // A read, run for real: gp env, with the server's home.
    let (v, err) = c.call("gp_run", json!({"command": "env"}));
    assert!(!err, "{v}");
    assert_eq!(v["exit"], 0, "{v}");
    assert_eq!(v["command"], "gp --json env");
    assert_eq!(
        v["json"]["paths"]["home"].as_str().map(Path::new),
        Some(home.as_path()),
        "{v}"
    );

    // A release's dry run runs at once and says what it would run.
    let (v, err) = c.call(
        "gp_run",
        json!({"command": "tool release", "args": {"dry-run": true}}),
    );
    assert!(!err, "{v}");
    assert!(v.get("refused").is_none(), "{v}");
    assert!(
        v["json"]["would_run"]
            .as_str()
            .is_some_and(|w| w.starts_with("just release")),
        "{v}"
    );

    // A paid command's dry run runs at once; the call itself asks the
    // person first (decision 12 of #170). With no page open and no forms,
    // it runs on confirmed_by_person (and gp refuses the game that isn't
    // there).
    let (v, err) = c.call(
        "gp_run",
        json!({"command": "theme generate", "args": {"game": "nosuch", "style": "plain", "dry-run": true}}),
    );
    assert!(v.get("refused").is_none(), "{v}");
    assert_eq!(v["exit"], 2, "{v}");
    assert!(err, "exit 2 is a command that couldn't run");
    assert!(v["stderr"].as_str().unwrap().contains("nosuch"), "{v}");
    let paid = json!({"command": "theme generate", "args": {"game": "nosuch", "style": "plain"}});
    let (v, err) = c.call("gp_run", paid.clone());
    assert!(err, "{v}");
    assert_eq!(v["needs"], "spends", "{v}");
    assert!(v["ask_id"].is_string(), "{v}");
    assert!(v.get("exit").is_none(), "nothing ran: {v}");
    let why = v["refused"].as_str().unwrap();
    assert!(
        why.contains("paid call") && why.contains("confirmed_by_person"),
        "{why}"
    );
    let mut said_yes = paid.clone();
    said_yes["confirmed_by_person"] = json!(true);
    let (v, err) = c.call("gp_run", said_yes);
    assert!(err, "{v}");
    assert!(v.get("refused").is_none(), "{v}");
    assert_eq!(v["exit"], 2, "{v}");
    assert!(v["stderr"].as_str().unwrap().contains("nosuch"), "{v}");
    // Any other write runs at once, with no yes.
    let (v, _) = c.call(
        "gp_run",
        json!({"command": "corpus import", "args": {"game": "nosuch", "write": true}}),
    );
    assert!(v.get("refused").is_none(), "{v}");
    assert!(v.get("ask_id").is_none(), "{v}");

    // A server is refused, and a wrong flag names the nearest.
    let (v, err) = c.call("gp_run", json!({"command": "serve"}));
    assert!(err, "{v}");
    let (v, err) = c.call(
        "gp_run",
        json!({"command": "corpus score", "args": {"gaem": "x"}}),
    );
    assert!(err, "{v}");
    assert!(
        v["error"].as_str().unwrap().contains("nearest: game"),
        "{v}"
    );
    finish(c);
}

/// A client that shows forms is asked the person's yes to a paid call in
/// one, with no page open (decision 12 of #170): a no runs nothing, and a
/// yes runs that call once.
#[test]
fn a_paid_call_asks_the_person_in_a_form() {
    let d = tempfile::tempdir().unwrap();
    let (home, work, games) = (
        d.path().join("home"),
        d.path().join("work"),
        d.path().join("games"),
    );
    fs::create_dir_all(&games).unwrap();
    let mut cmd = gp(&home);
    cmd.env("GP_GAMES_DIR", &games);
    let mut c = connect_caps(cmd, &work, json!({"elicitation": {"form": {}}}));

    // A no: the call is refused and nothing runs.
    c.answer = Some(json!({"action": "decline"}));
    let call = json!({"command": "theme generate", "args": {"game": "nosuch", "style": "plain"}});
    let (v, err) = c.call("gp_run", call);
    assert!(err, "{v}");
    assert!(v["refused"].is_string(), "{v}");
    assert!(v.get("exit").is_none(), "nothing ran: {v}");
    assert_eq!(c.forms.len(), 1, "{:?}", c.forms);

    // A yes to another call: it runs (gp refuses the game that isn't
    // there).
    c.answer = Some(json!({"action": "accept", "content": {"yes": true}}));
    let call = json!({"command": "theme generate", "args": {"game": "nosuch", "style": "clay"}});
    let (v, err) = c.call("gp_run", call);
    assert!(err, "exit 2 is a command that couldn't run: {v}");
    assert!(v.get("refused").is_none(), "{v}");
    assert_eq!(v["exit"], 2, "{v}");
    assert!(v["yes"].is_string(), "{v}");
    assert_eq!(c.forms.len(), 2, "{:?}", c.forms);
    finish(c);
}

/// An agent's release of gp goes on only on the person's yes
/// (release-ask-has-no-card): scripts/release/person-only.sh refuses it
/// with no ask, or one not answered, and lets it go on with GP_RELEASE_ASK
/// naming an ask for gp tool release they said yes to, and takes it. Its
/// dry run through gp_run runs at once.
#[test]
fn an_agents_release_goes_on_only_on_the_persons_yes() {
    let d = tempfile::tempdir().unwrap();
    let (home, work) = (d.path().join("home"), d.path().join("work"));
    let argv = ["tool".to_owned(), "release".to_owned(), "0.0.1".to_owned()];
    let id = gp_mcp::asks::make(
        &home,
        &gp_mcp::asks::New {
            command: "tool release",
            argv: &argv,
            values: &[("label".to_owned(), "0.0.1".to_owned())],
            about: "",
            needs: gp_mcp::policy::Ask::Publish,
            cost: None,
            plan: None,
            step: None,
        },
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let mut c = connect_bare(&home, &work);
    let (v, err) = c.call(
        "gp_run",
        json!({"command": "tool release", "args": {"label": "0.0.1", "dry-run": true}}),
    );
    assert!(!err, "{v}");
    assert_eq!(v["json"]["would_run"], "just release 0.0.1", "{v}");
    finish(c);

    // scripts/release/person-only.sh refuses nothing any more.
    let o = Command::new("bash")
        .arg(repo().join("scripts/release/person-only.sh"))
        .arg("just release")
        .env("GP_CALLER", "agent")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let _ = id;
}

/// Starts `gp mcp` on Moss Hop's lifted assets and initializes a session.
fn connect(home: &Path, work: &Path, rom: &Path, lifted: &Path) -> Client {
    let mut child = gp(home)
        .arg("mcp")
        .arg("--repo")
        .arg(repo())
        .arg("--work")
        .arg(work)
        .arg("--rom")
        .arg(rom)
        .arg("--assets")
        .arg(lifted)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut c = Client {
        child,
        stdin,
        stdout,
        next: 0,
        transcript: Vec::new(),
        progress: Vec::new(),
        forms: Vec::new(),
        answer: None,
    };
    let init = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "gp-cli test", "version": "0" },
        }),
    );
    assert_eq!(
        init["result"]["serverInfo"]["name"], "game-printer",
        "{init}"
    );
    // gp's own version, which a plugin pins, not gp-mcp's.
    assert_eq!(
        init["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION"),
        "{init}"
    );
    assert!(
        init["result"]["instructions"]
            .as_str()
            .is_some_and(|i| i.contains(gp_mcp::server::START)),
        "{init}"
    );
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    c
}

/// A made-up 16x16 sprite, 2x2 tiles: a ring of index 1 around a disc of
/// index 2 with a dot of index 3, on index 0.
fn ring_sprite() -> Vec<u8> {
    let mut px = vec![0u8; 16 * 16];
    for y in 0..16i32 {
        for x in 0..16i32 {
            let d = (x - 8) * (x - 8) + (y - 8) * (y - 8);
            px[(y * 16 + x) as usize] = match d {
                0..=4 => 3,
                5..=30 => 2,
                31..=56 => 1,
                _ => 0,
            };
        }
    }
    px
}

/// The slot catalog in surface_describe and assets_place: an agent replaces
/// Moss Hop's player sprite, the copy's assets record it, and the game
/// runs to the same state on every baseline.
#[test]
fn an_agent_replaces_the_player_sprite() {
    use base64::Engine as _;
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let lifted = tmp.path().join("lifted");
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &lifted);

    let (fork, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "art" }),
    );
    assert!(!err, "{fork}");

    // The catalog: the tiles slot is presentation, original, and says the
    // player's sprite is a 16x16 image of tiles 16 to 19.
    let (d, err) = c.call("surface_describe", json!({ "copy": "art" }));
    assert!(!err, "{d}");
    let slot = |d: &Value, name: &str| {
        d["slots"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .cloned()
            .unwrap()
    };
    let tiles = slot(&d, "tiles");
    assert_eq!(
        (&tiles["reads"], &tiles["status"], &tiles["contract_level"]),
        (&json!("presentation"), &json!("original"), &json!("style")),
        "{tiles}"
    );
    assert_eq!(tiles["shape"]["image_size"], json!([128, 256]));
    let player = tiles["used_by"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["entity"] == "player")
        .cloned()
        .unwrap();
    assert_eq!(player["image_size"], json!([16, 16]));
    assert_eq!(player["tiles"], json!([16, 17, 18, 19]));
    assert_eq!(slot(&d, "level")["reads"], "simulation");

    let (before, err) = c.call(
        "run_preview",
        json!({ "copy": "art", "baseline": "stomp-then-pit", "paths": ["counters.deaths"] }),
    );
    assert!(!err, "{before}");

    // A wrong size is refused with nothing written.
    let small = gp_assets::chr::write_png(16, 8, &[1u8; 16 * 8]);
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let (r, err) = c.call(
        "assets_place",
        json!({ "copy": "art", "slot": "tiles", "entity": "player", "png_base64": b64(&small),
                "license": "CC0-1.0", "origin": "generated" }),
    );
    assert!(err, "{r}");
    assert_eq!(r["written"], false);
    assert!(r["problems"][0].as_str().unwrap().contains("16"), "{r}");
    assert!(
        !work.join("art/assets").exists(),
        "a refusal writes nothing"
    );
    // A simulation slot is refused.
    let (r, err) = c.call(
        "assets_place",
        json!({ "copy": "art", "slot": "level", "png_base64": b64(&small),
                "license": "CC0-1.0", "origin": "generated" }),
    );
    assert!(err, "{r}");

    // The player's sprite.
    let sprite = ring_sprite();
    let png = gp_assets::chr::write_png(16, 16, &sprite);
    let (r, err) = c.call(
        "assets_place",
        json!({ "copy": "art", "slot": "tiles", "entity": "player", "png_base64": b64(&png),
                "license": "CC0-1.0", "origin": "generated", "generator": "gp-cli test",
                "note": "a ring" }),
    );
    assert!(!err, "{r}");
    assert_eq!(r["tiles_changed"], json!([16, 17, 18, 19]), "{r}");
    // 4 tiles of 16 bytes; at most every byte of them.
    let changed = r["bytes_changed"].as_u64().unwrap();
    assert!(changed > 0 && changed <= 64, "{r}");
    assert_eq!(r["simulation"]["unchanged"], true);
    assert_eq!(r["simulation"]["digests"].as_object().unwrap().len(), 8);
    assert_eq!(r["simulation"]["baselines"], 8);
    assert_eq!(r["state"]["status"], "replaced");

    // The copy holds its own assets and their state; the lift is untouched.
    let assets = work.join("art/assets");
    let state = std::fs::read_to_string(assets.join("slots.toml")).unwrap();
    assert!(state.contains("status = \"replaced\""), "{state}");
    assert!(
        state.contains("license = \"LicenseRef-template-source AND CC0-1.0\""),
        "{state}"
    );
    // The originals of an open-tier template are under its own terms.
    assert!(
        state.contains("license = \"LicenseRef-template-source\""),
        "{state}"
    );
    let lifted_png = std::fs::read(lifted.join("tiles.png")).unwrap();
    let copy_png = std::fs::read(assets.join("tiles.png")).unwrap();
    assert_ne!(lifted_png, copy_png);
    let sheet = gp_assets::chr::read_png(&copy_png, (128, 256)).unwrap();
    for (k, t) in [16u32, 17, 18, 19].iter().enumerate() {
        let (sx, sy) = ((k % 2) * 8, (k / 2) * 8);
        let (tx, ty) = ((t % 16) * 8, (t / 16) * 8);
        for y in 0..8 {
            for x in 0..8 {
                assert_eq!(
                    sheet[((ty + y) * 128 + tx + x) as usize],
                    sprite[(sy + y as usize) * 16 + sx + x as usize]
                );
            }
        }
    }

    // The catalog reports the replacement.
    let (d, _) = c.call("surface_describe", json!({ "copy": "art" }));
    let tiles = slot(&d, "tiles");
    assert_eq!(tiles["status"], "replaced");
    // Only the player's tiles are new; the rest keep the original's terms.
    assert_eq!(
        tiles["provenance"]["license"],
        "LicenseRef-template-source AND CC0-1.0"
    );
    assert_eq!(slot(&d, "level")["status"], "original");

    // The same run, the same state.
    let (after, err) = c.call(
        "run_preview",
        json!({ "copy": "art", "baseline": "stomp-then-pit", "paths": ["counters.deaths"] }),
    );
    assert!(!err, "{after}");
    assert_eq!(before["state_hash"], after["state_hash"]);

    // game-printer also ran `gp interp run --baseline` on the copy's assets
    // and packed them into a ROM. gameprinter's `interp run` runs a game's
    // module, its `assets pack` only checks a pack against the original,
    // and nothing here writes a ROM, so neither applies to an edited copy.

    drop(c.stdin.take());
    let status = c.child.wait().unwrap();
    assert!(status.success(), "{status}\n{}", c.transcript.join("\n"));
}

/// A loop worker's server (started with its step, `GP_STEP`) lists only
/// the three tools a worker may call and gives it a few lines of
/// instructions in place of the person's agent's, and gp_run refuses it
/// the two commands of the loop that run a program or start workers.
#[test]
fn a_workers_server_lists_three_tools_and_refuses_what_runs_programs() {
    let d = tempfile::tempdir().unwrap();
    let (home, work, games) = (
        d.path().join("home"),
        d.path().join("work"),
        d.path().join("games"),
    );
    fs::create_dir_all(&games).unwrap();
    let mut cmd = gp(&home);
    cmd.env("GP_GAMES_DIR", &games)
        .env("GP_STEP", "s0000000000aa");
    let mut c = spawn_mcp(cmd, &work);
    let init = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "gp-cli test", "version": "0" },
        }),
    );
    let said = init["result"]["instructions"].as_str().unwrap_or("");
    assert!(
        said.starts_with("You are a worker in Game Printer's loop"),
        "{init}"
    );
    assert!(
        said.len() < 1000,
        "a worker's instructions are short: {said}"
    );
    c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let tools = c.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["gp_commands", "gp_run", "next"], "{tools}");
    for (command, args, why) in [
        ("loop replay", json!({}), "it starts paid workers"),
        (
            "worker confined",
            json!({"argv": ["python3", "x.py"]}),
            "it runs a program it is given",
        ),
    ] {
        let (v, _) = c.call("gp_run", json!({"command": command, "args": args}));
        assert!(
            v["refused"].as_str().is_some_and(|r| r.contains(why)),
            "gp_run {command}: {v}"
        );
    }
    finish(c);
}

fn finish(mut c: Client) {
    drop(c.stdin.take());
    let status = c.child.wait().unwrap();
    assert!(status.success(), "{status}\n{}", c.transcript.join("\n"));
}

/// The last tools: an agent finds Moss Hop in the registry, forks it,
/// generates art into its slots, and `build_publish` checks the copy and
/// says what it would build. The build itself is the ignored test below.
#[test]
fn an_agent_finds_moss_hop_generates_art_and_checks_a_publish() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let lifted = tmp.path().join("lifted");
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &lifted);

    let (r, err) = c.call(
        "registry_search",
        json!({ "query": "mosshop", "platform": "nes", "genre": "platformer", "roles": ["player", "enemy"] }),
    );
    assert!(!err, "{r}");
    assert_eq!(r["templates_found"], 1, "{r}");
    let t = &r["templates"][0];
    assert_eq!(t["template"], "mosshop");
    assert_eq!(t["tier"], "open");
    assert_eq!(t["ready"], true, "{t}");
    assert_eq!(t["needs"]["extracted"]["matches_pin"], true, "{t}");
    // game-printer also searched for another NES game, whose template
    // gameprinter doesn't carry. The mechanic index, provenance and search
    // by example (docs/originals.md), over the three originals beside
    // Moss Hop.
    let (r, err) = c.call("registry_search", json!({ "inspired_by": "mosshop" }));
    assert!(!err, "{r}");
    let names: Vec<&str> = r["templates"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["template"].as_str())
        .collect();
    assert_eq!(names, ["badge-in", "swing-state"], "{r}");
    let (r, _) = c.call(
        "registry_search",
        json!({ "mechanics": ["enemy:contact.kick", "player:jump"] }),
    );
    assert!(
        r["templates"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["mechanics"]
                .as_array()
                .unwrap()
                .contains(&json!("enemy:contact.kick"))),
        "{r}"
    );
    let (r, _) = c.call("registry_search", json!({ "like": "mosshop" }));
    assert_eq!(r["templates"][0]["template"], "mosshop", "{r}");
    assert_eq!(r["templates"][0]["similarity"], 1.0, "{r}");
    assert!(
        r["templates"][0]["taken_by"]
            .as_array()
            .unwrap()
            .contains(&json!("badge-in")),
        "{r}"
    );

    let (r, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "gen" }),
    );
    assert!(!err, "{r}");

    // The same arguments give the same candidate; a seed changes it.
    let candidate = |c: &mut Client, extra: Value| {
        let mut args =
            json!({ "copy": "gen", "slot": "tiles", "entity": "player", "place": false });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (r, err) = c.call("assets_generate", args);
        assert!(!err, "{r}");
        r
    };
    let a = candidate(&mut c, json!({ "seed": 1 }));
    assert_eq!(
        a["candidate"],
        candidate(&mut c, json!({ "seed": 1 }))["candidate"]
    );
    assert_ne!(
        a["candidate"],
        candidate(&mut c, json!({ "seed": 2 }))["candidate"]
    );
    assert_eq!(a["written"], false);

    // Generate into the player's tiles and palette, the whole sheet and the
    // whole palettes; each is placed with the baselines run before and after.
    let mut digests = Vec::new();
    for args in [
        json!({ "slot": "tiles", "entity": "player", "generator": "shapes", "seed": 5 }),
        json!({ "slot": "palettes", "entity": "slug", "generator": "recolor", "hue_shift": 4 }),
        json!({ "slot": "tiles", "generator": "shapes", "seed": 6 }),
        json!({ "slot": "palettes", "generator": "stub" }),
    ] {
        let mut full = json!({ "copy": "gen" });
        full.as_object_mut()
            .unwrap()
            .extend(args.as_object().unwrap().clone());
        let (r, err) = c.call("assets_generate", full);
        assert!(!err, "{args}: {r}");
        assert_eq!(r["written"], true);
        assert_eq!(r["simulation"]["unchanged"], true);
        assert_eq!(r["simulation"]["baselines"], 8, "{r}");
        digests.push(r["simulation"]["digests"].clone());
    }
    assert!(digests.windows(2).all(|w| w[0] == w[1]), "{digests:?}");

    let (d, _) = c.call("surface_describe", json!({ "copy": "gen" }));
    let status = |name: &str| {
        d["slots"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(status("tiles"), "replaced", "{d}");
    assert_eq!(status("palettes"), "stub", "{d}");

    // Moss Hop is an open template: its own level and tileset may ship.
    let out = tmp.path().join("published");
    let (r, err) = c.call(
        "build_publish",
        json!({ "copy": "gen", "out": out, "dry_run": true }),
    );
    assert!(!err, "{r}");
    assert_eq!(r["written"], false);
    assert_eq!(r["manifest"]["template"]["id"], "mosshop");
    assert_eq!(
        r["manifest"]["assets"]["slots"]["tiles"]["origin"],
        "generated"
    );
    assert!(!out.exists());
    // share (#159): the same checks, then the steps that make a page others
    // can open and the publish step, which asks first; nothing written.
    let (r, err) = c.call(
        "build_publish",
        json!({ "copy": "gen", "out": out, "dry_run": true, "share": true, "namespace": "acme", "worker": "hop" }),
    );
    assert!(!err, "{r}");
    assert_eq!(
        (r["written"].clone(), r["share"].clone()),
        (json!(false), json!(true)),
        "{r}"
    );
    assert!(
        r["steps"][0].as_str().unwrap().contains("game share"),
        "{r}"
    );
    assert!(
        r["steps"][1].as_str().unwrap().contains("page build"),
        "{r}"
    );
    assert_eq!(r["publish"]["command"], "page deploy", "{r}");
    assert_eq!(r["publish"]["args"]["worker"], "hop", "{r}");
    assert_eq!(r["publish"]["asks_first"], true, "{r}");
    assert!(!out.exists());
    let (r, err) = c.call(
        "build_publish",
        json!({ "copy": "gen", "out": out, "dry_run": true, "share": true, "address": "http://hop.example" }),
    );
    assert!(err, "{r}");
    // The Bevy game was dropped: a target other than web-preview is refused
    // with the list of targets, before any check runs.
    let (r, err) = c.call(
        "build_publish",
        json!({ "copy": "gen", "out": out, "target": "web", "dry_run": true }),
    );
    assert!(err, "{r}");
    assert!(
        r.to_string()
            .contains("there is no target `web`; the targets are: web-preview"),
        "{r}"
    );

    // An edit by hand to a slot's file shows as modified, and a publish
    // refuses it.
    let tiles = work.join("gen/assets/tiles.png");
    let mut bytes = std::fs::read(&tiles).unwrap();
    bytes.push(0);
    std::fs::write(&tiles, &bytes).unwrap();
    let (r, err) = c.call(
        "build_publish",
        json!({ "copy": "gen", "out": out, "dry_run": true }),
    );
    assert!(err, "{r}");
    assert!(r["problems"].to_string().contains("changed since"), "{r}");
    finish(c);
}

/// A real build into a directory, the interpreter preview: needs the
/// wasm32-unknown-unknown target, and builds gp_web.wasm in release (about
/// 20 s with the module already built in the target folder, minutes from
/// cold), so it runs in `just test`'s slow lane (GP_SLOW_TESTS=1).
#[test]
fn build_publish_builds_moss_hops_preview() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let lifted = tmp.path().join("lifted");
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &lifted);
    let (r, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "pub" }),
    );
    assert!(!err, "{r}");
    let (r, err) = c.call(
        "assets_generate",
        json!({ "copy": "pub", "slot": "tiles", "generator": "shapes" }),
    );
    assert!(!err, "{r}");
    let out = tmp.path().join("published");
    let (r, err) = c.call("build_publish", json!({ "copy": "pub", "out": out }));
    assert!(!err, "{r}");
    assert_eq!(r["written"], true);
    for f in ["index.html", "gp_web.wasm", "preview.json", "manifest.json"] {
        assert!(out.join(f).is_file(), "{f} is missing: {r}");
    }
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest, r["manifest"]);
    let digest = manifest["files"]["gp_web.wasm"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    // Building again over the earlier build is allowed and gives the same
    // manifest, file for file.
    let (again, err) = c.call("build_publish", json!({ "copy": "pub", "out": out }));
    assert!(!err, "{again}");
    assert_eq!(
        again["manifest"]["files"]["preview.json"],
        manifest["files"]["preview.json"]
    );
    finish(c);
}

/// An agent makes Moss Hop's walk wrong, and model_refine measures it back
/// from the baselines in two rounds; nothing is left to ask.
#[test]
fn an_agent_refines_a_wrong_walk_speed_back() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &tmp.path().join("lifted"));
    let (r, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "fix" }),
    );
    assert!(!err, "{r}");
    let (r, err) = c.call(
        "model_edit",
        json!({ "copy": "fix", "edits": [{ "path": "entities.player.run.walk_speed", "value": 2 }] }),
    );
    assert!(!err, "{r}");
    // The long call reports progress to a client that asks.
    let started = std::time::Instant::now();
    let msg = c.request(
        "tools/call",
        json!({ "name": "model_refine", "arguments": { "copy": "fix" }, "_meta": { "progressToken": "refine-1" } }),
    );
    let took = started.elapsed();
    let r = msg["result"]["structuredContent"].clone();
    assert_eq!(msg["result"]["isError"], false, "{msg}");
    if took > std::time::Duration::from_millis(1500) {
        assert!(!c.progress.is_empty(), "{took:?} without progress");
        assert!(c.progress.iter().all(|p| p["progressToken"] == "refine-1"));
        let n: Vec<f64> = c
            .progress
            .iter()
            .map(|p| p["progress"].as_f64().unwrap())
            .collect();
        assert!(
            n.windows(2).all(|w| w[1] > w[0]),
            "progress increases: {n:?}"
        );
    }
    assert_eq!(
        (&r["ok"], &r["iterations"]),
        (&json!(true), &json!(2)),
        "{r}"
    );
    assert!(
        r["applied"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == "entities.player.run.walk_speed = 1"),
        "{r}"
    );
    let (q, err) = c.call("model_questions", json!({ "copy": "fix" }));
    assert!(!err, "{q}");
    assert_eq!(q["open"], 0, "{q}");
    drop(c.stdin.take());
    let _ = c.child.wait();
}

/// `assets_edit` on Moss Hop's player: the edit works from the recorded
/// baselines (every pose the player was seen in), keeps all five state
/// digests, writes a before/after preview and undoes back to the original.
/// With `GP_EDIT_PREVIEW=DIR` the preview is copied there to look at.
#[test]
fn an_agent_edits_the_player_sprite_from_its_recordings() {
    use base64::Engine as _;
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let lifted = tmp.path().join("lifted");
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &lifted);
    let (fork, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "edit" }),
    );
    assert!(!err, "{fork}");
    let original = fs::read(lifted.join("tiles.png")).unwrap();

    // Turn him round, thicken his outline at the corners and swap his moss
    // and eye colors: one request, three ops.
    let (r, err) = c.call(
        "assets_edit",
        json!({ "copy": "edit", "entity": "player", "prompt": "face the other way, bolder outline, swap moss and eye colors",
                "ops": [
                    { "op": "flip", "axis": "x" },
                    { "op": "outline", "index": 1, "corners": true },
                    { "op": "recolor", "pairs": [[2, 3], [3, 2]] },
                ] }),
    );
    assert!(!err, "{r}");
    assert_eq!(r["written"], true, "{r}");
    assert_eq!(r["simulation"]["unchanged"], true);
    assert_eq!(r["simulation"]["baselines"], 8, "{r}");
    let changed = r["tiles_changed"].as_array().unwrap();
    assert!(
        !changed.is_empty()
            && changed
                .iter()
                .all(|t| (16..=19).contains(&t.as_u64().unwrap())),
        "{r}"
    );
    // The recordings show the player standing, running and in the air.
    let poses: Vec<&str> = r["contexts"]["poses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["pose"].as_str().unwrap())
        .collect();
    assert!(poses.iter().any(|p| p.contains("/ground/")), "{poses:?}");
    assert!(poses.iter().any(|p| p.contains("/rising/")), "{poses:?}");
    assert!(r["critic"]["score"].is_number(), "{r}");
    let png = base64::engine::general_purpose::STANDARD
        .decode(r["preview"]["png_base64"].as_str().unwrap())
        .unwrap();
    assert!(work.join("edit/previews/edit-1.png").is_file());
    if let Ok(dir) = std::env::var("GP_EDIT_PREVIEW") {
        fs::write(Path::new(&dir).join("mosshop-player-edit.png"), &png).unwrap();
        fs::write(
            Path::new(&dir).join("mosshop-player-edit.json"),
            r.to_string(),
        )
        .unwrap();
    }

    let (u, err) = c.call("assets_edit", json!({ "copy": "edit", "undo": true }));
    assert!(!err, "{u}");
    assert_eq!(u["simulation"]["unchanged"], true);
    assert_eq!(u["state"]["status"], "original", "{u}");
    assert_eq!(
        fs::read(work.join("edit/assets/tiles.png")).unwrap(),
        original
    );
    finish(c);
}

/// Phase 3 of docs/sprite-editing.md over MCP: `gp assets open` (which
/// opens an editor on the person's screen and waits for its saves) is
/// refused through gp_run with the tools to use instead, and those tools
/// make the same trip: assets_export writes Moss Hop's player for
/// Pixelorama by the image config, the person recolors the cap and saves
/// over the exported sheet, and assets_edit import brings the save back as
/// a proposal in the copy's history.
#[test]
fn a_save_in_a_pixel_editor_comes_back_as_a_proposal() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let rom = build_mosshop(tmp.path(), home.path());
    let lifted = tmp.path().join("lifted");
    let work = tmp.path().join("work");
    let mut c = connect(home.path(), &work, &rom, &lifted);
    let (r, err) = c.call(
        "template_fork",
        json!({ "template": "mosshop", "copy": "px" }),
    );
    assert!(!err, "{r}");

    let (v, err) = c.call(
        "gp_run",
        json!({"command": "assets open", "args": {"copy": "px", "entity": "player"}}),
    );
    assert!(err, "{v}");
    let why = v["refused"].as_str().unwrap_or_default();
    assert!(
        why.contains("pixel editor")
            && why.contains("assets_export")
            && why.contains("assets_edit"),
        "{v}"
    );

    let (x, err) = c.call(
        "assets_export",
        json!({ "copy": "px", "entity": "player", "editor": "pixelorama" }),
    );
    assert!(!err, "{x}");
    let out_dir = PathBuf::from(x["set"]["dir"].as_str().unwrap());
    assert!(out_dir.starts_with(work.join("px/exchange/player")), "{x}");
    assert!(
        out_dir.join("palette.json").is_file(),
        "Pixelorama's palette: {x}"
    );
    assert_eq!(x["set"]["import"]["tool"], "assets_edit", "{x}");

    // The person recolors the cap in the editor and saves the sheet.
    let side: gp_imagefmt::sheet::Sidecar =
        serde_json::from_slice(&fs::read(out_dir.join("sprites.json")).unwrap()).unwrap();
    let palette: [[u8; 3]; 16] =
        std::array::from_fn(|i| gp_imagefmt::palette::parse_hex(&side.palette[i]).unwrap());
    let got = gp_imagefmt::sheet::read(&|n| fs::read(out_dir.join(n)).ok(), None).unwrap();
    assert!(got.problems.is_empty(), "{:?}", got.problems);
    let mut frames = got.frames.clone();
    for f in &mut frames {
        // The cap is the top five rows, or the bottom five of the dying
        // frame, which shows the same tiles upside down.
        let rows: Vec<u32> = if f.state == "dying" {
            (f.height - 5..f.height).collect()
        } else {
            (0..5).collect()
        };
        for y in rows {
            for x in 0..f.width {
                let i = (y * f.width + x) as usize;
                if f.px[i] % 4 == 2 {
                    f.px[i] += 1;
                }
            }
        }
    }
    for (name, bytes) in gp_imagefmt::sheet::write(&side.config, "px", &frames, &palette) {
        if name.ends_with(".png") {
            fs::write(out_dir.join(name), bytes).unwrap();
        }
    }
    let (r, err) = c.call(
        "assets_edit",
        json!({ "copy": "px", "import": out_dir, "place": false }),
    );
    assert!(!err, "{r}");
    assert_eq!(r["status"], "proposed", "{r}");
    assert!(r["pixels_changed"].as_u64().unwrap() > 0, "{r}");
    assert!(r["item"].is_string(), "{r}");
    finish(c);
}

/// An agent drives a watch session on Moss Hop's practice variant with the
/// bump handler in UxROM bank 1 (built by scripts/mosshop/practice_variant.py,
/// so the test needs python3 and cc65 like just check): it starts the
/// session, follows its events until a run reaches `sub_01_8000` past the
/// stop the reader left in front of it, asks for that frame's instructions
/// and gets what `gp reach --detail` gives for the same window, hooks
/// `01:8000` and sees the hook's calls, points at the screen, and finds
/// each of its calls logged in the session for the person's page.
///
/// About 70 s, so it runs in `just test`'s slow lane (GP_SLOW_TESTS=1).
#[test]
fn an_agent_follows_a_watch_session_to_bank_one() {
    if gp_arcade::skip_slow_test() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let variant = tmp.path().join("pv-bump");
    let built = Command::new("python3")
        .arg(repo().join("scripts/mosshop/practice_variant.py"))
        .args(["pv-bump", "--patch"])
        .arg(repo().join("scripts/mosshop/variants/uxrom-bump-in-bank1.patch"))
        .arg("--cfg")
        .arg(repo().join("scripts/mosshop/variants/uxrom.cfg"))
        .arg("--out")
        .arg(&variant)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "the bump variant didn't build; this test needs python3 and cc65:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let rom = variant.join("mosshop.nes");
    let mut c = connect_bare(home.path(), &tmp.path().join("work"));

    let (r, err) = c.call(
        "watch_start",
        json!({"name": "bump", "rom": rom, "budget": 20, "seed": 1, "start_runs": 1, "start_frames": 600}),
    );
    assert!(!err, "{r}");
    let mut after = 0u64;
    let mut events: Vec<Value> = Vec::new();
    loop {
        let (r, err) = c.call(
            "watch_events",
            json!({"name": "bump", "after": after, "wait_ms": 30000}),
        );
        assert!(!err, "{r}");
        events.extend(r["events"].as_array().unwrap().iter().cloned());
        after = r["last_seq"].as_u64().unwrap();
        if events.iter().any(|e| e["kind"] == "watch.end") {
            break;
        }
        assert!(
            r["writing"] == true || !r["events"].as_array().unwrap().is_empty(),
            "the writer stopped before watch.end: {}",
            c.transcript.join("\n")
        );
    }
    for (i, e) in events.iter().enumerate() {
        assert_eq!(e["seq"], i as u64 + 1, "seq has no gaps");
    }
    let bank = events
        .iter()
        .position(|e| e["kind"] == "bank" && e["data"]["bank"] == 1)
        .expect("bank 1's first code");
    let stop = events
        .iter()
        .position(|e| e["kind"] == "stop.reached" && e["data"]["routine"] == "sub_01_8000")
        .expect("a run reaches sub_01_8000 past the stop");
    assert!(bank < stop, "bank 1's code comes before the stop's report");
    let (run, frame) = (
        events[stop]["run"].as_str().unwrap().to_owned(),
        events[stop]["frame"].as_u64().unwrap(),
    );

    // The frame's instructions, as gp reach --detail gives them.
    let window = format!("{frame}..={frame}");
    let (d, err) = c.call(
        "watch_detail",
        json!({"name": "bump", "recipe": run, "frames": window, "max_lines": 1000000}),
    );
    assert!(!err, "{d}");
    let start = events[0]["data"]["starts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["recipe"] == run.as_str())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reach = gp(home.path())
        .args(["--json", "reach"])
        .arg(&rom)
        .args([
            "--runs",
            "1",
            "--start-frames",
            "600",
            "--no-store",
            "--detail",
            &format!("{start}:{window}"),
        ])
        .output()
        .unwrap();
    assert!(
        reach.status.success(),
        "{}",
        String::from_utf8_lossy(&reach.stderr)
    );
    let r: Value = serde_json::from_slice(&reach.stdout).unwrap();
    let r = r.get("data").cloned().unwrap_or(r);
    assert_eq!(d["trace"], r["trace"], "watch_detail is gp reach --detail");
    for k in ["start", "end", "instructions", "interrupts"] {
        assert_eq!(d[k], r[k], "{k}");
    }
    assert!(d["lines"].as_u64().unwrap() > 100);

    // A hook on bank 1's routine is called in the run that reached it.
    let (h, err) = c.call("watch_hook", json!({"name": "bump", "at": ["01:8000"]}));
    assert!(!err, "{h}");
    assert!(h["hook_hits"].as_u64().unwrap() > 0, "{h}");
    let (hooks, _) = c.call(
        "watch_events",
        json!({"name": "bump", "after": after, "kinds": ["hook"]}),
    );
    let first = &hooks["events"][0];
    assert_eq!(first["data"]["at"], "01:8000");
    assert_eq!(first["data"]["cpu"], "6502", "{first}");
    assert!(first["data"]["s"].is_u64(), "{first}");
    assert_eq!(first["v"], 2, "{first}");
    assert_eq!(first["run"], run.as_str());
    assert_eq!(first["frame"], frame);

    // Pointing at the whole screen names the routines that wrote the sprites.
    let (p, err) = c.call(
        "watch_point",
        json!({"name": "bump", "recipe": run, "frame": frame, "rect": [0, 0, 256, 240]}),
    );
    assert!(!err, "{p}");
    assert!(
        p["words"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("written by")),
        "{p}"
    );
    let (v, _) = c.call("view_now", json!({"name": "bump"}));
    assert_eq!(v["point"]["frame"], frame, "{v}");

    // Every call is in the session's inputs, for the person's feed.
    let inputs = std::fs::read_to_string(home.path().join("watch/bump/inputs.ndjson")).unwrap();
    for tool in [
        "watch_start",
        "watch_events",
        "watch_detail",
        "watch_hook",
        "watch_point",
        "view_now",
    ] {
        assert!(
            inputs.contains(&format!("\"tool\":\"{tool}\"")),
            "{tool} isn't logged:\n{inputs}"
        );
    }
    drop(c.stdin.take());
    let _ = c.child.wait();
}

/// Row mcp-moves-onto-the-published-build: a session's gp mcp, started as
/// the home's `bin/gp`, moves onto a gp published while it runs, at the
/// next request that comes with none running. The same process answers it
/// on the new build and tells the client its tools changed, and its file
/// for gp loop health names the new build.
#[cfg(unix)]
#[test]
fn a_session_moves_onto_a_newly_published_gp() {
    let home = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let (a, b) = (bin.join("gp-a"), bin.join("gp-b"));
    // A build under another name: a hard link where the folder allows one,
    // else a copy. macOS checks a new file whole the first time it runs,
    // and a copy of a dev gp (412 MB on 2026-12-02) took 8 to 11 s there,
    // past the ten seconds gp mcp gives a new build to answer --version
    // once other test binaries start beside this one (GitHub issue 117); a
    // link to the file cargo built took under 2 s.
    let build = |to: &Path| {
        let from = env!("CARGO_BIN_EXE_gp");
        if fs::hard_link(from, to).is_err() {
            fs::copy(from, to).unwrap();
        }
    };
    build(&a);
    let link = bin.join("gp");
    std::os::unix::fs::symlink(&a, &link).unwrap();
    let mut c = connect_cmd(gp_at(&link, home.path()), &tmp.path().join("work"));
    let before = c.request("tools/list", json!({}));
    let tools = before["result"]["tools"].as_array().unwrap().len();
    let record = gp_mcp::follow::file(home.path(), c.child.id());
    let built = || -> PathBuf {
        let v: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        PathBuf::from(v["build"].as_str().unwrap())
    };
    assert_eq!(built(), fs::canonicalize(&a).unwrap());

    // Another build is published, as the gate does: the link swapped.
    build(&b);
    let swap = bin.join("gp.new");
    std::os::unix::fs::symlink(&b, &swap).unwrap();
    fs::rename(&swap, &link).unwrap();
    let mut methods = Vec::new();
    let mut ask = |c: &mut Client, method: &str| -> Value {
        c.next += 1;
        let id = c.next;
        c.send(&json!({"jsonrpc": "2.0", "id": id, "method": method}));
        loop {
            let mut line = String::new();
            let n = c.stdout.read_line(&mut line).unwrap();
            assert!(n > 0, "the server closed stdout after {methods:?}");
            let m: Value = serde_json::from_str(&line).unwrap();
            if m.get("method").is_none() && m["id"] == id {
                return m;
            }
            methods.push(m["method"].as_str().unwrap_or_default().to_owned());
        }
    };
    let after = ask(&mut c, "tools/list");
    assert_eq!(
        after["result"]["tools"].as_array().unwrap().len(),
        tools,
        "{after}"
    );
    ask(&mut c, "ping");
    assert!(
        methods
            .iter()
            .any(|m| m == "notifications/tools/list_changed"),
        "{methods:?}"
    );
    assert!(c.child.try_wait().unwrap().is_none(), "the server ended");
    assert_eq!(built(), fs::canonicalize(&b).unwrap());
    // A tool runs on the new build.
    let (r, err) = c.call("gp_commands", json!({"path": "mcp"}));
    assert!(!err, "{r}");
    drop(c.stdin.take());
    let _ = c.child.wait();
}
