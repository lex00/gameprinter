//! Over HTTP: a registry read over HTTPS, as a player reads it, and the
//! files of a built page served with its headers (moved from gp-cli's
//! registry.rs, which re-exports them).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use gp_package::registry::Target;

/// A registry read over HTTPS, as a player reads it.
pub struct Http(pub String);

impl Target for Http {
    fn read(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let url = format!("{}/{key}", self.0.trim_end_matches('/'));
        let tmp = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        let o = Command::new("curl")
            .args(["-sS", "--max-time", "60", "-o"])
            .arg(tmp.path())
            .args(["-w", "%{http_code}", &url])
            .output()
            .map_err(|e| format!("running curl: {e}"))?;
        let code = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        match code.as_str() {
            "200" => fs::read(tmp.path()).map(Some).map_err(|e| e.to_string()),
            // A public bucket with no list permission answers 403 for a key
            // it doesn't hold.
            "404" | "403" => Ok(None),
            _ => Err(format!("{url}: HTTP {code}")),
        }
    }

    fn write_once(&self, key: &str, _: &[u8]) -> Result<bool, String> {
        Err(format!("{key}: an https registry is read only"))
    }

    fn replace(&self, key: &str, _: &[u8]) -> Result<(), String> {
        Err(format!("{key}: an https registry is read only"))
    }
}

/// The headers file a built page is served under: its own `_headers`
/// (scripts/web/public/_headers, which build-page.sh copies in), else the
/// public page's as this gp was built with it, so no way of serving a page
/// on this machine goes without its policy (gp_mcp::page_headers).
pub fn page_headers(page: &Path) -> String {
    fs::read_to_string(page.join("_headers"))
        .unwrap_or_else(|_| gp_mcp::page_headers::PUBLIC.to_owned())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("toml" | "txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

/// The file a request path names, in the first of `roots` that has it (the
/// page's files, then the registry's). None for anything else, and for any
/// path that climbs out.
fn local_file(roots: &[PathBuf], url: &str) -> Option<PathBuf> {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let rel = match path {
        "/" | "/p" => "index.html",
        p => p.strip_prefix('/')?,
    };
    if rel
        .split('/')
        .any(|part| part.is_empty() || part == ".." || part == ".")
        || rel.contains('\\')
    {
        return None;
    }
    roots
        .iter()
        .map(|root| root.join(rel))
        .find(|p| p.is_file())
}

/// Answers one request from the files under `roots`, with the headers the
/// rules of `headers` (a page's _headers text) give its path on every
/// answer.
pub fn answer(mut stream: std::net::TcpStream, roots: &[PathBuf], headers: &str) {
    use std::io::{BufRead as _, BufReader, Write as _};
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line.trim() != "" {
        line.clear();
    }
    let mut parts = first.split_whitespace();
    let (method, url) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let file = matches!(method, "GET" | "HEAD")
        .then(|| local_file(roots, url))
        .flatten();
    let (status, kind, body) = match file.and_then(|p| Some((content_type(&p), fs::read(&p).ok()?)))
    {
        Some((kind, body)) => ("200 OK", kind, body),
        None => ("404 Not Found", "text/plain", Vec::new()),
    };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    let path = url.split(['?', '#']).next().unwrap_or("");
    for h in gp_mcp::page_headers::lines(&gp_mcp::page_headers::for_path(headers, path)) {
        head.push_str(&h);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    if method == "GET" {
        let _ = stream.write_all(&body);
    }
}
