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
//!
//! Every rung is reached (GitHub issue 276): gp-cli's ladder_reach walks
//! each ladder from an empty state through its reader, and [`unreached`]
//! says which rung nothing leads to, the walk and the hints together.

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

/// The Mechanics stage's step for a scripted scene (GitHub issues 39 and
/// 276): one of the mechanics, drafted and checked with the scene tools.
pub const SCENES: &str = "a scripted scene (an attract demo, an instruction scene) is a mechanic: scene_find drafts it from the code a clip ran (gp scene find ROM --only ID --frames A..B), and scene_check holds the model's scene to its clip (gp scene check)";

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
        Rung {
            also: &[SCENES],
            ..r(
                "mechanics",
                "Mechanics",
                Agent,
                "No missing-mechanic finding is open",
            )
        },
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

/// One command's place on one ladder, for its hint (gp-cli's hints.rs):
/// which rung it is mostly run at and what usually comes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint {
    /// The command's path, as `gp self commands` names it.
    pub cmd: &'static str,
    pub ladder: &'static Ladder,
    /// The rung's key; empty for a command used at any rung.
    pub at: &'static str,
    /// The last rung of a range from `at`; empty for one rung.
    pub to: &'static str,
    /// What usually comes next. Empty: the ladder's next rung.
    pub next: &'static str,
    /// MCP tools for this command beyond the ladder's own.
    pub mcp: &'static [&'static str],
}

const fn h(
    cmd: &'static str,
    ladder: &'static Ladder,
    at: &'static str,
    next: &'static str,
) -> Hint {
    Hint {
        cmd,
        ladder,
        at,
        to: "",
        next,
        mcp: &[],
    }
}

const fn hs(
    cmd: &'static str,
    ladder: &'static Ladder,
    at: &'static str,
    to: &'static str,
    next: &'static str,
) -> Hint {
    Hint {
        cmd,
        ladder,
        at,
        to,
        next,
        mcp: &[],
    }
}

const fn ht(
    cmd: &'static str,
    ladder: &'static Ladder,
    at: &'static str,
    next: &'static str,
    mcp: &'static [&'static str],
) -> Hint {
    Hint {
        cmd,
        ladder,
        at,
        to: "",
        next,
        mcp,
    }
}

