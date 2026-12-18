//! Sets `GP_CLI_VERSION`: gp's own version, the one the release stamps
//! into `crates/gp-cli/Cargo.toml` (GitHub issue 276). The workspace's
//! version, this crate's `CARGO_PKG_VERSION`, is not gp's, so the records
//! the theme commands write (a candidate's and an approval's `gp`) take
//! this one, as gp's own `--version` does, and no crate asks gp for it.

use std::fs;

fn main() {
    let toml = "../gp-cli/Cargo.toml";
    println!("cargo:rerun-if-changed={toml}");
    let text = fs::read_to_string(toml).unwrap_or_default();
    // The first `version = "..."` is the [package] table's.
    let v = text
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("version = \"")
                .and_then(|r| r.strip_suffix('"'))
        })
        .map(str::to_owned)
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_default());
    println!("cargo:rustc-env=GP_CLI_VERSION={v}");
}
