//! An input log's frames as a run takes them (moved from gp-cli's run.rs,
//! which re-exports it).

use gp_evidence::InputLog;
use gp_runtime::InputFrame;

pub fn frames(input: &InputLog) -> Vec<InputFrame> {
    input
        .frames
        .iter()
        .map(|f| InputFrame {
            buttons: f.buttons_word(),
            axes: Vec::new(),
            reset: f.reset,
        })
        .collect()
}
