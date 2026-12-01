//! gp mcp moves onto a newly published gp between calls, as gp serve does
//! (crates/gp-cli/src/serve/reload.rs; row mcp-moves-onto-the-published-build).
//!
//! The server reads stdin itself ([`Stdio`], the transport it gives rmcp)
//! so it knows what it holds. When a line comes from the client, nothing
//! more of the client's is read and not yet taken, no request of the
//! client's is unanswered, nothing the server sent is still unwritten, the
//! session has answered a request (its initialize, or any one on a
//! protocol without it), and `$GP_HOME/bin/gp` is another file than when
//! this build began serving, the process becomes the published gp (exec,
//! with the arguments it was started with). The line and the client's
//! initialize params go with it in [`RESUME_ENV`]; the new build serves
//! with no handshake (rmcp's serve_directly), tells the client its tools
//! changed (notifications/tools/list_changed) and answers the line. The
//! rest of the client's input is still in the pipe, unread, and the new
//! build reads it. stdin and stdout stay the same pipes across the exec.
//!
//! A loop worker's server doesn't move: the runner started it on the gp
//! its step runs. `GP_MCP_NO_RELOAD=1` keeps any other on its build.
//!
//! Each person's server writes `work/loop/mcp/PID.json` (its pid, when it
//! started, the build it runs and since when, whether it follows), which
//! `gp loop health` reads ([`health`]): the process keeps its pid and start
//! time across the exec, so `ps` alone can't tell the build it runs.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use rmcp::RoleServer;
use rmcp::model::{ClientJsonRpcMessage, ServerJsonRpcMessage};
use rmcp::transport::Transport;
use serde_json::{Value, json};

/// Set on the published gp the server becomes: the session it takes up
/// ([`Handover`]).
pub const RESUME_ENV: &str = "GP_MCP_RESUME";
/// Set to keep a server on the build it started on.
pub const NO_RELOAD_ENV: &str = "GP_MCP_NO_RELOAD";
/// A line longer than this waits for a shorter one to move with: it goes
/// in the environment, which the system holds to about a megabyte.
pub const MAX_HANDED: usize = 256 * 1024;

/// What `bin/gp` resolves to and when that file was written: a change
/// means a new build was published.
pub fn published_id(link: &Path) -> Option<(PathBuf, SystemTime)> {
    let real = std::fs::canonicalize(link).ok()?;
    let when = std::fs::metadata(&real).ok()?.modified().ok()?;
    Some((real, when))
}

/// Whether `bin --version` exits 0 within ten seconds.
pub fn runs(bin: &Path) -> bool {
    let Ok(mut child) = std::process::Command::new(bin)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if started.elapsed() < std::time::Duration::from_secs(10) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// The session a server hands the build it becomes: its process (the
/// same pid after the exec), when it first started, the client's
/// initialize params (null on a protocol without one) and the line it
/// read last, which the new build answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Handover {
    pub pid: u32,
    pub started_ms: u64,
    pub peer: Value,
    pub line: String,
}

impl Handover {
    pub fn to_env(&self) -> String {
        json!({
            "pid": self.pid,
            "started_ms": self.started_ms,
            "peer": self.peer,
            "line": self.line,
        })
        .to_string()
    }

    /// The handover in `text` when it is this process's (`pid`): a gp
    /// started by the new build inherits the variable, with another pid.
    pub fn from_env(text: &str, pid: u32) -> Option<Self> {
        let v: Value = serde_json::from_str(text).ok()?;
        (v["pid"].as_u64() == Some(u64::from(pid))).then(|| Self {
            pid,
            started_ms: v["started_ms"].as_u64().unwrap_or(0),
            peer: v["peer"].clone(),
            line: v["line"].as_str().unwrap_or_default().to_owned(),
        })
    }

    /// The handover this process was started with, if it was.
    pub fn resumed() -> Option<Self> {
        let text = std::env::var(RESUME_ENV).ok()?;
        Self::from_env(&text, std::process::id())
    }
}

/// What is under way between the client and the server.
#[derive(Debug, Default)]
struct Flow {
    /// The client's requests not yet answered, by id as JSON.
    running: BTreeSet<String>,
    /// Messages read from the client and not yet taken by the server.
    queued: usize,
    /// Messages the server sent and not yet written out.
    unwritten: usize,
    /// Requests answered in this session.
    answered: usize,
    /// The client's initialize params, null before.
    peer: Value,
}

impl Flow {
    fn idle(&self) -> bool {
        self.running.is_empty() && self.queued == 0 && self.unwritten == 0 && self.answered > 0
    }
}

