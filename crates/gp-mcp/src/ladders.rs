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

const fn r(key: &'static str, name: &'static str, who: Turn, asks: &'static str) -> Rung {
    Rung {
        key,
        name,
        who,
        asks,
        also: &[],
    }
}

use Turn::{Agent, Person, Tools};

/// The port's road, as `next` walks it (gp-cli's next.rs): which rung a
/// game is at is the first not passed, from the facts next reads.
pub const ROAD: Ladder = Ladder {
    kind: "port",
    name: "porting a game",
    skill: None,
    mcp: &["next"],
    doc: Some("site page Bring in a game, bring.md"),
    rungs: &[
        r(
            "which_game",
            "Which game",
            Person,
            "is a game opened or named?",
        ),
        r(
            "no_rom",
            "No game file",
            Person,
            "is a ROM on this computer?",
        ),
        r(
            "no_game",
            "A game file, no game yet",
            Agent,
            "is a game set up from it?",
        ),
        r(
            "player",
            "Finding the player",
            Agent,
            "does the mapping name the player's fields?",
        ),
        r("first_clips", "First clips", Tools, "is any play recorded?"),
        r(
            "keep_clips",
            "Keeping the clips",
            Agent,
            "is every clip in the game's tests?",
        ),
        r(
            "scoring",
            "Scoring",
            Tools,
            "is every clip scored on the model as it stands?",
        ),
        r(
            "fixing",
            "Fixing the model",
            Agent,
            "does every clip play the same on the model?",
        ),
        r(
            "your_play",
            "Play only you can give",
            Person,
            "is play the tools could not get still wanted?",
        ),
        r(
            "full_run",
            "A full run",
            Tools,
            "was a full run checked on the model as it stands?",
        ),
        r(
            "run_parts",
            "The full run parts",
            Agent,
            "does the full run play the same all the way?",
        ),
        r(
            "ready",
            "Ready to go online",
            Person,
            "is the game published?",
        ),
        r("online", "Online", Person, ""),
    ],
};

/// The port's ladder of measures, as `gp progress` counts it (gp-cli's
/// progress.rs): each rung a number from 0 to 100 over the game.
pub const PORT: Ladder = Ladder {
    kind: "port measure",
    name: "a port's measures",
    skill: None,
    mcp: &[],
    doc: Some("docs/progress.md"),
    rungs: &[
        r(
            "source",
            "Source",
            Tools,
            "The ROM is registered, its hash verified, and its labels are there",
        ),
        r(
            "memory",
            "Memory map",
            Agent,
            "Every game-state RAM byte the game changes in a full playthrough is named by the state mapping, and every other one is in its ignore list with a reason",
        ),
        r(
            "objects",
            "Objects",
            Agent,
            "Every kind of object seen in a full playthrough is modelled, and a scored clip measures it",
        ),
        r(
            "levels",
            "Levels",
            Agent,
            "Every level of the game is in the model, and the rebuilt game can begin at every start",
        ),
        r(
            "mechanics",
            "Mechanics",
            Agent,
            "No missing-mechanic finding is open",
        ),
        r(
            "clips",
            "Clips",
            Tools,
            "The clips run all the code a full playthrough runs, and a kept clip catches every fix's mutant",
        ),
        r(
            "behaviour",
            "Behaviour",
            Agent,
            "Every scored clip plays exactly as the original",
        ),
        r(
            "picture",
            "Picture and sound",
            Agent,
            "The pictures match on every clip and no picture-gap group is open",
        ),
        r(
            "whole",
            "Whole game",
            Tools,
            "The whole playthrough plays identically on the rebuilt game, started from the original's state",
        ),
    ],
};

/// A ROM theme's ladder (gp-theme-cli's theme_ladder.rs, `gp progress
/// GAME/THEME`): each rung a question over the theme's catalogue, which
/// that module asks.
pub const ROM_THEME: Ladder = Ladder {
    kind: "rom theme",
    name: "the theme procedure",
    skill: Some("theme-generation"),
    mcp: &["next"],
    doc: None,
    rungs: &[
        r("catalogue", "Catalogue", Tools, ""),
        r("look", "Look", Person, ""),
        // Actors (GitHub issue 169): the key stays `characters` until the
        // rung counts actors in place of characters.
        r("characters", "Actors", Person, ""),
        r("recipes", "Recipes", Agent, ""),
        r("items", "Items", Agent, ""),
        r("blocks", "Building blocks", Agent, ""),
        r("stale", "Stale", Agent, ""),
        r("rebuilds", "Rebuilds", Tools, ""),
        r("sound", "Sound", Agent, ""),
        r("in_game", "In the game", Tools, ""),
        r("played", "Played", Person, ""),
        r("published", "Published", Agent, ""),
    ],
};

/// A theme copy of the person's own (`$GP_HOME/work/themes/NAME`, gp-cli's
/// journeys.rs): the steps the page lists.
pub const THEME_COPY: Ladder = Ladder {
    kind: "theme",
    name: "a theme of your own",
    skill: Some("theme-generation"),
    mcp: &["next"],
    doc: None,
    rungs: &[
        r("style", "Pick the game and a style", Person, ""),
        r("pictures", "Make the pictures", Agent, ""),
        r("check", "The look check", Tools, ""),
        r("see", "See it in the game", Person, ""),
        r("change", "Change pictures", Person, ""),
        r("share", "Share it", Person, ""),
    ],
};

