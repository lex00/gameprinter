# Agent tools over MCP

`gp mcp` serves Game Printer's agent tools to an agent over MCP. It came from game-printer (crates/gp-mcp whole, and gp-cli's mcp.rs) in wave 7 of the port; "In gameprinter" below says what works here and what waits for other commands. The rest of this page is game-printer's, with paths edited; it was written for Milestone 3 there, and its links to pages gameprinter doesn't have (show, point and tell, capture live) mean game-printer's docs/. It began as a research spike and was adopted by the user on 2026-10-28. The roadmap's agent tools are `registry.search`, `template.fork`, `surface.describe`, `model.edit`, `contract.edit`, `assets.generate`, `assets.place`, `run.preview`, `validate` and `build.publish`. This page describes the server and those tools, with three more: `model.refine`, `model.questions` and `show.explain`. The agent skill that went with it is game-printer's docs/agent-skill.md.

The code is `crates/gp-mcp`, with the command in `crates/gp-cli/src/mcp.rs`.

## Run it

```sh
just mosshop
gp assets lift target/mosshop/mosshop.nes -o ~/.gameprinter/work/assets/mosshop --map assets/mosshop.toml
gp mcp --rom target/mosshop/mosshop.nes
```

`gp mcp` speaks MCP on stdin and stdout until stdin closes. It takes no `--json`, since stdout is the MCP channel. An MCP client starts it as a local command; there's no network transport. Its options:

