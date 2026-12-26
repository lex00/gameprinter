//! gp serve's record (`work/serve/serve.json`, gp_mcp::asks::served) is
//! taken away once its process has stopped, however it stopped (Ctrl+C,
//! a kill, a crash): left, it named a pid and a port no server had (GitHub
//! issue 293). A reader holds a record whose pid is gone as no server too.
//!
//! A process that has stopped can't take its own record, and gp's code
//! sets no signal handlers (no unsafe code), so a small watcher does: a
//! shell in a process group of its own (Ctrl+C to the server's group
//! leaves it), holding none of the server's output, that waits for the
//! pid to go and then removes the record if it is still that process's. A
//! move onto a newly published gp is an exec on the same pid: the watcher
//! goes on waiting, the new image writes its record again, and starts no
//! second watcher ([`WATCHED_ENV`]).
//!
//! The record is that process's when it names the pid and was written
//! since the process started (its `started_ms` no earlier than the
//! process's start, which an exec keeps). The watcher checks that on the
//! record it has moved aside, not on the record in place: a newer server's
//! record written meanwhile is never the one removed, and one it moved
//! aside that is not its own goes back unless a newer one is there.

use std::path::Path;
use std::process::{Command, Stdio};

/// Set on the process a gp serve becomes by exec, to its pid: the watcher
/// that pid has goes on, and the new image starts none.
pub(crate) const WATCHED_ENV: &str = "GP_SERVE_WATCHED";

/// The watcher's script: `$1` the pid, `$2` the record, `$3` when the
/// process started (ms; 0 when unknown).
#[cfg(unix)]
const WATCH: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 1; done
[ -f "$2" ] || exit 0
aside="$2.gone.$$"
mv -f "$2" "$aside" 2>/dev/null || exit 0
at=$(sed -n 's/.*"started_ms":\([0-9]*\).*/\1/p' "$aside")
if grep -q "\"pid\":$1[,}]" "$aside" && [ "${at:-0}" -ge "$3" ]; then
  rm -f "$aside"
else
  ln "$aside" "$2" 2>/dev/null; rm -f "$aside"
fi"#;

/// Whether this process needs a watcher of its own: none when it became
/// this build by an exec of a gp serve that had one (`watched`, the value
/// of [`WATCHED_ENV`], names this pid).
pub(crate) fn needs_watcher(pid: u32, watched: Option<&str>) -> bool {
    watched != Some(pid.to_string().as_str())
}

/// Once process `pid` has stopped, `file` is removed if it is still that
/// process's record (the module's doc). A process that became this build
/// by exec has its watcher already.
pub(crate) fn remove_when_gone(pid: u32, file: &Path) {
    if !needs_watcher(pid, std::env::var(WATCHED_ENV).ok().as_deref()) {
        return;
    }
    watch(pid, file);
}

fn watch(pid: u32, file: &Path) {
    #[cfg(unix)]
    {
        // A second early, as served() reads it.
        let started =
            gp_mcp::proc::started_ms(u64::from(pid)).map_or(0, |s| s.saturating_sub(1000));
        let mut c = Command::new("sh");
        c.args(["-c", WATCH, "gp-serve-record"])
            .arg(pid.to_string())
            .arg(file)
            .arg(started.to_string())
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

    /// Whether the record is there once the watcher has had `secs` to
    /// act. Not a poll: the watcher moves a record aside to read it and
    /// puts back one that is not its own, so it is briefly absent.
    fn left_after(f: &Path, secs: u64) -> bool {
        std::thread::sleep(std::time::Duration::from_secs(secs));
        f.exists()
    }

    fn now_ms() -> u64 {
        gp_mcp::asks::now_ms()
    }

    /// GitHub issue 293: once the server's process stops its record goes;
    /// a record naming another process is left, and so is one naming its
    /// pid written before it started.
    #[test]
    fn the_record_goes_once_the_server_has_stopped() {
        let d = tempfile::tempdir().unwrap();
        let mut server = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = server.id();
        let f = d.path().join("serve.json");
        std::fs::write(
            &f,
            format!(
                r#"{{"pid":{pid},"port":7801,"started_ms":{}}}"#,
                now_ms() + 5000
            ),
        )
        .unwrap();
        watch(pid, &f);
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
        watch(pid, &f);
        server.kill().unwrap();
        server.wait().unwrap();
        assert!(left_after(&f, 3));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), other);

        // A record of its pid from before it started (a pid used again).
        let mut server = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = server.id();
        let old = format!(r#"{{"pid":{pid},"port":7801,"started_ms":1000}}"#);
        std::fs::write(&f, &old).unwrap();
        watch(pid, &f);
        server.kill().unwrap();
        server.wait().unwrap();
        assert!(left_after(&f, 3));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), old);
        let left: Vec<_> = std::fs::read_dir(d.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "nothing left aside");
    }

    /// GitHub issue 293: a gp serve that became this build by exec starts
    /// no second watcher; one started any other way does.
    #[test]
    fn an_exec_starts_no_second_watcher() {
        assert!(!needs_watcher(42, Some("42")));
        assert!(needs_watcher(42, None));
        assert!(needs_watcher(42, Some("41")));
    }
}
