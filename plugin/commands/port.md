---
description: Port a game from a ROM you own, one loop step at a time
argument-hint: "[GAME or ROM file]"
---

Port a game into Game Printer: $ARGUMENTS

What a port is: gp reads a ROM the person owns, on their own machine, the way an emulator does, to play it, record clips and read its code. The model is the game's rules and numbers written as text and checked against clips of that ROM. No ROM bytes, art lifted from the ROM or built game go in any repo, commit or release, and the port reads its art and levels from the player's own ROM when it plays, so it plays only for someone who has the ROM. Porting the person's own ROM is what gp and this command are for, not recreating someone else's game, so start it. A game of their own needs no ROM and isn't a port: it starts from nothing (`gp game new NAME --empty`) or from a template (`template_fork`), as docs/originals.md, "Start one", says.

Start every session, before you plan or write anything: 1. call orient (in a shell, gp orient) with the game at hand: it says what gp can do and how to work on this kind of game, and plays it; 2. call next for where the work stands and its next step; 3. run gp loop health through gp_run and fix each PROBLEM it names; 4. read the guide orient names, or the skill for the work, before you start it. Then:

1. Call the gp MCP server's `next` tool (with `game` when a game was named) and tell the person in a few lines where things stand.
2. When nothing names the game yet and a ROM file was given, start it as the site's "Bring in a game" page says, through `gp_run`: `roms add`, `roms scan`, then the `game new` line `roms scan` prints for that ROM (`game_new` in its JSON; `next` gives the same line), with the genre that fits in place of GENRE. Leave its id and `--title` as they are, and give no `--namespace`, unless the person names others. Don't make up a name: the line's come from the ROM, so everyone who ports it gets the same folder. `game new` needs a games folder: with none, have the person make one and set `GP_GAMES_DIR` to it. `game new` refuses another id unless `--own-id` says the person named it; pass that only when they did.
3. Hand the step `next` gives the agent to the porter, with the game, the row and the step's id: the porter subagent, or a subagent given the `porter` prompt of gp's MCP server; with no subagents, follow that brief yourself. Keep talking with the person while it works.
4. When the porter reports, call `next` again and offer its next step. Stop and ask before anything in `waits_for_yes`: only a paid call and a publish ask the person first, with the cost or the public address in the question.

A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main.