/// What moves the server onto the published gp, given the line it holds:
/// true once it moved (in a real process it doesn't return then), false to
/// answer the line here.
pub type Mover = Box<dyn FnMut(&Handover) -> bool + Send>;

/// The server's stdio, read and written on threads of its own: see the
/// module's words.
pub struct Stdio {
    flow: Arc<Mutex<Flow>>,
    rx: tokio::sync::mpsc::UnboundedReceiver<ClientJsonRpcMessage>,
    out: std::sync::mpsc::Sender<(Vec<u8>, Option<String>)>,
}

fn lock(f: &Mutex<Flow>) -> std::sync::MutexGuard<'_, Flow> {
    f.lock().unwrap_or_else(|e| e.into_inner())
}

impl Stdio {
    /// Reads `input` and writes `output`, beginning with the line a
    /// handover gave; with a `mover`, moves when it may.
    pub fn new(
        input: impl Read + Send + 'static,
        mut output: impl Write + Send + 'static,
        resumed: Option<&Handover>,
        started_ms: u64,
        mover: Option<Mover>,
    ) -> Self {
        let flow = Arc::new(Mutex::new(Flow::default()));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let first = resumed.map(|h| {
            let mut f = lock(&flow);
            f.peer = h.peer.clone();
            // The old build answered a request, or it wouldn't have moved.
            f.answered = 1;
            h.line.clone()
        });
        {
            let flow = flow.clone();
            std::thread::spawn(move || read(input, first, &flow, &tx, started_ms, mover));
        }
        let (out, written) = std::sync::mpsc::channel::<(Vec<u8>, Option<String>)>();
        {
            let flow = flow.clone();
            std::thread::spawn(move || {
                for (bytes, answers) in written {
                    let _ = output.write_all(&bytes).and_then(|()| output.flush());
                    let mut f = lock(&flow);
                    f.unwritten -= 1;
                    if let Some(id) = answers
                        && f.running.remove(&id)
                    {
                        f.answered += 1;
                    }
                }
            });
        }
        Self { flow, rx, out }
    }

    /// A message for the writer, counted as unwritten until it is out.
    fn queue(&self, item: &ServerJsonRpcMessage) -> std::io::Result<()> {
        let v = serde_json::to_value(item)?;
        // A response or an error answers the client's request.
        let answers = v
            .get("method")
            .is_none()
            .then(|| v.get("id").map(Value::to_string))
            .flatten();
        let mut bytes = serde_json::to_vec(&v)?;
        bytes.push(b'\n');
        lock(&self.flow).unwritten += 1;
        if self.out.send((bytes, answers)).is_err() {
            lock(&self.flow).unwritten -= 1;
            return Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "stdout is closed",
            ));
        }
        Ok(())
    }
}

/// Reads the client's lines until its input ends: each one to the server,
/// or with the session to the published gp when the mover moves.
fn read(
    input: impl Read,
    first: Option<String>,
    flow: &Mutex<Flow>,
    tx: &tokio::sync::mpsc::UnboundedSender<ClientJsonRpcMessage>,
    started_ms: u64,
    mut mover: Option<Mover>,
) {
    let mut input = BufReader::new(input);
    let mut handed = first;
    loop {
        let (line, handed_now) = match handed.take() {
            Some(l) => (l, true),
            None => {
                let mut l = String::new();
                match input.read_line(&mut l) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => (l, false),
                }
            }
        };
        let line = line.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            eprintln!("gp mcp: a line from the client isn't JSON: {line}");
            continue;
        };
        if !handed_now
            && input.buffer().is_empty()
            && line.len() <= MAX_HANDED
            && v["method"] != json!("initialize")
            && let Some(m) = mover.as_mut()
        {
            let h = {
                let f = lock(flow);
                f.idle().then(|| Handover {
                    pid: std::process::id(),
                    started_ms,
                    peer: f.peer.clone(),
                    line: line.to_owned(),
                })
            };
            if let Some(h) = h
                && m(&h)
            {
                return;
            }
        }
        let msg = match serde_json::from_value::<ClientJsonRpcMessage>(v.clone()) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("gp mcp: a message from the client isn't one rmcp reads ({e}): {line}");
                continue;
            }
        };
        {
            let mut f = lock(flow);
            if v["method"] == json!("initialize") {
                f.peer = v["params"].clone();
            }
            if v.get("method").is_some()
                && let Some(id) = v.get("id")
            {
                f.running.insert(id.to_string());
            }
            f.queued += 1;
        }
        if tx.send(msg).is_err() {
            return;
        }
    }
}

impl Transport<RoleServer> for Stdio {
    type Error = std::io::Error;