/// Every command's hint. A command's first row is the one it is mostly
/// run for; its other rows are said as "also". A command no ladder uses
/// has no row.
pub const HINTS: &[Hint] = &[
    h(
        "progress",
        &ROAD,
        "",
        "the step it names; gp progress --next again after it",
    ),
    h(
        "roms add",
        &ROAD,
        "no_rom",
        "gp roms scan names the file by its hash",
    ),
    h(
        "roms scan",
        &ROAD,
        "no_game",
        "gp roms diff if there are several revisions, else gp game new GAME --rom ROM",
    ),
    h(
        "roms diff",
        &ROAD,
        "no_game",
        "gp game new GAME --rom ROM with the chosen revision",
    ),
    h(
        "game new",
        &ROAD,
        "no_game",
        "gp model check, gp template check and gp package scan",
    ),
    hs(
        "game new",
        &NEW,
        "start",
        "name",
        "gp validate GAME, then BUILD IT TO PLAY on its page",
    ),
    h(
        "model check",
        &ROAD,
        "player",
        "a commit lands it, then gp clip check GAME --since HEAD~",
    ),
    h(
        "model check",
        &LEVEL,
        "verify",
        "gp level measure --template T",
    ),
    h(
        "template check",
        &ROAD,
        "player",
        "a commit lands it, then gp clip check GAME --since HEAD~",
    ),
    h(
        "template check",
        &LEVEL,
        "verify",
        "gp level measure --template T, then gp level difficulty",
    ),
    h(
        "package scan",
        &ROAD,
        "player",
        "a commit lands it, then gp clip check GAME --since HEAD~",
    ),
    h("clip check", &ROAD, "player", "a movie that syncs"),
    h(
        "clip check",
        &ROAD,
        "fixing",
        "the next quest log row, from gp mechanic queue GAME",
    ),
    h(
        "clip check",
        &ELEMENT,
        "fix",
        "the done checks: gp picture, gp model fmt --check",
    ),
    h(
        "clip check",
        &IMPROVE,
        "check",
        "when it passes, a pull request with its result",
    ),
    h(
        "movie import",
        &ROAD,
        "player",
        "gp movie diagnose, then the stage byte and gp mechanic harvest",
    ),
    h(
        "movie diagnose",
        &ROAD,
        "player",
        "the stage byte in observe.toml, then gp mechanic harvest GAME RECORDING --add",
    ),
    h(
        "mechanic harvest",
        &ROAD,
        "player",
        "a walk clip, then gp model blind for the player's bytes",
    ),
    h(
        "model blind",
        &ROAD,
        "player",
        "the player's x and y into mapping.toml, then its [scope]",
    ),
    h(
        "labels lookup",
        &ROAD,
        "player",
        "the player's x and y into mapping.toml, then its [scope]",
    ),
    h(
        "labels propose",
        &ROAD,
        "player",
        "the player's x and y into mapping.toml, then its [scope]",
    ),
    h(
        "labels show",
        &ELEMENT,
        "assets",
        "gp element inputs --run GAME --clip ID for its routines and inputs",
    ),
    h(
        "mechanic start",
        &ROAD,
        "player",
        "record on the CLIPS tab and hand off, then gp corpus import GAME --write",
    ),
    h(
        "mechanic start",
        &ROAD,
        "first_clips",
        "gp corpus import GAME --write",
    ),
    h(
        "corpus import",
        &ROAD,
        "keep_clips",
        "gp interp draws --find for the random draws, then gp clip score",
    ),
    h(
        "clip presses",
        &ROAD,
        "keep_clips",
        "gp interp draws --find for the random draws, then gp clip score",
    ),
    h(
        "clip log",
        &ROAD,
        "scoring",
        "gp interp draws --find ROM --input LOG",
    ),
    h(
        "interp draws",
        &ROAD,
        "scoring",
        "the proposed [[draws]] into mapping.toml, then gp clip score GAME SESSION:N",
    ),
    h(
        "clip score",
        &ROAD,
        "scoring",
        "gp mechanic probe GAME --import SESSION:N keeps its measures",
    ),
    h(
        "clip score",
        &ELEMENT,
        "differences",
        "gp solve GAME --run RUN --missing, gp interp moments",
    ),
    h(
        "clip screen",
        &ROAD,
        "scoring",
        "gp clip score GAME SESSION:N",
    ),
    h(
        "corpus score",
        &ROAD,
        "scoring",
        "gp mechanic probe to keep a clip's measures",
    ),
    h(
        "corpus score",
        &ELEMENT,
        "differences",
        "gp solve GAME --run RUN --missing, gp interp moments",
    ),
    h(
        "corpus score",
        &ROM_THEME,
        "catalogue",
        "gp theme look sheet --game GAME",
    ),
    h(
        "mechanic probe",
        &ROAD,
        "fixing",
        "each mechanic with the element-extraction skill",
    ),
    h(
        "mechanic probe",
        &ELEMENT,
        "branches",
        "gp clip score GAME SESSION:N or gp corpus score GAME --only ID",
    ),
    h(
        "mechanic queue",
        &ROAD,
        "fixing",
        "the next row's clips; land each change as a commit",
    ),
    h(
        "mechanic leads",
        &ROAD,
        "your_play",
        "the person records the rows it adds on the CLIPS tab; then gp picture GAME --run RUN",
    ),
    h(
        "mechanic sweep",
        &ROAD,
        "your_play",
        "gp corpus import GAME --write, then gp picture GAME --run RUN",
    ),
    h(
        "picture",
        &ROAD,
        "full_run",
        "the held-out runs, then gp sealed score",
    ),
    h(
        "picture",
        &ROM_THEME,
        "catalogue",
        "gp theme look sheet --game GAME",
    ),
    h(
        "sealed score",
        &ROAD,
        "full_run",
        "gp progress --next for what is left",
    ),
    hs(
        "element explain",
        &ELEMENT,
        "assets",
        "inputs",
        "compare the inputs with the model's rule: gp model mechanics",
    ),
    h(
        "element inputs",
        &ELEMENT,
        "inputs",
        "compare the inputs with the model's rule: gp model check, gp model mechanics",
    ),
    h(
        "element inputs",
        &ROAD,
        "fixing",
        "gp model refine for the numbers; land it as a commit",
    ),
    h(
        "agent brief",
        &ELEMENT,
        "inputs",
        "the commands it writes out, then gp model mechanics",
    ),
    h(
        "code listing",
        &ELEMENT,
        "code",
        "gp element inputs for what each routine reads",
    ),
    h(
        "code tables",
        &ELEMENT,
        "code",
        "gp element inputs for what each routine reads",
    ),
    h(
        "model mechanics",
        &ELEMENT,
        "model",
        "clips that take every branch: gp capture dense, gp capture carry, gp mechanic probe",
    ),
    h(
        "capture dense",
        &ELEMENT,
        "branches",
        "gp clip score or gp corpus score --only ID",
    ),
    h(
        "capture carry",
        &ELEMENT,
        "branches",
        "gp clip score or gp corpus score --only ID",
    ),
    h(
        "interp scenarios",
        &ELEMENT,
        "branches",
        "gp clip score or gp corpus score --only ID",
    ),
    h(
        "interp compare",
        &ELEMENT,
        "differences",
        "gp solve GAME --run RUN --missing, gp interp moments",
    ),
    h(
        "interp slots",
        &ELEMENT,
        "differences",
        "gp solve GAME --run RUN --missing, gp interp moments",
    ),
    h(
        "agent score",
        &ELEMENT,
        "differences",
        "gp solve GAME --run RUN --missing, gp interp moments",
    ),
    h(
        "solve",
        &ELEMENT,
        "answer",
        "a fix that reads the missing input, with the code cited: gp model refine",
    ),
    ht(
        "interp moments",
        &ELEMENT,
        "answer",
        "gp model refine --lockstep on that clip and moment",
        &["moments"],
    ),
    ht(
        "model refine",
        &ELEMENT,
        "fix",
        "score the fix, commit it, then gp clip check GAME --since HEAD~",
        &["model_refine"],
    ),
    h(
        "model refine",
        &ROAD,
        "fixing",
        "land each change as a commit, then gp clip check",
    ),
    h(
        "model refine",
        &IMPROVE,
        "change",
        "gp model questions for what it couldn't fix, then commit and gp clip check",
    ),
    h(
        "agent attempt",
        &ELEMENT,
        "fix",
        "gp agent score for the try, then commit it and gp clip check",
    ),
    h(
        "model fmt",
        &ELEMENT,
        "fix",
        "the done checks: gp picture GAME --run RUN, and the notes log's row",
    ),
    ht(
        "model questions",
        &IMPROVE,
        "change",
        "copy the numbers you want into your fork, then commit and gp clip check",
        &["model_questions"],
    ),
    h(
        "model propose",
        &IMPROVE,
        "change",
        "gp model refine writes the values a failing check backs up",
    ),
    ht(
        "validate",
        &IMPROVE,
        "change",
        "gp model refine for what fails, then commit and gp clip check",
        &["validate"],
    ),
    h(
        "model derive",
        &IMPROVE,
        "change",
        "answer where the facts and their evidence differ, then commit and gp clip check",
    ),
    h(
        "game kit",
        &IMPROVE,
        "change",
        "gp game build GAME --kit KIT -o MODULE.wasm",
    ),
    h(
        "game build",
        &IMPROVE,
        "change",
        "gp model refine GAME --lockstep --model COPY --module MODULE.wasm",
    ),
    h(
        "theme look sheet",
        &ROM_THEME,
        "catalogue",
        "a clip for any room missing from names.toml, then gp theme kit GAME",
    ),
    h(
        "theme kit",
        &ROM_THEME,
        "catalogue",
        "words.toml, one phrase per frame and a deny list, then gp theme sheet",
    ),
    h(
        "theme sheet",
        &ROM_THEME,
        "look",
        "paid art after the person's yes, then gp theme fit",
    ),
    h(
        "theme look new",
        &ROM_THEME,
        "in_game",
        "gp theme fit into it, then gp theme look check THEME --game GAME",
    ),
    h(
        "theme look new",
        &NEW,
        "give_look",
        "gp theme look check THEME --game GAME",
    ),
    h(
        "theme fit",
        &ROM_THEME,
        "in_game",
        "gp theme look check THEME --game GAME until it reports no problems",
    ),
    h(
        "theme look stage",
        &ROM_THEME,
        "played",
        "the theme in the page's menu: a look on the page, then gp theme look stage ID --game GAME --off",
    ),
    h(
        "theme look cut",
        &ROM_THEME,
        "in_game",
        "its pic line in theme/art.txt, then gp theme look check THEME --game GAME",
    ),
    h(
        "theme look fonts",
        &ROM_THEME,
        "in_game",
        "each problem's line in theme/art.txt, then gp theme look check THEME --game GAME",
    ),
    h(
        "theme look check",
        &ROM_THEME,
        "in_game",
        "gp theme look play THEME --game GAME --shots DIR --against Original",
    ),
    hs(
        "theme pose make",
        &POSES,
        "dry_run",
        "other_poses",
        "with --look-first CELL: the dry run and the owner's yes for its cost, --first-only and a look at that pose, --rest-only, then gp theme pose sheet of every cell",
    ),
    h(
        "theme pose banks",
        &POSES,
        "cells",
        "gp theme pose sheet GAME THEME CELL... --banks of a bank's cells to read each original",
    ),
    h(
        "theme pose part",
        &POSES,
        "cells",
        "gp theme pose sheet GAME THEME CELL of the new cell to read its original",
    ),
    h(
        "theme pose sheet",
        &POSES,
        "sheet",
        "check each pose against its original and show the owner the sheet, then gp theme pose approve with the cells they approved",
    ),
    h("theme pose sheet", &POSES, "originals", ""),
    h("theme pose sheet", &POSES, "look_pose", ""),
    h(
        "theme pose approve",
        &POSES,
        "approvals",
        "the push command it printed, then tell the owner the commit and the cost",
    ),
    h(
        "theme sound propose",
        &ROM_THEME,
        "sound",
        "the person's ACCEPT or REJECT on the page; gp theme sound list reads it",
    ),
    h(
        "theme sound list",
        &ROM_THEME,
        "sound",
        "after an ACCEPT, gp theme look check again",
    ),
    h(
        "theme sound accept",
        &ROM_THEME,
        "sound",
        "gp theme look check again",
    ),
    h(
        "theme sound reject",
        &ROM_THEME,
        "sound",
        "read what the person wrote and propose again",
    ),
    h(
        "theme sound undo",
        &ROM_THEME,
        "sound",
        "gp theme look check again",
    ),
    h(
        "theme look play",
        &ROM_THEME,
        "played",
        "the theme into GAME/themes/NAME in the games repo, then gp registry publish",
    ),
    h(
        "theme look take",
        &ROM_THEME,
        "played",
        "commit it in the games checkout, then gp clip check GAME --since HEAD~",
    ),
    h(
        "registry host",
        &HOST,
        "",
        "the first step it shows as not done",
    ),
    h(
        "registry init",
        &HOST,
        "registry",
        "gp registry grant for your namespace",
    ),
    h(
        "registry grant",
        &HOST,
        "namespace",
        "gp registry publish, then gp registry reindex --keep NAME@VERSION",
    ),
    h(
        "registry publish",
        &HOST,
        "publish",
        "gp registry reindex --keep NAME@VERSION",
    ),
    h(
        "registry publish",
        &ROM_THEME,
        "published",
        "gp registry reindex, then gp registry check --for GAME --theme NAME",
    ),
    h(
        "registry reindex",
        &HOST,
        "publish",
        "gp registry check RAW_URL --for GAME --theme NAME",
    ),
    h(
        "registry reindex",
        &ROM_THEME,
        "published",
        "gp registry check --for GAME --theme NAME",
    ),
    // No next of its own: the host road's next rung, sharing the link.
    h("registry check", &HOST, "check", ""),
    h(
        "registry check",
        &ROM_THEME,
        "published",
        "the theme is offered, or the reason it isn't",
    ),
    h(
        "registry yank",
        &ROM_THEME,
        "published",
        "gp registry reindex --keep --drop NAME@VERSION takes it off the list",
    ),
    h(
        "level kit",
        &LEVEL,
        "kit",
        "read GAME/level-kit/level-kit.md top to bottom, then lay the stage out",
    ),
    h(
        "level list",
        &LEVEL,
        "kit",
        "gp level show COPY --level main",
    ),
    h("level show", &LEVEL, "kit", "gp level edit COPY --op ..."),
    h(
        "level show",
        &NEW,
        "change_stage",
        "gp level edit COPY --op ...",
    ),
    h(
        "level render",
        &LEVEL,
        "lay_out",
        "show the picture to the person; gp level verify COPY",
    ),
    h(
        "level edit",
        &LEVEL,
        "lay_out",
        "gp level render COPY, then gp level verify COPY; gp level undo takes it back",
    ),
    h("level edit", &NEW, "change_stage", "gp level verify COPY"),
    h(
        "level undo",
        &LEVEL,
        "lay_out",
        "another gp level edit, or gp level verify COPY",
    ),
    h(
        "template derive",
        &LEVEL,
        "lay_out",
        "the stage's slots in your own numbers, then gp model check T",
    ),
    h(
        "level verify",
        &LEVEL,
        "verify",
        "show the person; then theme it with the theme-generation skill",
    ),
    h("level verify", &NEW, "change_stage", "give it a look"),
    h(
        "level measure",
        &LEVEL,
        "verify",
        "move what an out-of-tolerance measure names and measure again; then gp level difficulty",
    ),
    h("level difficulty", &LEVEL, "verify", "theme it"),
    h("template build", &LEVEL, "verify", "gp template check T"),
    h(
        "template build",
        &NEW,
        "see_play",
        "play it, then change a stage with gp level show and gp level edit",
    ),
    h(
        "interp baselines",
        &LEVEL,
        "verify",
        "with --write only when you meant to change how the game plays",
    ),
    h("game share", &NEW, "share", ""),
    h(
        "game hooks",
        &NEW,
        "change_stage",
        "write the rule in ext/src/lib.rs, then gp game build DIR",
    ),
    h(
        "page build",
        &HOST,
        "page",
        "gp page deploy PAGE_DIR --worker NAME --dry-run, then without it after the person's yes",
    ),
    h("page deploy", &HOST, "page", ""),
];

