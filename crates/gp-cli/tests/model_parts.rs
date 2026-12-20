//! A model in parts (GitHub issue 302): model.toml and part files
//! model/NAME.toml, read as one TOML document. Two copies of Moss Hop
//! (templates/mosshop, our own game), one split by `gp model split`, pass
//! `gp model check` and `gp model fmt --check`, take the same edit by
//! model path through `gp mcp`'s model_edit, and play a baseline's frames
//! to the same state hashes. The edit's evidence lands in the evidence
//! part, a refused edit writes nothing in any file, and `gp model join`
//! gives the one file back. Needs cc65, like just check.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gp(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_gp"));
    cmd.env("GP_HOME", home)
        .env("GP_ROM_DIR", home.join("roms"))
        .env_remove("GP_STORE")
        .env_remove("GP_GAMES_DIR")
        .env_remove("GP_LOG")
        .env_remove("GP_RUN_GROUP")
        .env_remove("GP_STEP")
        .env_remove("GP_WORKER")
        .current_dir(repo());
    cmd
}

fn run(home: &Path, args: &[&str]) -> String {
    let o = gp(home).args(args).output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(
        o.status.success(),
        "gp {}:\n{out}{}",
        args.join(" "),
        String::from_utf8_lossy(&o.stderr)
    );
    out
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// Every file of a model folder's model and its text, by name.
fn model_files(dir: &Path) -> Vec<(String, String)> {
    gp_model::parts::Files::read(dir).unwrap().files
}

/// A minimal MCP client: newline-delimited JSON-RPC on the child's stdio.
struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn start(home: &Path, work: &Path) -> Self {
        let mut child = gp(home)
            .arg("mcp")
            .arg("--repo")
            .arg(repo())
            .arg("--work")
            .arg(work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Self {
            child,
            stdin,
            stdout,
            next: 0,
        };
        c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": { "name": "gp-cli test", "version": "0" },
            }),
        );
        c.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        c
    }

    fn send(&mut self, msg: &Value) {
        writeln!(self.stdin, "{msg}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "gp mcp closed"
            );
            let msg: Value = serde_json::from_str(&line).unwrap();
            if msg["method"] == "elicitation/create" {
                self.send(
                    &json!({ "jsonrpc": "2.0", "id": msg["id"], "result": {"action": "cancel"} }),
                );
                continue;
            }
            if msg.get("method").is_none() && msg["id"] == id {
                return msg;
            }
        }
    }

    /// A tool's structured reply and whether it is an error.
    fn call(&mut self, name: &str, args: Value) -> (Value, bool) {
        let msg = self.request("tools/call", json!({ "name": name, "arguments": args }));
        let r = &msg["result"];
        assert!(r.is_object(), "{name}: {msg}");
        (r["structuredContent"].clone(), r["isError"] == true)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_split_copy_checks_edits_and_plays_as_the_one_file_copy() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    let work = t.path().join("work");
    std::fs::create_dir_all(&home).unwrap();
    let built = t.path().join("built");
    let out = Command::new(repo().join("scripts/mosshop/build.sh"))
        .arg(&built)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "Moss Hop didn't build; this test needs cc65 (ca65 and ld65), like just check:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lifted = t.path().join("lifted");
    run(
        &home,
        &[
            "assets",
            "lift",
            built.join("mosshop.nes").to_str().unwrap(),
            "-o",
            lifted.to_str().unwrap(),
            "--map",
            "assets/mosshop.toml",
        ],
    );

    let (one, split) = (work.join("one"), work.join("split"));
    copy_dir(&repo().join("templates/mosshop"), &one);
    copy_dir(&repo().join("templates/mosshop"), &split);
    let whole = std::fs::read_to_string(one.join("model.toml")).unwrap();
    run(&home, &["model", "split", split.to_str().unwrap()]);
    let names: Vec<String> = model_files(&split).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["model.toml", "model/evidence.toml"]);
    assert_eq!(
        gp_model::parts::read(&split).unwrap(),
        gp_model::parts::read(&one).unwrap()
    );

    let root = repo();
    let root = root.to_str().unwrap();
    for dir in [&one, &split] {
        let d = dir.to_str().unwrap();
        run(&home, &["model", "check", d, "--root", root]);
        run(&home, &["model", "fmt", "--check", d]);
    }

    // The same edit by model path in both, with its evidence.
    let mut c = Client::start(&home, &work);
    let edit = |copy: &str| {
        json!({
            "copy": copy,
            "edits": [{ "path": "entities.player.jump.gravity", "value": "0.1875" }],
            "evidence": { "source": "inferred", "confidence": 0, "note": "a made-up change" },
        })
    };
    for copy in ["one", "split"] {
        let (r, err) = c.call("model_edit", edit(copy));
        assert!(!err, "{copy}: {r}");
        assert_eq!(r["written"], true, "{r}");
    }
    let files = model_files(&split);
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files[0].1.contains("gravity = \"0.1875\""));
    assert!(!files[0].1.contains("[evidence"));
    assert!(
        files[1]
            .1
            .contains("[evidence.\"entities.player.jump.gravity\"]"),
        "{}",
        files[1].1
    );
    // The version the edit replies with is the one surface_describe gives.
    let (d, err) = c.call("surface_describe", json!({ "copy": "split" }));
    assert!(!err, "{d}");
    let (r, err) = c.call(
        "model_edit",
        json!({
            "copy": "split",
            "base": d["versions"]["model.toml"],
            "edits": [{ "path": "entities.player.jump.gravity", "value": "0.1875" }],
        }),
    );
    assert!(!err, "{r}");
    // A refused edit writes nothing in any file: a spawn of a body that
    // isn't there, with evidence for the evidence part.
    let (r, err) = c.call(
        "model_edit",
        json!({
            "copy": "split",
            "edits": [{ "path": "levels.main.spawn[0].entity", "value": "nobody" }],
            "evidence": { "source": "inferred", "confidence": 0 },
        }),
    );
    assert!(err && r["written"] == false, "{r}");
    assert_eq!(model_files(&split), files);
    drop(c);
    for dir in [&one, &split] {
        let d = dir.to_str().unwrap();
        run(&home, &["model", "check", d, "--root", root]);
        run(&home, &["model", "fmt", "--check", d]);
    }

    // A play of a baseline's frames: the same state hashes.
    let baseline = repo().join("baselines/mosshop/jump-height.toml");
    let mut hashes = Vec::new();
    for dir in [&one, &split] {
        let h = dir.with_extension("hashes");
        run(
            &home,
            &[
                "interp",
                "run",
                dir.to_str().unwrap(),
                "--baseline",
                baseline.to_str().unwrap(),
                "--assets",
                lifted.to_str().unwrap(),
                "--hashes",
                h.to_str().unwrap(),
            ],
        );
        hashes.push(std::fs::read_to_string(&h).unwrap());
    }
    assert!(hashes[0].lines().count() > 10, "{}", hashes[0]);
    assert_eq!(hashes[0], hashes[1]);

    // Join gives one file, the one-file copy's text.
    run(&home, &["model", "join", split.to_str().unwrap()]);
    assert!(!split.join("model").exists());
    assert_eq!(
        std::fs::read_to_string(split.join("model.toml")).unwrap(),
        std::fs::read_to_string(one.join("model.toml")).unwrap()
    );
    assert_ne!(
        std::fs::read_to_string(one.join("model.toml")).unwrap(),
        whole
    );
}
