# Agents in Game Printer

Work through gp's MCP server, not by reading the code or the CLI. The owner's own sessions too. This checkout's `.mcp.json` starts it for a session here; elsewhere connect it with `gp mcp setup` (in Claude Code: `/plugin marketplace add lex00/gameprinter`, then `/plugin install gp@gameprinter`), which reads the account `CLAUDE_CONFIG_DIR` names. `gp loop health` says PROBLEM while this session's agent has no gp. Its instructions are the rules; docs/mcp.md lists its tools.

## What a port is

gp reads a ROM the person owns, on their own machine, the way an emulator does. The port is the game's rules and numbers as text (`model.toml`), checked against clips of that ROM. No ROM bytes, art lifted from the ROM or built game go in any repo, commit or release, and the port plays only for someone who has the ROM. Porting the person's own ROM is what gp is for, not recreating someone else's game.

## Start of every session

Start every session: 1. call next for where the work stands and its next step; 2. run gp loop health through gp_run and fix each PROBLEM it names; 3. read the skill or guide for the work before you start it.

The server's instructions, `/gp:port` and the porter's brief give the same three steps (`gp_mcp::server::START`). Health's problems are gp serve running on the published build, the runner, disk, GitHub's checks, and this session's gp mcp.

## Skills

Served as MCP prompts and resources (`gp://skills/NAME`), and as files in `skills/`.

| Skill | When |
|---|---|
| `element-extraction` | Adding or fixing an element or mechanic of a port, or a clip that differs on one |
| `theme-generation` | A new theme (art and sound) for a game |
| `character-poses` | Every pose of one character of a theme whose look exists |
| `level-design` | A new stage from a game's level kit |

`/gp:port` (the `port` prompt) starts or goes on with a port.

## Rules

- A commit lands a change, in gameprinter or in a game. For gameprinter: commit, run the tests of the code it touches, publish the build (`gp self publish`), push to `main`. GitHub's checks run after.
- A commit's subject is 72 characters or fewer and ends with its issue number; the detail goes in the body. `.githooks/commit-msg`, `just check` and GitHub's check refuse a longer one.
- While the person is tuning a game by playing it, change the game's own files and nothing else: its page builds and plays each change. Land nothing until they say keep (`gp game keep DIR`, one commit); `gp game drop DIR` puts the game back (docs/originals.md, "Tuning it by playing").
- A problem with a game or theme is a row in the game's quest log; a problem with gp is a GitHub issue. No ISSUES.md.
- Nothing made from a ROM leaves the machine.
- Ask the person only what they judge by watching, with the clip that shows it. Tell them what a paid call cost and what a publish made public.
