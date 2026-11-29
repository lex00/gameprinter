# What the prompts and memory notes ask, and what holds it

Audit of 2026-11-29 (row skills-memory-audit). The owner's words: "anything
relying on skills/session to work right need to be formalized". A rule that
only a prompt or a session's memory note states works only while an agent
reads it and does what it says. Each rule below is held by code (the file
that refuses or checks it) or by a row filed to put it in code.

The prompts are the ones gp's MCP server serves (crates/gp-mcp/src/prompts.rs):
`/gp:port` (port), the porter's brief (porter) and the three skills. The
memory notes are the ones the repo names; the session memory folder itself is
outside what a loop worker may read, so its other notes are row
memory-notes-into-docs.

gp-mcp's test `prompts::tests::every_skill_rule_is_held_by_code_or_a_row`
reads the table: each file named under Held by must exist, each row name must
be a row's name, and every prompt must have a rule here.

Held by is `code` and the files, or `row` and the row's name. Left is what no
code holds yet; for a row, what the code holds now is said there too. When a
row lands, its rule moves to code with the files that hold it.

| ID | From | Rule | Held by | Left |
|----|------|------|---------|------|
| P1 | port | No ROM bytes, lifted art or built game go in any repo, commit or release | code `.githooks/pre-commit` `scripts/romguard/rom_text.py` `crates/gp-cli/src/gate.rs` `crates/gp-cli/src/tool_gate.rs` | |
| P2 | port | A new game keeps the id and title roms scan prints for its ROM, no made-up name | code `crates/gp-cli/src/game_new.rs` | another id needs --own-id, the person naming it (row game-new-keeps-the-roms-id) |
| P3 | port | A landing, a publish or a paid call runs only on the person's YES | code `crates/gp-mcp/src/policy.rs` `crates/gp-mcp/src/lib.rs` | |
| B1 | porter | Never edit a file in a game's folder of the games checkout by hand | code `crates/gp-cli/src/loop_hook.rs` | |
| B2 | porter | Every write, landing or publish goes through gp_run | code `crates/gp-mcp/src/steps.rs` `crates/gp-cli/src/main.rs` | |
| B3 | porter | A game changes only through a gate, dry run first, with its model formatted | code `crates/gp-cli/src/gate.rs` `crates/gp-cli/src/model.rs` | |
| B4 | porter | Ask the person only what they judge by watching, with the clip that shows it | row `worker-ask-needs-a-clip-everywhere` | mechanic::worker_ask_refused refuses an ask with no clip only inside a step |
| B5 | porter | A problem that isn't the row's becomes a row of its own, not a fix in this step | code `crates/gp-cli/src/gate.rs` | the gate holds a patch to its game's folder only; within it, nothing checks the patch against the row |
| E1 | element-extraction | Every number cites the code, by routine name and label | row `inferred-evidence-names-its-code` | gp-model validate.rs check_evidence lets inferred evidence name no ref |
| E2 | element-extraction | Don't ask a person what an element does | row `worker-ask-needs-a-clip-everywhere` | as B4 |
| E3 | element-extraction | The gate refuses a patch that adds a kind with no picture to a game whose kinds all have one | row `gate-refuses-a-kind-without-a-picture` | the skill names a gate rule that neither gate.rs nor docs/gate.md has |
| E4 | element-extraction | Each element's run is kept in a dossier, with a notes log | row `element-run-dossier` | |
| L1 | level-design | Never copy or trace the original's layout | code `crates/gp-cli/src/level_edit.rs` | |
| L2 | level-design | Work on the person's copy, never the game's own folder or a published package | code `crates/gp-mcp/src/lib.rs` `crates/gp-cli/src/level_edit.rs` | |
| L3 | level-design | Keep to what the kit's code rules fix, and verify the stage on the model | code `crates/gp-cli/src/level_edit.rs` | |
| T1 | theme-generation | Only our own files go to an image model, never the original or anything made from the ROM | code `crates/gp-cli/src/theme_generate.rs` | |
| T2 | theme-generation | Every prompt is checked against the words file's deny list before it is sent | code `crates/gp-cli/src/theme_sheet.rs` `crates/gp-cli/src/theme_generate.rs` | |
| T3 | theme-generation | A paid run shows its estimate and cap, waits for the person's yes and stops at the cap | code `crates/gp-cli/src/theme_generate.rs` `crates/gp-mcp/src/policy.rs` | |
| T4 | theme-generation | Never print, log or write the API key | code `crates/gp-cli/src/theme_runway.rs` | |
| T5 | theme-generation | Nothing from the ROM goes into a theme, and a room is built from pieces, never a painted screen | row `theme-holds-no-rom-picture` | theme_look.rs checks ROM data by name only, with no pixel check, and nothing refuses a painted room |
| T6 | theme-generation | Theme work is outside every repo, and the theme ends in the games repo with its pictures in Git LFS, never a repo of its own | row `theme-folder-in-the-games-repo-with-lfs` | refused only for sheets and the kit; nothing checks LFS or a theme folder that is a repo |
| T7 | theme-generation | Every picture and sound role still to draw is reported before the theme is done | code `crates/gp-cli/src/theme_look.rs` `crates/gp-cli/src/theme_look/sound.rs` | |
| T8 | theme-generation | The steps go in order: corpus score, sheet, kit, words, grids, paid art | row `theme-steps-in-order` | gp theme kit and gp theme sheet only warn when an earlier step is missing |
| T9 | theme-generation | Fit never keys by colour distance or resizes by Lanczos | code `crates/gp-cli/src/theme_fit.rs` `docs/theme-kit.md` | the key clears only what floods from the edges; the flood itself keeps a tolerance, which stops at a figure's outline (docs/theme-kit.md) |
| T10 | theme-generation | Never commit the side-by-side shots | code `crates/gp-cli/src/theme_play.rs` | gp theme look play refuses a shots folder or strip inside a git work tree; a shot copied in by hand isn't checked |
| M1 | memory workers-no-rm | A loop worker never runs rm | code `crates/gp-cli/src/serve/runner.rs` | |
| M2 | memory no-midstream-validation | Rows built together are checked once at the end, not each midway | row `batch-rows-hand-in` | |
| M3 | memory pixel-exact-is-situational | Timing differences of a frame don't matter for a theme's pictures | row `memory-notes-into-docs` | the note is in the session memory only; it and the folder's other notes go into docs |