    fn send(
        &mut self,
        item: ServerJsonRpcMessage,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        std::future::ready(self.queue(&item))
    }

    fn receive(&mut self) -> impl Future<Output = Option<ClientJsonRpcMessage>> + Send {
        let flow = self.flow.clone();
        let rx = &mut self.rx;
        async move {
            let m = rx.recv().await;
            if m.is_some() {
                lock(&flow).queued -= 1;
            }
            m
        }
    }

    fn close(&mut self) -> impl Future<Output = Result<(), Self::Error>> + Send {
        std::future::ready(Ok(()))
    }
}

/// The server's stdin, read so that nothing of the client's is held
/// where a new build couldn't read it: a file of its own on the same pipe
/// (std's stdin keeps a buffer of its own). None where there's none.
pub fn stdin() -> Option<std::fs::File> {
    if cfg!(unix) {
        std::fs::File::open("/dev/stdin").ok()
    } else {
        None
    }
}

/// This server's own file, which `gp loop health` reads.
pub fn file(home: &Path, pid: u32) -> PathBuf {
    crate::steps::loop_dir(home)
        .join("mcp")
        .join(format!("{pid}.json"))
}

/// Writes this server's own file: when it first started, the build it
/// runs (since `build_ms`), whether it follows the published gp, and why
/// it stays when a move failed. Files of servers no longer running go.
pub fn record(home: &Path, started_ms: u64, build_ms: u64, follows: bool, stays: Option<&str>) {
    let pid = std::process::id();
    let f = file(home, pid);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let other = e
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .and_then(|n| n.parse::<u64>().ok());
            if other.is_some_and(|p| !crate::proc::alive(p)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // The file it runs: started as `bin/gp`, the link, it is the build the
    // link named then, not whatever it names later.
    let build = std::env::current_exe()
        .ok()
        .map(|e| std::fs::canonicalize(&e).unwrap_or(e));
    let v = json!({
        "pid": pid,
        "started_ms": started_ms,
        "build": build,
        "build_ms": build_ms,
        "follows": follows,
        "stays": stays,
    });
    let tmp = f.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_vec_pretty(&v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

/// The mover of a person's server in `home`: it moves when `bin/gp` is
/// another file than when this build began serving, and the new one runs.
#[cfg(unix)]
pub fn mover(home: PathBuf, started_ms: u64, build_ms: u64) -> Mover {
    let link = home.join("bin").join("gp");
    let mut seen = published_id(&link);
    Box::new(move |h: &Handover| {
        use std::os::unix::process::CommandExt as _;
        let now = published_id(&link);
        let Some((bin, _)) = now.clone().filter(|_| now != seen) else {
            return false;
        };
        // Tried once per publish: a build that fails stays failed.
        seen = now;
        if !runs(&bin) {
            let why = format!("{} doesn't run `--version`", bin.display());
            eprintln!("gp mcp: {why}; staying on this build");
            record(&home, started_ms, build_ms, true, Some(&why));
            return false;
        }
        eprintln!("gp mcp: moving onto {}", bin.display());
        let e = std::process::Command::new(&bin)
            .args(std::env::args_os().skip(1))
            .env(RESUME_ENV, h.to_env())
            .exec();
        let why = format!("couldn't move onto {}: {e}", bin.display());
        eprintln!("gp mcp: {why}");
        record(&home, started_ms, build_ms, true, Some(&why));
        false
    })
}

/// Windows can't replace a running process with another: the server
/// stays on its build.
#[cfg(not(unix))]
pub fn mover(home: PathBuf, started_ms: u64, build_ms: u64) -> Mover {
    let _ = (home, started_ms, build_ms);
    Box::new(|_: &Handover| false)
}

/// `gp loop health`'s lines for the person's gp mcp servers in `home` at
/// `now_ms`: Ok for an OK line, Err for a problem. One on an older gp than
/// the published one is a problem when it won't move onto it.
pub fn health(home: &Path, now_ms: u64) -> Vec<Result<String, String>> {
    let published = published_id(&home.join("bin").join("gp"));
    let published_ms = published
        .as_ref()
        .and_then(|(_, t)| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    let dir = crate::steps::loop_dir(home).join("mcp");
    let mut found: Vec<Value> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    found.sort_by_key(|v: &Value| v["pid"].as_u64());
    let mut out = Vec::new();
    for v in found {
        let pid = v["pid"].as_u64().unwrap_or(0);
        let started_ms = v["started_ms"].as_u64().unwrap_or(0);
        if !crate::proc::alive_since(pid, started_ms) {
            continue;
        }
        let started = crate::clients::ago(started_ms, now_ms);
        let build = v["build"].as_str().map(PathBuf::from);
        let build_ms = v["build_ms"].as_u64().unwrap_or(started_ms);
        let on_published = build
            .as_ref()
            .and_then(|b| std::fs::canonicalize(b).ok())
            .zip(published.as_ref())
            .is_some_and(|(b, (p, _))| &b == p);
        if on_published {
            out.push(Ok(format!(
                "gp mcp {pid} (started {started}): on the published build"
            )));
        } else if published_ms <= build_ms + 1000 {
            let b = build.map_or_else(|| "a gp".to_owned(), |b| b.display().to_string());
            out.push(Ok(format!(
                "gp mcp {pid} (started {started}): runs {b}, not the published gp"
            )));
        } else if v["follows"] == json!(true) && v["stays"].is_null() {
            out.push(Ok(format!(
                "gp mcp {pid} (started {started}) is on an older gp than the published one; it moves onto it at its next tool call"
            )));
        } else {
            let why = v["stays"].as_str().map_or_else(
                || format!("it doesn't follow ({NO_RELOAD_ENV})"),
                str::to_owned,
            );
            out.push(Err(format!(
                "gp mcp {pid} (started {started}) runs an older gp than the one published and stays on it: {why}. Restart the agent's MCP server (in Claude Code, /mcp) to put it on the published build."
            )));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// A pipe the test writes the client's lines into, a chunk per read.
    struct Pipe(std::sync::mpsc::Receiver<Vec<u8>>, Vec<u8>);

    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.1.is_empty() {
                match self.0.recv() {
                    Ok(b) => self.1 = b,
                    Err(_) => return Ok(0),
                }
            }
            let n = buf.len().min(self.1.len());
            buf[..n].copy_from_slice(&self.1[..n]);
            self.1.drain(..n);
            Ok(n)
        }
    }

    /// What the server wrote.
    #[derive(Clone, Default)]
    struct Out(Arc<Mutex<Vec<u8>>>);

    impl Write for Out {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn call(id: u64) -> String {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "next", "arguments": {}}})
            .to_string()
            + "\n"
    }

    fn answer(id: u64) -> ServerJsonRpcMessage {
        serde_json::from_value(json!({"jsonrpc": "2.0", "id": id, "result": {"content": []}}))
            .unwrap()
    }

    /// The row's measure: a call that comes while none runs, once another
    /// gp is published, goes to it with the session; one that comes while
    /// a call runs, or before the session answered anything, stays here.
    #[test]
    fn a_call_between_calls_goes_to_the_newly_published_build() {
        let (feed, pipe) = std::sync::mpsc::channel();
        let out = Out::default();
        let published = Arc::new(AtomicBool::new(false));
        let asked = Arc::new(AtomicUsize::new(0));
        let moved: Arc<Mutex<Option<Handover>>> = Arc::default();
        let mover: Mover = {
            let (published, asked, moved) = (published.clone(), asked.clone(), moved.clone());
            Box::new(move |h: &Handover| {
                asked.fetch_add(1, Ordering::SeqCst);
                if published.load(Ordering::SeqCst) {
                    *moved.lock().unwrap() = Some(h.clone());
                    return true;
                }
                false
            })
        };
        let mut t = Stdio::new(Pipe(pipe, Vec::new()), out.clone(), None, 7, Some(mover));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let wait_answered = |t: &Stdio, n: usize| {
            let start = std::time::Instant::now();
            while lock(&t.flow).answered < n {
                assert!(start.elapsed().as_secs() < 5, "{:?}", lock(&t.flow));
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "rooftop-agent", "version": "1"}}});
        // The initialize isn't handed on, whatever is published.
        published.store(true, Ordering::SeqCst);
        feed.send(format!("{init}\n").into_bytes()).unwrap();
        assert!(rt.block_on(t.receive()).is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        published.store(false, Ordering::SeqCst);
        rt.block_on(t.send(answer(1))).unwrap();
        wait_answered(&t, 1);
        // Nothing new published: the call is answered here.
        feed.send(call(2).into_bytes()).unwrap();
        assert!(rt.block_on(t.receive()).is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // A call while 2 runs isn't handed on, even once one is published.
        published.store(true, Ordering::SeqCst);
        feed.send(call(3).into_bytes()).unwrap();
        assert!(rt.block_on(t.receive()).is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // Two lines read at once: the first isn't handed on, as the second
        // is held here.
        rt.block_on(t.send(answer(2))).unwrap();
        rt.block_on(t.send(answer(3))).unwrap();
        wait_answered(&t, 3);
        feed.send((call(4) + &call(5)).into_bytes()).unwrap();
        assert!(rt.block_on(t.receive()).is_some());
        assert!(rt.block_on(t.receive()).is_some());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert!(moved.lock().unwrap().is_none());
        rt.block_on(t.send(answer(4))).unwrap();
        rt.block_on(t.send(answer(5))).unwrap();
        wait_answered(&t, 5);
        // Nothing runs: the next call goes to the new build, with the
        // client's initialize params, and isn't answered here.
        feed.send(call(6).into_bytes()).unwrap();
        let start = std::time::Instant::now();
        while moved.lock().unwrap().is_none() {
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let h = moved.lock().unwrap().clone().unwrap();
        assert_eq!(h.line, call(6).trim_end());
        assert_eq!(h.peer, init["params"]);
        assert_eq!(h.started_ms, 7);
        assert_eq!(h.pid, std::process::id());
        assert!(rt.block_on(t.receive()).is_none());
        let written = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        assert_eq!(written.lines().count(), 5, "{written}");
    }

    /// The new build takes up the handover: the line it was given first,
    /// then the client's input, and it may move on again itself.
    #[test]
    fn the_new_build_answers_the_line_it_was_handed() {
        let h = Handover {
            pid: std::process::id(),
            started_ms: 7,
            peer: json!({"clientInfo": {"name": "hilltop-agent"}}),
            line: call(6).trim_end().to_owned(),
        };
        let text = h.to_env();
        assert_eq!(
            Handover::from_env(&text, std::process::id()),
            Some(h.clone())
        );
        // A gp the new build starts has another pid.
        assert_eq!(Handover::from_env(&text, std::process::id() + 1), None);
        let (feed, pipe) = std::sync::mpsc::channel();
        let mut t = Stdio::new(Pipe(pipe, Vec::new()), Out::default(), Some(&h), 7, None);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        feed.send(call(7).into_bytes()).unwrap();
        let first = serde_json::to_value(rt.block_on(t.receive()).unwrap()).unwrap();
        assert_eq!(first["id"], 6);
        let next = serde_json::to_value(rt.block_on(t.receive()).unwrap()).unwrap();
        assert_eq!(next["id"], 7);
        let f = lock(&t.flow);
        assert_eq!(f.peer, h.peer);
        assert_eq!(f.running.len(), 2);
    }

    /// gp loop health names a server on an older gp than the published
    /// one, with its pid and start: a problem when it won't move.
    #[cfg(unix)]
    #[test]
    fn health_names_a_gp_mcp_on_an_older_build() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("gp-old"), "old").unwrap();
        std::fs::write(bin.join("gp-new"), "new").unwrap();
        std::os::unix::fs::symlink(bin.join("gp-new"), bin.join("gp")).unwrap();
        let published_ms = std::fs::metadata(bin.join("gp-new"))
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let pid = std::process::id();
        let now = published_ms + 5000;
        let started = crate::proc::started_ms(u64::from(pid)).unwrap_or(published_ms - 60_000);
        let write_as = |pid: u32, build: &Path, follows: bool, stays: Value| {
            let f = file(home, pid);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let v = json!({"pid": pid, "started_ms": started, "build": build,
                "build_ms": published_ms - 60_000, "follows": follows, "stays": stays});
            std::fs::write(f, v.to_string()).unwrap();
        };
        let write =
            |build: &Path, follows: bool, stays: Value| write_as(pid, build, follows, stays);
        write(&bin.join("gp-new"), true, Value::Null);
        let l = health(home, now);
        assert_eq!(l.len(), 1);
        assert!(l[0].as_ref().unwrap().contains("on the published build"));
        write(&bin.join("gp-old"), true, Value::Null);
        let l = health(home, now);
        assert!(
            l[0].as_ref()
                .unwrap()
                .contains("moves onto it at its next tool call")
        );
        write(&bin.join("gp-old"), false, Value::Null);
        let p = health(home, now)[0].clone().unwrap_err();
        assert!(p.contains(&format!("gp mcp {pid} (started ")), "{p}");
        assert!(p.contains("older gp") && p.contains(NO_RELOAD_ENV), "{p}");
        write(&bin.join("gp-old"), true, json!("it doesn't run"));
        let p = health(home, now)[0].clone().unwrap_err();
        assert!(p.contains("stays on it: it doesn't run"), "{p}");
        // A process that is gone has no line.
        std::fs::remove_file(file(home, pid)).unwrap();
        write_as(999_999_999, &bin.join("gp-old"), false, Value::Null);
        assert!(health(home, now).is_empty());
    }
}