/// A game of the person's own, from nothing or a template (a copy under
/// `$GP_HOME/work/mcp/NAME`, gp-cli's journeys.rs).
pub const NEW: Ladder = Ladder {
    kind: "new",
    name: "a game of your own",
    skill: None,
    mcp: &["next", "template_fork"],
    doc: Some("site page Make your own game, make.md"),
    rungs: &[
        r("start", "Start from nothing or a template", Person, ""),
        r("name", "Name it", Person, ""),
        r("see_play", "See it play", Tools, ""),
        r("change_stage", "Change a stage", Person, ""),
        r("give_look", "Give it a look", Person, ""),
        r("share", "Play and share", Person, ""),
    ],
};

/// Every pose of one new character of a theme, the character-poses
/// skill's numbered steps.
pub const POSES: Ladder = Ladder {
    kind: "poses",
    name: "a new character's poses",
    skill: Some("character-poses"),
    mcp: &[
        "actor_make",
        "actor_sheet",
        "candidate_propose",
        "candidate_review",
    ],
    doc: None,
    rungs: &[
        r("cells", "his cells and his bank", Agent, ""),
        r("originals", "every original, looked at", Agent, ""),
        r("sentence", "the one sentence and the look pose", Agent, ""),
        r("spec", "the spec", Agent, ""),
        r("dry_run", "a dry run and the cost", Person, ""),
        r("look_pose", "the look pose", Agent, ""),
        r("other_poses", "the other poses", Agent, ""),
        r(
            "sheet",
            "the whole sheet, checked against the originals",
            Agent,
            "",
        ),
        r(
            "owner_look",
            "the owner's look at the sheet, on the pending page",
            Person,
            "",
        ),
        r(
            "approvals",
            "the approvals entered, and a commit",
            Agent,
            "",
        ),
        r("tell", "tell the owner", Agent, ""),
    ],
};

/// One element from a ROM into the model, code first.
pub const ELEMENT: Ladder = Ladder {
    kind: "element",
    name: "element extraction",
    skill: Some("element-extraction"),
    mcp: &[],
    doc: None,
    rungs: &[
        r("assets", "element to assets", Agent, ""),
        r("code", "assets to code", Agent, ""),
        r("inputs", "code to inputs", Agent, ""),
        r("model", "inputs to the model", Agent, ""),
        r("branches", "branches to clips", Agent, ""),
        r("differences", "clips to differences", Tools, ""),
        r("answer", "differences to the answer", Agent, ""),
        r("fix", "answer to the fix", Agent, ""),
    ],
};

/// A new stage by hand from a game's level kit.
pub const LEVEL: Ladder = Ladder {
    kind: "level",
    name: "level design",
    skill: Some("level-design"),
    mcp: &["template_fork", "gp_run"],
    doc: None,
    rungs: &[
        r("kit", "read the kit", Agent, ""),
        r("lay_out", "lay the stage out on a grid", Agent, ""),
        r("reach", "check the reach by hand", Agent, ""),
        r("verify", "verify", Tools, ""),
        r("theme", "theme it", Agent, ""),
    ],
};

/// A registry and a page of the person's own: the road `gp registry host`
/// and host_your_own walk (gp-cli's registry_host.rs).
pub const HOST: Ladder = Ladder {
    kind: "host",
    name: "hosting your own",
    skill: None,
    mcp: &["host_your_own"],
    doc: Some("site page Host your game or theme, host-your-own.md"),
    rungs: &[
        r("repo", "Make a repo for your registry", Person, ""),
        r("registry", "Make it a registry", Agent, ""),
        r("namespace", "Grant your namespace", Agent, ""),
        r("publish", "Publish your theme", Agent, ""),
        r("check", "Check it from outside", Agent, ""),
        r("share", "Share the link", Person, ""),
        r("page", "A page of your own (if you want one)", Person, ""),
    ],
};

/// A fix to a published game, sent back as a commit (improve.md).
pub const IMPROVE: Ladder = Ladder {
    kind: "improve",
    name: "improving a game",
    skill: None,
    mcp: &[],
    doc: Some("site page Improve a game, improve.md"),
    rungs: &[
        r("change", "make the change in your fork", Person, ""),
        r(
            "check",
            "commit it and run gp clip check GAME --since main",
            Person,
            "",
        ),
        r(
            "pull_request",
            "open a pull request with the check's result",
            Person,
            "",
        ),
    ],
};

/// Every ladder.
pub const ALL: &[&Ladder] = &[
    &ROAD,
    &PORT,
    &ROM_THEME,
    &THEME_COPY,
    &NEW,
    &POSES,
    &ELEMENT,
    &LEVEL,
    &HOST,
    &IMPROVE,
];

/// The ladder of a kind.
pub fn of(kind: &str) -> Option<&'static Ladder> {
    ALL.iter().copied().find(|l| l.kind == kind)
}