/// What is wrong with how `l`'s rungs are reached (GitHub issue 276, "A
/// reach test per workflow"), given `walked`: the rungs its reader named
/// as where a subject stands, state after state, from an empty one. A
/// rung is reached when the walk names it, when a hint of `hints` sits at
/// it (or in its range), or when it comes just after a hint's last rung
/// and that hint says no next of its own (it prints the ladder's next
/// rung). Says each rung nothing leads to, and each rung the walk or a
/// hint names that the ladder lacks. Empty when all is well.
pub fn unreached_with(l: &Ladder, walked: &[&str], hints: &[Hint]) -> Vec<String> {
    let mut out = Vec::new();
    let mut reached = vec![false; l.rungs.len()];
    for k in walked {
        match l.at(k) {
            Some((n, _)) => reached[n - 1] = true,
            None => out.push(format!(
                "the walk names rung {k}, which the {} ladder lacks",
                l.kind
            )),
        }
    }
    for h in hints.iter().filter(|h| h.ladder.kind == l.kind) {
        let mut places = Vec::new();
        for k in [h.at, h.to].into_iter().filter(|k| !k.is_empty()) {
            match l.at(k) {
                Some((n, _)) => places.push(n),
                None => out.push(format!(
                    "the hint of gp {} names rung {k}, which the {} ladder lacks",
                    h.cmd, l.kind
                )),
            }
        }
        if places.len() != [h.at, h.to].iter().filter(|k| !k.is_empty()).count() {
            continue;
        }
        let (Some(&from), Some(&to)) = (places.first(), places.last()) else {
            continue;
        };
        for r in &mut reached[from - 1..to] {
            *r = true;
        }
        if h.next.is_empty() && to < reached.len() {
            reached[to] = true;
        }
    }
    for (i, r) in l.rungs.iter().enumerate() {
        if !reached[i] {
            out.push(format!(
                "nothing leads to rung {} of the {} ladder, {}",
                i + 1,
                l.kind,
                r.key
            ));
        }
    }
    out
}

