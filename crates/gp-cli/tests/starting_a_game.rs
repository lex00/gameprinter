//! Starting a game in a fresh home, with a ROM and with none (GitHub issue
//! 400): the commands a person is given work as they are given, from any
//! folder, with no games folder, no git repo and no ROM folder.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

/// A fresh home, and a folder to run gp from that is in no git repo and
/// holds no `games`.
struct Fresh {
    dir: tempfile::TempDir,
}

impl Fresh {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        Self { dir }
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn cwd(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    fn gp(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_gp"));
        c.current_dir(self.cwd())
            .env("GP_HOME", self.home())
            .env_remove("GP_GAMES_DIR")
            .env_remove("GP_ROM_DIR")
            .env_remove("GP_STORE")
            .env_remove("GP_NO_HINTS")
            .stdin(Stdio::null());
        c
    }

    /// gp with `args`, which must exit 0.
    fn ok(&self, args: &[&str]) -> Output {
        let o = self.gp().args(args).output().unwrap();
        assert!(o.status.success(), "gp {args:?}: {}", said(&o));
        o
    }
}

/// gp's MCP server, started as an agent's app starts it in the folder.
struct Server {
    child: std::process::Child,
    out: std::io::Lines<BufReader<std::process::ChildStdout>>,
    id: u64,
}

impl Server {
    fn new(f: &Fresh) -> Self {
        let mut child = f
            .gp()
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut s = Self { child, out, id: 0 };
        s.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "1"}}),
        );
        s
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let m = json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params});
        writeln!(self.child.stdin.as_mut().unwrap(), "{m}").unwrap();
        loop {
            let l = self.out.next().expect("the server ended").unwrap();
            let v: Value = serde_json::from_str(&l).unwrap();
            if v["id"] == json!(self.id) {
                return v["result"].clone();
            }
        }
    }

    /// A tool's reply, as JSON.
    fn call(&mut self, tool: &str, args: Value) -> Value {
        let r = self.request("tools/call", json!({"name": tool, "arguments": args}));
        assert_ne!(r["isError"], json!(true), "{tool}: {r}");
        serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a command printed, both streams.
fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// A made-up NROM image: a header and filler, never a real game's bytes.
fn put_rom(at: &Path) {
    let mut rom = b"NES\x1a\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
    rom.extend((0..32768 + 8192).map(|i| (i * 7 % 251) as u8));
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, rom).unwrap();
}

