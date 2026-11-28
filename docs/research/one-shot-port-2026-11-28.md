# A one-shot port with gp today: what the two finished ports say

Research only. Nothing was run on a ROM and nothing was written to a repo, the corpus or the registry. Read-only gp commands were run: `gp --help`, `gp clip feasible`, `gp progress --next`. So were small counting scripts, kept in `scratchpad/py2/`.

Tags used below:
- [V] verified: read in a file, counted by a script, or printed by a command.
- [I] inference: my reading, not checked.

gameprinter is at 16af3cc8 and the published gp is 0.1.9. The games repo was read as of 2026-11-28.

## 0. The `gp port` command

There is no `gp port` command. [V] Here is where I looked:
- `~/.gameprinter/bin/gp port --help` answers `error: unrecognized subcommand 'port'`. Every other published build in `~/.gameprinter/bin/gp-*` answers the same.
- CLI.md, which `gp self docs` generates from the command tree, has no `port` row.
- `crates/gp-cli/src/main.rs` has no `Port` subcommand. The nearest is `Game`, whose help at main.rs:493 reads "Port a game from a ROM you own (new), fetch ...".
- `git log --all -S"gp port"` finds nothing in gameprinter.

The one-shot flow that exists today is split across these pieces [V]:

| Piece | Where | What it does |
|---|---|---|
| `/gp:port` | plugin/commands/port.md (13 lines) | Calls `next`. If no game exists, runs `roms add`, `roms scan` and the `game new` line through `gp_run`. Hands each agent step to the porter, then calls `next` again. It stops and asks before anything in `waits_for_yes` |
| porter agent | plugin/agents/porter.md (20 lines) | Does one step: reads the row, works code first (element-extraction skill), lands only through `gp model gate` via `gp_run`, and asks the person only about looks |
| `next` / `gp progress --next` | crates/gp-cli/src/next.rs | Places the port on 13 stages, P0 to P12 (next.rs:562-613), and emits the one next step |
| the runner | crates/gp-cli/src/serve/runner.rs, docs/loop.md:71-114 | Starts workers on open agent steps, up to `max_workers` (default 2) |
| port run | crates/gp-cli/src/port_run.rs:1-16 | Pins one gp build for a game's port while it runs |
| PORT flow | crates/gp-cli/src/hints.rs:25-52 | The 20 named steps of bring.md, printed as a hint on stderr. No code checks them |

So in the rest of this report, "what `gp port` does" means what `/gp:port` plus `next` plus the runner do. A gap is something that neither these nor any other gp command or MCP tool covers.

How far that flow gets on its own [V]:
- It sets the game up (P2).
- It names the player's bytes only if `gp model blind` finds them. Blind fails on Donkey Kong (bring.md:270).
- It makes clips only through triage (P4). On a new game, triage has no auto-player, movie or probes to draw on, so most rows come back "needs you" [I].
- It imports clips, scores them, and starts workers on "the clip that goes wrong first" (P7).
- It lands nothing in a game without a person's YES on each model-gate card (gate.md:17, loop.md:316).
- It cannot reach P12. Nothing writes the published record it checks for (progress.md:23).

## 1. The answer on one page

A one-shot today would set up the game in a few minutes. Then it would stall within the first hour, on three things gp does not do:
1. Map RAM bytes to model state beyond the player.
2. Make clips of real play without a person or a game-specific driver.
3. Land model changes without a person's YES on each card.

The two finished models are built mostly from things a running agent wrote by hand:
- the state mapping: 202 and 105 fields [V]
- the Rust hooks: 11,326 and 8,629 lines [V]
- Tapper's whole board-presentation table: 34,508 of its 40,016 lines [V]

gp's deterministic tools produced the clips' scores and the measures. They did not produce the model text. The from-scratch bench on Donkey Kong, run on 2026-11-28, got 0 of 6,442 facts and 0 frames exact (`~/.gameprinter/work/bench/donkey-kong-scratch/report.json`) [V].

The phases a one-shot needs, with their kind:

