//! gp serve's record (`work/serve/serve.json`, gp_mcp::asks::served) is
//! taken away once its process has stopped, however it stopped (Ctrl+C,
//! a kill, a crash): left, it named a pid and a port no server had (GitHub
//! issue 293). A reader holds a record whose pid is gone as no server too.
//!
//! A process that has stopped can't take its own record, and gp's code
//! sets no signal handlers (no unsafe code), so a small watcher does: a
//! shell in a process group of its own (Ctrl+C to the server's group
//! leaves it), holding none of the server's output, that waits for the
//! pid to go and then removes the record if it still names that pid. A
//! move onto a newly published gp is an exec on the same pid: the watcher
//! goes on waiting, and the new image writes its record again.

use std::path::Path;
use std::process::{Command, Stdio};

/// The watcher's script: `$1` the pid, `$2` the record.
#[cfg(unix)]
const WATCH: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 1; done
grep -q "\"pid\":$1[,}]" "$2" 2>/dev/null && rm -f "$2""#;

/// Once process `pid` has stopped, `file` is removed if it names it.
pub(crate) fn remove_when_gone(pid: u32, file: &Path) {
    #[cfg(unix)]
    {
        let mut c = Command::new("sh");
        c.args(["-c", WATCH, "gp-serve-record"])
            .arg(pid.to_string())
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        gp_mcp::proc::own_group(&mut c);
        // Reaped by a thread, so it is no zombie of the server's.
        if let Ok(mut child) = c.spawn() {
            std::thread::spawn(move || child.wait());
        }
    }
    #[cfg(not(unix))]
    let _ = (pid, file, Command::new, Stdio::null);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn gone_within(f: &Path, secs: u64) -> bool {
        for _ in 0..secs * 10 {
            if !f.exists() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    /// GitHub issue 293: once the server's process stops its record goes;
    /// a record naming another process is left.
    #[test]
    fn the_record_goes_once_the_server_has_stopped() {
        let d = tempfile::tempdir().unwrap();
        let mut server = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = server.id();
        let f = d.path().join("serve.json");
        std::fs::write(&f, format!(r#"{{"pid":{pid},"port":7801}}"#)).unwrap();
        remove_when_gone(pid, &f);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(f.exists(), "kept while the server runs");
        server.kill().unwrap();
        server.wait().unwrap();
        assert!(gone_within(&f, 5), "the record is gone");

        // A record a later server wrote over it is left.
        let mut server = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = server.id();
        let other = r#"{"pid":1,"port":7801}"#;
        std::fs::write(&f, other).unwrap();
        remove_when_gone(pid, &f);
        server.kill().unwrap();
        server.wait().unwrap();
        assert!(!gone_within(&f, 3));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), other);
    }
}