/// `gp serve` as orient gives it starts with no games folder anywhere, on
/// one of gp's own.
#[test]
fn gp_serve_starts_with_no_games_folder() {
    let f = Fresh::new();
    let mut c = f
        .gp()
        .args(["serve", "--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(c.stdout.take().unwrap()).lines();
    let mut err = BufReader::new(c.stderr.take().unwrap()).lines();
    // Its address is its first line, on either stream.
    let (send, first) = std::sync::mpsc::channel();
    let send2 = send.clone();
    std::thread::spawn(move || {
        out.by_ref()
            .map_while(Result::ok)
            .for_each(|l| drop(send.send(l)))
    });
    std::thread::spawn(move || {
        err.by_ref()
            .map_while(Result::ok)
            .for_each(|l| drop(send2.send(l)))
    });
    let mut all = String::new();
    while !all.contains("http://127.0.0.1:") {
        match first.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(l) => all.push_str(&format!("{l}\n")),
            Err(_) => break,
        }
    }
    let _ = c.kill();
    let _ = c.wait();
    assert!(all.contains("http://127.0.0.1:"), "{all}");
    assert!(f.home().join("games").is_dir(), "{all}");
    // `gp agent` reads its runs there too (issue 403).
    let f = Fresh::new();
    let o = f
        .gp()
        .args(["agent", "tells", "--run", "x"])
        .output()
        .unwrap();
    assert!(said(&o).contains("no run x"), "{}", said(&o));
}

/// `gp game new` from a ROM, with no games folder named: gp's own takes the
/// game, and a command after it finds the game there by name.
#[test]
fn a_first_port_needs_no_games_folder() {
    let f = Fresh::new();
    put_rom(&f.home().join("roms/nes/test.nes"));
    f.ok(&[
        "game",
        "new",
        "test",
        "--rom",
        "nes/test.nes",
        "--genre",
        "platformer",
        "--no-draws",
    ]);
    assert!(f.home().join("games/test/roms.toml").is_file());
    let o = f.ok(&["progress", "--next", "--template", "test"]);
    assert!(said(&o).contains("is set up"), "{}", said(&o));
    // An empty folder called games, where the command is run, is the one.
    let f = Fresh::new();
    put_rom(&f.home().join("roms/nes/test.nes"));
    std::fs::create_dir_all(f.cwd().join("games")).unwrap();
    f.ok(&[
        "game",
        "new",
        "test",
        "--rom",
        "nes/test.nes",
        "--genre",
        "platformer",
        "--no-draws",
    ]);
    assert!(f.cwd().join("games/test/roms.toml").is_file());
}

/// A home whose only game has no ROM is told that game's steps: no hint,
/// step or problem of a port's.
#[test]
fn a_home_with_one_game_with_no_rom_hears_nothing_of_a_port() {
    let f = Fresh::new();
    let port = ["of 13", "clip", "your copy of the game"];
    let none = |o: &Output| {
        for w in port {
            assert!(!said(o).contains(w), "{w}: {}", said(o));
        }
    };
    none(&f.ok(&["game", "new", "my_hop", "--empty"]));
    none(&f.ok(&["validate", "my_hop"]));
    let next = f.ok(&["progress", "--next"]);
    none(&next);
    assert!(
        said(&next).contains("your new game my_hop"),
        "{}",
        said(&next)
    );
    let steps = f.ok(&["--json", "loop", "steps"]);
    assert!(said(&steps).contains("my_hop"), "{}", said(&steps));
    none(&steps);
    let health = f.gp().args(["loop", "health"]).output().unwrap();
    for w in ["PROBLEM  No gp serve", "PROBLEM  The runner is off"] {
        assert!(!said(&health).contains(w), "{}", said(&health));
    }
    assert!(said(&health).contains("NOTE     The runner is off"));
    // A game whose quest log has open rows needs both.
    put_rom(&f.home().join("roms/nes/test.nes"));
    f.ok(&[
        "game",
        "new",
        "test",
        "--rom",
        "nes/test.nes",
        "--genre",
        "platformer",
        "--no-draws",
    ]);
    let health = f.gp().args(["loop", "health"]).output().unwrap();
    for w in ["PROBLEM  No gp serve", "PROBLEM  The runner is off"] {
        assert!(said(&health).contains(w), "{}", said(&health));
    }
}

/// The MCP server's own replies say the same, and a template that is built
/// from its own files needs no ROM.
#[test]
fn a_template_with_no_rom_is_copied_and_built_with_none() {
    let f = Fresh::new();
    let mut s = Server::new(&f);
    let r = s.call("registry_search", json!({}));
    let needs = |id: &str| {
        let t = r["templates"].as_array().unwrap();
        let t = t.iter().find(|t| t["id"] == json!(id)).unwrap();
        t["needs"]["rom"]["needed"].clone()
    };
    assert_eq!(needs("badge-in"), json!(false));
    assert_eq!(needs("mosshop"), json!(true));
    s.call(
        "template_fork",
        json!({"template": "badge-in", "copy": "desk"}),
    );
    // A reply on nothing in particular gives the only game's step.
    let r = s.call("registry_search", json!({"query": "platformer"}));
    let step = r["next_step"]["says"].as_str().unwrap();
    assert!(step.contains("BUILD IT TO PLAY"), "{step}");
}

/// A new game's record starts when it is made, so its first edit is a
/// change that gp can put back.
#[test]
fn a_new_games_first_edit_can_be_dropped() {
    let f = Fresh::new();
    f.ok(&["game", "new", "my_hop", "--empty"]);
    Server::new(&f).call(
        "template_fork",
        json!({"template": "badge-in", "copy": "desk"}),
    );
    for name in ["my_hop", "desk"] {
        let dir = f.home().join("work/mcp").join(name);
        let model = std::fs::read_to_string(dir.join("model.toml")).unwrap();
        std::fs::write(dir.join("model.toml"), format!("{model}\n# faster\n")).unwrap();
        let dir = dir.to_str().unwrap();
        let o = f.ok(&["game", "changed", dir]);
        assert!(said(&o).contains("changed  model.toml"), "{}", said(&o));
        f.ok(&["game", "drop", dir]);
        let now = std::fs::read_to_string(Path::new(dir).join("model.toml")).unwrap();
        assert_eq!(now, model);
    }
}

/// Every command takes a game by its name from any folder, in a repo or
/// not: the ones `gp game new` names, and those a new game's docs do.
#[test]
fn a_game_is_named_from_any_folder() {
    let f = Fresh::new();
    put_rom(&f.home().join("roms/nes/test.nes"));
    f.ok(&[
        "game",
        "new",
        "test",
        "--rom",
        "nes/test.nes",
        "--genre",
        "platformer",
        "--no-draws",
    ]);
    f.ok(&["model", "check", "test"]);
    f.ok(&["template", "check", "test"]);
    f.ok(&["package", "scan", "test"]);
    f.ok(&["game", "new", "my_hop", "--empty"]);
    f.ok(&["model", "check", "my_hop"]);
    // Held to the image its own files build, with no ROM folder (issue 403).
    f.ok(&["template", "check", "my_hop"]);
    f.ok(&["interp", "reach", "my_hop", "--record"]);
    f.ok(&["interp", "baselines", "my_hop"]);
    f.ok(&["game", "changed", "my_hop"]);
    // One that isn't there is named in the error.
    let o = f.gp().args(["interp", "reach", "no_hop"]).output().unwrap();
    assert!(said(&o).contains("no_hop"), "{}", said(&o));
    // gp host finds its templates with no repo around it.
    for args in [
        &["host", "scenarios", "my_hop"][..],
        &[
            "host",
            "search",
            "my_hop",
            "--goal",
            "a=1",
            "--progress",
            "b",
        ],
    ] {
        let o = f.gp().args(args).output().unwrap();
        assert!(!said(&o).contains("--repo"), "{}", said(&o));
    }
}

/// The step for a copy whose pictures aren't there names the command that
/// makes them for that game.
#[test]
fn a_copy_with_no_pictures_is_told_how_its_own_are_made() {
    let f = Fresh::new();
    let mut s = Server::new(&f);
    s.call(
        "template_fork",
        json!({"template": "mosshop", "copy": "moss"}),
    );
    let o = f.ok(&["progress", "--next", "--copy", "moss"]);
    assert!(!said(&o).contains("template build"), "{}", said(&o));
    assert!(said(&o).contains("just mosshop"), "{}", said(&o));
}

/// A theme made in a shell knows its game, and a first build with no code
/// to compile isn't called slow.
#[test]
fn a_theme_made_in_a_shell_knows_its_game() {
    let f = Fresh::new();
    f.ok(&["game", "new", "my_hop", "--empty"]);
    let next = f.ok(&["progress", "--next"]);
    assert!(said(&next).contains("BUILD IT TO PLAY"), "{}", said(&next));
    assert!(!said(&next).contains("minutes"), "{}", said(&next));
    let theme = f.home().join("work/themes/dusk");
    f.ok(&[
        "theme",
        "look",
        "new",
        theme.to_str().unwrap(),
        // The copy's name, as every other command takes it (issue 403).
        "--game",
        "my_hop",
        "--name",
        "local/dusk",
        "--title",
        "Dusk",
    ]);
    let next = f.ok(&["progress", "--next", "--copy", "theme/dusk"]);
    assert!(
        said(&next).contains("Your theme Dusk is for My hop"),
        "{}",
        said(&next)
    );
    assert!(!said(&next).contains("of 13"), "{}", said(&next));
}