| Option | Default | What it is |
|---|---|---|
| `--repo DIR` | The git work tree of the current directory when it has `templates/`, else the files a released gp carries, else the checkout gp was built from (so a source build started outside any repo, as an agent app starts the plugin's server, still serves); with none of them it exits saying what to install | Where `templates/` and `baselines/` are, and what evidence refs are read against |
| `--work DIR` | `$GP_HOME/work/mcp` | Working copies, and the store validation keeps results in (`DIR/.store`). It must be outside any git work tree |
| `--rom FILE` | Found in `$GP_ROM_DIR` by hash | The original's ROM, for validation |
| `--assets DIR` | `$GP_HOME/work/assets/<model.source>` | Lifted assets, for previews and validation, and copied into a working copy's own `assets/` by its first `assets_place` |

## In gameprinter

The crate came over whole, with these changes: its generator calls go to gp-look (gameprinter's home for game-printer's gp-gen-bevy `present` module), the catalogue no longer describes Super Mario Bros.' area and enemy tables (cut from gp-assets), two tests name Donkey Kong where they named that game, and the check no longer passes `--root` to `gp model check`, which gameprinter's doesn't take. Its 83 unit tests pass.

Many tools run `gp` as a child process; every command they need is in gameprinter:

| Tool | Needs |
|---|---|
| next | `gp progress --next`; with `theme`, `gp progress GAME/THEME --next` |
| registry_search, template_fork, surface_describe, model_edit, contract_edit, run_preview, assets_*, sound_* | gp-mcp itself, `gp model check`, `gp roms scan` |
| watch_start, watch_events, watch_watch, watch_hook, watch_explore, watch_point | `gp watch` |
| watch_detail | `gp watch detail`, over `gp reach` |
| validate | `gp validate`, which picks the check that fits the copy |
| model_refine, model_questions | `gp model refine` (its recording-driven loop), `gp model questions`, `gp input-log generate`, `gp record` |
| game_compare | `gp game compare` |
| moments | `gp interp moments` |
| scene_find, scene_check | `gp scene find`, `gp scene check` |
| search | `gp search` |
| build_publish | scripts/web/build-preview.sh; with `share`, `gp game share` and `gp page build` |
| view_now | the watch session's `inputs.ndjson`, which the watch page of `gp mechanic watch` or `gp mechanic start` writes as the person looks and points |
| screen_show | gp-mcp itself (`gp_mcp::screen`); the game's screen page on gp serve reads what it writes. `gp mechanic screen` is its twin |
| picture_show (pose_show), candidate_show, candidate_propose, picture_approve (pose_approve) | gp-mcp itself (`gp_mcp::picture_tools`, `gp_mcp::pose`); gp serve's `api/poses` routes, `gp theme generate` and `gp theme fit --large` read and write the same records |
| actor_sheet, actor_make, picture_edit, candidate_review | `gp theme pose sheet`, `gp theme pose make` (`gp theme pose clip` with `clip`), `gp theme pose edit` and `gp theme pending say` with `gp theme pose approve`, run through `gp_run` so its rules (a paid call asks first) hold |

tests/mcp.rs (game-printer's, end to end over stdio) runs eleven tests, none ignored: an agent forks Moss Hop, edits it, previews, validates and puts it back; refines a wrong walk speed back from the baselines; replaces and edits the player sprite; brings a pixel editor's save back through assets_export and assets_edit import (gp_run refuses `gp assets open`, which opens an editor on the person's screen); lists and runs any command through gp_run; follows a watch session into bank 1; and builds Moss Hop's preview. Each builds Moss Hop with cc65 and uses made-up bytes only. The default run takes about 25 s; the watch session (about 70 s) and the preview build (about 20 s with gp_web.wasm already built, minutes from cold) run only with GP_SLOW_TESTS=1, as `just test`'s slow lane sets it.

## How it's built

The server is Rust, in the workspace, on `rmcp` 3.8.0, the official Rust SDK (docs/open-questions.md, "Which MCP implementation do the agent tools use?"). It uses only the SDK's server and its stdio transport.

Each tool is a plain function from JSON arguments to a JSON reply (`gp_mcp::tools::call`), so tools test without MCP, and the MCP layer (`gp_mcp::server`) only lists them and wraps replies. Arguments are Rust types whose JSON Schema `schemars` generates, as it does the model's. So a tool's schema and its parser can't disagree.

Work is split by where the code already is:

| Work | Where it runs | Why |
|---|---|---|
| Reading a model and contract, applying edits, the interpreter | In the server, on `gp-model`, `gp-contract` and `gp-interp` | These are library crates, and the edits need the model tree |
| `gp model check` and `gp validate` | `gp --json` as a child process, the same binary | These live in `gp-cli`, a binary crate. A child process gives the CLI's answers and exit codes exactly, records the same runs and metrics, and a crash in a run can't take the server down |

The child's stdin is closed, since the server's stdin is the MCP channel.

The server keeps the recordings its children query open between calls: a `gp query` child asks it over a local socket, and gets the answer a recording opened again would give ([sessions](runtime-protocol.md#sessions)).

A person's server follows the published gp, as gp serve does (`gp_mcp::follow`). It reads stdin itself, through its own transport for the SDK, so it knows what of the client's it holds. When a request comes while no call runs, nothing else of the client's is read and waiting, nothing it sent is unwritten, and `$GP_HOME/bin/gp` names another file than when this build began serving, the process becomes that gp (exec, the same arguments and pid). The request and the client's initialize params go with it in `GP_MCP_RESUME`; the new build serves the session with no handshake, sends `notifications/tools/list_changed` (the server says `tools.listChanged`) and answers the request. So a command or flag published during a long session is callable without restarting it. A loop worker's server stays on the gp its step runs; `GP_MCP_NO_RELOAD=1` keeps any other on its build. Each person's server writes `work/loop/mcp/PID.json` (its start, the build it runs and since when, whether it follows), and `gp loop health` reads it: OK on the published build or moving at its next call, a PROBLEM with its pid and start when it is on an older gp and won't move.

## Registering it with an agent

`gp mcp setup` says how to connect an agent: for each of Claude Code, Codex, Cursor, Gemini CLI and VS Code found on the machine (its program on PATH, `code` for VS Code, or its folder in the home; every one when none is), whether gp is connected there already (for Claude Code, the gp plugin installed, a server named gp in the account's `.claude.json`, for every project or for the checkout alone, or in the checkout's own `.mcp.json`) and the line that connects it. `--harness claude|codex|cursor|gemini|vscode` picks one, and `--write` with it makes the connection after printing what it writes: Codex gets `[mcp_servers.gp]` at the end of `~/.codex/config.toml`, Cursor gets `mcpServers.gp` in `~/.cursor/mcp.json`, Gemini CLI `mcpServers.gp` in `~/.gemini/settings.json`, VS Code `servers.gp` with `"type": "stdio"` in its user `mcp.json` (`~/Library/Application Support/Code/User` on macOS, `~/.config/Code/User` on Linux; what else a file has is kept), and Claude Code runs its own `claude mcp add --scope user gp -- GP mcp`. A config already naming gp is left as it is. The gp in the line is gp on PATH, else `~/.gameprinter/bin/gp`, else the gp running. On Claude Code the plugin is the shorter road: `/plugin marketplace add lex00/gameprinter`, then `/plugin install gp@gameprinter`.

Claude Code's account is the one `CLAUDE_CONFIG_DIR` names when it is set (its plugins under that folder, its servers in `.claude.json` there), else `~/.claude` and `~/.claude.json`: a session signed in as another account reads only that account's. The gameprinter checkout has a `.mcp.json` that starts `gp mcp` through `plugin/bin/gp`, so a session there has gp's tools once Claude Code is allowed to start the project's server. `gp loop health` run by hand ends with one line on this session's agent (GitHub issue 186): OK when the call came through `gp_run`, or when the account or the checkout has gp; a PROBLEM when neither has, with the line that connects it.

gp is used through an agent, so gp says when none is connected. Every client that starts a session with `gp mcp` is kept in `$GP_HOME/agents.json` (its name and version from `initialize`, the gp serving it, when, and whether it was a loop worker's; `gp_mcp::clients`). A client on protocol 2026-07-28 sends no `initialize`: it is kept from its first request (any tool, prompt or resource request; its name and version from the request's `_meta` clientInfo, else "an MCP client"), and a session open for long is kept again at most once an hour, so the loop's workers and a session open all week count. Before this, those clients were never kept and the page said none had connected while they used gp all day. While none connected in the last week:

- `gp self check`'s first line after the home is `missing an agent`, with which agents the machine has and the line that connects the first one found, and each kind of work says it needs one. Once one connected it says which, its version, how long ago and the gp it ran.
- A command run by hand in a terminal prints `gp: gp works through your agent, and none has connected to gp mcp this week; run gp mcp setup to connect one` on stderr, at most once a day (the time is kept in `$GP_HOME/agents-nudged`). It doesn't come with `--json`, when stderr isn't a terminal, for `gp mcp`, `gp self`, `gp worker` or `gp help`, in a loop worker (`GP_STEP`), in a gp another gp started, on a home in the temp folder, or with `GP_NO_HINTS=1`.
- The screen page of `gp serve` shows the same line over the screens (`no_agent` in its `api/session`).

### Hooks for the other agents

Claude Code gets gp's [hooks](plugin.md#the-hooks) from the plugin. The two that run the search ([search](search.md#the-hooks-that-ask-it)) reach another agent as far as its own hooks allow (GitHub issue 344). `gp mcp setup --harness NAME --write` adds them beside the connection, keeping what the file has:

| Agent | On each prompt | Before an issue on gp's repo | Where | What it needs |
|---|---|---|---|---|
| Codex | Yes, `UserPromptSubmit` | Yes, `PreToolUse` on `Bash` | `~/.codex/hooks.json` | The person trusts them once in `/hooks`; until then Codex skips them |
| Gemini CLI | Yes, `BeforeAgent` | Yes, `BeforeTool` on `run_shell_command` | `~/.gemini/settings.json` | Nothing |
| Cursor | No: `beforeSubmitPrompt` can stop a prompt and add nothing for the agent | Yes, `beforeShellExecution`. The second try asks the person, since Cursor wants a decision | `~/.cursor/hooks.json` | Nothing |
| VS Code (Copilot) | No: what a command hook on a prompt prints is dropped | Yes, `PreToolUse` | `~/.copilot/hooks/gp.json` | Nothing |

Each runs `gp loop hook EVENT --agent NAME`, which answers in that agent's form. The forms are from each agent's hook docs as read on 2026-12-22; the tests hold what gp writes and answers, and no run inside the four apps has been made. Cloud agents and any other MCP client get no hook.

What only the instructions can carry: for Cursor and VS Code, to search before saying gp can't do a thing; for all four, the rule against a hand edit in a game's folder, the stop on an unused yes and the session's start.

Any MCP client can launch it as a command. In a config file of the form `claude --mcp-config` reads, name the server `gp`; its tools are then `mcp__gp__*`:

```json
{"mcpServers": {"gp": {"command": "/path/to/gp", "args": ["mcp", "--repo", "/path/to/gameprinter"], "env": {"GP_HOME": "/home/me/.gameprinter"}}}}
```

`gp serve` writes this file itself for the agent it starts on a point-and-tell request, and lets that agent call `mcp__gp` and nothing else.

## Prompts and resources

So every agent reads the same words, the server serves the gp plugin's own files as MCP prompts, and each as a resource too (`text/markdown`), for clients that read resources and not prompts (crates/gp-mcp/src/prompts.rs). They are built into the server from plugin/ (the skills from `skills/`, which `plugin/skills` and `.claude/skills` link to), so there is one copy of each.

| Prompt | Resource | The file | Arguments |
|---|---|---|---|
| `port` | `gp://commands/port` | `plugin/commands/port.md`, what `/gp:port` says | `target`: the game's name or the ROM's path, for its `$ARGUMENTS` |
| `porter` | `gp://agents/porter` | `plugin/agents/porter.md`, the brief for one step of a port | `game`, `row`, `step`, named in a last line |
| `element-extraction` | `gp://skills/element-extraction` | the skill | none |
| `level-design` | `gp://skills/level-design` | the skill | none |
| `theme-generation` | `gp://skills/theme-generation` | the skill | none |
| `character-poses` | `gp://skills/character-poses` | the skill | none |

A prompt is the file without its front matter, as one user message; its description is the front matter's. A resource is the whole file. `prompts/get` with a name there isn't refuses with the names there are. The instructions name every prompt and say when to read a skill.

## Working copies

A working copy (in what the person reads, "your copy") is a template's files copied for the agent to change. A template is a game's folder holding `template.toml` and a model and no ROM data ([templates](templates.md)); every ported game's folder is one, but `template_fork` and `registry_search` see only the folders under the repo's `templates/` today. A tool never writes to the repo. `template_fork` copies a template's files into `<work>/<copy>/`, and every other tool names that copy. A copy's name is a name in the model path grammar (letters, digits and `_`), so it can't reach outside the work directory. Evidence refs are read against `--repo`, so a copy outside the repo still passes `gp model check`.

## Names

MCP allows dots in tool names, but some clients allow only letters, digits, `_` and `-`, so each tool is the roadmap's name with `_` for `.`: `surface.describe` is `surface_describe`.

## Results and errors

Every reply is a JSON object, sent as the result's `structuredContent` and also as its text, for clients that read only text. A tool that shows pictures (the picture and candidate tools, `actor_sheet`, `picture_edit`'s region, `screen_show` and `run_preview` with `picture`) sends each after the text as MCP image content (`type: image`, a PNG), with a text line before it that names it (GitHub issue 182).

Every reply over MCP also carries `next_step`, the loop's next step (crates/gp-mcp/src/next_step.rs): `{"id", "who", "says"}`, and the result's last text item, after the JSON's, is the line `NEXT STEP ID (WHO): SAYS`. A worker the runner started (`GP_STEP`) is given its own step. Any other caller gets `next`'s step for the game or copy the call named (`game`, `args.game` of a gp_run, or `copy`), or for the one opened last. The tool `next` gives its own answer's step. When `next` can't answer, `id` is null and `why` says why. Two agents on the same home are given the same step, and its id is the one a write cites as gp_run's `step`.

| What happened | Reply |
|---|---|
| The tool did what was asked | `isError` false |
| A check ran and failed (`gp validate` exit 1, `gp model check` exit 1 inside `validate`) | `isError` false, with `ok` false. A failed check is a result |
| An edit was refused: it doesn't parse, or `gp model check` fails on it (exit 1) | `isError` true, with `ok` false, `written` false and the `problems`. Nothing is written |
| Arguments that don't fit the schema, a missing working copy, or a `gp` run that exits 2 | `isError` true, with `error`, the message |
| A tool that doesn't exist | A JSON-RPC error, -32602 |

Each tool carries the MCP annotations. `readOnlyHint` marks the tools that leave the working copies as they are (`validate` still keeps its results in the store), and `destructiveHint` the ones that may replace a working copy's files. Nothing reaches outside the machine (`openWorldHint` false).

## The tools

The server's instructions (`gp_mcp::server::INSTRUCTIONS`) are under 520 words (GitHub issues 183, 253, 332 and 381). They begin with the rule to ask gp first (`gp_mcp::server::ASK_GP_FIRST`, GitHub issue 344): "Before you say gp can't do a thing, and before you build or file one, call search: it answers with the tool and the passage." Then come what gp is and what a port is, a numbered start, every named tool by the job to reach for it (learning gp and seeing the game played, playing a game on scripted input, comparing two builds, a new original, a number to tune, a frame to see, pictures, sound, a ROM's code), how to work by the kind of game (a game made here is tuned by playing with no runner, a remake plays the earlier build first, a port follows the port prompt; GitHub issue 381), the rule that only a paid call and a publish ask first (wait with `next` and `wait_s`, then call again with the `ask_id`), ask the person only about a look with its clip, the rule for tuning by playing (change the copy only, commit on the person's keep, GitHub issue 332), how a change lands in the one sentence every agent-facing place quotes (`HOW_A_CHANGE_LANDS`), and the prompts. The numbered start is one sentence, `gp_mcp::server::START`, which the instructions, AGENTS.md, `/gp:port` and the porter's brief quote word for word: "Start every session, before you plan or write anything: 1. call orient (in a shell, gp orient) with the game at hand: it says what gp can do and how to work on this kind of game, and plays it; 2. call next for where the work stands and its next step; 3. run gp loop health through gp_run and fix each PROBLEM it names; 4. read the guide orient names, or the skill for the work, before you start it." Tests hold the count, the rule's place, the start in every entry, and that no entry names a call gp_run refuses (`server::tests`). The rest is in the tools' descriptions, the prompts and the skills.

| Roadmap name | MCP name | Status | Backed by | Read-only |
|---|---|---|---|---|
| | `orient` | Built: what gp can do by job, the way of working for the game at hand, the game played on a short input, and what is known to be broken ([orient](#orient)); the server puts it ahead of a session's first answer | `gp orient`, `gp_mcp::orient` | Yes |
| | `next` | Built: where the port of a game stands, the one next step and who does it, other steps, the calls that start an original, tune a number and ask whether gp has a thing (`ways_in`), what runs and anything waiting for the person's yes, with `wait_s` (at most 30 s) to hear a hand-off ([what next](progress.md#what-next)); with `theme` set to `GAME/THEME`, the first unfinished stage of that theme's ladder and its step ([a ROM theme's ladder](progress.md#a-rom-themes-ladder)) | `gp progress --next`, `gp progress GAME/THEME --next` | Yes |
| | `host_your_own` | Built: the road to a registry and a page of the person's own, step by step (a repo, the registry, their namespace, their theme, the check from outside, the public page with `r=`, which adds their themes to its own registry's games, a page of their own), each step's commands for `gp_run` and whether it writes to the outside world, which `gp_run` asks the person's yes for ([host your own](host-your-own.md)) | `gp registry host` | Yes |
| `registry.search` | `registry_search` | Built, the repo's `templates/` and `sources/` | `sources/*.toml`, each `template.toml` and model, `gp roms scan`, and the mechanic index (`gp_mcp::registry::mechanics`, [originals](originals.md#the-mechanic-index)) | Yes |
| `template.fork` | `template_fork` | Built, local templates only | Copies `templates/<name>/` | No |
| `surface.describe` | `surface_describe` | Built, the whole model | `gp-model` (facts, evidence), `gp-contract` (levels) | Yes |
| `model.edit` | `model_edit` | Built | `gp_model::path`, `Model::to_toml`, `gp model check` | No |
| `contract.edit` | `contract_edit` | Built | `gp_contract`, `gp model check` | No |
| `assets.generate` | `assets_generate` | Built: deterministic generators, a consistency critic on every candidate, progressive generation across slots. No image model | `gp_mcp::generate`, `gp_mcp::critic`, `gp_mcp::progressive`, then `assets_place`'s checks | No |
| `assets.place` | `assets_place` | Built, tiles and palettes slots ([stubs](stubs.md)) | `gp-assets` (pack), `gp-interp` (state digests), `gp model check` | No |
| `assets.edit` | `assets_edit` | Built ([sprite editing](sprite-editing.md)): deterministic semantic ops on the frames of an entity's sprite set or on its palette, or on a level tile kind's picture or background palette (`tile`), gated on the model knowing the sprite, drawn into the recorded frames with readability against their backgrounds, proposals, accept and reject, undo, redo, resize | `gp_mcp::sprite_ops`, `gp_mcp::sprite_set`, `gp_mcp::ready`, `gp_mcp::contexts`, `gp_mcp::scene`, `gp_mcp::edit_log`, `gp_mcp::resize`, `gp_mcp::tile_edit`, the critic, then `assets_place`'s checks | No |
| `assets.history` | `assets_history` | Built: a copy's art edits with their status and who decided | `gp_mcp::edit_log` | No |
| `assets.export` | `assets_export` | One entity's whole sprite set for an external pixel editor, by the image format config: a sheet or frame PNGs, the editor's palette file and the sidecars; `assets_edit`'s `import` brings the saved folder back | `gp_mcp::exchange` | No |
| `sound.banks` | `sound_banks` | Built: the APU synthesizer's voices and every SF2 and SFZ in the bank folders, each patch with a one-second preview WAV ([sound](sound.md)) | `gp_sound::banks`, `gp-sound-bank` | Yes |
| `sound.describe` | `sound_describe` | Built: a copy's songs and effects, their instruments, roles and targets, origin, confidence, bindings and readiness | `gp_sound::song`, `gp_sound::edit::readiness` | Yes |
| `sound.edit` | `sound_edit` | Built: deterministic ops on songs and the sound bank mapping, gated on readiness, with before and after clips, proposed to the person by default and written on their ACCEPT, history, undo, and a theme's restyled-audio layer. A large-art theme's sound for a role, or a further take of one, is proposed through `gp_run` with `gp theme sound propose DIR --role ROLE --wav FILE` (below) | `gp_sound::edit`, `gp-sound-bank`, `gp_mcp::sound_proposal` | No |
| `sound.preview` | `sound_preview` | Built: the copy in the interpreter on a baseline's input, its music and effects cued as the game cues them, into a WAV | `gp-interp`, `gp_present::sound`, `gp_sound::player` | Yes |
| `run.preview` | `run_preview` | Built; with `picture` the last frame as an image | `gp-interp`, `gp_present::raster` | Yes |
| `validate` | `validate` | Built | `gp model check`, `gp validate --runtime interp` | Yes, besides its result cache |
| `build.publish` | `build_publish` | Built: the interpreter preview, and with `share` a page others can open, checked, with its link and the publish step | `scripts/web/` ([web.md](web.md)), `gp game share`, `gp page build` and `gp page deploy`. A playable link on localhost comes from `gp host` ([host.md](host.md)) | No |
| `model.refine` | `model_refine` | Built: records the source's baselines, then `gp model refine` on the copy ([mechanics](mechanics.md)) | `gp record`, `gp model refine` | No |
| | `game_compare` | Built: an earlier build and its remake played on one input, and the first frame each named value parts ([originals](originals.md#a-remake-of-an-earlier-build)). To fit a number: `gp_run` with `gp model refine --against-game` | `gp game compare` | Yes, besides a module it builds |
| `model.questions` | `model_questions` | Built: lists the copy's questions and writes chosen answers | `gp model questions` | No |
| | `moments` | Built: the game's own moments in a recording of a game (`run` is the game; no capture run needed: the copy the page keeps in `$GP_HOME/work/serve/GAME/moments/`, else found by gp serve's moments route when it runs, else `gp interp moments` with `gp mcp --rom`) with what the model does at each, and the one the person's words name (`said`, with `frame` for "this one") in `found` ([moments in words](point-and-tell.md#moments-in-words)) | `gp interp moments`, `gp_interp::moments::find` | Yes |
| | `watch_start` | Built: a watch session on a ROM, run in the background ([watching stage 0](watch.md)) | `gp watch start` | No |
| | `watch_events` | Built: a session's events after a `seq`, by kind, waiting up to 30 s for new ones while it is written | `gp-capture`'s reader on the session's file | Yes |
| | `watch_watch`, `watch_hook` | Built: the session's recipes run again with addresses watched or instructions hooked through the cartridge shim, the hits as `watch` and `hook` events | `gp watch rerun` | No |
| | `watch_detail` | Built: L3 for a window of a recipe, as `gp reach --detail` gives it | `gp watch detail` | Yes |
| | `watch_explore` | Built: another search in the session, in the background | `gp watch explore` | No |
| | `watch_point` | Built: the sprites under a box at a frame and the routine that wrote each | `gp watch point` | Yes, besides the point it logs |
| | `view_now` | Built: what the person's watch page shows and the last point | The session's `inputs.ndjson` | Yes |
| | `screen_show` | Built: sets what the game's screen shows (a clip at a frame or live play, the game's own pictures or a theme, side by side, on top at a transparency, the difference or the model alone) and reads back what it shows, the person's own choice included ([the screen](mechanic-page.md#the-screen)); with `picture` the page sends a picture of its two screens, returned as an image | `$GP_HOME/work/serve/GAME/screen-ask.json`, `screen-shown.json` and `screen-frame.png` | No: it writes the ask |
| | `picture_show` (`pose_show`) | Built: one picture of a theme as the pose workspace shows it: its record (prompt, model, references, recipe, picked candidate, approved) and every candidate with its round, model, credits and outline score, one whose picture `gp theme pose prune` took marked `pruned`, each proposal's review (`reviews`) and an open Request changes note (`review_note`). A pose that composes its prompt from the theme's layers shows the composed prompt, and `approved_differs` compares that with the words that made its approved picture ([the pose editor](mechanic-page.md#the-pose-editor)). Images: the three pictures the stage draws, the original, the picked candidate (or `sha256`'s) and that candidate as the game draws it | `$GP_HOME/work/theme-runs/GAME/THEME/poses/` | Yes |
| | `candidate_show` | Built: one candidate's line and its review, with the picture's original, the candidate, the candidate as drawn, its raw output when gp snapped it to the theme's palette and grid, and the outline as images | The run's `poses/CELL.candidates.jsonl` and pictures | Yes |
| | `actor_sheet` | Built: `gp theme pose sheet` for an actor or named poses, the sheet returned as an image | `gp theme pose sheet` | Yes, besides the picture it writes in `$GP_HOME/work/mcp-pictures` |
| | `actor_make` | Built: `gp theme pose make` with the spec given inline, or with `clip` `gp theme pose clip`: one pose drawn as a clip from a video; a dry run unless `dry_run` is false, and then a paid call asks the person first | `gp theme pose make` through `gp_run` | No |
| | `picture_edit` | Built: `gp theme pose edit`, one region of a pose's or an element's picture changed and the rest kept, the region by boxes, parts or colours of the original; a dry run unless `dry_run` is false, with the region tinted on the picture as an image | `gp theme pose edit` through `gp_run` | No |
| | `candidate_propose` | Built: the agent's proposed candidate, kept in the run's `proposals.jsonl` for the person's review (Approve, Request changes with a note, Reject); it approves nothing | `RUN/proposals.jsonl` | No: it writes the proposal |
| | `candidate_review` | Built: enters the person's answer from chat through the verdict path: approve (`gp theme pending say --approved`, then `gp theme pose approve`), request_changes (`--sent-back` with their note, which the next paid call for the picture adds to its words) or reject (`gp theme verdict give refuse` on the candidate with their words, and no send-back; the pending list and `candidate_show` show it rejected) | `gp theme pending say`, `RUN/verdicts.jsonl`, `gp theme verdict give`, `THEME-src/verdicts.jsonl` | No |
| | `picture_approve` (`pose_approve`) | Built: approves a pose with one of its candidates and locks it, so no later round or fit changes it. A pruned candidate is refused. The record keeps the approved picture's recipe (`[approved_recipe]`: its model and settings, each reference by content, the layers' versions, the call); this tool pastes nothing, so the recipe's paste is the one the pose's kept frame has | `RUN/poses/CELL.toml` | No: it writes the record |
| | `search` | Built: whether gp has a thing and how to reach it, in one call: one query over gp's docs (each section), guides, skills, every command's help, these tools, the quest logs' rows, gameprinter's cached GitHub issues and the theme records' prompts and verdicts, each hit with the passage that says it and the tool or command with when it is used ([search](search.md)) | `gp search`, over the derived index `gp index rebuild` builds | Yes, besides rebuilding a stale index |
| | `gp_commands` | Built: every gp command by group, with its road and rule; one command's help and the JSON Schema of its arguments; a search of the help ([every command](#every-command)) | `gp self commands` | Yes |
| | `gp_run` | Built: runs any gp command by its words, with arguments as JSON, under the rules below ([every command](#every-command)) | the gp serving MCP | No |
| | `scene_find` | Built: a scripted scene of a ported game drafted from the code one clip of its corpus ran: the routine, the actors, the steps with their `pc`, frame and the address each value is read from, and the draft as `scenes.NAME` in `toml` ([scripted scenes](scripted-scenes.md#the-mcp-tool)). It writes nothing | `gp scene find` | Yes |
| | `scene_check` | Built: a model's scene held to one clip of the game's corpus, each step's frame in the original beside the model's, the first that differs in `first_off` ([scripted scenes](scripted-scenes.md#checking-a-scene)) | `gp scene check` | Yes |

Every call shows on the person's page. A `gp_run` call and every named tool's call but `next`, `gp_commands` and `watch_events` (which an agent repeats to follow along) write one plain line to the agent's log the page's side panel shows, for the game the call names (its `game`, `template` or `run`, else the game whose page was opened last): a few words saying what the agent did, from a table of plain phrases for the commands and tools a person's journey uses (`Scored the game's tests`, `Checked the model`, `Copied a template`), else `Ran` and the command path (`Ran corpus reduce`), never the command's help; then how it ended (done, done with a check that failed, refused or failed with the first short reason in its errors cut to about 80 characters, stopped at its time limit) and how long it took: `Scored the game's tests: done, 41 s`, `Looked up the game's tests: failed (no such game), 0.1 s`. A call that waits for the person's yes says `Asked to publish the game: waiting for your yes`, and one they said no to, `Asked to publish the game: you said no`. The line's record keeps the command path or tool name as `command`, for the JSON and the page's hover, not in the sentence. The page shows each line's time in the person's own time zone; the file keeps it in UTC. The line goes to the mechanic open on the page (`$GP_HOME/mechanics/GAME/current`), else to a topic named `agent`, in `watch/log.ndjson`, the file `gp mechanic log` writes (crates/gp-mcp/src/activity.rs). No argument's value but the game's name and none of the output goes in. A call still running after 3 s also writes a line saying so and a record, `$GP_HOME/work/runs/ID.json`, which `next` reports in `running` and the page's status line shows until the call ends. A `gp_run` that writes counts a change for its game (`$GP_HOME/work/serve/GAME/changes`), which `next` gives as `changes` and the page uses to refresh what it shows.

A call that carries a `progressToken` in its `_meta` gets `notifications/progress` every second while it runs (`progress` 1, 2, 3, ...), with how long it has run as the message. Until 2026-11-13 every tool also took a `run`, a capture run to log the call in; nothing made a capture run any more, the log above replaced it, and the argument was removed.

When the person points at the screen on their page and says what's wrong, it reaches the agent as their turn in the talk of the mechanic open there, with a `point` (the recording, the frame, the box, its label, the choice and what is under it) ([mechanic page](mechanic-page.md)). The agent hears it with `next` and `wait_s` (at most 30 s; gp_run refuses `gp mechanic wait`, which waits with no limit), reads it with `gp mechanic show GAME MECHANIC`, which prints where they pointed, and answers with `gp mechanic say`, both through `gp_run`. The `requests` tool, which read the same requests from a capture run, was removed on 2026-11-13.

### orient

What gp can do, shown and not only told (GitHub issue 381). On 2026-12-24 an agent asked to learn gp spent 90 seconds, ran nothing, and then worked most of a day on wrong ideas of it; the instructions already told it to call `next`, to search and to read the guide. `orient` answers in one reply, and the server gives it without being asked.

| Part | What it gives |
|---|---|
| The jobs | What gp does, one line each with its tools and commands: play a game on scripted input, record play, compare, refine, make a game, change it while the person plays, pictures, sound, share, port a ROM, ask gp. The list is `gp_mcp::orient::JOBS`; tests hold each name to a tool the server lists, a command of gp's tree and a heading of the docs |
| The way of working | For the kind of game at hand, with the one guide to follow and whether the runner is part of it. A port (its folder has a `roms.toml`): the port prompt and `next`. A game made here: tuned by playing, with no runner ([originals](originals.md#tuning-it-by-playing)). A remake of an earlier build (`earlier`): the earlier build is played first and is the thing to match |
| The game played | Its assets are built from `authored.toml` and its own code into its module when they are missing, then it is played on its first baseline, or 300 frames with nothing held, and its level, counters and rules' states are read back, with a picture when `run_preview` can draw the copy. The reply names the commands that did it. For a remake both builds are played |
| Where the person plays it | The game's PLAY page on the gp serve running for this home (`/start/?copy=new/NAME&tab=play`). When it plays the game, `orient` makes that link work itself: it links the game's folder among the copies when no copy has its name and builds it for the page the quick way (`build_publish` with `tuning`), in the reply when asked for and behind it when carried on another tool's answer. Once it plays there, the reply starts with that link and the instruction to write it to the person first (`0_say_first`). With no gp serve it says so |
| What is broken | The open GitHub issues of the cache `gp index rebuild --issues` fills whose text has a line `Use instead: ...`, left out for a kind of game an `Affects:` line doesn't name |

The game is `copy` (a copy's name), `dir` (a folder with a `model.toml`), or the game in the folder the session started in: that folder, or the one folder under it that holds a model. `play: false` leaves the play out.

The guides are carried in gp itself (`gp_mcp::orient::GUIDES`), since a session opened in a game's folder has no checkout to read them from: the trial session of 2026-12-24 looked for `docs/originals.md` on disk and didn't find it. For a game made here and for a remake the reply gives the two sections to follow in full ([tuning it by playing](originals.md#tuning-it-by-playing) and [a remake of an earlier build](originals.md#a-remake-of-an-earlier-build)). `guide` reads any other in place of the rest: a doc whole (`docs/originals.md`) or one section (`docs/originals.md#model-baselines`); in a shell, `gp orient --guide NAME`.

| When | What a reply carries ahead of its own answer |
|---|---|
| The first tool call of a session, whichever tool | All of it, with the game at hand played. The play waits at most 100 s for a first build; past that the reply says to call `orient` |
| Every `next`, the 25th call since, or a call after 20 minutes with none | A short form: the jobs by tool and the three ways in a sentence each. The server isn't told when a client summarizes its context, so it says it again |
| A loop worker's server | Nothing: its brief is its work |

It comes under the key `0_read_this_first` of the reply's JSON, which sorts ahead of the tool's own keys, so it is the first thing in the text too; the picture of the game played is the reply's first picture. From a shell, the first gp command of an agent's session (one whose environment names a session, such as `CLAUDE_CODE_SESSION_ID`) prints the jobs and the way of working on stderr once, without the play, and names `gp orient`; the note that it was shown is `$GP_HOME/work/oriented/SESSION`.

The search answers the same questions (`gp_mcp::orient::WAYS`, GitHub issue 383): what gp can do, the way for a game with no ROM, recording and refining, and a remake are entries of kind `way`, each given whole and ahead of the pages that share its words.

A folder gets the server from its own `.mcp.json` (GitHub issue 389): `gp game new` and `template_fork` write one into a new game, and `gp mcp setup --here [DIR]` into a game moved to a repo of its own or a games checkout. It looks for gp where it is installed, so any session opened there has the tools, whatever account it is signed in to, with no plugin. Claude Code asks the person once whether to use a folder's servers.

### template_fork

| | |
|---|---|
| Input | `template`, a directory under `templates/`; `copy`, the new working copy's name |
| Output | `copy`, `template`, `dir`, and `files`, the files copied |
| Errors | No such template; the copy exists; a name that isn't a path name |

A template's manifest, `template.toml` ([templates.md](templates.md)), declares its source by hash and its extraction recipe, and is copied with the rest. What else a template holds (scenario tests, change recipes) is still open in Milestone 3. A commercial-game template ships with empty slots (AGENTS.md), so forking one should run `gp template extract` on the user's ROM from `$GP_ROM_DIR` into the copy's own assets; today `template_fork` copies the files and validation reads the assets `gp assets lift` wrote (open-questions row, M3).

#### A new game from nothing

A person can also start a game from nothing, not from a template. There is no tool of its own: the agent runs `gp game new NAME --empty` through `gp_run` (`{"command": "game new", "args": {"game": "NAME", "empty": true}}`), as the page's MAKE A NEW GAME does when the person picks Nothing. It writes the smallest game that builds, validates and plays on the page into `<work>/NAME/`, where `template_fork` puts a copy: one stage of floor, a player that walks, runs and jumps, a goal, its own pictures drawn as plain shapes (`tiles.pix`), no sound, and a level kit. It builds the game's assets from its `authored.toml` and writes the new-game journey's record, so `next` answers for it as for any copy (from the step See it play). Every other tool then names it as a copy: `surface_describe`, `model_edit` for a new element, `run_preview`, `validate`, `build_publish`, and through `gp_run` `gp level edit`, `gp theme look new` and `gp game share`.

### surface_describe

| | |
|---|---|
| Input | `copy` |
| Output | `model`: the model's header only (name, title, source, schema, extensions, view, systems, start level). `input`: the device and actions. `entities`, `levels`, `rules`, `counters`: their names. `slots`: the slot catalog ([stubs](stubs.md)), each slot's kind, role, `from`, item roles, shape, the entities that draw from it, whether the simulation reads it, its contract level, status and provenance, and the checks a replacement must pass. `contract`: the default level, each rule with its `index`, and `facts_by_level`. `facts`: every fact by concrete model path, with its `value`, the `level` that governs it, the `tolerance` of a metric level, the `rule` that sets it, and its `evidence` (key, source, confidence). `versions`: the version of `model.toml` and `fidelity.toml` as read, the `base` a write starts from |

On Moss Hop that's 95 facts (about 17KB of JSON), and the tool list is about 10KB. Today it describes the whole model. A template's change recipes come with it as `recipes` (the copy's `AGENTS.md`, up to 64 KB) and its scenario tests as `scenarios` (name and description of each entry in `scenarios.toml`). The modification surface proper is still to do. It will lead with the parts a template invites changes to, and the tool will keep the full list behind an option.

### model_edit

| | |
|---|---|
| Input | `copy`; `edits`, each a concrete model `path` with a `value` or `remove: true`; optionally `evidence` (`source`, `confidence`, `note`, `refs`) to record for every path set; optionally `base`, the version of `model.toml` the edit starts from |
| Output | `ok`, `written`, `changes`: each change by model path with `old` and `new`, from `gp_model::diff`, and `evidence_dropped`: the evidence entries a removal left naming nothing, which go with it, and `version`: the file's version now |
| Refused | `ok` false, `written` false, `problems` as `gp model check` gives them; or `moved` (`file`, `base`, `now`) when the file moved underneath |

An edit names one part. A path may name an existing part, a new key in a table that exists, or the position one past the end of a list, which appends. A pattern (`[*]`, a range or a filter) is refused. So is a path into the evidence table or the `model` header. The header names the model and where it comes from, which an edit shouldn't change. Values are JSON, and a table or list is written as JSON too. A fraction is an exact decimal string, as in the model (`"0.1875"`); a JSON float is refused.

All the edits in one call apply to the model's tree in order, then the tree is parsed as a model and written in canonical form (`Model::to_toml`), so the file is always what `gp model fmt` writes and an edit to one fact changes one line. A model in parts keeps its parts: the edit lands in the file the rule gives ([model.md](model.md#a-model-in-parts)). Then `gp model check` runs on the copy, with `--root` the repo and `--assets` the lifted assets when they're there. If it fails, the old files go back as they were.

A write names the version it starts from (GitHub issue 215). The version is `sha256:` and 16 hex digits of the file's bytes. With `base`, an edit to a file that has moved since (another writer changed it) is refused with both versions named, and nothing is written: read it again and retry. Without `base`, the edit starts from the file as the call read it, and is refused the same way when the file moves while the check runs. A failed check puts the old text back only over the edit's own text.

An edited fact keeps the evidence that covered it unless the call gives `evidence`. That's wrong for an agent's own choice, which should be `inferred`; the open question is whether `model_edit` should require it (see "What's left").

### contract_edit

| | |
|---|---|
| Input | `copy`; optionally `base`, as `model_edit`'s for `fidelity.toml`; `ops`, each one of `{"op": "add", "rule": R}`, `{"op": "set", "at": A, "rule": R}`, `{"op": "remove", "at": A}`, `{"op": "default", "level": L}`. A rule is a contract rule as in [the contract format](formats/contract.md). `at` is a rule's position, or a path that exactly one rule has |
| Output | `ok`, `written`, `version`, `rules` (each with its `index`), `default`, and `levels_changed`: each fact whose level changed, with `old` and `new` |
| Refused | As `model_edit` |

The operations apply in order, so a position after a `remove` counts the rules that are left. The contract is written in canonical form and checked with `gp model check`, which checks it against the model, `when` conditions included.

### run_preview

| | |
|---|---|
| Input | `copy`; the input as `frames` (default 60) and `holds` in the baseline syntax (`a@60-70`, `right+b@10-`, a stick `left_x=52@10-60`, the pointer `press=120,88@30-34`: [controls](controls.md)), or `baseline`, one by name: the copy's own (`baselines/NAME.toml`, played from the level it names), else its source's in the repo; `paths`, state paths to read, `*` for every value (default: the frame, the level, the counters, the rules' states and the player's values); `at`, frames to read them at besides the last; `picture`; `theme`, the theme the picture is drawn in |
| Output | `frames`, `state_hash` (the protocol's 8 bytes, in hex), `events` (`frame`, `kind`, `entity`; at most 1,000, and `events_dropped` past that), and `samples`, each a `frame` and its `state` by path; `state_note`, what the default left out, with the other bodies counted by kind; `not_run` (`hooks`, `why`) when the game's own code couldn't be run; with `picture`, `picture` (`frame`, `width`, `height`), `picture_theme` (the theme drawn, or `original`), `picture_note` (what the picture goes without) and the last frame as an image |
| Errors | No lifted assets; a path the interpreter doesn't answer; a stick or pointer the model doesn't declare; a `theme` the copy hasn't got; more than 36,000 frames; more than 1,000 frames in `at`, or one past the end |

State paths are the interpreter's ([the interpreter](interpreter.md#state-by-model-path)): `entities.player[0].y`, `entities.slug[*].x`, `rules.game.state`, `counters.deaths`. Integers and flags come back as JSON numbers and booleans, fixed-point values as exact decimal strings. A baseline's input plays as `gp interp run --baseline` plays it, frame for frame, without the original's lag frames taken out.

A game with hook code of its own plays through its module, the one PLAY uses (`gp game build --tuning`), built when its code changed and reused after. When it can't be built the model plays without its hooks, and `not_run` says which and why.

With `picture: true` the last frame comes back as an image (GitHub issues 158, 182 and 369), as the page shows the game. With no `theme` it is drawn in the first large-art theme of the copy's `themes/` by name (a folder with a look.txt), a perspective or turning view too: the frame `gp_present::art::Painter` gives the page, painted on the CPU by `gp_look::paint` (`gp_look::shown`), at the scale the page draws it, made smaller to stay within 1,536 pixels a side. It differs from the browser's picture within the tolerance of [the two painters](formats/format-v1.md#the-two-painters). A look's scenes, which the page plays over a held game, are not drawn.

`theme` picks another by its folder's name, or `original` for the game's own pictures. Those, and a theme of `theme.toml`'s, are drawn by `gp_present::raster::draw`, the drawing the screen measure uses: the level, its cycling colours, each body's picture and the HUD, without a theme's particles and overlay. A theme over an arcade board's pictures isn't drawn here. `picture_note` says each of these when it holds. When the copy's pictures can't be read, `picture` is null and `picture_note` says why.

### validate

| | |
|---|---|
| Input | `copy`; `baselines`, names of baselines of the model's source to hold the contract to (default: the check `gp validate` picks for the copy, [validation.md](validation.md#the-check-that-fits-a-game)); `scenarios`, to also run the copy's scenario tests; `scenario_names`, to run only some; `targets`, difficulty targets for a changed or new game (`NAME=VALUE`, `NAME=VALUE+-TOL`, `NAME=VALUE+-TOL%`, as `gp validate --target`, [validation.md](validation.md#difficulty-against-a-target)) |
| Output | `ok`, `stage` (`model check` or `validate`), and for `validate`: `check` (`contract`, `port` or `changed`), `also` (`changed` beside the contract for a copy), `why` (the reason in words), `decided_by` (`changed` for a copy, whose changed-game check then decides `ok`), `contract` (for a copy, the contract's own result: `ok`, `exit`, `passed`, `failed`, `says`, "differs from the original, as you changed it" when the change shows), `changed` (the changed-game check: `ok`, `complete`, `well_formed`, `stages`, `failed`, `unchecked`), `port` (the corpus score: `ok`, `state_ok`, `clips`, `exact`, `not_exact`, `fidelity_permille`, and `picture` apart from the state, which decides for an arcade game), `difficulty` (with `targets`: each target held on each stage that measures it, the names no stage measures, and `feel`, which says the feel asked for in words isn't measured), and for the contract `passed`, `failed`, `unexercised`, `failing` (the failed checks), `checks` (every check as `gp validate --json` gives it, with an `example` of what was measured and expected), `unchecked_facts` (a count per level), `recordings`, `subject`, `original`. For `model check`: `problems`. With `scenarios`, `scenarios` holds the run ([host.md](host.md#scenarios)): `ok`, `scenarios`, `passed`, `failed`, `store_object` (the hash of the stored outcome) and each scenario's result, with only its failing expectations |

It runs `gp model check`, then `gp validate COPY --runtime interp` (with `--against` for the baselines named), which picks the check that fits the copy: the contract against the repo's `baselines/<source>` when there are some, with the changed-game check too for a copy (a folder in no git work tree), which then decides `ok`, since a copy may be changed on purpose; a port's corpus score; or the changed-game check alone, which holds a copy with baselines of its own to them ([validation.md](validation.md#a-games-own-baselines)). Results are kept in the server's store, keyed by the model's text among other things, so validating an unchanged copy again is quick.

A check against the model compares the original's run with the model's own numbers, and names the fact that's off. A check against the original compares the two runs, and one change can fail several. With Moss Hop's gravity lowered from 0.25 to 0.1875 the jump fails both ways. The higher jump also kills the player in `finish-level`. From there the game's state and counters part from the original's, as does the level graph.

### registry_search

| | |
|---|---|
| Input | All optional: `query`, words that must each start a word of a template's or source's id, title, description, entity names, roles or mechanics; `platform` (`nes`); `genre`, a model extension name (`platformer`); `roles`, entity roles every result must have (`boss`); `systems` (`platformer.enemies`); `mechanics`, mechanics every result must use, as `role:mechanic` (`enemy:contact.kick`) or a mechanic for any role (`jump.coyote`); `inspired_by`, a template the results took mechanics from; `like`, a template to rank by likeness to; `limit` (default 20) |
| Output | `templates`: for each, `template` (the directory to give `template_fork`), `id`, `title`, `tier`, `platform`, `genre`, `systems`, `roles` (a count per role), `entities`, `levels`, `slots`, `source` (its registry entry, how it's made and the ROM hashes it accepts), `mechanics` (its mechanic index), `inspired_by` (its manifest's provenance: `template`, `took`, `into`, `note`), `taken_by` (the templates whose provenance names it), `similarity` (with `like`: the share of mechanics in common with the example, 0 to 1), `needs` and `ready`. `sources`: registered sources by words and platform, with `rom_present` and the templates that use them. `templates_found` and `sources_found` count before `limit` |

`needs.rom` says whether an accepted ROM is in `$GP_ROM_DIR` (found by `gp roms scan`) or is the one the server was given. `needs.extracted` reports whether lifted assets are at hand: the server's `--assets`, `$GP_HOME/work/assets/<source>`, or where `gp template extract` puts them, and whether their digest is the one the template pins. `ready` is true when assets are there and not contradicted by the pin; `next` says what to do when they aren't. Sources have no model, so a `genre`, `roles` or `systems` filter leaves them out. With `like`, results come most alike first; otherwise a template whose directory or ID the `query` names comes before one that only mentions it. A `mechanics`, `inspired_by` or `like` filter leaves sources out too. An original template ([originals](originals.md)) is `ready` once `gp template build` has written its assets, and `next` says to run it until then. It reads the repo's templates and `sources/nes.toml`.

### assets_generate

| | |
|---|---|
| Input | `copy`; `slot`, a tiles or palettes slot; optionally `entity` (only its sprite's tiles, or its palette); `generator` (`stub`, `shapes` or `recolor`; default `shapes` for tiles, `stub` for palettes); `seed` (default 0); `hue_shift` (for `recolor`); `prompt` and `author` (recorded in the slot's note); `place` (default true); `critic` (`off`, `advise` by default, or `enforce`); `min_score` (default 0.7, for `enforce` and `progressive`); `progressive`, `plan_only` and `tries` (below) |
| Output | `generator` (name, seed, label), `candidate` (a base64 PNG and its `image_size`, or the palettes), `critic` (the review: `critic`, `score`, `pass` and `checks`, each with `name`, `verdict`, `value`, `limit` and `message`; null when `critic` is `off`), and, when placed, `assets_place`'s output. With `enforce`, a review that fails or scores under `min_score` gives `ok` false, `written` false and `stage` `critic` |
| Refused | As `assets_place`: the candidate is held to the slot's shape and the same checks run. A generator that doesn't fit the slot, a `hue_shift` that turns every color back to itself, or an unknown generator is an `error` |

The tool is deterministic and offline, so the same arguments give the same bytes. `stub` draws what `gp assets stub` draws, `shapes` draws a shape per entity role at the sprite's size (a whole sheet is stub tiles with every sprite drawn in), and `recolor` permutes a tiles slot's color indices or turns a palette's hues round the NES color wheel. The first two hold no one's work and are `CC0-1.0`; `recolor` keeps the license of the content it was made from. A whole-slot `stub` records `status = "stub"` and the others `replaced`, with `origin = "generated"`. A generator is a Rust trait (`gp_mcp::generate::Generator`) taking the checked slot and returning pixels or palettes of the right shape, so an image model can be added behind it without touching the checks. `place: false` returns the candidate and writes nothing.

The critic is `gp_mcp::critic::Critic`, a trait taking the candidate in the context of the copy (the palettes, the other sprites of the sheet, the level's backdrop) and returning a review. The one built in is deterministic: shape and size checks, palette coherence, contrast against the backdrop and style against the other art, each with a fixed threshold ([host.md](host.md#critic) lists them). An image model would be a second implementation behind the same trait.

With `progressive: true` the tool fills every presentation slot in an order the catalog implies: palettes first, followed by each tiles slot's base sheet and its sprites by role (player, enemies and bosses, characters, pickups, projectiles, hazards). For each sprite it tries up to `tries` seeds (default 4, at most 16) without placing and reads each review. It places the first to pass with `min_score`, or else the best. `plan_only` returns the order. The reply gives the seed and score of each step, with its problems and whether the simulation was unchanged.

### assets_place

| | |
|---|---|
| Input | `copy`; `slot`, a tiles or palettes slot; optionally `entity`, to replace only what its sprite uses (its tiles, or its one palette); for a tiles slot the image as `file` or `png_base64`, an indexed PNG of the slot's or the sprite's `image_size`; for a palettes slot `palettes`, lists of four NES color numbers from 0 to 63; `license` (SPDX); `origin` (`generated` or `uploaded`); optionally `generator`, `author`, `note`, and `base`, the version of the slot's asset file the placement starts from |
| Output | `ok`, `written`, `slot`, `entity`, `assets` (the copy's assets directory), `file`, `version` (the file's version now), `tiles_changed` or `palettes_changed` (and `shared_with`, the other entities that draw with a replaced palette), `bytes_changed`, `state` (the slot's new entry in `slots.toml`), and `simulation` with `unchanged`, `baselines` (how many ran) and each baseline's state digest |
| Refused | `ok` false, `written` false, `problems`: a wrong size, color index, palette count or color number, pixels past the last tile, a pack that fails, a changed digest, a failed model check; the files and `slots.toml` go back. `moved` (`file`, `base`, `now`) when the asset file moved since the slot was read (or since `base`): nothing is written, and `assets_edit` and `assets_generate`, which place through it, are refused the same way. A simulation slot (or one sharing its asset), a kind other than tiles and palettes, a source with no baselines or a license that isn't an SPDX expression is an `error` |

[stubs.md](stubs.md) gives each step. The copy gets its own `assets/` on first use, and `run_preview`, `validate` and model checks use it from then on. Replacing part of a slot (`entity`) records both licenses (`LicenseRef-own-copy AND CC0-1.0`). Slots filled from the same asset share its file, so a placement updates the state of all of them. `surface_describe` compares each slot's files with the digest `slots.toml` recorded and reports `status` `modified` (with `files_sha256`) when they differ, as after an edit by hand.

### assets_edit

[Sprite editing](sprite-editing.md) is the product doc. Level tiles go through the same tool with `tile` in place of `entity`, not a sibling tool: they share the ops and palette ops, the copy's history and decisions, and the previews and `assets_place`'s checks. A proposal's item is the same `<copy>:<seq>`, accepted and rejected by its number the same way ([sprite editing](sprite-editing.md#level-tiles)).

| | |
|---|---|
| Input | `copy`; `entity`, or `tile` for a level tile kind (its asset map name, `<slot>[<index>]` or its tiles in hex); optionally `slot` (default `tiles`, or the first palettes slot for `palette_ops`); `ops`, run in order on each frame: `recolor` (`pairs`, optional `region`), `flip`, `mirror`, `shift`, `outline`, `fill`, `pixels`, `copy`, `load`, `match_style` (`entity`), `tween` (`from`, `to`: frame ids); `frames` (frame ids, a clip's name, or `all`; default the sprite's own); `pictures` (whole frames by id, rows of indices); `import` (a folder an editor saved into, from `assets_export`); `editor`; `resize` (`[width, height]` in tiles); or `palette_ops` (`color`, `swap`, `hue`, `brightness`, `copy_from`) with `same_role`; `place` (default true; false makes a proposal); `in_context` (default true); `critic` and `min_score` as `assets_generate`; `prompt`, `author`. Or alone: `undo` (with `seq` for an older edit), `redo`, `accept: SEQ`, `reject: SEQ` |
| Output | `readiness`, `contexts` (poses and moments in the baselines), `sprite_set` (its frames and those skipped), `frames` (each edited frame's ops, changed pixels, body checks), `ops`, `pixels_changed`, `ink`, `body`, `checks` (body and `context.readability`), `tiles`, `critic`, `preview` (close-up, base64), `in_context` (`shots`, `readability`, the strip as base64), `after`, `item` (`<copy>:<seq>`), `seq`, `status`, `previews` (files), and when placed `assets_place`'s output and `history`; a palette edit gives `palette`, `palettes_changed`, `shared_with`, `colors`; a resize gives `resize` (`tiles`, `free_tiles`); a tile edit gives `tile` (the kind's facts: slot, index, role, tiles, tiles slot, palette with its role and same-role palettes, where levels draw it, what shares its tiles and colors), `also_changes` (other tile kinds) and `also_changes_sprites`, and `contexts` as `seen` and `baselines` |
| Refused | `stage` `model` with the readiness list when the model doesn't know the sprite well enough; an op whose arguments don't fit, named by its frame and number; a resize without enough free tiles; then as `assets_place`. Undo, redo and accept refuse when the tiles changed since the edit |

### assets_history

| | |
|---|---|
| Input | `copy` |
| Output | `placed`, `undone`, `proposals` (each `seq`, `status`, `entity`, `slot`, `frames`, `ops`, `tiles`, `palettes`, `prompt`, `decided_by`), `waiting` (open proposals) and `next_seq` |

### assets_export

| | |
|---|---|
| Input | `copy`, `entity`, optionally `slot` |
| Input | also `editor`: `pixelorama` (default), `aseprite` or `libresprite`, or `png` |
| Output | `set` (the whole sprite set by the image format config: `dir`, `files`, `frames`, `config`, and `import`, the `assets_edit` call that brings it back); for a sprite whose own frame is a grid of tiles also `image`, `palette_file`, `sidecar`, `image_size`; `readiness`, `open_with` |
| On an arcade copy | `set` holds one PNG a picture code of the entity's board sprites, with `rules` and `proposal`; `assets_edit` with `import` reads a save back with its checks and replies at the `proposal` stage, since the art history can't hold a board sprite's 16 values yet ([sprite editing](sprite-editing.md#arcade-boards)) |

### sound_banks, sound_describe, sound_edit, sound_preview

Music editing is talking to an agent: there's no editor of its own in Game Printer, and no file to take to a tracker since `gp sound export` and `import` were removed on 2026-11-13 ([sound](sound.md), "Editing by asking an agent").

| Tool | Input | Output |
|---|---|---|
| `sound_banks` | Optionally `copy` (its `sound/` folder is searched too) and `previews` (default true) | `folders`, and `banks`: each `name`, `kind` (`apu`, `sf2`, `sfz`), `path`, `license` and `patches` (`name`, `bank`, `program`, `keys` for an SFZ region, `preview` for the first eight) |
| `sound_describe` | `copy`, optionally `slot` and `song` | Each sound slot's songs: `kind`, `origin`, `driver`, `confidence`, `frames`, `loop_frame`, `tempo`, `channels`, `instruments` (`name`, `voice`, `role`, `notes`, `plays_through`), `bound_in_model`, `editable` and `missing`; and the mapping's `mix` and `banks` |
| `sound_edit` | `copy`, `ops` (`remap`, `role`, `transpose`, `tempo`, `mute`, `solo`, `gain`, `swap`; `gp_sound::edit::Op`), optionally `slot`, `place` (default true), `clip_song`, `seconds` (default 8, at most 60), `theme`, `prompt`, `why` (one sentence for the person; default `prompt`), `write` and `confirmed_by_person`; or `undo` | `said` (what each op did), `before` and `after` (WAV clips); proposed: `id`, `proposed`, `waiting` and `next`; written: `history` (`seq`, `depth`) |
| `sound_preview` | `copy`, a `baseline`, or `frames` (default 600) and `holds` | `file` (a WAV in `<copy>/previews/`), `frames`, `seconds`, `cued` (each music change and effect with its frame), `notes` |

`sound_edit` refuses an op that names a song the model doesn't know completely, with `stage` `readiness` and the `missing` list. A song is known completely when capture is 80% sure of it, every instrument has a role and the loop is known, and when it's bound to a level or state (an effect to an event). Ops that change only the mix or remap by role in every song don't need a song to be ready. Every result is checked against the NES's channels; nothing is clamped. An edit writes the copy's `sound/<slot>.songs.json` and `sound/banks.toml` (or `themes/<id>/audio-banks.toml` and the theme's `audio` entry), appends the files as they were to `sound-edits.jsonl`, and `undo` puts them back.

By default `sound_edit` proposes rather than writes, as a picture for the person's theme is proposed (below, "Every command"): the edit is worked out, checked and rendered the same way, then kept in `$GP_HOME/work/proposals/sounds/ID/` (`gp_mcp::sound_proposal`) with the clip song now and with the change (`old.wav`, `new.wav`), the copy's song set and mapping as they were and as ACCEPT writes them. Nothing in the copy changes until the person's ACCEPT on the page's card, which plays both clips. ACCEPT writes the files and a history entry, so `undo` sees it, and PUT THE OLD ONE BACK restores them. A copy changed since the proposal is not overwritten: the proposal turns `stale`. `write: true` keeps the old direct write for callers that had it, and `undo` is one too: both change the person's sound without their ACCEPT, so `gp_mcp::policy::direct_sound_edit` refuses them while the page is open (the card is the yes there) and runs them with no page open only with `confirmed_by_person`. `place: false` still previews and keeps nothing.

### build_publish

| | |
|---|---|
| Input | `copy`; `target`: `web-preview` (default and the only one, the interpreter preview; any other is refused with the list of targets); `out`, a directory outside any git work tree (default `<work>/.publish/<copy>/<target>`, with `share` `<work>/.publish/<copy>/share`); `dry_run`; `tuning` (a game's own code built the quick way, as PLAY on its page does: [how long a change takes](originals.md#how-long-a-change-takes); not with `share`); `fetch_tools`; `from_source`; `share`, with `namespace`, `registry`, `address` and `worker` |
| Output | `ok`, `written`, `out`, `index`, `manifest`, `serve` (a command that serves `out` on localhost). With `dry_run`, the same checks and the manifest without a build. With `share`: `name`, `version`, `registry`, `link`, `check` (the page check's lines) and `publish` (the gp_run call that uploads, which asks first); with `dry_run`, `steps` |
| Refused | `ok` false, `written` false, `stage` (`model check`, `slots`, `share` or `publish check`) and `problems`: the model check fails; a slot's files don't match the digest in `slots.toml`; a slot has no recorded provenance; any slot still holds an original asset of a commercial source; with `share`, gp game share refuses the package (anything of a ROM in it, say) or the page check fails |

A game made here whose built assets are gone from `$GP_HOME/work/assets` gets them built again first, from its `authored.toml` (`gp template build`), here and in `run_preview`; only a port's come from its ROM.

There is no remote and no hosted runtime, so publishing is local: the directory is what a host would serve, and `index.html` plays it. A published gp builds with the page's modules, its scripts and gp-web-prep as they were published with it ([published builds](landing.md#published-builds)), so a game's build compiles nothing of gp and doesn't read the checkout's sources, which may be half way through a change; `wasm.from` in the manifest is then `published`. `from_source: true`, and a gp run from a checkout's `target/`, run the checkout's `scripts/web/build-preview.sh` as a child process, as `just web-mosshop` does, and `wasm.from` is `source`. A game's own code is built from the running gp's kit either way. `manifest.json` (format 0.2.0) holds the template (`id`, `title`, `tier`) and the model's name, SHA-256 and canonical SHA-256 and the contract's. It holds the asset map's digest too, and every slot's `status`, `origin`, `license`, `generator`, `sha256` and whether the simulation or presentation reads it. The rest is the set of asset licenses and the baselines the preview replays, with the SHA-256 of every file in `out`. Format 0.2.0 adds three fields. `parent` names the template the copy came from (`template`, `found`, the SHA-256 of the template's model and contract, and the `content_sha256` of the template's packed files, when the copy's `template.toml` records it in a `[parent]` table). `changes` lists what differs from that template. `model` has the model facts added, removed or changed, as `gp model diff` shows them, evidence aside. `contract_rules` lists the rules added, removed or whose level changed. `contract_set_free` is the paths now at `free` that weren't, and `slots` is every slot that is no longer original. `wasm` gives the preview module's size and whether `wasm-opt` shrank it. A viewer can tell a published Moss Hop with a Free jump from the original. Building again over an earlier build is allowed, and replaces it whole: the new one is made beside it and moved in when it is done, so a page read meanwhile is one build or the other, and a build that fails leaves the one before. A directory that holds other files is refused.

A build from source shrinks the preview module with `wasm-opt` when `$WEB_TOOLS` names the web tools or an earlier fetch left them in `$GP_HOME/work/web-tools/`. With `fetch_tools: true` it fetches them first (binaryen pinned by SHA-256 on macOS arm64 and Linux x86_64; wasm-bindgen-cli built with `cargo install --locked`, which takes minutes the first time). When it can't, it ships the unshrunk module (1.4 MB against 1.2 MB) and says so in `wasm.note`. The published modules were shrunk if the machine had the tools when gp was published. The `web` target always fetches.

The commercial-original rule (docs/stubs.md) refuses a slot when its license names `LicenseRef-own-copy`, which includes a slot only partly replaced, or when it is an original and the copy isn't from an open-tier template (a `template.toml` with `tier = "open"` in the copy). Presentation slots are replaced with `assets_generate` or `assets_place`. A simulation slot (a level, its tileset, spawn tables) can't be, so a copy of a commercial template needs new levels through `model_edit` before it can be published. This check refuses sharing by accident; it doesn't stop a person who edits `slots.toml` or `template.toml` by hand.

With `share: true` (GitHub issue 159) the same checks run, then the road of [A game with its own pictures](host-your-own.md#one-game-in-one-folder): `gp game share` publishes the copy into the registry folder (`registry`, default `$GP_HOME/work/share/registry`, under `namespace`, default `local`; it compares the package with every ROM in `$GP_ROM_DIR` and refuses one that holds anything of one), and `gp page build OUT --from PAGE --registry REG --game NS/NAME` puts that registry beside the page gp game share built, in one folder. The build ends with `gp page check`, the publish check: the page's files, its page.json, and the registry in the folder read as a page reads it, listing the game. `link` is `ADDRESS/p?g=NS/NAME` (`address`, the page's https address once online, else `YOUR_PAGE`). Nothing goes online: `publish` is `gp_run` with `page deploy` and the folder (and `worker`), a publish that asks the person first. gp game share builds the package with the checkout's `scripts/web/build-page.sh`.

## Every command

The named tools above are the short road for common steps. `gp_commands` and `gp_run` reach every other gp command, so gp-mcp carries no second copy of any.

`gp_commands` reads the command tree from the gp serving MCP (`gp --json self commands`, generated from gp's own clap tree with the walk `gp self docs` uses), once per server. With no arguments it lists the groups, journey first, developer and off-target tools last and marked, with the rules and how many commands each holds. With `path` set to a group it lists that group's commands; with a command it gives the command's help, its rule in words and the JSON Schema of the `args` gp_run takes. `find` searches the help for words.

`gp_run` takes `command` (`corpus score`), `args` (by name: `{"game": "tapper", "run": "trial", "only": ["a", "b"], "dry-run": true}`), `confirmed_by_person`, `ask_id`, `step` (the loop's step the call is, below) and `timeout_s`. Before anything runs, each name is checked against the command's own arguments and flags (a wrong one is refused with the nearest names), switches must be true or false, a list is taken only where the flag repeats, and choices and numbers are checked. It then runs the same binary with `--json`, in the games checkout (`GP_GAMES_DIR` set to it; the work folder when there is none). The server finds the checkout as gp's commands do: `--games`, `$GP_GAMES_DIR`, the one the running gp serve records in serve.json, the current folder or one above it that holds a game, else a `games` folder beside the current checkout (the gameprinter checkout, or the main checkout of a worktree of it); "no game X" names the checkout and its games, or every place looked and with the server's `GP_HOME`, stdin closed and `GP_CALLER=mcp` set (so a command that would ask on a terminal, such as a paid `theme generate` without `--yes`, refuses instead; every gp the server runs has it), and returns `command` (what ran), `exit` (0 done, 1 a check that failed, 2 couldn't run; exit 2 or none sets `isError`), `json` (stdout, when it is JSON) or `stdout`, and `stderr`. A command that couldn't run (exit 2 or none) also has `error`, gp's own words for why, whole: its JSON's `error`, else its last `gp: WHY` line on stderr, else stderr's last line; and its next step is the home's when the game it named isn't there, so a failed `game new hilltop` reads as gp's reason and never as "no game hilltop". Stdout over 48 KB is cut in the middle: `stdout` holds its first 32 KB and `stdout_end` its last 12 KB, where a command prints its result, and for a JSON object `json_small` holds its small top-level values whole (`ok`, counts, a summary). Stderr over 8 KB keeps its last 8 KB. Either way `cut` says it was cut, by how many bytes, and names the file under `WORK/gp-run/` holding the whole. A command stops after `timeout_s` (at most 3600), with everything it started. Left out, the limit is 300 s, or longer for a command known to run long: the table `LONG` in crates/gp-mcp/src/policy.rs gives 1800 s to whole-corpus scoring and verifying (`corpus score` on Tapper took 444 s in a debug build), `model refine`, `model static`, `mechanic triage` and `agent attempt`, 900 s to `game build` and `game test`, 1800 s to `game share` (it builds the page), and 3600 s to `model gate` and `tool preflight`; `gp_commands` shows a command's limit as `timeout_s`. A reply stopped at its limit sets `timed_out` to a sentence that says it timed out and after how long, that the command may have been working and only slow, and how to ask for longer (or, at 3600 s, to narrow it or run it in a terminal), and `timeout_s` to the limit it ran under. A command that works through a list says how far it is in the file `GP_PROGRESS` names (`gp_mcp::progress::Progress`; `corpus score` and the other clip scorers and `clip check`, a clip at a time, and `interp baselines`, a baseline at a time). When it then says nothing new for as long as it promised (5 minutes for baselines, 10 for clips), gp_run ends it with everything it started, before its limit: `error` begins "Stalled:" and gives the last thing it said, and `stalled` has that and the seconds since. A command that keeps no such account has only its limit, since silence alone is no sign of a hang.

The rules are one table, crates/gp-mcp/src/policy.rs, with a row for every command and its road (journey, port stage, developer, off target, from the product review). A gp-cli test walks the clap tree and fails when a command has no row or a row names no command, so a new command can't reach an agent unclassified. A command missing from the table anyway (a different gp) is judged by its words: one that sounds like publishing or a paid call asks first, and one that sounds like a server is refused.

Only two kinds of call ask the person first, a paid call (`Ask::Spend`) and a publish (`Ask::Publish`), and nothing else does (decision 12 of #170, the owner on 2026-12-05). `Ask::guarded` says which kinds those are, and `policy::decide` returns `NeedsYes` for them alone. A decision written as the person's (an approval, a pick kept) is a verdict whose judge is the person: a plain write, which the agent makes with what they said. gp_run's, gp_commands' and host_your_own's descriptions, and gp_commands' rules, take their words from the table (`policy::guard_words` and `policy::publish_words`, which list the commands of each kind), so none says more than `decide` does. An agent runs gp from its own shell like the person does; the guard is gp_run's.

A write is decided by the call, not only by its command (row read-only-flags-are-decided-as-reads): `READS_WITH` in policy.rs lists the writes whose `--check` or `--dry-run` makes the call write nothing (`model fmt --check`, `self docs --check`, `theme fit --dry-run`, `theme pose approve --dry-run` and the rest), and a call that gives that flag is a read, for gp_run, an agent's shell and a loop worker's shell alike. `progress` is listed with its `subject`: `gp progress GAME/THEME` (a theme's ladder, [progress.md](progress.md#a-rom-themes-ladder)) and `gp progress GAME` are reads, with `--next` too, since gp refuses a subject beside `--measure`, `--write-ignore` and `--propose-mapping`; `gp progress --template GAME` and a bare `gp progress --next` stay the write its row says. `WRITES_WITH` lists the other kind, the writes that write only with a flag: `theme pose refs` writes with `--write` alone, so a call without it is a read by the same rule, as are `theme element keep`, `theme element repoint` and `theme pose keep` without `--write` and `theme element check` without `--run-scripts`, and a policy test holds the two decisions. `just check` and `just check-web` set `GP_CHECK_RUN` on each line to the pid of the `just` running the recipe; a gp that finds that `just` among its own ancestors is the check's own line. The variable alone, with no such `just` above the gp, counts for nothing.

| Rule | Commands | What runs |
|---|---|---|
| read | 131 | At once. Writes nothing outside the home's work and cache areas (`dataset grade` with a key among them) |
| write | 196 | At once. Writes the person's games, working copies or home; `wrote` has what the command reported. Among them: `corpus import`, with or without `--replace` and `--remove`; `loop set-aside`; `game fetch`, `testroms fetch` and `run`; `theme element check` and `build` with `--run-scripts`; and the verdicts whose judge is the person: `theme element keep` and `theme pose keep` with `--write`, `theme pose approve` and `unapprove`, and `theme pending say` with `--keep-approved` |
| ask | 18 | Only with the person's yes, asked first (below). A publish: `registry publish`, `reindex`, `grant`, `yank` and `submit`, `game attest`, `theme recheck`, `agent integrate` and `tool release`. A paid call: `theme generate`, `theme element generate`, `theme pose edit`, `theme pose make`, `theme picture regenerate`, `theme pose clip` with `--words`, and `capture background` with `--agents` above 0, which lets gp serve start paid Claude clip agents. A dry-run flag runs at once |
| refused | 23 | Never: `serve`, `mcp`, `loop set`, `loop wrong` and `loop resume` (only the person changes the loop's settings, marks a step wrong or resumes the loop), `loop replay` (it starts paid workers to score them), `worker confined` (it runs python3 or cp, from a worker's shell only), `host serve`, `registry serve`, `mechanic start`, `watch` and `wait`, `assets open`, `metrics time` (it runs any program), `watch events --follow` and `capture watch` without `--seconds`, and `theme look play` in the foreground (with `--background` or `--shots` it is a write). Nor `theme sound` and `assets proposal`'s `accept`, `reject` and `undo`: only the person decides a proposal, on their page or in their own terminal (and `assets_edit` refuses to accept or reject a sprite proposal, or an edit the person decided). The refusal names what to use instead. A test (`policy::tests::the_docs_count_the_commands_of_each_rule`) counts each rule's commands from the table, so these numbers fail it when they go stale |

The person's yes is a record a click made (crates/gp-mcp/src/asks.rs). When gp_run refuses a paid call or a publish for want of it, it writes an ask, `$GP_HOME/work/asks/ID.json`: the command and its arguments as gp gets them, a key of the two, the game, why it asks (publishes or spends), what it does in plain words for the person, when, and a state (open, yes, no, used). The question carries what the person needs to answer: for a paid call the cost its dry run prints (`cost`, in the reply and on the card), for a publish where it goes public (`public_address`, from the call's `git:`, `s3://` or web address, or its `target`, `registry`, `to`, `url`, `repo` or `remote`; the card reads "Make something public, at ..."). The reply gives `ask_id`. The page shows each open ask as a card under the status line on every tab (gp serve's `GET /api/asks` and `POST /api/asks/ID`), with YES and NO, and under them KEEP IT AND FIX THIS and NOT NEEDED ANY MORE (the card and its row are closed). Each card has a short id (`short`, such as K7Q2), which `ask_id` takes as well as the ask's own id. The buttons come from one list (gp_mcp::asks::buttons, each ask's `buttons`), and gp_run's refusal and `next`'s step name the ones the card has. `next` lists open asks and unused yeses in `waits_for_yes` with their `id`, `state` and `buttons`, so `next` with `wait_s` (at most 30) wakes on the answer. Called again with `ask_id`, or with the same command and arguments, gp_run runs only on a yes for that exact call, recorded in the last 30 minutes and not used yet, and marks it used: one yes, one run. A changed argument is another call and gets a new ask; a no keeps refusing (for 10 minutes without `ask_id`) and the reply tells the agent not to run it. While gp serve runs for the home, `confirmed_by_person` is not enough on its own. With no page served (an agent in a terminal only), `confirmed_by_person: true` runs it, the reply says so in `yes`, and the ask is kept in case the person opens the page. The yes guards against a careless agent: a program that can write the home can write a yes. The tests are `policy::tests::only_a_paid_call_and_a_publish_ask_first`, `policy::tests::the_guard_s_words_come_from_the_table` and gp-cli's `a_paid_call_asks_the_person_in_a_form`.

When no page is served and the client said at its start that it shows forms (an `elicitation` capability with form mode, on a protocol before 2026-07-28), gp_run asks the person itself instead (crates/gp-mcp/src/elicit.rs, questions-as-elicitation). It sends `elicitation/create` with the card's own words and "Do you say yes to this?", and one required switch, `yes`, so every agent's question is the same form in the same words. A form sent with `yes` on is the card's YES, written to the ask and used at once, and the call runs; the reply's `yes` says the person answered in the form. A no, or `yes` off, is the card's NO. A form closed unanswered leaves the ask open, and the next call asks again. While forms can be shown, `confirmed_by_person` doesn't replace the person's answer; only when the form can't reach the client (it failed, or no answer in 15 minutes) does it count. `template_fork` asks the same way for the path of the person's own ROM when a copy needs one that isn't in their ROM folder: it adds the file with `gp roms add` and lifts the copy's assets from it, or says why it couldn't. The page, when it is open, stays the one place the person answers.

No agent-facing text promises a card, a refusal or a landing the code doesn't make: `server::tests::no_agent_facing_text_promises_a_guard_the_policy_has_not` reads the instructions, every tool's description, gp_commands' rules, each rule's words, the prompts and the skills for the words of the guards that went. How a change lands is one sentence, `gp_mcp::server::HOW_A_CHANGE_LANDS`, the rule of AGENTS.md: "A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main." The instructions, port.md, porter.md, the skills, the plugin's pre-tool-use hook and `next`'s step for a fault in gp quote it word for word (`server::tests::every_agent_facing_place_says_how_a_change_lands_the_same_way`, `loop_hook::tests::the_hook_and_next_quote_how_a_change_lands`).

### A theme's kept scripts

`gp theme element check` and `gp theme element build` can run a script that a theme's element record names in a `script` step ([element records](formats/element.md#a-script-step)). They do so only with `--run-scripts`. Without the flag neither starts any process: check is a read, build a write, and both list the scripts the flag would run (`scripts` in their JSON, each with its path and sha256). With the flag check also writes: for each record whose scripts gave its files it adds a line of proof to `GAME/themes/NAME-src/elements/proved/ID.jsonl` in the games checkout, and a line that ends a proof when a run differs ([element records](formats/element.md#a-script-records-proof)). Both are writes then, with no yes. A script is not sandboxed: it runs as the person, in a folder of its own with only its declared inputs, and can reach anything they can by an absolute path. `metrics time` and `worker confined`, which run any program the call gives them, stay refused. The test is `policy::tests::an_elements_scripts_run_as_a_write`.

`gp theme element original` is a write. It writes the game's own picture of one output of an element into the home's theme run, outside any repo, and with `-o` one picture to the file named, which it refuses inside a repository ([element records](formats/element.md#an-outputs-original)). It writes nothing to the theme or its source folder, makes no call and runs no script. It may lift the person's own romset to read a screen's cells.

`gp theme element keep` writes into adopted records the decision that their pictures are kept as shipped, with who decided and why: a verdict whose judge is the person. With `--write` it is a write, by ids and by `--plan` alike; without it it writes nothing and runs at once as a read, which is the list to show the person first.

`gp theme element repoint` puts the hash of a pose's picked picture in place of an earlier one in element records' pose inputs ([element records](formats/element.md#a-pose-approved-again)). Without `--write` it writes nothing and runs at once as a read, so an agent can see which records wait, and its JSON lists under `replaces` each input with the record's file, the old hash and the new. With `--write` it is a write.

`gp theme pose keep` writes into approved poses' records, in the pose run the theme's source keeps and in the home's theme run, the decision that each pose's approved picture stays as it is, with who decided, why, and what it was decided against ([the theme kit](theme-kit.md#a-pose-kept-as-approved)); `--remove --write` takes it back. Both are verdicts whose judge is the person, written with `--write`; without it the call writes nothing and runs at once as a read. `asks::tests::cards_of_one_command_say_what_differs` holds the words a card of these commands has, should one be raised.

`gp theme pose unapprove` takes the approval off poses as the owner said, with their words (`--why`, required), and `gp theme pose approve` enters approvals the owner gave for poses they were shown, each through the running gp serve's approve route, the one the pose editor's APPROVE posts to ([the theme kit](theme-kit.md#approvals-given-in-words), [an approval taken off](theme-kit.md#an-approval-taken-off)). Both write a verdict whose judge is the person, as a plain write; with `--dry-run` each says what it would change and is decided as a read. Neither pushes.

`gp theme pose move` is a write with `--write` and a read without it. With `--write` it copies the home's theme run's text and the pictures a person ruled on into the theme's source folder in the games checkout and links the run to it; a commit there lands it. `gp theme pose backfill` is the same: a write with `--write`, a read without. `gp theme pose calls` is a read.

`gp loop trees clean` is a write (`loop trees clean`, the plain `write` rule). With `--write` it removes the cargo target folders of worktrees nothing uses, under the gameprinter checkout's `.claude/worktrees` and the loop's trees, and never a tree ([the loop](loop.md#build-folders-and-the-disk)). Without `--write` it lists them with sizes and removes nothing; it is decided as a write all the same, as the other commands with a `--write` flag are. It changes no file of the games checkout, and the next build makes again what it removed.

### Writes as the loop's steps

With `steps_required` on in the home's `$GP_HOME/loop.toml` (off by default; the person turns it on with `gp loop set --steps-required on`), gp_run runs a call that writes, spends or publishes only as one of the loop's steps ([loop.md](loop.md)): the call gives `step`, the id of a step open now (`next`'s `open`, or `gp loop steps`), and that step's `commands` include the call's command. Otherwise the reply is refused with `needs: "step"`, a sentence naming the open steps that run the command and all the open steps, and `open_steps`. Reads run without a step. The check is `policy::decide_step`, applied to what `policy::decide` returns, before an ask card is made. gp_run reads the open steps by running `gp --json loop steps` with its home and games checkout.

A change to how the person's copy sounds takes the same road (`sound_edit`, above, or `gp theme sound propose COPY --ops JSON --why S`, which gp_run runs at once). So does a sound for one role of the person's own copy of a large-art theme (issue #30): `gp theme sound propose DIR --game GAME --role ROLE --wav FILE --why S`, with `--take N` for a further take (`sound/takes/ROLE.N.wav`, which the page plays in turn with the role's others), checked first (a 16-bit PCM WAV the page plays, a role the game's kit has, takes in order with no gap, and `gp theme look check` with it in place finding no problem the theme didn't have, the ROM-data check among them) and kept in the same store as `kind: "role"` with the file as it is (`old.wav`, absent when there is none), the one proposed and `look.txt` as it is and with the file's line. ACCEPT writes both; PUT THE OLD ONE BACK puts them back, taking a new take and its line away. Its card plays the song as it is now and with the change, with ACCEPT, REJECT and the box for words; `next` lists it with `what: "sound"` (its `sound` the proposal), and the answer until the agent reads it with `gp theme sound list`. `gp theme sound accept`, `reject` and `undo` are refused from a tool. gp serve's routes are `GET /api/sounds`, `GET /api/sounds/ID/old.wav` and `new.wav`, and `POST /api/sounds/ID` with `{answer, words?}`.

A person's stage goes the same road: `level list`, `level show`, `level render` and `level verify` run as reads, `level edit` and `level undo` as writes to their copy with no ask, as other edits to a copy are. The edit itself refuses the games checkout's original and a published package, so `gp_run` needs no rule of its own for them ([level kit](level-kit.md#editing-a-stage)). They are gp commands rather than a tool of their own: an operation is a short string (`--op "move ladder 9 x=176"`), a whole level the JSON `level show --data` gives, and the reply is gp's JSON with the picture's path, which gp_run already carries.

A `--port` of 7710 or 7720 is refused. `mechanic demo`, `mechanic say --judge` and `mechanic triage` (not its dry run) ask Laya at 127.0.0.1:7720 for moves and would start it when nothing answers, so gp_run runs them only while Laya or `gp serve` answers: Laya at `$GP_LAYA_URL` when it is on 127.0.0.1 (else 7720), gp serve at `$GP_SERVE_URL` likewise, else at the port the gp serve running for the home records in `$GP_HOME/work/serve/serve.json` (its pid, port and games checkout, written when it starts; a gp serve on an older build wrote `page.json` in the same folder, read when there is no serve.json), else 7710. The refusal names where it looked for each; when a gp serve runs but doesn't answer it says not to start another and to run `gp loop health`, and only when none runs does it say to ask the person to start one. The refusal carries `needs: "laya"`, and the page's LET THE TOOLS TRY tells the person in plain words that Laya isn't running, keeping the refusal as the record's `detail`. gp_run then runs the command with `$GP_LAYA_URL` and `$GP_SERVE_URL` set to the addresses it checked, and every gp command's `--decide` left out reads `$GP_LAYA_URL` before its built-in `http://127.0.0.1:7720` (`mechanic demo`, `mechanic say --judge`, `mechanic triage`, `localize`, `model blind`, `farm` and `farm topdown`), so one variable decides where Laya is everywhere. The mechanic page check gives its gp serve a stand-in decision server as `$GP_LAYA_URL`, so it doesn't need the person's Laya and nothing it runs connects to 7720.

## Keeping up

The server has to follow gp as gp changes: a tool added or renamed, a command removed, a worker given new words. Tests that `just check` runs fail when it doesn't, each saying what to change (crates/gp-cli/src/mcp_keeps_up.rs unless named):

| Check | Fails when |
|---|---|
| `the_instructions_name_every_tool_and_no_gone_one` | The instructions a client reads on connecting (`gp_mcp::server::INSTRUCTIONS`) leave a named tool out, or hold a snake_case word that is no tool, no tool's argument and no field a tool's description gives |
| `the_tools_descriptions_name_only_tools_there_are` | A tool's description names a tool that isn't there (a snake_case word that begins as a tool's name does) |
| `the_server_names_only_commands_gp_has` | A `gp WORDS` in the instructions or a description names no command of gp's, or a flag the command hasn't. `gp_run WORDS` is held the same way when its first word is a command's |
| `a_rows_step_runs_commands_gp_has` | A command a quest-log row's step runs (crates/gp-cli/src/steps.rs `ROW_CLI`) is gone, which would drop it from the step's commands without a word |
| `a_workers_brief_names_commands_gp_has_and_tools_it_may_call` (serve/runner.rs) | A worker's brief names a gp command or flag gp hasn't, or a tool the worker isn't allowed: a worker reaches the loop through the same MCP tools, `gp_run` above all, as a person's agent |
| `everything_names_only_tools_the_server_has` | Any file git tracks (a worker's allowed tools, a skill, a plugin's hooks and commands, the docs) names `mcp__gp__NAME` for a tool the server hasn't |
| `the_instructions_begin_with_asking_gp_and_name_originals_and_tuning` (gp-mcp's server.rs) | The instructions don't begin with the rule to ask gp first, or an occasion loses its tool |
| `one_search_answers_whether_gp_has_a_thing_and_how_to_reach_it` (ask_first/tests.rs) | A search for turning a sprite, a value in a range on the settings screen or a game with no ROM no longer gives the doc passage and the command or tool first |
| `the_docs_table_has_every_tool` | The table of the tools above has no row for a tool, or a row for one gone |
| `a_plugin_carries_gps_version` | A plugin manifest in the repo (`.claude-plugin/plugin.json`) has a version other than gp's (crates/gp-cli/Cargo.toml) |
| `the_prompts_are_the_plugins_files` | A command, agent or skill in plugin/ has no prompt, a prompt names no file there or isn't its text, the instructions leave a prompt out, or `port` or `porter` names a gp command or flag gp hasn't (the skills join once they name none: row skills-name-gone-commands) |
| `every_command_has_a_rule_in_gp_run_s_policy` (cli_tree.rs) | A command has no rule in gp_run's policy, or a rule names no command |
| tests/mcp.rs, every tool call | A named tool's reply over stdio has no `next_step` (its id, or null with why), or has an id and its last text item doesn't say `NEXT STEP ID` |

The server says gp's version as its own (`serverInfo.version`, from gp-cli), not gp-mcp's crate version, so a plugin pinned to a gp release and the server it starts agree; tests/mcp.rs checks it on connecting.

A new capability reaches an agent through these: a new command through gp_run (its policy rule) and a line in the instructions or a tool's description when it is one an agent should reach for unasked; a new named tool through its row above and its words in the instructions. The gameprinter plugin is held as it lands: its skills, hooks and `/gp:port` may name only tools the server has (the scan of tracked files), and its manifest carries gp's version.

## The audit of 2026-11-21

The quest-log row mcp-audit held the server against what a person and a worker did that day. Each gap is fixed in the same change or is a line of the checks above, or a row of its own.

| What they do | Where an agent reaches it | Gap, and what was done |
|---|---|---|
| Connect an agent app that isn't Claude Code | `gp mcp setup` | It covered Claude Code, Codex and Cursor (row cli-nudges-mcp): Gemini CLI and VS Code added (above), and AGENTS.md points at it |
| Read `/gp:port`, the porter's brief and the skills | The prompts and resources | Only Claude Code read them, through the plugin: served as prompts and resources from the plugin's files, held by `the_prompts_are_the_plugins_files` |
| The session-start hook: call `next` first, or `gp loop health` with the runner on | The instructions | Already said |
| The stop hook: a yes not used yet, a card just raised | The instructions, `next`'s `waits_for_yes` | Not said: added to the instructions |
| The pre-tool-use hook: no hand edit in a game's folder | `gp loop health`, the instructions | Not said, and only Claude Code was held. The guard every agent has is that `gp loop health` says PROBLEM while the checkout holds a local change; the hook only adds to it |
| The runner and its workers | `gp loop health` through `gp_run`, the instructions | Already said. A worker's brief is held by `a_workers_brief_names_commands_gp_has_and_tools_it_may_call` |
| Cards and YES | `gp_run`'s ask, `next`'s `waits_for_yes`, MCP forms | Already said |
| LOOK AT IT and saved looks | `gp mechanic queue --status "asking you" --clip --frames --look`, `gp mechanic approve`, both through `gp_run` | Only the porter said it: the instructions now say to ask only about a look, with its clip, and that a yes locks it. The commands and flags are held by `the_server_names_only_commands_gp_has` |
| A row waiting on another row | `gp mechanic queue --waits-on` | The porter didn't say it: added |
| The archive of finished rows | gp serve's runner | Nothing for an agent to call |
| Port runs pinned to a gp | `gp loop health`'s port run lines | Already in what `gp loop health` prints |
| Scripted clips | `gp corpus import` through `gp_run` (a write) | Already reachable; corpus.toml's `[import.script]` is the game's, not an agent's |
| Structured results | The runner's worker | A worker's alone; nothing for the server |
| MCP forms | `gp_run`, `template_fork` | Already said |
| The skills name only commands gp has | The prompts | Held: they name none gp lacks, and `scripts/check/gp-commands.py` (in the words lint, GitHub issue 185) holds every backticked `gp ...` of the docs, skills, plugin, site and AGENTS.md to gp's commands and flags |

## Measurements

On 2026-10-28, on this machine (Apple M-series, debug build):

| What | Time |
|---|---|
| `crates/gp-cli/tests/mcp.rs`, the whole stdio session below, with the ROM build and asset lift | 6.6 s |
| `validate` on all five Moss Hop baselines | About 2.2 s |
| `gp model check`, as each edit runs it | About 0.05 s |
| Building `gp-mcp` and its new dependencies from clean | About 10 s, 25 new crates (tokio, futures, chrono and their own) |

The tests are part of `cargo test --workspace`, so `just check` runs them.

- The first forks Moss Hop and describes it. A contract rule with a bad `when` is refused, and so is a float. Lowering the jump's gravity changes one line, and a preview shows the jump's peak 64.1875 pixels up. Validation then fails the jump against the model's numbers and the original's, and `contract.says` it differs from the original, as the person changed it; the copy is a person's, so the changed-game check decides, and it passes, with `ok` true. With the gravity put back the copy is the template byte for byte, and every check passes. It also checks that an unknown tool is a JSON-RPC error and that closing stdin ends the server with exit 0 and nothing more on stdout.
- The art tests replace the player's sprite, and find Moss Hop with `registry_search`, generate art into its sprite and palette slots and see all five baselines unchanged, and check a publish without building it, and that a target other than `web-preview` is refused.
- Unit tests in `crates/gp-mcp` run the placement, generation and publishing paths and the registry on a made-up game with a stand-in for `gp`. They cover a whole-slot placement and pixels past the last tile, and a refusal after a write that restores both files. They also cover two slots on one asset and calls on one copy taking turns.
- An ignored test builds the preview for real. game-printer's `just check-cycle` ran it as the step `publish-mosshop`; gameprinter has no such step.

## What's left

| Item | Default |
|---|---|
| Evidence for agent edits | Require `evidence` on `model_edit` for every fact set, defaulting to `inferred` with the request as the note, so `gp model check` and `surface_describe` show what an agent chose |
| A copy's history | Keep each edit's model-path diff in the copy (a log next to `model.toml`), so an agent can undo by step and the editor can show what changed |
| Long validations | Progress notifications are sent (above). Still open: tasks (SEP-2663, which `rmcp` 3.8.0 supports) and cancelling a long call, before a long validation runs through the server |
| Writes that can't be seen half done | Done: a fork is copied under another name and renamed into place, and a call holds a lock on its working copy for its whole run, so two calls on one copy take turns. Still open: `model_edit` and `contract_edit` write the file and put it back on failure, so a server killed mid-edit leaves an unchecked file, and a preview in another process can read it. Check in a temporary copy and rename into place (open-questions row, M3) |
| The protocol | `rmcp` 3.8.0 knows revisions up to 2026-07-28, which replaces the `initialize` handshake with per-request metadata. The test client negotiates 2025-11-25. Follow the SDK, and pin it exactly |
| Previews from a snapshot | Fork the interpreter at a frame and preview variants from there, which `gp_runtime::Runtime::fork` already allows |
