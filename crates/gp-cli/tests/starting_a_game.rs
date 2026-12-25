//! Starting a game in a fresh home, with a ROM and with none (GitHub issue
//! 400): the commands a person is given work as they are given, from any
//! folder, with no games folder, no git repo and no ROM folder.

use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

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
