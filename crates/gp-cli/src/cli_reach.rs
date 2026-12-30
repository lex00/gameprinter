//! Who reaches each gp command (GitHub issue 204): the one list of gp's
//! commands with what runs each, which `gp self docs` and `gp --help`
//! read. A command is public when a step of a ladder (`next`, a theme's
//! ladder, the journeys) names it, an MCP tool runs or names it, the page
//! runs or shows it, or a person's own setup tells them to type it
//! (AGENTS.md, the README, the server's instructions, the plugin's
//! briefs, the install and hosting guides). Every other command is
//! hidden: it still runs, `gp self commands` lists it marked hidden, and
//! CLI.md and `gp --help` leave it out. A skill's words alone don't make
//! a command public. A command nothing reaches is deleted, and goes on
//! scripts/check/gp-commands.py's DELETED; so is a hidden one only a
//! guide or a skill names, unless `KEPT` says why it stays.
//!
//! Each row names the command, who reaches it and the file that shows it
//! (a `games:` file is in the games checkout, which isn't here to read).
//! A new command needs a row: `gp self docs` refuses one without.

/// Who reaches a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    /// A step of a ladder names it: `next` (crate::next), a theme's
    /// ladder (crate::theme_ladder), a new game's or theme's journey
    /// (crate::journeys), a row's step (crate::steps).
    Ladder,
    /// An MCP tool runs it, or its reply or description names it.
    Mcp,
    /// The page runs it (a route, a page action, gp serve's runner) or
    /// shows it for the person to run.
    Page,
    /// A person's own setup and operation: AGENTS.md, the README, the
    /// server's instructions, the plugin's briefs and the person's guides
    /// to installing, hosting and the loop.
    Person,
    /// gp itself runs it, or names it in what it prints.
    Gp,
    /// The repo's own machinery: the justfile, a hook, a script, CI.
    Repo,
    /// The games checkout's justfile, hooks and scripts, or a game's
    /// hook crate or model there that reads what it prints.
    Games,
    /// A template's own files (its AGENTS.md, scenarios.toml, level kit),
    /// which every copy of it carries, tell an agent working on the copy
    /// to run it.
    Template,
    /// Only tests run it.
    Test,
    /// Only a skill's words name it.
    Skill,
    /// Only a guide in docs/ or the site tells someone to run it.
    Doc,
    /// The same job as the public command the row names, kept under its
    /// old name (game-printer's).
    Alias,
}

impl By {
    /// Whether this reach makes a command public.
    pub(crate) fn public(self) -> bool {
        matches!(self, By::Ladder | By::Mcp | By::Page | By::Person)
    }

    /// Its name, as `gp self commands` gives it.
    pub(crate) fn word(self) -> &'static str {
        match self {
            By::Ladder => "ladder",
            By::Mcp => "mcp",
            By::Page => "page",
            By::Person => "person",
            By::Gp => "gp",
            By::Repo => "repo",
            By::Games => "games",
            By::Template => "template",
            By::Test => "test",
            By::Skill => "skill",
            By::Doc => "doc",
            By::Alias => "alias",
        }
    }
}

/// One command and one thing that reaches it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reach {
    pub command: &'static str,
    pub by: By,
    /// The file that shows it, from the repo's root (`games:` for one in
    /// the games checkout), or for an alias the public command.
    pub at: &'static str,
}

const fn r(command: &'static str, by: By, at: &'static str) -> Reach {
    Reach { command, by, at }
}

use By::*;