| # | Phase | Kind | Stop measure, and whether gp computes it |
|---|---|---|---|
| 0 | Machine and loop ready | workflow, plus a person's settings | `gp self check`, `gp loop health` (computed) |
| 1 | ROM in and identified | workflow, deterministic | `roms scan` names it (computed) |
| 2 | Platform supported (board or mapper) | gate. Tool work when the platform is missing | Oracle diff against MAME or Mesen (computed). No command says "this board is supported" |
| 3 | Skeleton | workflow, deterministic | model check, template check, package scan (computed) |
| 4 | Static harvest | deterministic | Open facts listed (computed). Nothing feeds them into the model |
| 5 | Player, stage byte and draws in the mapping | deterministic proposals, accepted by the agent | `player_mapped` (computed, next.rs:1809-1817) |
| 6 | Clips | recursion: triage, generated clips, then a person | Progress stage 6 code coverage and mutants caught (computed when asked; not a gate) |
| 7 | Corpus import and scoring | deterministic, by the runner | Clips exact (computed) |
| 8 | Element by element | recursion led by agent judgement | First wrong clip; P7 to P8 (computed) |
| 9 | Mapping widening | recursion | Progress stage 2 share of RAM named (computed on NES, half on arcade) |
| 10 | Picture pass | recursion | Scoreboard background and sprites frames (computed). The lines themselves are written by hand |
| 11 | Sound pass | agent judgement | Not computed: no scoreboard column, progress stage 8 says sound is not counted |
| 12 | Looks locked | the person's judgement | approved.toml (computed once locked) |
| 13 | Full run | deterministic measure, then agent work | P9 to P10, `progress --measure` (computed) |
| 14 | Held-out runs | person records, coordinator scores | Sealed ledger (computed). Never seeded as a row |
| 15 | Publish | person's YES | P11. P12 can never be reached |

The gaps that decide whether a one-shot is possible:
1. **State mapping from RAM.** No command proposes the mapping's entities, counters and slots from a run except the player (blind), slots (`gp track --propose-slots`), draws (`interp draws --find`) and the NES ignore list. The mapping is also the exam: "a clip scored over no fields agrees on every frame" (bring.md:24). So an agent writing it sets its own measure.
2. **Clips without a person.** Tapper's corpus came from a 1,262-line game-specific auto-player that an agent wrote (`tapper/autoplay/src/main.rs`), plus probes. Donkey Kong's came from a TAS movie found by hand and about 27 hand-offs by the owner. gp's generic clip makers (explore, dense, demo, farm, triage) do not play a new game through its levels.
3. **Hooks and presentation as hand-written content.** Tapper has 0 rule machines and puts its whole flow in Rust. Donkey Kong's sound driver, cycle counts and enemies are Rust. No tool proposes a hook or a board-presentation table.
4. **A person in the landing path.** Every model landing waits on a card (loop.md:316). Scoreboard lines, quirk rulings, look locks and sealed runs are the owner's. These are rules by design, but they make a true one-shot impossible.

## 2. What a finished model holds

All counts are [V], from `py2/model_counts.py`, `ext_counts.py` and `folder_counts.py`. "DK" is Donkey Kong (NES); "Tapper" is the arcade game.

