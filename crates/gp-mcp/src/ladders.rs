//! The order of work, in one file (GitHub issues 116 and 286): every
//! ladder gp walks, each an ordered list of rungs as data, and which rung
//! each command's hint is at. `next` (gp-cli's next.rs and journeys.rs),
//! `gp progress` (progress.rs and gp-theme-cli's theme_ladder.rs), the
//! hints (hints.rs), the host road (registry_host.rs) and the page (which
//! reads `next`'s and `gp progress`'s JSON) read their rungs from here.
//!
//! A rung is a key, a name, whose turn it mostly is, and what it asks.
//! What a reader computes over its facts (which rung a subject is at, its
//! count, its step's command) stays with the reader, keyed by the rung's
//! key; the order and the names are only here. A test of this module
//! fails when another file holds a step table.

use serde::Serialize;

/// Whose turn a rung mostly is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    /// gp's tools, free and unattended.
    Tools,
    Agent,
    Person,
}

/// One rung of a ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rung {
    /// Its key, the rung's id in an answer's JSON.
    pub key: &'static str,
    pub name: &'static str,
    pub who: Turn,
    /// What the rung asks of the data, and so when it is done. Empty
    /// where its reader says it.
    pub asks: &'static str,
    /// Steps of the rung besides the one its reader derives, each in
    /// words with its command.
    pub also: &'static [&'static str],
}

/// A ladder: a kind of work and its rungs in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ladder {
    /// Its kind, as an answer's `journey` or a ladder's `kind` says it.
    pub kind: &'static str,
    /// Its name in a sentence ("porting a game").
    pub name: &'static str,
    /// The skill that drives it, under .claude/skills.
    pub skill: Option<&'static str>,
    /// The MCP tools (gp mcp) that drive it.
    pub mcp: &'static [&'static str],
    /// The page that describes it, when no skill does.
    pub doc: Option<&'static str>,
    pub rungs: &'static [Rung],
}

impl Ladder {
    /// The rung of `key`, and its place from 1.
    pub fn at(&self, key: &str) -> Option<(usize, &'static Rung)> {
        self.rungs
            .iter()
            .enumerate()
            .find(|(_, r)| r.key == key)
            .map(|(i, r)| (i + 1, r))
    }

    /// The rung of `key`. A key the ladder lacks is a bug in its reader.
    pub fn rung(&self, key: &str) -> &'static Rung {
        self.at(key)
            .unwrap_or_else(|| panic!("the {} ladder has no rung {key}", self.kind))
            .1
    }

    /// The place of `key`, from 1.
    pub fn place(&self, key: &str) -> usize {
        self.at(key)
            .unwrap_or_else(|| panic!("the {} ladder has no rung {key}", self.kind))
            .0
    }
}
