//! The gp serve processes running for a home: their heartbeats and the
//! file each keeps of itself (moved from gp-cli's serve/mod.rs,
//! serve/reload.rs and trouble.rs, which re-export them).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Another gp serve that runs for the home (one-serve-per-home): the pid of
/// a heartbeat (gp_mcp::steps::beat) other than `own`'s whose process has
/// run since it beat (a pid given again to a newer process isn't it).
pub fn other_server(
    beats: &[Value],
    own: u64,
    alive_since: impl Fn(u64, u64) -> bool,
) -> Option<u64> {
    beats.iter().find_map(|b| {
        let pid = b["pid"].as_u64().filter(|&p| p != 0 && p != own)?;
        alive_since(pid, b["at_ms"].as_u64().unwrap_or(0)).then_some(pid)
    })
}

/// This server's own file, which `gp loop health` reads.
pub fn file(home: &Path, pid: u32) -> PathBuf {
    gp_mcp::steps::loop_dir(home)
        .join("serve")
        .join(format!("{pid}.json"))
}

/// Every server heartbeat on the home (gp_mcp::steps::beat).
pub fn beats(home: &Path) -> Vec<Value> {
    fs::read_dir(gp_mcp::steps::loop_dir(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| gp_mcp::steps::is_beat_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| fs::read(e.path()).ok())
        .filter_map(|b| serde_json::from_slice(&b).ok())
        .collect()
}
