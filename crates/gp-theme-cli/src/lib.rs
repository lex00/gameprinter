//! The `gp theme ...` commands: a theme's kit, looks, sheets, fits,
//! elements, poses and play, as gp-cli ran them (docs/theme-kit.md). The
//! pictures' maths is gp-theme's and the records gp-theme-records'; this
//! crate is the command half. gp-cli holds the one `gp theme` variant and
//! calls [`theme::run`]; what the commands need of the CLI itself comes
//! through gp_cli_kit::host.

pub mod cli;
pub mod clip_key;
pub mod ladder;
pub mod moves;
pub mod theme;
pub mod theme_actor;
pub mod theme_actor_copy;
pub mod theme_actor_new;
pub mod theme_apng;
pub mod theme_approve;
pub mod theme_board;
pub mod theme_board_kit;
pub mod theme_build;
pub mod theme_catalogue;
pub mod theme_clip;
pub mod theme_coverage;
pub mod theme_data;
pub mod theme_element;
pub mod theme_element_grow;
pub mod theme_element_item;
pub mod theme_element_original;
pub mod theme_element_place;
pub mod theme_element_repoint;
pub mod theme_fit;
pub mod theme_fit_dry;
pub mod theme_fit_large;
pub mod theme_frame_checks;
pub mod theme_frame_words;
pub mod theme_generate;
pub mod theme_geometry;
pub mod theme_hint;
pub mod theme_kit;
pub mod theme_ladder;
pub mod theme_look;
pub mod theme_look_cut;
pub mod theme_look_item;
pub mod theme_migrate;
pub mod theme_models;
pub mod theme_ops;
pub mod theme_original;
pub mod theme_paint;
pub mod theme_paper;
pub mod theme_pending;
pub mod theme_picture;
pub mod theme_picture_hand;
pub mod theme_pieces;
pub mod theme_play;
pub mod theme_pose;
pub mod theme_pose_approve;
pub mod theme_pose_banks;
pub mod theme_pose_calls;
pub mod theme_pose_clip;
pub mod theme_pose_codes;
pub mod theme_pose_edit;
pub mod theme_pose_editor;
pub mod theme_pose_facts;
pub mod theme_pose_guide;
pub mod theme_pose_make;
pub mod theme_pose_part;
pub mod theme_pose_refs;
pub mod theme_pose_sheet;
pub mod theme_pose_tint;
pub mod theme_pose_unapprove;
pub mod theme_prompts;
pub mod theme_proof;
pub mod theme_recheck;
pub mod theme_refit;
pub mod theme_regenerate;
pub mod theme_run;
pub mod theme_runway;
pub mod theme_script;
pub mod theme_serve;
pub mod theme_sheet;
pub mod theme_slots;
pub mod theme_snap;
pub mod theme_sound;
pub mod theme_style;
pub mod theme_take;
pub mod theme_template;
pub mod theme_verdict;
pub mod theme_verdicts;
pub mod theme_view;
pub mod theme_where;
pub mod theme_words;

pub use gp_cli_kit::Outcome;
use gp_cli_kit::{chrome, files, git};

#[cfg(test)]
mod steps;
#[cfg(test)]
mod test_host;

/// GitHub issue 276: the version the theme commands write into their
/// records is gp-cli's, read when the crate is built, with no call to gp:
/// the same as gp-cli's Cargo.toml says, which the release stamps.
#[cfg(test)]
#[test]
fn the_theme_crates_gp_version_is_gp_clis() {
    let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-cli/Cargo.toml");
    let t = std::fs::read_to_string(&f).unwrap();
    let v: toml::Value = toml::from_str(&t).unwrap();
    assert_eq!(
        gp_mcp::pose::GP_VERSION,
        v["package"]["version"].as_str().unwrap()
    );
}

/// A home's paths for tests (gp_cli_kit::test_paths), with the stand-in
/// for gp-cli's hosts installed: a test that makes a home may reach what
/// this crate calls of gp-cli.
#[cfg(test)]
pub(crate) fn test_paths(home: &std::path::Path) -> gp_evidence::Paths {
    test_host::install();
    gp_cli_kit::test_paths(home)
}