| Kind of thing | DK | Tapper | Evidence that pins it | gp that produces the evidence | gp that checks it |
|---|---|---|---|---|---|
| Header: frame rate, view, system order | 9 systems, 25 own events | 9 systems, 0 events | Hardware facts, a clip | `gp game new` writes it | `gp model check` |
| Input device and actions | 7 actions + latching | 7 (coin, start, 4-way, tap) | Controller reads in the trace | `gp model blind` finds buttons | Scored clips |
| Asset slots, read from the player's ROM | 78 slots, 708 lines | 244 slots, 2,196 lines (227 `rows`, 84 of them the program's own code) | Asset map offsets, code listing | `gp assets lift`, `gp code tables` (proposes map entries), `gp model static` | `gp assets pack --check`, `template check` |
| Entities | 35 (23 npc, 8 enemy) | 16 (15 npc) | Slot tables in RAM, sprites | `gp track --propose-slots`, `gp catalog`, `gp model static` (elements) | Progress stage 3, `interp slots` |
| Entity state machines | 4 entities, 12 states, 15 transitions | 0 | Code branches, clips | `gp model static` (skeletons) | Mutants (transition), scores |
| Game rules (flow, attract, demo) | 8 machines, 38 states, 101 transitions | 0; all in `tapper_flow` | Code, the attract and demo clips | `gp model static` (machines); the demo's presses from the ROM | Scored clips |
| Counters (score, lives, timers) | 202 counters, 28 changes; 170 mapped to RAM | 116 counters, 0 changes (set by hooks); 71 mapped | RAM mapping and clips | `gp model blind` (score on lane games), `interp moments` | Clips through the mapping |
| Levels and spawns | 4 levels, 72 spawns | 1 empty level, 8 spawns | Asset map layouts, the stage byte | `gp assets lift`, `code tables`; stage byte by hand (observe.toml) | Progress stage 4 |
| Presentation: HUD, screens, effects | 32 HUD fields, 17 screens, 4 effects, 188 sprite clips | Board table: 34,508 lines, 275 looks, 2,561 palette writes, 352 counter draws, 100 texts | Pictures of the original, frame by frame | `gp sprites capture` (proposes; arcade can't apply), `gp theme look where`, `gp picture --propose` | `gp picture`, scoreboard background and sprites, approved.toml |
| Sound | 0 in `present.sound`; `dk_sound` hook (1,187 lines) keeps the driver's RAM; 30 sound counters | `tapper_sound` hook (385 lines) queues latch requests | APU or AY register log, RAM | `gp sound capture`, `decode`; `gp gaps` sound requests | `gp sound fidelity`, `compare`. Only the mapped RAM reaches the gate |
| Timing and CPU cost | `cost` table, 59 terms; 4 cost-only modules (3,390 lines) | none | gp-cycles on the original | `gp cycles chain`, `split`, `readset` | Clips with own draws |
| Random draws | 10 draw sites | 13 draw sites | The trace's reads of the random byte | `gp interp draws --find` | `interp odds`, `own_draws` lines |
| Quirks as switches | 12 switches | 13 switches (board 3, easier 9, fixes 1) | Owner rulings, clips | none | Profiles' clip checks |
| Hooks (ext/) | 17 hooks, 14 files, 11,326 lines; 300 ext_params, 98 ext_tables, 51 ext_rows | 7 hooks, 2 files, 8,629 lines; 56 params, 178 rows | ROM addresses cited: 636 and 668 distinct | none | `gp game build`, `game test`, `model mechanics` (lists them as debt) |
| Evidence | 109 entries (101 observed) | 283 entries (279 observed, 284 clip refs) | | | `gp model check` (each ref's file and line) |
| State mapping (mapping.toml) | 202 fields over 268 RAM addresses, 12 slots | 105 fields over 154 addresses, 9 slots | RAM dumps of clips | blind (player), track (slots), draws --find, `--write-ignore` (NES) | Progress stage 2, `labels check` |
| Corpus | 115 clips, 152,825 frames | 97 clips, 116,820 frames | | triage, autoplay, explore, dense, probes, movie import, a person | `corpus score`, `corpus verify`, gate |
| Probes | 125 probes | 6 | RAM measures | `gp mechanic probe --import` | `gp mechanic probe` |
| Held-out runs | 2 sealed runs, last scored 2026-11-04 | none | | the person (STOP AND SEAL) | `gp sealed score` |

The Rust is there because the model text cannot hold four kinds of thing [V, quoted by the counting agent]:

- A per-game update order of many bodies: "this one body moves them all, so the order is the game's" (tapper/ext/src/lib.rs:2031-2032).
- Cycle-exact randomness: the random register steps once per idle pass, and "the frame's spare time decides how many passes fit" (donkey-kong/ext/src/idle.rs:6-8).
- A sound driver kept as RAM state (donkey-kong/ext/src/sound.rs:6-7).
- Scripted scenes, which docs/scripted-scenes.md:3 calls "debt in the catalog".

Every number a hook uses stays in the model's ext_params (both lib.rs:1-4, docs/model.md:1166). gp's rule is that a hook is allowed "while no component says what it does" (docs/mechanics.md:9).

How much of each model depends on hand-written parts [V by line count; the share of behavior is I]:
- DK: 11,326 Rust lines beside 11,306 model lines.
- Tapper: 8,629 Rust lines carry all of the game's flow, bars, customers and sound; the model has no rules.
- Tapper's 34,508-line board table was filled commit by commit against `gp picture` (about 60 "a frame earlier or later" commits, 11-20 to 11-23, per the history agent).

## 3. Phase by phase

Each phase gives what it takes in and hands on, its kind, its stop measure, and what the two ports show.

### Phase 0: machine and loop ready
- **In:** a machine. **Out:** a home with the runner on and a worker command set.
- **Kind:** the person's workflow. `gp loop set` is refused through gp_run, so only the person runs it (loop.md:37).
- **Stop measure:** `gp loop health` has no PROBLEM lines (computed).
- **Stall [V]:** while no runner goes, every write from outside the loop exits 3 (main.rs:2089-2101, loop.md:243-245). The DK scratch bench of 2026-11-28 hit exactly this. Every stage tool in it reported "gp model static writes, so it doesn't run outside the loop", and the same for capture dense, clip log and model refine (report.json, stages 0 to 3).

### Phase 1: ROM in and identity
- **Tools:** `gp roms add`, `roms scan` and `roms diff` (bring.md:30-31).
- **Kind:** deterministic workflow.
- **Done:** scan names the file by its hash.
- **Arcade:** a romset is known only if some game's roms.toml lists its chips. Today that is only Tapper's 5 sets (bring.md:167). A new arcade set goes in "as unknown" with a `game new` line (CLI.md:63).

### Phase 2: the platform runs the game
This phase is not in the 20 steps.
- **In:** a ROM. **Out:** an emulator that plays it frame for frame like the reference.
- **NES:** gp-nes, with the harvest reading mappers 0, 1, 2 and 4 (plan-extraction-process.md:185). Other boards are read in part.
- **Arcade:** gp-arcade emulates Tapper's MCR board (commit c7a81add, 2026-11-11).
- **Kind:** a gate, measured by `gp oracle diff` and `oracle board` against MAME, or `oracle check` against Mesen.
- **History [V]:** Tapper's emulator, MAME oracle and milestones 1 to 4 took 2026-11-11 and 11-12 before the game's first commit (history agent; gameprinter commits f5bcb708, c7a81add, b7407ba9, 32c6a7bd). A one-shot on any other arcade board stops here. That would be tool work, not port work.

### Phase 3: skeleton
- **Tools:** `gp game new` (bring.md:32), then model check, template check and package scan (bring.md:33).
- **Kind:** deterministic. game_new.rs writes the folder, the corpus plan, an empty scoreboard and triage, and the quest log seeded from mechanic/checklists.toml. That is 7 rows for `other` and 11 for `platformer`.
- **Missing row [V]:** the checklist has no sealed-run row. Its header still says "sealed runs aren't in gameprinter yet, so that row is left out" (checklists.toml:9-10), although they are (docs/sealed.md).

### Phase 4: static harvest
- **Tools:** `gp model static`, `gp dataset rom` and the `watch_start` MCP tool.
- **Kind:** deterministic, byte-identical twice (plan-extraction-process.md:185).
- **Out:** routines, elements, constants, machines and open facts.
- **Gap [V]:** nothing carries these facts into the game's model. On Moss Hop the harvest settled 36 of 36 numbers, but only with the answer key. "Stage 0's honest numbers, without the key: 27 of 284" (plan-extraction-process.md:239). On DK's scratch bench, 0 of 6,442 facts came from tools. On an arcade romset `--clips` and `--unread` don't work yet (bring.md:252).

### Phase 5: player, stage byte, draws, scope
- **Player tools:** `gp model blind` (bring.md:270) and, on arcade, `gp labels propose` (CLI.md:197). After either, `next` asks the agent to put "the player's fields into games/G/mapping.toml" (next.rs:1112-1118).
- **Stage byte:** typed into observe.toml by hand (bring.md:37).
- **Scope:** `[scope]` is typed into mapping.toml by hand (bring.md:39).
- **Draws:** `interp draws --find` proposes them (bring.md:41).
- **Kind:** deterministic proposals that an agent accepts.
- **History [V]:** on DK, blind discovery failed on a slow walker. Mario's x ($46), y ($47) and the stage byte ($53) were read off RAM dumps by a worker (dk-25m-retrospective.md:72-86). On Tapper, blind found the bartender, his bar, the pour and the score (bring.md:270). Tapper's observe.toml still has no level byte (counting agent).

### Phase 6: clips
- **Kind:** recursion. The clip makers run in this order:
  1. `gp mechanic triage`, a tool step at P4 (next.rs:1176-1179). It tries the corpus, row presses, the game's auto-player, seeded presses and the demo (CLI.md:243).
  2. `gp explore`, `capture dense` and `mechanic leads`, which are code-coverage searches.
  3. `gp mechanic harvest` on a TAS movie.
  4. A person at P8.
- **Stop measures:** progress stage 6 (the code a playthrough runs that the corpus runs, plus mutants caught; progress.md:103), `gp corpus reduce`'s untaken branch ways, and `gp bench clips`' mutants. All of them are computed. None of them is a gate or a row target.
- **History [V]:**
  - DK: a TAS movie, 5658S, found by trying four submissions by hand (dk-25m-retrospective.md:74, 82), about 27 hand-offs (:27), and 21 generated clips.
  - Tapper: autoplay logs (oracle-mame.md:186) and probes.
  - `gp clip feasible` says 75 of Tapper's 97 clips and 39 of DK's 115 are presses a person could make. Tapper's "played" clips are mostly a script's presses (docs/formats/scoring-corpus.md:178, per the history agent).
  - The only owner-played Tapper clips are tapper.enemies.002 and .003 (tapper/corpus.toml:696, 705).
  - The DK bench of 2026-11-28 lists 995 branch ways the corpus leaves untaken, with 12 of 20 sampled mutants caught.

### Phase 7: corpus import and scoring
- **Kind:** deterministic. While on, the runner imports every 2 minutes and lands it with no card (gate.md:76). Scoring is a tools step (P6).
- **Stop measure:** scores are current (computed).

### Phase 8: element by element
- **Kind:** recursion led by agent judgement.
  - The step is "the clip that goes wrong first": `gp agent brief` then `gp model gate` (next.rs:1131-1146).
  - The method is the element-extraction skill (8 steps, with a "by hand until a tool exists" column; SKILL.md:18-27).
  - It repeats on each new first wrong clip.
- **Stop measure:** every clip is exact (P7 to P9, next.rs:604-610), computed. Rows with a target close themselves on the scoreboard (loop.md:299).
- **What the agent decides:** which feature, hook or mapping row fixes it.
- **History [V]:** DK 25m took about 9 h of modelling by six workers on 2026-11-02 (dk-25m-retrospective.md:46). It gained 68 named features, and "many rules were read by hand from the ROM with a scratch disassembler" (:123-125). deterministic-inference.md holds 179 dated rows of such hand-read cases. Tapper's behavior went from 38 of 52 clips exact on 11-14 (be7cc91) to 59 of 59 exact on state on 11-16 (01010ef), about 4 days.

### Phase 9: mapping widening
This phase is not one of the 20 steps.
- **Kind:** recursion.
- **Stop measure:** progress stage 2, the share of game-state RAM the mapping names (progress.md:99). The NES ignore list is written by a classifier (`--write-ignore`, progress.md:118). Arcade has no `--write-ignore`.
- **History [V]:** on 2026-11-13, DK's mapping named 116 of 411 game-state bytes and Tapper's 11 of 1,255 changed bytes (progress.md:143, 148). The mappings now name 268 and 154 addresses. No row or gate holds the share.

### Phase 10: picture pass
- **Kind:** recursion with a computed measure.
  - The idle finder runs `gp picture --propose --line` on each scoreboard line below full and files rows (loop.md:204).
  - Rows close on `LINE background/sprites at least N` (loop.md:295-299).
- **Judgement in it:** the scoreboard's lines. `gp game new` writes none (loop.md:249), and Tapper's 31 lines were added on the owner's word, bar by bar (cdcc9bb, 1b5fa0d, a8d088e, e85c197, 43123ad).
- **History [V]:**
  - DK: picture was first measured five hours after the first model commit. Every body was a box (dk-25m-retrospective.md:175-183).
  - Tapper: on 11-16 the picture matched on 3,694 of 54,884 screen frames (01010ef). Today all 31 lines are at 100% state, and background and sprites are within a few frames of full (`~/.gameprinter/work/scoreboard/tapper.json`, read by py2/sb2.py).

### Phase 11: sound pass
This phase is not one of the 20 steps.
- **Kind:** agent judgement. No stop measure is computed for the model's sound: the scoreboard has GAME STATE, BACKGROUND and SPRITES (loop.md:255-259), and progress stage 8 says "sound aren't counted yet" (progress.md:105).
- **Evidence tools:** `gp sound capture`, `fidelity`, `compare` and `decode`. They hold captures to register logs, not the model's output (docs/sound.md:176-178).
- **History [V]:** DK's driver "was read by hand from a scratch disassembly and copied as the dk_sound hook (633 lines)" (dk-25m-retrospective.md:187). It is 1,187 lines now. For Tapper's requests, docs/sound.md:176 says "None is bound to the model yet". Commit e838e8f (11-18) scores sound requests by queue, which reaches the gate only through mapped RAM [I].

### Phase 12: looks locked
- **Kind:** the person's judgement. A scoreboard line near full files a `confirm-LINE` row "asking you" (loop.md:300). The owner's YES runs `gp mechanic approve`, and approved.toml then holds the gate to that look (CLI.md:222).
- **History [V]:** Tapper has 31 locked looks, from 28 "lock the look" commits between 11-20 and 11-23. DK has none.

### Phase 13: full run
- **Kind:** a deterministic measure (P9, `gp progress --measure`), then agent work on where the two games part (P10).
- **History [V]:** today `gp progress --next` puts Tapper at "stage 9 of 12: A full run ... hasn't been checked yet" and DK at "stage 7 of 12: Fixing the model ... 112 of 115 clips". This home holds no measure under `work/progress/`. The only full-run numbers are from 2026-11-13: DK at 38% and Tapper at 866 of 10,839 frames (progress.md:137-148).

### Phase 14: held-out runs
- **Kind:** a person records the runs (STOP AND SEAL), and the coordinator scores them (`gp sealed score`, which gp serve's measurer runs; loop.md:291).
- **Stop measure:** the ledger lines (computed).
- **History [V]:** DK has 2 sealed runs, at 100% on 2026-11-04 (`~/.gameprinter/sealed/donkey-kong/ledger.txt`). Tapper has none (`~/.gameprinter/sealed/` holds only donkey-kong; the scoreboard's `held` is `{}`).

### Phase 15: publish
- **Kind:** the person's YES (P11).
- **Gap [V]:** P12 checks `work/published/GAME.json`, and "nothing writes it yet" (progress.md:23). Tapper was published as 0.1.12 to 0.1.14 by hand-run gates and scripts (0e81a46, c652e9f, per the history agent).

### Phases the documented journey lacks
These show up in the history but are not in the 20 steps or in P0 to P12 [V by history; the grouping is I]:
- the platform itself (Phase 2)
- a game-specific auto-player (Tapper)
- mapping widening (Phase 9)
- scoreboard lines (Phase 10)
- the sound pass (Phase 11)
- look locks (Phase 12)
- quirk and settings rulings: DK's "every behaviour a purist would expect is modelled behind a switch" (dk-25m-retrospective.md:123); Tapper's Easier settings after "i cannot pass level 7"
- tool upkeep: 372 of Tapper's 609 quest rows are tools rows, and 127 are the loop's own trouble rows

## 4. Gaps

A gap here is something neither the `/gp:port` flow nor any gp command or MCP tool covers. Each says where it showed up and how much depended on it.

1. **Clips of play with no person and no game driver.**
   - Missing: a generic player that clears a new game's levels and records the play.
   - What filled in:
     - Tapper: a 1,262-line beam-search auto-player that an agent wrote for this one game (tapper/autoplay/src/main.rs:1-40; checks.toml:24-29). It made the milestone-3 plays and the full cycle through level 15 (oracle-mame.md:186).
     - DK: TAS movie 5658S, found by hand, and the owner's hand-offs.
   - Why the generic tools fall short [V]: `gp mechanic autoplay` runs only a game's own driver ("A game without one has none", CLI.md:223). The decision-model player `gp farm` and `mechanic demo` exist, but blind play "stops at 'play start: no start run reaches play'" on DK (bring.md:270). No command finds a TAS movie that syncs: `gp game new` "doesn't find a movie that syncs" (bring.md:51).
   - Depended on it: the whole corpus of both games, P9's playthrough, and phase 14.

2. **RAM bytes to a state mapping.**
   - Missing: a proposal for the entities' fields, counters, slots and level grid from a run.
   - What exists: the player (blind), `[slots]` (`gp track --propose-slots`), draws (`--find`), labels drafts (arcade), and the ignore list (NES only).
   - What filled in [V]: agents typed the rest. DK's player bytes were read off RAM dumps by hand (dk-25m-retrospective.md:72-86). The retrospective's rank-12 "gp mapping propose" (:244) does not exist.
   - Depended on it: 202 and 105 fields. This is also what every score compares.

3. **Hooks.**
   - Missing: anything that proposes a hook, or a component that would replace one.
   - What filled in: 11,326 and 8,629 lines written by agents, much of it copying routines read from the ROM: 636 and 668 distinct addresses cited [V].
   - Depended on it: for Tapper, the whole of play, flow, attract and sound (0 rule machines). For DK, the enemies, scenes, sound and cycle timing.

4. **Presentation on an arcade board.**
   - Missing: a proposal for the board table's looks and palette writes. `gp sprites capture` only proposes on arcade (bring.md:276).
   - What filled in [V]: workers fitted 34,508 lines against `gp picture`, frame by frame, 11-14 to 11-23.
   - Depended on it: 86% of Tapper's model lines.

5. **Sound in the model.**
   - Missing: a measure of the model's sound against the original's, on the scoreboard or the ladder.
   - What filled in [V]: DK's driver copied by hand into a hook; Tapper's request queue.
   - Depended on it: all sound, unmeasured beyond mapped RAM [I].

6. **A new arcade board or an unread NES mapper.**
   - Missing: the emulator. gp-arcade plays Tapper's board.
   - What filled in [V]: two days of tool work before Tapper's first commit.
   - Depended on it: everything for that platform.

7. **Arcade-only holes.**
   - Missing [V]:
     - `gp mechanic sweep jump` is NES-only (bring.md:272).
     - `gp localize` refuses arcade (bring.md:292).
     - `--write-ignore` is NES-only (progress.md:13).
     - `model static --clips/--unread` doesn't work on arcade (bring.md:252).
     - TOOL-GAPS-2026-11-13.md lists 16 more, some since fixed (`gp input-log fork` exists now).

8. **Multiple ROM sets.**
   - Covered [V]: roms.toml holds 5 sets, the asset map holds 5, and one model plays every set (bring.md:181).
   - Partly missing [I]: the scoreboard and corpus are scored on one set. I found no gate that scores the other sets.
   - Depended on it: little behavior; mostly art.

9. **What nothing measures.**
   - Sound (above).
   - Held-out pictures: "A sealed run's pictures aren't checked" (loop.md:291).
   - The mapping's coverage as a gate.
   - Mutant catch rate as a gate: the bench takes up to an hour and is capped at 20 (benchmarks.md).
   - The full run: never measured in this home for Tapper.
   - Approved looks on DK: none.

10. **Seeding and closing the journey.**
    - No sealed-run row is seeded (checklists.toml:9-10).
    - The scoreboard starts empty, and lines are the owner's.
    - P12 is unreachable (progress.md:23).
    - `gp loop train` and every landing are the person's (loop.md:130, 316).

## 5. What to leave to an agent and what gp must decide

The test I used: a step can be left to an agent only when all three of these hold.
1. Its output is a patch that a deterministic gp measure accepts or refuses before it lands.
2. That measure was fixed before the agent started, and the agent cannot change it.
3. Two different passing outputs would be equally good for "same ROM, same model, same experience for anyone".

A step must be deterministic in gp when its output decides any of these:
- what is measured: the mapping, the scope, the corpus, the scoreboard lines, the bars
- when a phase stops
- which step comes next

Applied to each phase:

| Phase | Agent or gp | Why |
|---|---|---|
| 0, 1, 3, 7 | gp (they are) | Fixed steps |
| 2 platform | gp | The oracle decides. An agent may write emulator code, but only through the tool gate against MAME or Mesen |
| 4 static harvest | gp | It is the input every later step reads |
| 5 player, stage, scope, draws | gp, failing today | These choose what is compared. Left to an agent, the agent picks its own exam. Today an agent types the stage byte, the scope and most fields |
| 6 clips | gp for the choice and the stop measure; agent only to aim a search | The corpus is the exam. Its stop (coverage, mutants) should be a gate, and is not |
| 8 element fixes | agent | Passes test: the gate refuses a worse patch, and the corpus is fixed. But it fails part 3 when the corpus is thin |
| 9 mapping widening | gp should decide which bytes; agent may name them | Same reason as phase 5 |
| 10 picture fixes | agent | Passes test: the scoreboard frames are the measure. Choosing the lines is the owner's today and should be gp's (one line per level the stage byte shows) [I] |
| 11 sound | agent today; fails test | No measure to refuse a wrong patch |
| 12 looks | person | By the owner's rule ("Only a look asks the owner", loop.md:249) |
| 13 full run | gp measures, agent fixes | Passes test once measured |
| 14 held-out | person records, gp scores | By the rule that no worker reads them |
| 15 publish | person | Spends or makes public |

Two current habits put rules in an agent's memory rather than in gp [V from the memory index; their content is I]:
- The coordinator answering model fix cards "when the gate measures closer" (memory "answer-fix-cards-myself").
- Filing a tools row for every hand fix (memory "loop-is-self-improving"). The loop files its own trouble since 2026-11-20 (loop.md:206).

The first is the kind of rule the owner wants in gp.

## 6. What the user would see: a timeline

From `/gp:port ~/roms/new.nes` to a published game, with the history's durations:

1. **Minutes 0 to 5:** `next` says P1 or P2. The plugin runs `roms add`, `roms scan` and `game new` through gp_run [V, port.md]. If the runner is off, each write is refused with the NO RUNNER banner, and the person must run `gp serve`, `gp loop set --runner on` and set a clip agent themselves (loop.md:243-245). That is ask 1.
2. **Minutes 5 to 15:** the skeleton checks pass. Landing the skeleton through the model gate puts a card on the page (gate.md:17). That is ask 2 [I: the first gate of a new game may take the "a new game" path, gate.md:78].
3. **P3:** `gp model blind` runs. On a platformer it may find the player. On DK it failed and took about 2 h by hand (dk-25m-retrospective.md:43). An arcade game outside Tapper's board stops here for tool work (two days for Tapper's board).
4. **P4:** triage tries the 7 to 11 seeded rows. With no auto-player and no movie, rows come back "needs you" with a start point and what to do [I]. The person plays: DK took about 27 hand-offs over a day in six bursts (dk-25m-retrospective.md:105). The page's clue system nudges them (progress.md:45-55).
5. **P5 to P7:** the runner imports and scores. Workers take "the clip that goes wrong first". Each fix is a card the person answers YES or NO, about half an hour a landing with others waiting (loop.md:197).
   - Tapper's talk logs hold 163 player turns: 43 YES, 19 NO and 101 in their own words.
   - Behavior took about a day for DK 25m and about 4 days for Tapper's state.
   - Worker cost [V]: the runs ledger (2026-11-27 and 11-28 only) holds 79 runs, $201.47 and 16 hours of worker time (py2/runs.py).
6. **Scoreboard lines:** the person must say which parts to hold (Tapper: bar by bar). Without lines, the picture recursion does not start (loop.md:204).
7. **Picture pass and locks:** Tapper took about 9 days (11-14 to 11-23), with 31 look locks, each the owner's YES on a confirm row.
8. **Sound:** an agent copies the driver into a hook. Nothing tells the user how close it is.
9. **Full run and held-out runs:** the person records a long run and seals runs (STOP AND SEAL). P9 needs the longest store recording (progress.md:110).
10. **Publish:** the person's YES. The ladder never shows P12.

The person is asked something at three points: setup (1 or 2 times), each "needs you" row, and every model landing. Beyond those come the scoreboard lines, each look lock, the sealed runs and the publish. On Tapper's scale that is well over a hundred answers [V counts above; total I].

A one-shot would stall at these points today, in order:
1. No runner (exit 3).
2. Blind discovery failing on the player.
3. Triage with no driver and no movie, which means the person plays.
4. Every model landing waiting on a card.
5. An empty scoreboard.
6. No sound measure.
7. No sealed-run row.
8. P12.

## 7. What I could not determine

- Donkey Kong's full build history. It is in the old game-printer repo, kept only as `~/.gameprinter/archive/game-printer.bundle`. Reading it needs a clone (a write), so I did not open it. The DK durations come from dk-25m-retrospective.md and HANDOFF-2026-11-04.md.
- How many model-gate cards the owner answered on the page in all. The talk logs give 43 YES and 19 NO, but cards answered by the runner or the session are not in them.
- Whether Tapper's model produces sound at play time from the player's own sound CPU, or only queues requests. I read the hook's header, not its run.
- Whether the first gate of a new game needs a card.
- Whether any gate scores the other four Tapper sets.
- Whether a decision-model player (`gp farm`, `mechanic demo`) could clear a level of a new game. Nothing records a try on Tapper.
- The Tapper bench (`~/.gameprinter/work/bench/tapper/`) has no report. It looked stopped or unfinished on 2026-11-28.