/// Every command gp has, with what reaches it.
pub(crate) const REACH: &[Reach] = &[
    r("agent note", Ladder, "crates/gp-cli/src/next.rs"),
    r("agent tell", Page, "crates/gp-cli/src/serve/tell.rs"),
    r("agent tells", Ladder, "crates/gp-cli/src/next.rs"),
    r("agent attempt", Page, "crates/gp-cli/src/serve/runner.rs"),
    r("agent done", Gp, "crates/gp-cli/src/agent_cmd.rs"),
    r("agent state", Gp, "crates/gp-cli/src/agent_cmd.rs"),
    r("agent integrate", Doc, "docs/agents.md"),
    r("agent bench", Doc, "docs/agents.md"),
    r("agent brief", Ladder, "crates/gp-cli/src/next.rs"),
    r("agent clips", Gp, "crates/gp-cli/src/agent_brief.rs"),
    r("agent score", Gp, "crates/gp-cli/src/serve/work.rs"),
    r("env", Repo, "scripts/check/test-binaries.py"),
    r("noop", Test, "crates/gp-theme-cli/src/ladder.rs"),
    r("input-log check", Doc, "site/src/content/docs/improve.md"),
    r("input-log generate", Mcp, "crates/gp-mcp/src/refine.rs"),
    r("metrics time", Doc, "docs/formats/run-manifest.md"),
    r("metrics record", Repo, "justfile"),
    r("metrics check", Doc, "docs/formats/run-manifest.md"),
    r("metrics report", Doc, "docs/formats/run-manifest.md"),
    r("runs list", Doc, "docs/formats/run-manifest.md"),
    r("scorecard", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("findings ingest", Gp, "crates/gp-cli/src/findings.rs"),
    r("findings cut", Gp, "crates/gp-cli/src/findings.rs"),
    r("localize", Gp, "crates/gp-cli/src/localize_z80.rs"),
    r("testroms fetch", Gp, "crates/gp-cli/src/testroms.rs"),
    r("testroms run", Repo, "justfile"),
    r("testroms built", Repo, "justfile"),
    r("oracle record", Gp, "crates/gp-cli/src/oracle.rs"),
    r("oracle diff", Gp, "crates/gp-cli/src/oracle.rs"),
    r("oracle triage", Gp, "crates/gp-oracle/src/triage.rs"),
    r(
        "oracle golden",
        Test,
        "crates/gp-evidence/src/recordings.rs",
    ),
    r("oracle check", Repo, "justfile"),
    r("oracle board", Games, "games:justfile"),
    r("progress", Ladder, "crates/gp-cli/src/next.rs"),
    r(
        "assets proposal list",
        Gp,
        "crates/gp-mcp/src/sprite_proposal.rs",
    ),
    r(
        "assets proposal accept",
        Mcp,
        "crates/gp-mcp/src/sprite_proposal.rs",
    ),
    r(
        "assets proposal reject",
        Mcp,
        "crates/gp-mcp/src/sprite_proposal.rs",
    ),
    r(
        "assets proposal undo",
        Mcp,
        "crates/gp-mcp/src/sprite_proposal.rs",
    ),
    r("assets lift", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("assets pack", Mcp, "crates/gp-mcp/src/catalog.rs"),
    r("assets stub", Gp, "crates/gp-assets/src/stub.rs"),
    r("assets open", Mcp, "crates/gp-mcp/src/asset_edit.rs"),
    r("assets hash", Gp, "crates/gp-assets/src/content.rs"),
    r("assets find", Gp, "crates/gp-assets/src/content.rs"),
    r("corpus show", Test, "crates/gp-mcp/src/activity.rs"),
    r("corpus diff", Doc, "site/src/content/docs/improve.md"),
    r("corpus verify", Page, "crates/gp-cli/src/serve/jobs.rs"),
    r("corpus init", Gp, "crates/gp-cli/src/corpus_score.rs"),
    r("corpus bump", Gp, "crates/gp-cli/src/corpus_score.rs"),
    r("corpus import", Ladder, "crates/gp-cli/src/next.rs"),
    r("corpus score", Ladder, "crates/gp-cli/src/next.rs"),
    r("corpus reduce", Gp, "crates/gp-cli/src/bench_clips.rs"),
    r("clip log", Gp, "crates/gp-cli/src/bench_scratch.rs"),
    r("clip presses", Ladder, "crates/gp-cli/src/steps.rs"),
    r("clip feasible", Page, "mechanic/screen.js"),
    r("clip screen", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("clip check", Ladder, "crates/gp-cli/src/next.rs"),
    r("clip play", Gp, "crates/gp-cli/src/clip_play.rs"),
    r("clip score", Page, "mechanic/screen.js"),
    r("model check", Mcp, "crates/gp-mcp/src/catalog.rs"),
    r("model mechanics", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("model static", Gp, "crates/gp-arcade/src/harvest/mod.rs"),
    r("model refine", Mcp, "crates/gp-mcp/src/refine.rs"),
    r("model blind", Ladder, "crates/gp-cli/src/next.rs"),
    r("model derive", Gp, "crates/gp-cli/src/bench_scratch.rs"),
    r("model propose", Gp, "crates/gp-cli/src/bench_scratch.rs"),
    r("model questions", Mcp, "crates/gp-mcp/src/refine.rs"),
    r("model fmt", Gp, "crates/gp-cli/src/model.rs"),
    r("model split", Test, "crates/gp-cli/tests/model_parts.rs"),
    r("model join", Test, "crates/gp-cli/tests/model_parts.rs"),
    r("model diff", Doc, "docs/mcp.md"),
    r("model mutants", Test, "crates/gp-cli/src/bench_clips.rs"),
    r("model schema", Doc, "docs/formats/contract.md"),
    r("baseline check", Person, "README.md"),
    r("interp run", Repo, "scripts/web/parity-arcade.sh"),
    r("interp reach", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("interp baselines", Gp, "crates/gp-cli/src/search.rs"),
    r(
        "interp compare",
        Gp,
        "crates/gp-interp/src/mapping_features.rs",
    ),
    r("interp translate", Gp, "crates/gp-cli/src/lockstep.rs"),
    r("interp moments", Mcp, "crates/gp-mcp/src/moments.rs"),
    r("interp slots", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("interp scenarios", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("interp draws", Gp, "crates/gp-cli/src/draws_find.rs"),
    r(
        "level difficulty",
        Gp,
        "crates/gp-cli/src/validate_target.rs",
    ),
    r("level measure", Gp, "crates/gp-cli/src/level_kit.rs"),
    r("level kit", Gp, "crates/gp-cli/src/game_empty.rs"),
    r("level list", Test, "crates/gp-mcp/src/policy.rs"),
    r("level show", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("level render", Page, "crates/gp-cli/src/serve/journeys.rs"),
    r("level edit", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("level undo", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("level verify", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("track", Gp, "crates/gp-cli/src/agent_brief.rs"),
    r("chunks", Gp, "crates/gp-cli/src/schemas.rs"),
    r("validate", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("coverage", Gp, "crates/gp-cli/src/attest.rs"),
    r("coverage check", Test, "crates/gp-cli/tests/detectors.rs"),
    r("gaps changes", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("gaps interactive", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("gaps drawn", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("gaps all", Gp, "crates/gp-cli/src/scorecard.rs"),
    r("video", Page, "crates/gp-cli/src/mechanic/evidence.rs"),
    r("sound capture", Mcp, "crates/gp-mcp/src/sound.rs"),
    r("sound fidelity", Gp, "crates/gp-cli/src/progress.rs"),
    r("sound compare", Test, "crates/gp-cli/tests/detectors.rs"),
    r("sound banks", Gp, "crates/gp-sound/src/banks.rs"),
    r("sound drivers", Doc, "docs/sources.md"),
    r("bench", Gp, "crates/gp-cli/src/bench_clips.rs"),
    r("bench clips", Gp, "crates/gp-cli/src/bench_clips.rs"),
    r("bench scratch", Gp, "crates/gp-cli/src/bench_clips.rs"),
    r("bench report", Test, "crates/gp-cli/src/bench_clips.rs"),
    r("dataset rom", Page, "crates/gp-cli/src/mechanic/detect.rs"),
    r("dataset grade", Test, "crates/gp-mcp/src/policy.rs"),
    r("sprites capture", Mcp, "crates/gp-mcp/src/ready.rs"),
    r("sprites schema", Test, "crates/gp-imagefmt/src/tests.rs"),
    r("game new", Ladder, "crates/gp-cli/src/next.rs"),
    r("game fetch", Person, "site/src/content/docs/improve.md"),
    r("game kit", Person, "docs/modules.md"),
    r("game score", Gp, "crates/gp-cli/src/attest.rs"),
    r("game attest", Test, "crates/gp-mcp/src/policy.rs"),
    r("game share", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("game build", Mcp, "crates/gp-mcp/src/fork.rs"),
    r("game hooks", Ladder, "crates/gp-mcp/src/ladders.rs"),
    r("game changed", Page, "crates/gp-cli/src/serve/journeys.rs"),
    r("game compare", Mcp, "crates/gp-mcp/src/game_compare.rs"),
    r("game keep", Page, "crates/gp-cli/src/serve/journeys.rs"),
    r("game drop", Page, "crates/gp-cli/src/serve/journeys.rs"),
    r("game test", Person, "docs/modules.md"),
    r("mechanic start", Ladder, "crates/gp-cli/src/next.rs"),
    r(
        "mechanic watch",
        Page,
        "crates/gp-cli/src/mechanic/watch_page.rs",
    ),
    r("mechanic busy", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("mechanic log", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("mechanic pin", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("mechanic problem", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("mechanic propose", Person, "plugin/agents/porter.md"),
    r(
        "mechanic approve",
        Page,
        "crates/gp-cli/src/serve/runner.rs",
    ),
    r("mechanic wait", Test, "crates/gp-cli/src/mcp_keeps_up.rs"),
    r("mechanic show", Ladder, "crates/gp-cli/src/next.rs"),
    r("mechanic screen", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("mechanic say", Mcp, "crates/gp-mcp/src/iterating.rs"),
    r("mechanic demo", Page, "crates/gp-cli/src/mechanic/demo.rs"),
    r("mechanic probe", Ladder, "crates/gp-cli/src/steps.rs"),
    r("mechanic queue", Ladder, "crates/gp-cli/src/steps.rs"),
    r("mechanic sweep", Gp, "crates/gp-cli/src/sweep.rs"),
    r("mechanic harvest", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("mechanic triage", Ladder, "crates/gp-cli/src/next.rs"),
    r(
        "mechanic autoplay",
        Page,
        "crates/gp-cli/src/mechanic/autoplay.rs",
    ),
    r(
        "mechanic contacts",
        Page,
        "crates/gp-cli/src/mechanic/server.rs",
    ),
    r("mechanic video", Doc, "docs/video.md"),
    r("mechanic leads", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("labels show", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("labels lookup", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("labels check", Repo, "justfile"),
    r("labels propose", Gp, "crates/gp-cli/src/labels_propose.rs"),
    r("rule jump", Page, "mechanic/refine.html"),
    r("rule lane", Gp, "crates/gp-cli/src/model_blind/lanes.rs"),
    r("serve", Person, "AGENTS.md"),
    r("roms scan", Ladder, "crates/gp-cli/src/next.rs"),
    r("roms add", Mcp, "crates/gp-mcp/src/elicit.rs"),
    r("roms clean", Gp, "crates/gp-cli/src/romclean.rs"),
    r("roms diff", Gp, "crates/gp-cli/src/romdiff.rs"),
    r("roms sets", Repo, "scripts/web/build-page.sh"),
    r("scene find", Mcp, "crates/gp-mcp/src/scene_tools.rs"),
    r("scene check", Mcp, "crates/gp-mcp/src/scene_tools.rs"),
    r("sealed score", Page, "mechanic/screen.html"),
    r(
        "theme check",
        Gp,
        "crates/gp-theme-cli/src/theme_generate.rs",
    ),
    r("theme paint", Gp, "crates/gp-theme-cli/src/theme.rs"),
    r("theme kit", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("theme refit", Gp, "crates/gp-theme-cli/src/theme_look.rs"),
    r("theme fit", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("theme sheet", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("theme look where", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("theme look check", Ladder, "crates/gp-cli/src/journeys.rs"),
    r(
        "theme look fonts",
        Gp,
        "crates/gp-theme-cli/src/theme_look.rs",
    ),
    r("theme look painters", Gp, "crates/gp-cli/src/land.rs"),
    r(
        "theme look cells",
        Gp,
        "crates/gp-theme-cli/src/theme_look/cells.rs",
    ),
    r("theme look coverage", Test, "crates/gp-look/src/board.rs"),
    r(
        "theme look scene",
        Gp,
        "crates/gp-theme-cli/src/theme_look/scene.rs",
    ),
    r(
        "theme look starts",
        Gp,
        "crates/gp-theme-cli/src/theme_look/scene.rs",
    ),
    r(
        "theme look new",
        Page,
        "crates/gp-cli/src/serve/journeys.rs",
    ),
    r("theme look play", Ladder, "crates/gp-cli/src/journeys.rs"),
    r(
        "theme look stage",
        Gp,
        "crates/gp-theme-cli/src/theme_look/restage.rs",
    ),
    r("theme look sheet", Ladder, "crates/gp-cli/src/journeys.rs"),
    r(
        "theme look item",
        Gp,
        "crates/gp-theme-cli/src/theme_look_item.rs",
    ),
    r(
        "theme look take",
        Gp,
        "crates/gp-theme-cli/src/theme_look/ship.rs",
    ),
    r("theme look cut", Ladder, "crates/gp-cli/src/journeys.rs"),
    r(
        "theme look piece",
        Gp,
        "crates/gp-theme-cli/src/theme_generate.rs",
    ),
    r(
        "theme room draft",
        Gp,
        "crates/gp-theme-cli/src/theme_look/room_draft.rs",
    ),
    r(
        "theme picture regenerate",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r("theme picture nudge", Page, "mechanic/pose-hand.js"),
    r(
        "theme picture snap",
        Gp,
        "crates/gp-theme-cli/src/theme_snap.rs",
    ),
    r("theme picture upload", Page, "mechanic/pose-hand.js"),
    r("theme picture edit", Page, "mechanic/pose-hand.js"),
    r("theme picture edited", Page, "mechanic/pose-hand.js"),
    r("theme picture mark", Page, "mechanic/pose-hand.js"),
    r("theme sound propose", Test, "crates/gp-mcp/src/policy.rs"),
    r("theme sound list", Ladder, "crates/gp-cli/src/next.rs"),
    r("theme sound accept", Test, "crates/gp-mcp/src/policy.rs"),
    r("theme sound reject", Test, "crates/gp-mcp/src/policy.rs"),
    r("theme sound undo", Test, "crates/gp-mcp/src/policy.rs"),
    r(
        "theme style new",
        Gp,
        "crates/gp-theme-cli/src/theme_style.rs",
    ),
    r(
        "theme words frame",
        Gp,
        "crates/gp-theme-cli/src/theme_generate.rs",
    ),
    r("theme prompts plan", Page, "mechanic/pose-layers.js"),
    r(
        "theme prompts migrate",
        Gp,
        "crates/gp-theme-cli/src/theme_pose_make.rs",
    ),
    r(
        "theme prompts show",
        Test,
        "crates/gp-cli/src/mechanic/approve_card.rs",
    ),
    r(
        "theme catalogue",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme migrate",
        Gp,
        "crates/gp-theme-cli/src/theme_migrate.rs",
    ),
    r(
        "theme verdict give",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder/verdicts.rs",
    ),
    r("theme verdict migrate", Doc, "docs/formats/verdict.md"),
    r(
        "theme element check",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r("theme element show", Test, "crates/gp-mcp/src/policy.rs"),
    r(
        "theme element adopt",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element keep",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element build",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element repoint",
        Page,
        "crates/gp-cli/src/mechanic/approve_card.rs",
    ),
    r(
        "theme element new",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element generate",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element candidates",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r(
        "theme element approve",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r("theme element nudge", Test, "crates/gp-mcp/src/policy.rs"),
    r("theme element grow", Test, "crates/gp-mcp/src/policy.rs"),
    r(
        "theme element original",
        Gp,
        "crates/gp-theme-cli/src/theme_element_original.rs",
    ),
    r(
        "theme actor import",
        Gp,
        "crates/gp-theme-cli/src/theme_pose.rs",
    ),
    r("theme actor new", Mcp, "crates/gp-mcp/src/picture_tools.rs"),
    r("theme actor check", Doc, "docs/formats/actor.md"),
    r("theme actor copy", Mcp, "crates/gp-mcp/src/orient.rs"),
    r(
        "theme actor moves status",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves joins",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves beside",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves routine",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves routine-make",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r("theme actor moves add", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("theme actor moves drop", Mcp, "crates/gp-mcp/src/orient.rs"),
    r(
        "theme actor moves defaults",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves recut",
        Mcp,
        "crates/gp-mcp/src/orient.rs",
    ),
    r(
        "theme actor moves make",
        Mcp,
        "crates/gp-mcp/src/picture_tools.rs",
    ),
    r("theme actor skin", Doc, "docs/formats/actor.md"),
    r("theme build", Gp, "crates/gp-theme-cli/src/theme_actor.rs"),
    r("theme data", Gp, "crates/gp-theme-cli/src/theme_data.rs"),
    r(
        "theme view check",
        Test,
        "crates/gp-cli/tests/format_v1_mosshop.rs",
    ),
    r("theme models", Doc, "docs/theme-kit.md"),
    r("theme pose clip", Mcp, "crates/gp-mcp/src/picture_tools.rs"),
    r("theme pose edit", Mcp, "crates/gp-mcp/src/picture_tools.rs"),
    r("theme pose tint", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("theme pose prune", Repo, "scripts/web/check-mechanic.mjs"),
    r(
        "theme pose show",
        Gp,
        "crates/gp-theme-cli/src/theme_pose_make.rs",
    ),
    r("theme pose recipe-check", Doc, "docs/mechanic-page.md"),
    r(
        "theme pose recipe-fill",
        Ladder,
        "crates/gp-theme-cli/src/theme_ladder.rs",
    ),
    r("theme pose keep", Page, "mechanic/pose-refs.js"),
    r("theme pose move", Mcp, "crates/gp-mcp/src/pose.rs"),
    r(
        "theme pose calls",
        Skill,
        "skills/theme-generation/SKILL.md",
    ),
    r(
        "theme pose backfill",
        Gp,
        "crates/gp-theme-cli/src/theme_pose_calls.rs",
    ),
    r("theme pose guide", Doc, "docs/theme-kit.md"),
    r("theme pose refs", Mcp, "crates/gp-mcp/src/pose.rs"),
    r("theme pose make", Mcp, "crates/gp-mcp/src/picture_tools.rs"),
    r(
        "theme pose banks",
        Page,
        "crates/gp-theme-cli/src/theme_pose_editor.rs",
    ),
    r(
        "theme pose codes",
        Gp,
        "crates/gp-theme-cli/src/theme_kit.rs",
    ),
    r("theme pose part", Gp, "crates/gp-mcp/src/ladders.rs"),
    r(
        "theme pose approve",
        Mcp,
        "crates/gp-mcp/src/picture_tools.rs",
    ),
    r(
        "theme pose unapprove",
        Mcp,
        "crates/gp-mcp/src/pose_hand.rs",
    ),
    r(
        "theme pose hint",
        Gp,
        "crates/gp-theme-cli/src/theme_pose_make.rs",
    ),
    r(
        "theme pose sheet",
        Mcp,
        "crates/gp-mcp/src/picture_tools.rs",
    ),
    r("theme pending", Ladder, "crates/gp-cli/src/next.rs"),
    r(
        "theme pending say",
        Mcp,
        "crates/gp-mcp/src/picture_tools.rs",
    ),
    r("theme generate", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("theme recheck", Test, "crates/gp-mcp/src/policy.rs"),
    r("theme video", Test, "crates/gp-theme-cli/src/theme_run.rs"),
    r("registry serve", Person, "docs/host-your-own.md"),
    r("registry init", Person, "docs/host-your-own.md"),
    r("registry publish", Page, "mechanic/card-answer.js"),
    r("registry reindex", Person, "docs/host-your-own.md"),
    r("registry grant", Person, "docs/host-your-own.md"),
    r(
        "registry grants",
        Person,
        "site/src/content/docs/registry.md",
    ),
    r("registry yank", Person, "site/src/content/docs/registry.md"),
    r("registry check", Person, "docs/host-your-own.md"),
    r("registry host", Ladder, "crates/gp-cli/src/journeys.rs"),
    r(
        "registry submit",
        Person,
        "site/src/content/docs/registry.md",
    ),
    r("registry send", Person, "site/src/content/docs/improve.md"),
    r("orient", Mcp, "crates/gp-mcp/src/server.rs"),
    r("search", Mcp, "crates/gp-mcp/src/search.rs"),
    r("index rebuild", Mcp, "crates/gp-mcp/src/search.rs"),
    r("index status", Person, "docs/search.md"),
    r("page build", Mcp, "crates/gp-mcp/src/host.rs"),
    r("page check", Person, "docs/host-your-own.md"),
    r("page deploy", Mcp, "crates/gp-mcp/src/host.rs"),
    r(
        "package changed",
        Gp,
        "crates/gp-cli/src/package/changed.rs",
    ),
    r("package passed", Games, "games:justfile"),
    r("package scan", Gp, "crates/gp-cli/src/attest.rs"),
    r(
        "package check-sources",
        Gp,
        "crates/gp-cli/src/package/sources.rs",
    ),
    r("template extract", Gp, "crates/gp-cli/src/level_edit.rs"),
    r("template build", Ladder, "crates/gp-cli/src/journeys.rs"),
    r("template check", Gp, "crates/gp-cli/src/game_new.rs"),
    r("template served", Gp, "crates/gp-cli/src/level_kit.rs"),
    r(
        "template derive",
        Gp,
        "crates/gp-cli/src/template_derive.rs",
    ),
    r("loop steps", Mcp, "crates/gp-mcp/src/steps.rs"),
    r("loop health", Mcp, "crates/gp-mcp/src/run.rs"),
    r("loop clean", Gp, "crates/gp-cli/src/build_folders.rs"),
    r("loop trees clean", Person, "docs/loop.md"),
    r("loop stats", Doc, "docs/loop.md"),
    r("loop replay", Gp, "crates/gp-cli/src/replay.rs"),
    r("loop set-aside", Ladder, "crates/gp-cli/src/steps.rs"),
    r("loop set", Ladder, "crates/gp-cli/src/steps.rs"),
    r("loop wrong", Gp, "crates/gp-mcp/src/policy.rs"),
    r("loop resume", Gp, "crates/gp-cli/src/wrong.rs"),
    r("loop hook", Test, "crates/gp-cli/src/loop_hook.rs"),
    r("worker env", Gp, "crates/gp-cli/src/worker.rs"),
    r("worker confined", Gp, "crates/gp-cli/src/worker.rs"),
    r("tool release", Page, "crates/gp-cli/src/serve/runner.rs"),
    r("tool preflight", Gp, "crates/gp-cli/src/tool_preflight.rs"),
    r("explore", Gp, "crates/gp-cli/src/capture/runs.rs"),
    r("watch start", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("watch events", Test, "crates/gp-cli/tests/watch.rs"),
    r("watch list", Test, "crates/gp-cli/tests/watch.rs"),
    r("watch explore", Mcp, "crates/gp-mcp/src/tools.rs"),
    r("watch rerun", Mcp, "crates/gp-mcp/src/watch.rs"),
    r("watch detail", Mcp, "crates/gp-mcp/src/watch.rs"),
    r("watch point", Mcp, "crates/gp-mcp/src/watch.rs"),
    r("capture dense", Gp, "crates/gp-cli/src/bench_clips.rs"),
    r("capture carry", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("capture list", Gp, "crates/gp-cli/src/capture/run.rs"),
    r("capture events", Doc, "docs/capture.md"),
    r("capture background", Test, "crates/gp-mcp/src/policy.rs"),
    r("capture fidelity", Alias, "corpus score"),
    r("capture regenerate", Alias, "corpus score"),
    r("capture verify", Alias, "corpus verify"),
    r("capture start", Alias, "capture background"),
    r("capture watch", Doc, "docs/capture.md"),
    r("capture grid", Gp, "crates/gp-cli/src/capture/runs.rs"),
    r("capture generate", Gp, "crates/gp-cli/src/capture/runs.rs"),
    r("capture steer", Gp, "crates/gp-cli/src/capture/runs.rs"),
    r("capture prune", Gp, "crates/gp-cli/src/capture/dense.rs"),
    r("record", Mcp, "crates/gp-mcp/src/ready.rs"),
    r("replay", Gp, "crates/gp-cli/src/findings_clip.rs"),
    r("query", Gp, "crates/gp-cli/src/query_clip.rs"),
    r("run-until", Test, "crates/gp-cli/tests/recordings.rs"),
    r("trace frame", Gp, "crates/gp-interp/src/external.rs"),
    r("trace diff", Test, "crates/gp-cli/tests/recordings.rs"),
    r("trace fields", Test, "crates/gp-cli/tests/recordings.rs"),
    r("trace verify", Gp, "crates/gp-cli/src/recordings.rs"),
    r("trace instructions", Gp, "crates/gp-cli/src/reach.rs"),
    r("events", Gp, "crates/gp-cli/src/capture/run.rs"),
    r("recordings list", Gp, "crates/gp-cli/src/recordings.rs"),
    r("recordings show", Gp, "crates/gp-cli/src/recordings.rs"),
    r(
        "recordings retire",
        Test,
        "crates/gp-cli/tests/recordings.rs",
    ),
    r("recordings unretire", Gp, "crates/gp-cli/src/recordings.rs"),
    r("move add", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move takes", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move beats", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move bars", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move onsets", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move chart", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move tap", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move watch", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move routine", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move measure", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move set", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move sheet", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move list", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move show", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move trim", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move ends", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move rig", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move figure", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("move drop", Mcp, "crates/gp-mcp/src/orient.rs"),
    r("movie import", Gp, "crates/gp-mcp/src/ladders.rs"),
    r("movie hashes", Gp, "crates/gp-cli/src/movie.rs"),
    r("movie diagnose", Gp, "crates/gp-cli/src/movie.rs"),
    r("code listing", Person, "plugin/agents/porter.md"),
    r("code tables", Test, "crates/gp-cli/tests/code_reading.rs"),
    r("reach", Gp, "crates/gp-cli/src/model_static_z80.rs"),
    r("cycles slice", Games, "games:GAME/ext/src"),
    r("cycles check", Gp, "crates/gp-cli/src/cycles.rs"),
    r("cycles chain", Games, "games:GAME/ext/src"),
    r("cycles split", Games, "games:GAME/ext/src"),
    r("element inputs", Person, "plugin/agents/porter.md"),
    r(
        "element explain",
        Page,
        "crates/gp-cli/src/mechanic/session.rs",
    ),
    r(
        "element dossier",
        Gp,
        "crates/gp-cli/src/element_dossier.rs",
    ),
    r("picture", Gp, "crates/gp-cli/src/approved.rs"),
    r("solve", Gp, "crates/gp-cli/src/bench_scratch.rs"),
    r("farm", Gp, "crates/gp-cli/src/farm/blind.rs"),
    r("farm-topdown", Gp, "crates/gp-cli/src/farm/topdown.rs"),
    r("host serve", Mcp, "crates/gp-mcp/src/publish.rs"),
    r("host scenarios", Template, "templates/mosshop/AGENTS.md"),
    r("host record", Mcp, "crates/gp-mcp/src/ready.rs"),
    r("host search", Template, "templates/mosshop/AGENTS.md"),
    r("mcp", Person, "AGENTS.md"),
    r("mcp setup", Mcp, "crates/gp-mcp/src/clients.rs"),
    r("store put", Test, "crates/gp-cli/tests/store.rs"),
    r("store get", Test, "crates/gp-cli/tests/store.rs"),
    r("store stats", Test, "crates/gp-cli/tests/store.rs"),
    r("store verify", Test, "crates/gp-cli/tests/store.rs"),
    r("store reindex", Gp, "crates/gp-cli/src/store.rs"),
    r("store unreferenced", Test, "crates/gp-cli/tests/store.rs"),
    r("store gc", Gp, "crates/gp-cli/src/recordings.rs"),
    r("self publish", Person, "AGENTS.md"),
    r("self docs", Repo, "justfile"),
    r("self schemas", Gp, "crates/gp-cli/src/agent_integrate.rs"),
    r("self features", Gp, "crates/gp-cli/src/schemas.rs"),
    r("self commands", Mcp, "crates/gp-mcp/src/run.rs"),
    r("self shell", Gp, "crates/gp-cli/src/docs_shell.rs"),
    r("self check", Person, "site/src/content/docs/install.md"),
];

/// The hidden commands kept though only a guide or a skill names them
/// (GitHub issue 276, from 204), each with why. Every other hidden
/// command has a caller: gp, the repo's machinery, the games checkout, a
/// template, a test or an alias. A guide's words alone are no caller
/// (`a_hidden_command_has_a_caller`). An entry goes when its command gets
/// a caller or is deleted.
#[cfg(test)]
pub(crate) const KEPT: &[(&str, &str)] = &[
    ("agent bench", PERSON_GUIDE),
    ("agent integrate", PERSON_GUIDE),
    ("corpus diff", PERSON_GUIDE),
    ("input-log check", PERSON_GUIDE),
    ("loop stats", PERSON_GUIDE),
    ("metrics check", PERSON_GUIDE),
    ("metrics report", PERSON_GUIDE),
    ("metrics time", PERSON_GUIDE),
    ("model diff", PERSON_GUIDE),
    ("model schema", PERSON_GUIDE),
    ("runs list", PERSON_GUIDE),
    ("capture events", FIXED_IN_276),
    ("capture watch", FIXED_IN_276),
    ("theme actor check", FIXED_IN_276),
    ("theme actor skin", OPEN_IN_276),
    ("theme pose calls", OPEN_IN_276),
    ("theme pose guide", OPEN_IN_276),
    (
        "mechanic video",
        "it runs gp video, the page's row of that public command: without it nothing reaches gp video",
    ),
    (
        "sound drivers",
        "it lists the names a roms.toml's sound_driver takes (docs/sources.md); its caller was sound decode, deleted here",
    ),
    (
        "theme verdict migrate",
        "its caller was theme verdict check, deleted here; it moves older stores into verdicts, an open row of issue 276",
    ),
    (
        "theme models",
        "its table holds what paid calls showed of each image model",
    ),
    (
        "theme pose recipe-check",
        "the tests of keep and recipe-fill read decisions through it, and the page says its words",
    ),
];

/// Why a command a person's guide names is kept: the site's improve page
/// or the loop's guide (both on the tests' PERSON list) tells the person
/// to type it, though its row says the guide alone.
#[cfg(test)]
const PERSON_GUIDE: &str =
    "a person's guide (the site's improve page, docs/loop.md) tells them to type it";
/// Why a command fixed under issue 276 is kept.
#[cfg(test)]
const FIXED_IN_276: &str = "issue 276 fixed it";
/// Why a command an open row of issue 276 names is kept.
#[cfg(test)]
const OPEN_IN_276: &str = "an open row of issue 276 names it";

/// Whether a command is public: something that makes it so reaches it.
pub(crate) fn public(command: &str) -> bool {
    REACH.iter().any(|r| r.command == command && r.by.public())
}

/// gp's command tree with every command that isn't public hidden, and
/// every group none of whose commands is: `gp --help` and CLI.md leave
/// them out, and each still runs.
pub(crate) fn hide(cli: clap::Command) -> clap::Command {
    /// The command with its own hidden, and whether any of it is shown.
    fn walk(mut cmd: clap::Command, words: &str) -> (clap::Command, bool) {
        let subs: Vec<String> = cmd
            .get_subcommands()
            .map(|c| c.get_name().to_owned())
            .filter(|n| n != "help")
            .collect();
        let mut shown = public(words);
        for name in subs {
            let w = if words.is_empty() {
                name.clone()
            } else {
                format!("{words} {name}")
            };
            let mut sub_shown = false;
            cmd = cmd.mut_subcommand(&name, |c| {
                let (c, s) = walk(c, &w);
                sub_shown = s;
                c
            });
            shown |= sub_shown;
        }
        if !words.is_empty() && !shown {
            cmd = cmd.hide(true);
        }
        (cmd, shown)
    }
    walk(cli, "").0
}

/// What reaches a command, as `gp self commands` gives it: each row's
/// `by` and `at`, and whether it makes the command public.
pub(crate) fn of(command: &str) -> Vec<serde_json::Value> {
    REACH
        .iter()
        .filter(|r| r.command == command)
        .map(|r| serde_json::json!({"by": r.by.word(), "at": r.at, "public": r.by.public()}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeSet;
    use std::path::Path;

    /// The repo's root, which every row's file is read from.
    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
    }

    /// The ladders' code: the ladders themselves (gp_mcp::ladders, whose
    /// rungs' `also` name commands), `next`, a theme's ladder, the
    /// journeys and the row steps, whose `cli` lines name the commands a
    /// step runs.
    const LADDERS: &[&str] = &[
        "crates/gp-mcp/src/ladders.rs",
        "crates/gp-theme-cli/src/ladder.rs",
        "crates/gp-theme-cli/src/theme_ladder",
        "crates/gp-cli/src/theme_ladder",
        "crates/gp-cli/src/next",
        "crates/gp-cli/src/steps.rs",
        "crates/gp-cli/src/journeys",
    ];

    /// The page: its server's code (the mechanic page's routes and gp
    /// serve's), and the pages' scripts and HTML.
    const PAGE: &[&str] = &[
        "crates/gp-cli/src/mechanic/",
        "crates/gp-theme-cli/src/theme_pose_editor.rs",
        "crates/gp-cli/src/serve/",
        "crates/gp-web",
        "mechanic/",
        "editor/",
        "scripts/web/public/",
    ];

    /// What a person reads to set gp up and run it.
    const PERSON: &[&str] = &[
        "AGENTS.md",
        "README.md",
        ".mcp.json",
        "crates/gp-mcp/src/server.rs",
        "plugin/agents/porter.md",
        "plugin/commands/port.md",
        "site/src/content/docs/install.md",
        "site/src/content/docs/registry.md",
        "site/src/content/docs/host-your-own.md",
        "site/src/content/docs/improve.md",
        "docs/host-your-own.md",
        "docs/loop.md",
        "docs/modules.md",
        "docs/search.md",
    ];

    /// Whether a public reach may be shown by this file. An MCP tool is
    /// gp-mcp's code, not gp_run's policy table (which has a row for every
    /// command, so it proves nothing) nor its activity words or asks.
    fn may_show(by: By, at: &str) -> bool {
        match by {
            By::Ladder => LADDERS.iter().any(|p| at.starts_with(p)),
            By::Mcp => {
                at.starts_with("crates/gp-mcp/src/")
                    && !["policy.rs", "activity.rs", "asks", "tests.rs"]
                        .iter()
                        .any(|x| at.contains(x))
            }
            By::Page => PAGE.iter().any(|p| at.starts_with(p)) && !at.ends_with(".test.mjs"),
            By::Person => PERSON.contains(&at),
            _ => true,
        }
    }

    /// A file's words that run or show something: for Rust its code before
    /// its tests, with no comment line; for a script, no comment line.
    fn code_of(path: &str, text: &str) -> String {
        if path.ends_with(".rs") {
            let code = text
                .find("\n#[cfg(test)]\nmod ")
                .map_or(text, |i| &text[..i]);
            return code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
        }
        if path.ends_with(".js") || path.ends_with(".mjs") {
            return text
                .lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !(t.starts_with("//") || t.starts_with('*') || t.starts_with("/*"))
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        text.to_owned()
    }

    /// The subcommands of the group a command's words lead to.
    fn subcommands(group: &[&str]) -> BTreeSet<String> {
        let mut at = crate::steps::root();
        for w in group {
            match at.find_subcommand(w) {
                Some(c) => at = c,
                None => return BTreeSet::new(),
            }
        }
        at.get_subcommands()
            .map(|c| c.get_name().to_owned())
            .filter(|n| n != "help")
            .collect()
    }

    /// The string literals of a text, each with where it starts and ends.
    fn literals(text: &str) -> Vec<(usize, usize, &str)> {
        let b = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'"' {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    if b[j] == b'\\' {
                        j += 1;
                    }
                    j += 1;
                }
                let j = j.min(b.len());
                out.push((i, j, text.get(i + 1..j).unwrap_or("")));
                i = j + 1;
            } else {
                i += 1;
            }
        }
        out
    }

    /// Whether a text names a command: `gp` and its words (`gp mechanic
    /// log, pin and problem` names all three), the words as a string
    /// (`"theme pose make"`, a page action's command), or each word as a
    /// string of an argument list (`["model", "questions"]`, `"input-log"
    /// .as_ref(), "generate".as_ref()`).
    fn names(text: &str, command: &str) -> bool {
        let words: Vec<&str> = command.split(' ').collect();
        let (group, leaf) = words.split_at(words.len() - 1);
        let leaf = leaf[0];
        let toks: Vec<&str> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|t| !t.is_empty())
            .collect();
        let siblings = subcommands(group);
        for (i, t) in toks.iter().enumerate() {
            if !t.eq_ignore_ascii_case("gp") {
                continue;
            }
            let mut j = i + 1;
            while toks.get(j).is_some_and(|t| t.starts_with('-')) {
                j += 1;
            }
            if toks.get(j..j + group.len()) != Some(group) {
                continue;
            }
            let mut k = j + group.len();
            while let Some(t) = toks.get(k) {
                if *t == leaf {
                    return true;
                }
                if group.is_empty() || !(siblings.contains(*t) || *t == "and" || *t == "or") {
                    break;
                }
                k += 1;
            }
        }
        let quoted = format!("\"{command}");
        let mut from = 0;
        while let Some(i) = text[from..].find(&quoted) {
            let end = from + i + quoted.len();
            let next = text[end..].chars().next();
            if !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return true;
            }
            from = from + i + 1;
        }
        let lits = literals(text);
        let gap_ok = |g: &str| {
            g.len() < 40
                && g.contains(',')
                && g.chars()
                    .all(|c| c.is_ascii_lowercase() || " \t\n,.()&_:".contains(c))
        };
        for a in 0..lits.len() {
            let fits = words.iter().enumerate().all(|(n, w)| {
                lits.get(a + n).is_some_and(|l| l.2 == *w)
                    && (n == 0 || gap_ok(&text[lits[a + n - 1].1 + 1..lits[a + n].0]))
            });
            if !fits {
                continue;
            }
            if words.len() > 1 {
                return true;
            }
            let before = text[..lits[a].0].trim_end();
            if before.ends_with('[') || before.ends_with(".arg(") {
                return true;
            }
        }
        false
    }

    /// Every command gp runs, as `gp self commands` lists them.
    fn commands() -> Vec<String> {
        let mut out = Vec::new();
        crate::cli_doc::walk(crate::steps::root(), "", &mut |w, c, leaf| {
            if !w.is_empty() && crate::cli_tree::runnable(c, leaf) {
                out.push(w.to_owned());
            }
        });
        out
    }

    #[test]
    fn every_command_has_a_row_and_every_row_a_command() {
        let have = commands();
        let missing: Vec<&String> = have
            .iter()
            .filter(|c| !REACH.iter().any(|r| r.command == c.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "commands with no row in REACH (say what reaches each): {missing:?}"
        );
        let stale: Vec<&str> = REACH
            .iter()
            .map(|r| r.command)
            .filter(|c| !have.iter().any(|h| h == c))
            .collect();
        assert!(
            stale.is_empty(),
            "rows of REACH that name no command: {stale:?}"
        );
        for r in REACH.iter().filter(|r| r.by == By::Alias) {
            assert!(
                have.iter().any(|h| h == r.at),
                "{} is an alias of {}, which isn't a command",
                r.command,
                r.at
            );
        }
    }

    /// The test issue 204 asks for: a command reached by nothing that makes
    /// it public fails, and so does a row whose file doesn't show it. A
    /// ladder's row is held to the ladders' code, an MCP tool's to gp-mcp's
    /// tools, the page's to its routes and scripts.
    #[test]
    fn a_public_command_is_reached_where_its_row_says() {
        let mut wrong = Vec::new();
        for r in REACH.iter().filter(|r| r.by.public()) {
            if !may_show(r.by, r.at) {
                wrong.push(format!(
                    "{}: {} can't show a {:?} reach",
                    r.command, r.at, r.by
                ));
                continue;
            }
            let Ok(text) = std::fs::read_to_string(root().join(r.at)) else {
                wrong.push(format!("{}: no file {}", r.command, r.at));
                continue;
            };
            if !names(&code_of(r.at, &text), r.command) {
                wrong.push(format!("{}: {} doesn't name it", r.command, r.at));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Each action the page starts (crate::serve::jobs::ACTIONS) is the
    /// page's reach of its command.
    #[test]
    fn the_page_s_actions_are_its_commands() {
        for a in crate::serve::jobs::ACTIONS {
            assert!(
                REACH
                    .iter()
                    .any(|r| r.command == a.command && r.by.public()),
                "the page's {} runs gp {}, which has no public row",
                a.name,
                a.command
            );
        }
    }

    /// A hidden command's row names a file here that names it (the games
    /// checkout's aren't here to read).
    #[test]
    fn a_hidden_command_s_row_names_a_file_that_names_it() {
        let mut wrong = Vec::new();
        for r in REACH.iter().filter(|r| !r.by.public()) {
            if matches!(r.by, By::Alias | By::Games) {
                continue;
            }
            match std::fs::read_to_string(root().join(r.at)) {
                Ok(text) if names(&text, r.command) => {}
                Ok(_) => wrong.push(format!("{}: {} doesn't name it", r.command, r.at)),
                Err(_) => wrong.push(format!("{}: no file {}", r.command, r.at)),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Issue 276 (from 204): a hidden command has a caller. A row that is
    /// a guide's or a skill's words alone (`Doc`, `Skill`) is no caller;
    /// a hidden command with only such rows fails, unless it is on
    /// [`KEPT`] with why. A row of gp's own must be its code, the repo's
    /// its machinery, a template's its folder; the existing test holds
    /// each file to name the command.
    #[test]
    fn a_hidden_command_has_a_caller() {
        let machinery = |at: &str| {
            at == "justfile"
                || [".github/", ".githooks/", "scripts/"]
                    .iter()
                    .any(|p| at.starts_with(p))
        };
        let mut wrong = Vec::new();
        for c in commands() {
            if public(&c) {
                continue;
            }
            let rows: Vec<&Reach> = REACH.iter().filter(|r| r.command == c).collect();
            for r in &rows {
                let ok = match r.by {
                    By::Gp => r.at.starts_with("crates/") && !r.at.contains("/tests/"),
                    By::Repo => machinery(r.at),
                    By::Template => r.at.starts_with("templates/"),
                    By::Games => r.at.starts_with("games:"),
                    _ => true,
                };
                if !ok {
                    wrong.push(format!("{c}: a {:?} row can't be {}", r.by, r.at));
                }
            }
            let called = rows.iter().any(|r| !matches!(r.by, By::Doc | By::Skill));
            let kept = KEPT.iter().any(|(k, _)| *k == c);
            if !called && !kept {
                wrong.push(format!(
                    "{c}: hidden, and only a guide or a skill names it ({}): delete it, or name its caller",
                    rows.iter().map(|r| r.at).collect::<Vec<_>>().join(", ")
                ));
            }
            if called && kept {
                wrong.push(format!("{c}: has a caller, so it comes off KEPT"));
            }
        }
        for (k, why) in KEPT {
            if !commands().iter().any(|c| c == k) || public(k) {
                wrong.push(format!("KEPT names {k}, which is no hidden command"));
            }
            assert!(!why.is_empty(), "{k} is kept with no why");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// `gp --help` and CLI.md show exactly the public commands.
    #[test]
    fn the_tree_hides_what_no_public_row_reaches() {
        let mut wrong = Vec::new();
        crate::cli_doc::walk(crate::steps::root(), "", &mut |w, c, leaf| {
            if !w.is_empty()
                && crate::cli_tree::runnable(c, leaf)
                && leaf
                && c.is_hide_set() == public(w)
            {
                wrong.push(w.to_owned());
            }
        });
        assert!(
            wrong.is_empty(),
            "hidden when public, or shown when not: {wrong:?}"
        );
    }

    #[test]
    fn a_name_is_found_in_its_forms() {
        assert!(names(
            "run gp mechanic log, pin and problem GAME",
            "mechanic pin"
        ));
        assert!(names("`gp --json loop steps`", "loop steps"));
        assert!(names("command: \"corpus verify\",", "corpus verify"));
        assert!(names(
            "vec![\"model\".as_ref(), \"questions\".as_ref()]",
            "model questions"
        ));
        assert!(names(".args([\"progress\", \"--next\"])", "progress"));
        assert!(!names("the model checks it", "model check"));
        assert!(!names("gp mechanic logs", "mechanic log"));
        assert!(!names("\"corpus verifying\"", "corpus verify"));
    }
}
