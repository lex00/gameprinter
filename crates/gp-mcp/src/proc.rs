//! Processes the same way on macOS, Linux and Windows: whether one is
//! running, starting one in a group of its own, and stopping that group
//! with what it started. std has no killpg and these crates no libc, so on
//! unix it goes through kill(1); on Windows through tasklist and taskkill,
//! which are part of Windows.

use std::process::{Command, Stdio};
use std::time::Duration;

/// Whether process `pid` is running. Pid 0 is none: a record without a pid
/// reads as 0, and `kill -0 0` asks this process group, which always runs.
pub fn alive(pid: u64) -> bool {
    // A pid past i32's range is no process: kill reads it as a negative
    // number, and -1 asks every process, which answers yes on Linux.
    if pid == 0 || pid > i32::MAX as u64 {
        return false;
    }
    if pid == u64::from(std::process::id()) {
        return true;
    }
    #[cfg(unix)]
    {
        Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        // One CSV line per match, "gp.exe","1234",...; none prints "INFO: ...".
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

/// When process `pid` started, in ms since the epoch (to the second); None
/// when it isn't running or that can't be told here.
pub fn started_ms(pid: u64) -> Option<u64> {
    #[cfg(unix)]
    {
        let o = Command::new("ps")
            .args(["-o", "lstart=", "-p", &pid.to_string()])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let lstart = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        if lstart.is_empty() {
            return None;
        }
        // BSD date (macOS), then GNU date (Linux).
        [
            vec!["-j", "-f", "%a %b %d %T %Y", lstart.as_str(), "+%s"],
            vec!["-d", lstart.as_str(), "+%s"],
        ]
        .iter()
        .find_map(|args| {
            let o = Command::new("date")
                .args(args)
                .stderr(Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())?;
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .parse::<u64>()
                .ok()
        })
        .map(|s| s * 1000)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        None
    }
}

/// Whether process `pid` is the one that wrote a record at `at_ms`: it is
/// running and had started by then. The system gives a pid out again once
/// its process ends, so a newer process on the same pid didn't write it.
/// Where the start can't be told, running is enough.
pub fn alive_since(pid: u64, at_ms: u64) -> bool {
    alive(pid) && started_ms(pid).is_none_or(|s| s <= at_ms + 1000)
}

/// Starts `cmd` in a process group of its own, so [`stop_group`] can stop
/// it and every process it starts. On Windows a new process group keeps
/// the console's Ctrl+C from reaching it, as on unix.
pub fn own_group(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
    #[cfg(windows)]
    {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        std::os::windows::process::CommandExt::creation_flags(cmd, CREATE_NEW_PROCESS_GROUP);
    }
    cmd
}

/// Starts `cmd`, trying again for up to a second while the system says its
/// program is busy (ETXTBSY). On Linux a program just written can't run
/// while any process holds it open for writing, and a process another
/// thread forks between its write and its exec does, until that child execs
/// (trouble-github-s-check-of-gameprinter-fails-on-f0bfff).
pub fn spawn_when_free(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    let mut tries = 0;
    loop {
        match cmd.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

/// Asks the group `pid` leads (started with [`own_group`]) to stop, then
/// after `grace` stops what is left of it. On Windows the whole tree under
/// `pid` is ended at once (taskkill /T /F): Windows has no polite signal a
/// console program without a window reliably takes.
pub fn stop_group(pid: u32, grace: Duration) {
    #[cfg(unix)]
    for (i, signal) in ["-TERM", "-KILL"].iter().enumerate() {
        if i == 1 {
            std::thread::sleep(grace);
        }
        let _ = Command::new("kill")
            .args([signal, "--"])
            .arg(format!("-{pid}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = grace;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (pid, grace);
}

/// Whether `path` is a file this system would run: an execute bit on unix,
/// on Windows a file at all (Windows runs by extension, not by mode).
pub fn is_executable(path: &std::path::Path) -> bool {
    let Ok(m) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        m.is_file() && m.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        m.is_file()
    }
}

/// Marks `path` executable where that is a file's mode (unix, 0755); a
/// no-op on Windows.
pub fn make_executable(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_alive_and_a_finished_one_is_not() {
        assert!(alive(u64::from(std::process::id())));
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!alive(u64::from(pid)));
        // A record with no pid (trouble-gp-serve-its-runner-last-looked-s-ago-4349a3).
        assert!(!alive(0));
        assert!(!alive_since(0, 0));
    }

    #[cfg(unix)]
    #[test]
    fn a_pid_given_again_isnt_the_process_that_wrote_before_it_started() {
        let me = u64::from(std::process::id());
        let now = crate::asks::now_ms();
        let started = started_ms(me).unwrap();
        assert!(started <= now + 1000);
        assert!(alive_since(me, now));
        // A record written before this process started isn't its.
        assert!(!alive_since(me, started.saturating_sub(60_000)));
        let mut child = Command::new("true").spawn().unwrap();
        let pid = u64::from(child.id());
        child.wait().unwrap();
        assert!(!alive_since(pid, now));
        assert_eq!(started_ms(pid), None);
    }

    #[cfg(unix)]
    #[test]
    fn stop_group_ends_the_group_and_its_children() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 30 & sleep 30"]);
        let mut child = own_group(&mut cmd).spawn().unwrap();
        stop_group(child.id(), Duration::from_millis(100));
        let st = child.wait().unwrap();
        assert!(!st.success());
    }

    /// A program still open for writing (Linux refuses to run it, ETXTBSY)
    /// starts once the writer lets go
    /// (trouble-github-s-check-of-gameprinter-fails-on-f0bfff).
    #[cfg(unix)]
    #[test]
    fn a_program_held_open_for_writing_starts_once_it_is_let_go() {
        use std::io::Write as _;
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("tool");
        let mut w = std::fs::File::create(&f).unwrap();
        w.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
        w.flush().unwrap();
        make_executable(&f).unwrap();
        let held = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(w);
        });
        let mut child = spawn_when_free(&mut Command::new(&f)).unwrap();
        assert!(child.wait().unwrap().success());
        held.join().unwrap();
    }

    #[test]
    fn executables() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("tool");
        std::fs::write(&f, "#!/bin/sh\n").unwrap();
        assert_eq!(is_executable(&f), cfg!(not(unix)));
        make_executable(&f).unwrap();
        assert!(is_executable(&f));
        assert!(!is_executable(&dir.path().join("none")));
    }
}
