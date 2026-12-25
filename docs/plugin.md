# The gp plugin

Everyone who ports a ROM gets the same agent setup, so two people on one ROM get the same model and the same experience. For Claude Code that setup is one plugin, `gp`, in this repo's `plugin/` folder, released with gp: its version is gp-cli's, and a test (`loop_hook::tests::the_plugin_is_released_with_gp_and_runs_these_hooks`) fails `just check` when they differ. The way in for every agent is gp's MCP server ([docs/mcp.md](mcp.md)), and the plugin is Claude Code's shortcut onto it: the server serves `/gp:port`, the porter and the skills as its prompts and resources from these same files, so Codex, Cursor, Gemini CLI and VS Code, connected with `gp mcp setup`, read the words Claude Code reads (`mcp_keeps_up::tests::the_prompts_are_the_plugins_files` fails when a file here has no prompt), and its instructions say what the hooks below hold. [AGENTS.md](../AGENTS.md) says the rest.

## What needs no plugin

Nothing gp does for an agent needs the plugin (the owner, 2026-12-24; GitHub issues 381 and 389). The MCP server gives every session the tools, the prompts (`port`, `porter`) and the skills as resources, its instructions with the ways of working, and what gp can do ahead of the session's first answer and again later ([orient](mcp.md#orient)). A session has the server from its folder's `.mcp.json` (`gp game new --empty` and `template_fork` write one; `gp mcp setup --here` for a folder that has none, such as a games checkout) or from its account (`gp mcp setup`).

| | From the server, for everyone | Only with the plugin |
|---|---|---|
| The tools, `orient`, `search`, `next` | Yes | |
| What gp can do, without asking | Ahead of the first tool call, a short form later and on every `next`; on the first gp command from a shell | |
| The port prompt and the porter's brief | As MCP prompts | `/gp:port` as a slash command, the porter as a subagent |
| The skills | As resources, `gp://skills/NAME` | As Claude Code skills |
| The hooks | | The state at the start of a session, and `gp search`'s answer beside each message |

## Install

```sh
/plugin marketplace add lex00/gameprinter
/plugin install gp@gameprinter
```

The repo root's `.claude-plugin/marketplace.json` is the marketplace; it lists the one plugin, `./plugin`. `/plugin update gp` brings the plugin to the newest release; `brew upgrade gp` does the same for gp. The session's first lines say when the two differ.

## What is in it

| Part | Where | What |
|---|---|---|
| The MCP server | `plugin/.claude-plugin/plugin.json`'s `mcpServers` | `gp mcp`, named `gp` (docs/mcp.md). Claude Code names a plugin's tools `mcp__plugin_gp_gp__NAME`; the tools are the same |
| The launcher | `plugin/bin/gp` | Finds gp, since agent apps don't read the shell's PATH: `$GP_PLUGIN_GP`, gp on PATH, `~/.gameprinter/bin/gp`, `~/.local/bin/gp`, then Homebrew's |
| The skills | `plugin/skills` | A link to the repo's `skills/`: element-extraction, level-design, theme-generation and character-poses, each a `SKILL.md`. `skills/` is their one copy, and `.claude/skills` is a link to it too, so Claude Code in the repo finds them as project skills. A skill is edited in `skills/`, since a loop worker in don't-ask mode is refused an edit under `.claude` (row loop-workers-cant-edit-skills); being words for agents, they may name a game, so the folder is outside the ones `scripts/check/no-game-names.sh` reads |
| The porter | `plugin/agents/porter.md` | A subagent that does one step of a port the loop's way: code first, writes through `gp_run`, a commit to land a change, questions only with a clip |
| `/gp:port` | `plugin/commands/port.md` | Starts or continues a port: `next`, then the step handed to the porter |
| The hooks | `plugin/hooks/hooks.json` | `gp loop hook EVENT`, below |

## The hooks

Each hook runs `gp loop hook EVENT` (crates/gp-cli/src/loop_hook.rs), which reads Claude Code's hook JSON on stdin and prints its answer. A worker the runner started (`GP_STEP` set) gets none of them: the runner scopes its tools, and its step ends with its report.

| Event | What it does |
|---|---|
| `session-start` | Brings the search index up to date, and puts in the session gp's and the plugin's versions; the gp serve running for the home, from its record (`$GP_HOME/work/serve/serve.json`: its address, so the session never starts a second) and the games checkout, or that none runs and where it looked; when `gp mcp` would not start in the session's folder (no templates/ to serve, or working copies inside a git work tree), why and what to install, shown to the person too, with `/mcp` to reconnect once fixed (Claude Code keeps a failed start for a while); whether the loop's runner works the rows (then the session watches the setup with `gp loop health`) or not (then it calls `next`), each yes the person gave to a paid call or a publish that hasn't been used, and `gp progress --next` |
| `user-prompt-submit` | Gives the agent, with the prompt, the two or three doc sections, commands, tools or skills [gp search](search.md#the-hooks-that-ask-it) finds for the person's words, each with its passage. Nothing when none is about them, and nothing for a slash command |
| `pre-tool-use` on `gh issue create` or a GitHub MCP server's tool | On gp's own repo only: refuses the first try with what gp's docs and commands have for the title and the open and closed issues near it. The same title again in the session goes through, and so does one nothing is near. A title in a shell variable isn't read |
| `pre-tool-use` on an edit | Refuses Edit, Write, MultiEdit and NotebookEdit on a file in a game's folder (one holding `roms.toml`) of a games checkout (its parent is `$GP_GAMES_DIR` or a git work tree's root), and says to change the game through gp's tools (`model_edit`, `contract_edit`, `assets_place`) or in a worktree of the games repo, where a commit lands it, quoting the sentence every agent-facing place uses: "A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main." A copy of a game outside a checkout is the person's to edit |
| `stop` | Only for the two kinds that ask first, a paid call and a publish (decision 12 of #170): refuses the first stop while the person's yes to one hasn't been used (call `gp_run` again with its `ask_id`), or while such a card raised in the last half hour waits for them (wait with `next`, `wait_s` up to its longest, 30, the number the hook names, or say the card is up). No other card holds a stop. A second stop in a row goes, as Claude Code's `stop_hook_active` says. A runner worker's cards don't hold it |

## The loop's workers

The runner starts its workers with a setup of its own (crates/gp-cli/src/serve/runner.rs: gp's MCP server with the worker's step, tools scoped to its worktree) and in a worktree of gameprinter or the games repo, so they read the same skills from `.claude/skills` without the plugin. A worker whose row changes a skill edits `skills/NAME/SKILL.md` and lands it with a commit; its Edit rule (the worktree) covers that path and not the same file named through `.claude`.