/// [`unreached_with`] with every command's hint ([`HINTS`]).
pub fn unreached(l: &Ladder, walked: &[&str]) -> Vec<String> {
    unreached_with(l, walked, HINTS)
}

/// The keys of `l` in its order: the walk of a ladder that only a skill
/// or a person walks, which no code names a rung of.
pub fn in_order(l: &Ladder) -> Vec<&'static str> {
    l.rungs.iter().map(|r| r.key).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    /// GitHub issue 276: the reach check finds a rung nothing leads to
    /// and a rung a hint or a walk names that the ladder lacks; a hint
    /// with no next of its own leads to the rung after it.
    #[test]
    fn a_rung_nothing_leads_to_and_a_hint_naming_a_missing_rung_are_found() {
        const L: Ladder = Ladder {
            kind: "made-up",
            name: "a made-up ladder",
            skill: None,
            mcp: &[],
            doc: None,
            rungs: &[
                r("a", "A", Agent, ""),
                r("b", "B", Agent, ""),
                r("c", "C", Agent, ""),
                r("d", "D", Agent, ""),
            ],
        };
        // The walk names a and b; a hint at b with no next leads to c.
        let leads = [h("x", &L, "b", "")];
        assert_eq!(
            unreached_with(&L, &["a", "b"], &leads),
            ["nothing leads to rung 4 of the made-up ladder, d"]
        );
        // A range reaches each rung in it.
        let range = [hs("y", &L, "b", "d", "something else")];
        assert!(unreached_with(&L, &["a"], &range).is_empty());
        // A hint with its own next leads nowhere past its rung.
        let says = [h("z", &L, "c", "something else")];
        assert_eq!(
            unreached_with(&L, &["a", "b"], &says),
            ["nothing leads to rung 4 of the made-up ladder, d"]
        );
        // A rung the ladder lacks, named by a hint or by the walk.
        let missing = [h("w", &L, "e", "")];
        assert_eq!(
            unreached_with(&L, &["a", "b", "c", "d", "f"], &missing),
            [
                "the walk names rung f, which the made-up ladder lacks",
                "the hint of gp w names rung e, which the made-up ladder lacks",
            ]
        );
        // Another ladder's hints are not this one's.
        let other = [h("v", &ROAD, "which_game", "")];
        assert_eq!(
            unreached_with(&L, &in_order(&L), &other),
            Vec::<String>::new()
        );
    }

    /// Every `.rs` file of the workspace's crates but this one, with its
    /// test code cut off: a file named tests.rs or under a tests/ folder
    /// is left out, and a file's text stops at its first `#[cfg(test)]`.
    fn sources() -> Vec<(PathBuf, String)> {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                let name = e.file_name();
                if p.is_dir() {
                    if name != "target" && name != "tests" {
                        walk(&p, out);
                    }
                } else if p.extension().is_some_and(|x| x == "rs") && name != "tests.rs" {
                    out.push(p);
                }
            }
        }
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let me = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ladders.rs");
        let mut files = Vec::new();
        walk(&crates, &mut files);
        files
            .into_iter()
            .filter(|p| !p.ends_with("gp-mcp/src/ladders.rs") && *p != me)
            .map(|p| {
                let t = std::fs::read_to_string(&p).unwrap_or_default();
                let code = t.split("#[cfg(test)]").next().unwrap_or("").to_owned();
                (p, code)
            })
            .collect()
    }

    /// A step table: a `const` named ..STEPS, ..STAGES, ..FLOW(S) or
    /// ..LADDER(S) that is a list of names or of tuples (`[(&str, ..)]`,
    /// `&[&str]`), a struct literal's `steps`, `stages` or `rungs` given
    /// as a list in place (`steps: &[` ending its line, or `&["`), or a
    /// function named `stage_name`.
    fn step_tables(code: &str) -> Vec<String> {
        let mut out = Vec::new();
        for line in code.lines().map(str::trim) {
            if line.starts_with("//") {
                continue;
            }
            if line.contains("fn stage_name") {
                out.push(line.to_owned());
                continue;
            }
            // A struct literal's list of steps (the hints' old `Flow`).
            let inline = ["steps: &[", "stages: &[", "rungs: &["]
                .iter()
                .any(|f| line == *f || line.starts_with(&format!("{f}\"")));
            if inline {
                out.push(line.to_owned());
                continue;
            }
            let Some(rest) = line
                .strip_prefix("pub(crate) const ")
                .or_else(|| line.strip_prefix("pub const "))
                .or_else(|| line.strip_prefix("const "))
            else {
                continue;
            };
            let Some((name, ty)) = rest.split_once(':') else {
                continue;
            };
            let named = ["STEPS", "STAGES", "FLOW", "FLOWS", "LADDER", "LADDERS"]
                .iter()
                .any(|s| name.trim().ends_with(s));
            let ty = ty.trim_start().trim_start_matches('&').trim_start();
            let list = ty.starts_with("[(") || ty.starts_with("[&") || ty.starts_with("['");
            if named && list {
                out.push(line.to_owned());
            }
        }
        out
    }

    /// The names of the rungs that are more than one word, each a string
    /// of its own in code (a comment may name one): a one-word name
    /// ("Look", "Sound") is an ordinary word and is not looked for.
    fn names_in(code: &str) -> Vec<&'static str> {
        let code: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        ALL.iter()
            .flat_map(|l| l.rungs.iter())
            .map(|r| r.name)
            .filter(|n| n.contains(' '))
            .filter(|n| code.contains(&format!("\"{n}\"")))
            .collect()
    }

    /// GitHub issues 116 and 286: this file is the one place that defines
    /// the order of work. The test reads every other `.rs` file of the
    /// crates, less its test code (see [`sources`]), and fails when one
    /// holds a step table ([`step_tables`]: a const list named for steps,
    /// stages, flows or ladders, or a `stage_name`) or spells out a
    /// rung's name of more than one word as a string ([`names_in`]): a
    /// reader takes a rung's name from here by its key.
    #[test]
    fn no_other_module_defines_steps() {
        let mut bad = Vec::new();
        for (p, code) in sources() {
            for t in step_tables(&code) {
                bad.push(format!("{} holds a step table: {t}", p.display()));
            }
            for n in names_in(&code) {
                bad.push(format!(
                    "{} spells out the rung {n:?}: take it from gp_mcp::ladders",
                    p.display()
                ));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The guard sees what it looks for: the tables and names the old
    /// lists were made of.
    #[test]
    fn the_guard_finds_a_step_table_and_a_rung_name() {
        let old = "pub(crate) const THEME_STEPS: [(&str, Who); 6] = [\n    (\"Pick the game and a style\", Who::Person),\n];\nconst STAGES: [(&str, &str); 12] = [];\nconst STEPS: usize = 400;\nfn stage_name(n: u8) -> &'static str {\n        1 => \"No game file\",\n";
        assert_eq!(step_tables(old).len(), 3, "{:?}", step_tables(old));
        let flow = "pub const PORT: Flow = Flow {\n    steps: &[\n        \"copy the ROM in\",\n    ],\n};\nfn f(steps: &[Step]) {}\n";
        assert_eq!(step_tables(flow), ["steps: &["]);
        assert_eq!(names_in(old), ["No game file", "Pick the game and a style"]);
        assert!(names_in("/// \"No game file\" in words\n").is_empty());
        assert!(step_tables("const STEPS: usize = 400;").is_empty());
    }

    /// GitHub issue 276: a scripted scene is a step of the port ladder's
    /// Mechanics stage, done with the scene tools the server serves.
    #[test]
    fn scenes_are_a_step_of_the_port_ladders_mechanics_stage() {
        let also = PORT.rung("mechanics").also;
        assert_eq!(also, [SCENES]);
        let served: Vec<&str> = crate::tools::list().iter().map(|t| t.name).collect();
        for tool in ["scene_find", "scene_check"] {
            assert!(SCENES.contains(tool), "{SCENES}");
            assert!(served.contains(&tool), "the server has no {tool}");
        }
        for cmd in ["gp scene find", "gp scene check"] {
            assert!(SCENES.contains(cmd), "{SCENES}");
        }
    }

    /// Every ladder's kind and every rung's key are its own: no two
    /// ladders of one kind, no two rungs of one key in a ladder.
    #[test]
    fn kinds_and_keys_are_one_each() {
        let mut kinds = BTreeSet::new();
        for l in ALL {
            assert!(kinds.insert(l.kind), "two ladders {}", l.kind);
            let mut keys = BTreeSet::new();
            for r in l.rungs {
                assert!(keys.insert(r.key), "{} has two rungs {}", l.kind, r.key);
            }
            assert_eq!(of(l.kind), Some(*l));
        }
    }
}
