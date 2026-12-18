//! The gp command's shared helpers: the command's outcome, git and file
//! walks, the worker pool, the headless browser, and the hooks into the
//! CLI ([`host`]) that the command crates beside gp-cli call. gp-cli
//! re-exports each at its old path.

pub mod chrome;
pub mod files;
pub mod git;
pub mod host;
pub mod pool;

use serde_json::Value;

/// What a command says: its text, its JSON, and its exit code (0 ok, 1 a
/// check failed).
pub struct Outcome {
    pub json: Value,
    pub text: String,
    pub exit: u8,
}

impl Outcome {
    pub fn ok(json: Value, text: String) -> Self {
        Self {
            json,
            text,
            exit: 0,
        }
    }
}

/// A home's paths for tests: its store and ROMs inside it.
#[cfg(any(test, feature = "test-support"))]
pub fn test_paths(home: &std::path::Path) -> gp_evidence::Paths {
    gp_evidence::Paths {
        home: home.to_path_buf(),
        store: home.join("store"),
        roms: home.join("roms"),
    }
}
