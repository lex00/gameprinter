---
title: Make your own game
description: Start a game with no ROM, from nothing or from a template, then change it and play each change in your browser.
prompt: |
  Read this page. Then help me make a game of my own with gp and no ROM. Call orient first. Start it from nothing, or show me the templates and let me pick one. Give me the link that plays it. Change it as I describe while I play, and keep a change only when I say so.
---

A game you make yourself is all yours, and it needs nobody's ROM. You start from nothing or from a template, then change its rules and numbers in one text file, `model.toml`, the game's model. The result plays in a browser. It is never a new ROM.

You need `gp`, an agent connected to it and a games folder ([Start here](../install/#start-here)). The easy way is to ask your agent and play what it makes. The steps below are what it does, with the command for each.

## Start from nothing

1. Make the game. It has one stage of floor and a player who walks and jumps. Its pictures are plain shapes and it has no sound:

   ```sh
   gp game new my_hop --empty
   ```

   It is a folder of its own, `~/.gameprinter/work/mcp/my_hop`. Any agent session opened there has gp's tools.

2. Ask what has changed, before the first edit. The answer is nothing. gp notes the game as it is now, and KEEP and DROP count from there:

   ```sh
   gp game changed ~/.gameprinter/work/mcp/my_hop
   ```

3. Record a run that finishes the stage, then check the game:

   ```sh
   gp interp reach ~/.gameprinter/work/mcp/my_hop --record
   gp validate my_hop
   ```

   The run is a baseline. From now on `gp validate` tells you when a change moves how the game plays.

4. Play it. Start the page and open `http://127.0.0.1:7710/start/?copy=new/my_hop&tab=play`:

   ```sh
   gp serve
   ```

5. Change something. Ask your agent, or edit `model.toml` yourself: `walk_speed = 2` makes the player walk twice as fast. PLAY builds the change and offers it to you.

6. Keep it or drop it. KEEP and DROP are on the PLAY tab. In a terminal, a change to how the game plays needs its baselines recorded again first:

   ```sh
   gp interp baselines ~/.gameprinter/work/mcp/my_hop --write
   gp validate my_hop
   gp game keep ~/.gameprinter/work/mcp/my_hop -m "Walk faster"
   ```

   `gp game drop` with the same folder puts the game back as you last kept it.

From here, `gp level edit` changes the stage and [a theme](../themes/) gives the game its look. [Its own code](https://github.com/lex00/gameprinter/blob/main/docs/originals.md#a-game-with-its-own-code) holds rules the model has no words for. `gp orient` with the game's folder plays it for your agent and says what to read.

## Start from a template

A template is a finished small game you copy. Ask your agent for a copy of one by name (its `template_fork` tool makes it), or press MAKE A NEW GAME on the page's first screen, `http://127.0.0.1:7710/start/`. Then go on from step 2 above.

| Template | What it is | What it needs |
|---|---|---|
| Badge In (`badge-in`) | Badge in at the end of each office floor before the standup | Nothing |
| Signal Failure (`signal-failure`) | Make the train before the doors close | Nothing |
| Swing State (`swing-state`) | Run a campaign trail to election night | Nothing |
| Moss Hop (`mosshop`) | Run and jump to a burrow, past the slugs | Its ROM, which you build from our source ([below](#moss-hop-beside-its-original)) |

The first three come with baselines, so skip step 3 for those. Each copy's `AGENTS.md` has recipes for changing it.

## Numbers to start with

These are Moss Hop's. A game from nothing has the player's too, with its own values:

| Path | Now | What it does |
|---|---|---|
| `entities.player.jump.gravity` | 0.25 | Pull while rising |
| `entities.player.jump.speed` | -5 | Launch speed, with up as negative |
| `entities.player.run.run_speed` | 2 | Speed with B held |
| `entities.slug.patrol.step` | 1 | Pixels a slug moves each step |

Write fractions in quotes, such as `gravity = "0.375"`. Game logic is fixed-point, so a fraction has to be an exact multiple of 1/65536, and a value like 0.4 is refused.

`gp model check` with the game's folder says whether the model is well formed. `gp validate` runs that too, plays every stage and replays the baselines.

## Moss Hop beside its original

We wrote Moss Hop as a real NES program to give the tools an original to check a model against. Your own game doesn't need one. To copy Moss Hop, build its ROM in a `gameprinter` checkout (this needs [cc65](../install/#build-it-from-source)) and add it to your ROM folder:

```sh
just mosshop
gp roms add target/mosshop/mosshop.nes
```

The ROM stays on your machine. A copy then reads its pictures and level from it. To compare the model with the original:

```sh
gp assets lift target/mosshop/mosshop.nes --map assets/mosshop.toml -o /tmp/moss-assets --force
gp model check templates/mosshop --assets /tmp/moss-assets
gp interp compare templates/mosshop --rom target/mosshop/mosshop.nes \
  --baseline baselines/mosshop/coins-and-pit.toml --assets /tmp/moss-assets
```

`gp interp compare` plays one recorded run on the original and on the model and tells you how closely they agree. The other recorded runs are in `baselines/mosshop/`.

`gp baseline check baselines/mosshop` replays each recorded run on the original and checks its frame hashes and RAM values. It finds each run's ROM in `$GP_ROM_DIR` by its hash (or takes `--rom`) and skips a run whose ROM isn't there. With `--video` it draws the picture too, and fails if any hash changes.

Without `--map`, `gp assets lift` finds the asset map by the ROM's hash (in `assets/` here, or in a game's `assets/` in the games checkout). Without `-o`, it writes to `~/.gameprinter/work/assets/SOURCE`. `gp assets pack DIR --check ROM` encodes the lifted files again and lists every byte that differs from the ROM, by asset and offset, and writes nothing. After an edit, that list is exactly what you changed. To try an edited table or tile, pass the edited folder as `--assets` to `gp model check` or `gp interp compare`. It runs on the model only, because Game Printer never writes a ROM to try it on the original.

`gp assets stub templates/mosshop --lifted /tmp/moss-assets -o /tmp/moss-stubs` copies the lifted files and swaps every presentation slot (tiles, palettes) for a placeholder of the same shape, licensed CC0-1.0. The slots the simulation reads stay as they are, and the game plays the same with its art missing (`docs/stubs.md`).

To draw sprites, `gp assets open COPY ENTITY` writes an entity's sprite set for a pixel editor, starts Pixelorama if you have it, and brings each save back through the edit checks (`docs/sprite-editing.md`). The layout it writes follows the image config (`docs/formats/image-config.md`; `gp sprites schema` prints its schema). It works on NES games only for now.

## Run and compare in more ways

`gp interp run` plays the model by itself on an input. It prints the frame count, a digest of every frame's state, and the last frame's state by model path:

```sh
gp interp run templates/mosshop --baseline baselines/mosshop/jump-height.toml --assets /tmp/moss-assets
```

The input can be an input log (`--input FILE`), a baseline's holds (`--baseline`), or a recording in the store (`--recording ID`, as `gp record` makes them). `--profile normal` runs it in a profile from `profiles.toml`, `--level NAME` starts on another level, and `--state FILE` starts from a saved model state instead of power-on. `--hashes`, `--frames` and `--apu-log` write each frame's state hash, the frames played and the hooks' sound writes ([the APU log](https://github.com/lex00/gameprinter/blob/main/docs/formats/apu-log.md)), for another runtime to check against. A model with hooks runs in its game's module (`--module FILE`). `--allow-missing-ext` runs it without one, and then the hooked entities do only what their components say.

`gp interp compare` takes the same inputs. It prints how well each mapped path agrees, then the lockstep's report. With `--mode free` it never copies the original's state back into the model, and you see the drift. `--from FRAME` starts both games at that frame of the original, `--mapping FILE` uses another state mapping, and `--draws FILE` hands the model the original's random draws ([the draws script](https://github.com/lex00/gameprinter/blob/main/docs/formats/draws.md)).

`gp model fmt` rewrites `model.toml` and `fidelity.toml` in their canonical form; with `--check` it only tells you whether they already are. `gp model check` also follows every evidence ref of the form `file:line` and checks that the line still holds its quote. Refs are relative to the git work tree, a game's package folder, or `--root DIR`.

When you write a game's data by hand (`source.how = "authored"`, with an `authored.toml`), `gp template build DIR` builds it. It writes a data image, its asset map and the lifted files into `~/.gameprinter/work/assets/SOURCE`, or wherever `-o` says. The data image is a file in NES formats that the model reads its levels and art from; nothing plays it. The build exits 1 when the asset map or `template.toml`'s pins are stale, and `--write` rewrites them.

A few more template commands (`docs/templates.md` has them in full):

- `gp template extract DIR` makes a copy of a template filled from your own ROM, in `~/.gameprinter/work/templates/ID`. It runs the lift, its round trip and `gp model check` with every slot filled, and records each hash in `extract.toml`.
- `gp template check DIR --original` is for a template derived from a game (`[derive] from` in `template.toml`). It compares each stage with the game's and refuses one that shares 0.6 of its cells or 0.5 of its ladders in the same places, or that has a data line of its built files in the game's lifted files. The game's files are lifted in memory from your ROM and never written.

## Derived templates, baselines and the level kit

A template can be a small change on top of another, such as a hack of a game, or a game made here on top of one. It names its base and a delta file under `[derive]` in `template.toml`. `gp template derive DIR` builds its model, contract, state mapping and other per-game files from the base's, renames the base's source to its own, and merges the delta over them. It exits 1 while any of those is stale, and `--write` rewrites them. It only reads files, so an NES game and an arcade romset work the same way.

`gp interp reach DIR --record` records a run through each level as a model baseline in `DIR/baselines/`. `gp interp baselines DIR` plays every baseline there on the model alone, through the game's module (`--module`) or the built-in interpreter, and exits 1 when a digest or an expectation differs. When you meant to change how the game plays, `--write` rewrites the ones that differ.

`gp level kit GAME` writes `level-kit/kit.toml` and `level-kit/level-kit.md`, which tell a designer how to make a stage by hand. It reads them from the model, the asset map and the hand-written `level-kit/rules.toml` ([the level kit](https://github.com/lex00/gameprinter/blob/main/docs/level-kit.md)). `gp game new` writes a stub rules file and the first kit.

`gp chunks GAME` reads the model's levels from their lifted assets and finds the groups of cells they're built from, with what each does for the player. Those include the format's own objects (a Donkey Kong stage's rows and columns of tiles), connected pieces, gaps, and patterns mined from the grid. The catalog holds the game's levels, so it goes to `~/.gameprinter/work/chunks/GAME/chunks.json` and never into a git checkout ([level chunks](https://github.com/lex00/gameprinter/blob/main/docs/chunks.md)). `--module` gives it the game's built module for the reachability tests.

Moss Hop has three siblings, games we wrote as models with no old game behind them: Badge In (`templates/badge-in`, badge in before the standup), Signal Failure (`templates/signal-failure`, make the train) and Swing State (`templates/swing-state`, a campaign trail). Each one is built from its `authored.toml` with `gp template build`, and its runs are model baselines you can replay with `gp interp baselines templates/badge-in`. `just originals` builds and checks all three (`docs/originals.md`).

## What has to be yours

Your game can't use another game's art, music, levels, characters or name. Copying how something moves is a much greyer area than it sounds. This site isn't legal advice; talk to a lawyer before you put up a game built on someone else's.

## Share it

The last step of making a game, Play and share, makes a share link. It puts the game in a registry of your own on your computer, with a page that plays it by name and asks for no ROM. To let people on other computers open it, ask your agent to share it with `build_publish` and `share`: the page and your registry go in one folder, checked, and `gp page deploy` puts that folder on your own Cloudflare account once you say yes. The public page lists a game only when its keepers add it.

## Find a mechanic to build from

Ask your agent for one. Its `registry_search` tool finds which templates have a mechanic, such as a stomp or a clock.
