# Mixing mutants, and other ways to score fewer passes

Research for `gp bench clips`, 2026-11-28. Read-only: no repo file changed, no bench run. Tags: [verified] means read in the code or counted from the files named; [inference] means my reasoning or an estimate from those numbers.

## Short answer

Mutants can be mixed with no risk of their behavior mixing only when no clip reads both of them: their changed elements (a kind, a level) must have disjoint clip sets in the real score's per-clip reads, and the combined run's own reads must confirm, clip by clip, that it never touched the other member's element. Under that rule the attribution is exact, by the same guarantee `--reuse` already relies on. But a mixed pass of that kind plays the same clips the separate passes would have played, so it saves only the fixed cost of a pass (at most about 14 s of Donkey Kong's 43 s), and only about 500 of Donkey Kong's 1,604 mutants qualify (the 25m, 50m, 75m and 100m stage parts). Tapper has almost none.

Mixing mutants that share clips is classic group testing. A caught batch must be split down to single mutants, so every reported catch is still confirmed alone. A clean batch proves its members uncaught only on the assumption that no member masks another. If that assumption fails, a caught mutant gets reported as uncaught, which makes the corpus look worse than it is. At the catch rates measured (Donkey Kong 12 of 20 today, 481 of 941 in the 2026-11-05 full run), group testing needs more passes than scoring each mutant alone: 1.26 to 1.73 passes per mutant for batch sizes 2 to 16. It pays off only in a stratum whose catch rate is below about 0.3.

The large savings come from elsewhere:

1. Stop making presentation mutants. 10,775 of Tapper's 11,023 mutants (97.8%) change `levels.main.present`, which the model's own classifier calls presentation, and 89 more change `entities.*.board_sprite`, documented "Presentation only". `worse` compares state alone, so these can't be caught. In today's 20-mutant Tapper run, 11 of the 20 passes are such mutants, about 1.7 h of a roughly 3.2 h run. Without them Tapper has 159 mutants, few enough to score them all.
2. Stop a mutant's pass at its first worse clip. On Donkey Kong's timings this would cut a caught mutant's pass from about 41 s to about 21 s, roughly 28% off today's 20-mutant run.
3. Report the caught share weighted by each kind's population, with a confidence interval. Today's "12 of 20" gives each kind 4 mutants whatever its size, so it doesn't estimate the corpus's catch rate (95% Wilson interval 0.39 to 0.78).

## What the code does today

[verified] Mutants are made from the behavior sections only (`entities`, `levels`, `cameras`, `rules`, `counters`) plus `model.systems`, skipping keys named `sprite`, `description`, `note`, `size`, `tile_size`, `kind_property`, `solid_property` (crates/gp-cli/src/mutants.rs:121-131). `present` and `board_sprite` are not skipped. Each scalar gets one change (an integer +1, a fraction +0.0625, a flag flipped), each numeric array one per element, each transition one deletion, each `if` one drop, each `stops`/`stops_at_once` item and each tile kind one drop, and each adjacent pair of systems one swap (mutants.rs:222-403). `spread` gives the kinds equal turns and spreads each kind's share evenly over its list (mutants.rs:491-515).

[verified] The bench scores the real model once with `gp corpus score --run real` (bench_clips.rs:684-688). It then scores each mutant in its own process with `--model DIR --reuse real.json` (bench_clips.rs:728-743, loop at 762-795). A mutant is caught when `worse` finds a clip that was exact and isn't now, or has a higher score, fewer frames together per thousand, or an error (bench_clips.rs:577-596). Nothing in `worse` looks at the row's `screen` measure.

[verified] `--reuse` does two things (corpus_score.rs:1512-1551, affected.rs:186-325):
- It scores only the clips whose recorded reads meet an element that changed (`ReadSet::meets`, gp-interp/src/reads.rs:58-64). Any change to what every clip reads (the spec outside the five lists, the pictures, the catalog, the mapping and so on) rescores every clip (affected.rs:227-246).
- Every clip the real score had exact stops at its first split (affected.rs:202-212, scenario.rs:616).

[verified] The reads guarantee is documented at gp-sim/src/reads.rs:6-11: "a run that noted no read of an element ran the same whatever that element holds". A clip's reads include its start's and its hook module's (scenario.rs:622-631).

[verified] So a pass already skips the clips that can't see the mutant, and already stops each clip at its first split. It doesn't stop the pass at the first worse clip: all selected clips run in the worker pool (scenario.rs:555-560, pool.rs:149), longest first (scenario.rs:543-554), and `worse` is computed afterwards. The pool uses half the cores by default (pool.rs:76).

[verified] Per-clip scenario results are cached under `$GP_HOME/work/regenerate/RUN` (clipset.rs:1028). In the bench, `GP_HOME` is the bench's home, which `fresh_work` deletes at every run (bench_clips.rs:334-348), so nothing carries over between bench runs.

## The data that decides independence

[verified] gp already records, per clip, which spec elements a run read. `gp corpus score --json` writes `reads` by clip id (corpus_score.rs:1951), as `ReadSet` names per list: `kinds`, `levels`, `machines`, `counters`, `cameras`, `hooks`. Read whole gives `*`. In the last real scores (~/.gameprinter/work/bench/*/real.json):

| | Donkey Kong (115 clips, 144,804 frames) | Tapper (97 clips, 116,727 frames) |
|---|---|---|
| machines, counters, cameras | read whole by every clip | read whole by every clip |
| levels | main by all; m100 by 27, m75 by 23, m50 by 23 | main by all (the only level) |
| kinds | 35; 13 read by every clip, the rest by 5 to 114 | 16; 7 read by every clip, the rest by 3 to 82 (dancer 3, legend 10, scene_customer 17, tip 26) |
| hooks | 17; 6 by every clip | 7; 4 by every clip |
| elements no clip reads | none | none |

[verified] m50 and m75 share no clip; m50 and m100 share none; m75 and m100 share 5.

This is element-level data. It can't tell two states of one machine apart, or two counters, or two fields of one kind. All rule mutants (`rules.*`: transitions, conditions, `stops`, periods) and all counter mutants therefore have the whole corpus as their clip set. [inference] Finer data would need new noting: which machine states were entered and which transitions were evaluated, which counters were changed or tested, and which `ext_params` a hook read. The `Parts` mechanism notes by list index only (gp-sim/src/reads.rs:217-300), and machines and counters are walked whole every frame.

Other per-clip data I checked:
- [verified] A row has `moved`, the mechanics owning the measures the original's values move on (gp-interp/src/scenario.rs:903-906). It describes the original's side at mechanic level (Donkey Kong: platformer.run, jump, contact, core.counters, flow, modes; Tapper: tapper.bartender, core.counters, tapper.sound). It is too coarse to attribute anything, and it isn't a read of the model.
- [verified] gp-coverage and games/known/coverage measure the original ROM's coverage (executed ROM bytes, RAM written, screens), not which model parts ran.
- [verified] A row has no per-clip time. The pass time is only in the run manifests (home/runs/DATE/*.json, `duration_ms`).

## Masking, and which direction is safe

Let M = A + B be the model with both mutations, scored with `--reuse`, every clip exact on the real model (true for both games: 115 of 115 and 97 of 97 exact [verified]).

Clips no member's element reads keep the real row. That is sound by the reads guarantee and is what `--reuse` does already.

On a clip c where M is worse (it split): the split could come from A, from B, or from the two together, and the clip stopped there, so nothing later in it is known for either member. One mutation's early desync can hide the other's effect. So a caught batch says nothing about any one member. It must be split, and a member is reported caught only from a pass of its own. That keeps the caught direction sound. It also costs extra passes: a batch whose members are all caught costs 2k - 1 passes under binary splitting, against k.

On a clip c where M plays exact to the end: each member is uncaught on c only if no member masks another. Masking here needs a member that changes the run's internal course with no observed difference, and so makes the other's changed code unreachable. Two examples: Y deletes a transition whose effect another transition covers on that clip, while X changes the `after` of the deleted one; or Y drops a `stops` entry for a system X's constant lives in. That can't be ruled out from element-level reads, so a clean batch is a claim resting on an assumption. If the assumption fails, a caught mutant is reported uncaught. For a measure of corpus quality that is the conservative error: the corpus looks worse than it is. But the bench lists uncaught mutants as coverage holes (docs/plan-extraction-process.md:100), so such an error sends someone after a hole that isn't there.

The provable case. Suppose the clip sets of A's element and B's element, taken from the real score's reads, are disjoint, and on every clip the combined run's reads (written by the combined pass itself) meet at most one member's element. Then on each clip M ran exactly as that one member alone would have, up to the same split or to the end. Every member's verdict on every clip is the verdict it would have alone. No splitting is needed, and masking is impossible. [verified for the parts: reads per clip are written for the combined run, including runs stopped at a split, since `noted` wraps the run (scenario.rs:616-631). The argument itself is inference from the reads guarantee.] The post-check matters. A member could steer a clip into reading the other member's element, which no prior data can exclude. A clip that fails the check is rescored with each member alone (`--only`).

Expected passes for group testing with binary splitting, from a simulation of independent catches at rate p (scratchpad py/gt.py; first number passes per mutant, second relative time). Time assumes a clean pass costs 1 and a caught pass 0.885, which is Donkey Kong's ratio today (40.9 s caught against 46.2 s uncaught, from the run manifests):

| p | alone | k = 2 | k = 4 | k = 8 | k = 16 |
|---|---|---|---|---|---|
| 0.6 (DK today, 12/20) | 1.00 / 0.93 | 1.34 / 1.22 | 1.55 / 1.41 | 1.66 / 1.51 | 1.73 / 1.56 |
| 0.51 (DK JU full run, 481/941) | 1.00 / 0.94 | 1.26 / 1.16 | 1.44 / 1.31 | 1.55 / 1.41 | 1.62 / 1.47 |
| 0.3 | 1.00 / 0.97 | 1.01 / 0.95 | 1.07 / 1.00 | 1.16 / 1.07 | 1.22 / 1.13 |
| 0.2 | 1.00 / 0.98 | 0.86 / 0.82 | 0.84 / 0.79 | 0.91 / 0.84 | 0.95 / 0.89 |
| 0.1 | 1.00 / 0.99 | 0.69 / 0.67 | 0.58 / 0.55 | 0.56 / 0.53 | 0.59 / 0.55 |

With a first-worse stop (a caught pass costing about 0.45), batches get cheaper. Even then, at p = 0.5 to 0.6 a batch costs 0.77 to 0.95 against 0.67 to 0.72 for scoring alone. [inference] Every kind's measured rate is above 0.3: in the 2026-11-05 Donkey Kong JU run, input 45/116, constant 361/699, transition 54/81, order 3/8, period 18/37 (docs/plan-extraction-process.md:106-115). So group testing doesn't pay on Donkey Kong in any kind. Tapper's rate is unknown until today's run ends.

## Lowering the count without mixing

Compared, largest first:

| Way | Sound? | Donkey Kong | Tapper | State today |
|---|---|---|---|---|
| Don't make presentation mutants | Yes, if presentation never reaches the state curve, as the classifier says (gp-model/src/classify.rs:10, 159-160, 184) | 47 of 1,604 (2.9%) | 10,864 of 11,023 (98.6%): 10,775 in `levels.main.present`, 89 in `entities.*.board_sprite` | Made and scored. `board_sprite` is documented presentation at gp-model/src/model.rs:618-625 but falls to Mechanic in classify.rs:156 |
| Skip mutants whose element no clip reads (uncaught with zero passes) | Yes (reads guarantee) | 0 today | 0 today | `--reuse` keeps every row but still costs a process. Worth it only with finer reads |
| Score a mutant only on the clips that read its part | Yes | Already done. Mean share of corpus frames a mutant's clips hold: constants 0.65, input 0.96, transition, period and order 1.0 | Sim constants 0.90, order 1.0 | Done by `--reuse` |
| Stop at the first split in each clip | Yes | Already done | Already done | `--reuse` stop list |
| Stop a mutant's pass at its first worse clip | Yes for caught or not; per-clip catches (`catches_by_clip`) are lost | Caught pass from ~41 s to ~21 s; 20-sample run 862 s to ~620 s | Unknown: depends on where its catches fall against the 27,707-frame clip | Not done |
| Pack mutants with disjoint clip sets in one pass | Yes, with the post-check | Saves at most ~14 s per merged mutant on ~500 stage-local mutants, about 1.5 h of a ~19 h full run (~7%) | ~17 mutants (dancer with scene_customer) | Not done |
| Duplicate mutants (same result twice) | n/a | 0 (no repeated items in any `stops` or `transition` list) | 0 | None exist |
| Population-weighted sample with an interval in place of a fixed 20 | Yes, for the rate; not a list of every hole | +/-0.10 at 95% needs about 97 mutants, +/-0.05 about 385 | Without presentation, the census of 159 is the answer | Equal quotas per kind, no interval |
| Keep mutant results between bench runs | Yes, if keyed by mutant text, clip recipe and the fingerprint's global part | Large for reruns after small corpus changes | Same | Lost: the bench home is wiped (bench_clips.rs:334-348) |

Notes on the table:
- [verified] Donkey Kong's 20 mutant passes took 31 to 47 s each (home/runs/2026-11-28). A least-squares fit of time against the share of corpus frames played whole (the clips that didn't catch) gives about 14 s + 32 s x share. Since stopped clips aren't free, 14 s is an upper bound on the fixed part. [inference] The fixed part covers process start, loading, the start translation and the fingerprint. That is what packing and a multi-mutant process would save.
- [verified] Tapper today: real score 709 s, wrong model 567 s, first mutant 571 s. The second mutant (constant-918, a `levels.main.present` palette cell) was still running at 14:11. The longest clip, tapper.gameover-no-place-in-table.001, has 27,707 of 116,727 frames (24%). [inference] With half of 18 cores as helpers, a pass whose longest clip isn't stopped can't end sooner than that one clip takes. Running two mutants at once, or several models in one process, would fill the idle helpers. I couldn't check this without per-clip times.
- [inference] A presentation mutant changes the pictures hash in the fingerprint (affected.rs:78-85) and, for Tapper, the one level every clip reads. So it rescores every clip in full and can never be worse by `worse`. Each costs a full pass, about 570 s on Tapper.
- [verified] The Tapper model has no `transition`, `if`, `stops` or `after` paths in its behavior sections, so it makes only constant and order mutants (11,015 and 8). My replica of `propose` counts 11,023 in all, matching the run's names (constant-10098 is the 12th of 12 even spread picks over 11,015). Donkey Kong: 1,604, matching the report's `made`.

## By kind

Counts from a replica of mutants.rs `propose` run on the two model.toml files (scratchpad py/count.py). Donkey Kong's total matches its report (1,604). Tapper's matches the spread names in its mutants.toml.

| Kind | Donkey Kong | Tapper | Mix with its own kind? | Mix with other kinds? | Why |
|---|---|---|---|---|---|
| constant | 1,260 (47 presentation; 1,213 state: player 120, levels m75 121, m100 111, main 109, m50 96, counters 89, rules 65, fire 56, barrel 51, ...) | 11,015 (10,864 presentation; 151 state: customer 35, player 28, flow 24, bars 23, levels.main 17, ...) | Provably safe only across elements with disjoint clip sets (DK m50 with m75 or m100; stage-only kinds). Across other elements, only by assumption. Never within one element (cells of one table, fields of one hitbox can interact) | Same rule; never with order | A bump changes values, not control flow, so masking is unlikely between unrelated elements, but element-level reads can't prove it |
| input | 168 (rules 128 via machines, levels.main tile kinds 21, player 7, ...) | 0 | No: every rule mutant's clip set is the whole corpus (machines read whole) | Not provable; never with a mutant in the same machine state or level | Dropping a condition or a `stops` entry changes control flow and can make another mutant's code unreachable |
| transition | 116 (machines 101, player 15) | 0 | No | Not provable; never with a mutant in the same or target state | Deleting a transition removes paths: the strongest masker |
| period | 52 (machines 36, player 9, counters 7) | 0 | No | Not provable; never with a deletion or condition drop of the same transition | Same transition fields interact |
| order | 8 | 8 | No: adjacent swaps share a system, and two of them compose into a rotation that is neither | No: it changes the spec outside the lists, so every clip, and it changes every system's inputs | Global by construction. Only 8 per game; score alone |
| mapping | 0 (the code can't make it) | 0 | n/a | n/a | mutants.rs edits model.toml only |
| presentation (a subset of constant) | 47 | 10,864 | Don't make them | Don't make them | `worse` compares state only, so they are uncaught by construction |

## Proposal: two tool changes

### Change 1: mutants that can be caught, and an honest headline (mutants.rs, bench_clips.rs)

What it changes:
- `propose` drops every path that `gp_model::classify::classify_path` calls presentation. In the same change, `entities.*.board_sprite` is classified as presentation, as model.rs:618-625 documents. This needs the model parsed once with `Model::parse` and `simulation_slots`, which classify.rs already exports.
- The report adds `presentation_left_out` and `uncaught_by_construction` (mutants whose element no clip of the real score reads; zero today, but free).
- The headline becomes the population-weighted caught share with a 95% Wilson interval per kind and overall: kind k weighs made_k / made. The spread can stay. A `[bench] mutants = "all"` scores the whole set when it is small (Tapper's 159).

Test that shows it is sound:
- A unit test on a made-up model with `levels.x.present.*` and `entities.e.board_sprite.*` numbers: no mutant made in either, the other kinds' counts unchanged.
- classify's own test that `entities.e.board_sprite.extra` is presentation.
- A unit test of the weighted estimate: per-kind results in, the weighted share and Wilson bounds out, checked against hand-computed values (12/20 gives 0.387 to 0.781).
- One check on real data, once: score the 47 Donkey Kong presentation mutants (roughly 47 x 20 s, as their clips are the 23 m50 ones). All should be uncaught. If any is caught, presentation reaches the state and the exclusion must go.

Expected cut:
- Tapper: the population falls from 11,023 to 159. In a 20-mutant run, the 11 presentation passes (about 1.7 h) go to mutants that can be caught. Scoring all 159 takes about 25 h at 570 s, against an impossible 73 days for 11,023.
- Donkey Kong: 1,604 to 1,557 (-2.9%). In a 20-mutant run, almost nothing (about 0.15 of a pass on average).

### Change 2: stop at the first worse clip, and pack disjoint mutants (corpus_score.rs, scenario.rs, bench_clips.rs)

What it changes:
- `gp corpus score --reuse F --stop-at-worse`: once any scored clip's row is worse than F's row (the same rule as `worse`), the clips not yet started are not run, and the output marks the pass as stopped. Running clips would need a cancel flag checked per frame to stop as well. The pool already orders by cost. With a previous report present, the bench could order clips by how many mutants each caught last time, so likely catches come first. The bench passes the flag unless `[bench] catches = true` asks for the per-clip catch table.
- Packing: before scoring, the bench groups mutants whose elements' clip sets (from real.json's reads, through the same element mapping `affected::select` uses) are pairwise disjoint, and that are not order mutants. Each group is scored as one model. A member's verdict is the worse/not-worse of the clips in its own set. Any clip whose combined-run reads meet more than one member's element is rescored with each of those members alone, using `--only`. A group whose model can't be made is scored member by member.

Test that shows it is sound:
- On a made-up game with two levels whose clips are disjoint and one mutant in each, the packed pass's verdicts and per-clip catches equal the two single passes'.
- A clip made to read both levels is caught by the post-check and rescored alone.
- `--stop-at-worse` gives the same caught set as the full pass on the same made-up corpus.
- On Donkey Kong, once: the 20 mutants of today's run scored both ways give the same 12 caught. The stage-local mutants among the 1,604, packed against alone, give the same verdicts. The verdicts are equal by construction; this check guards the reads mapping.

Expected cut [inference, from the fit above]:
- Donkey Kong: the first-worse stop takes a caught pass from about 41 s to about 21 s, about 28% off a 20-mutant run, about 23% off a full run at a 0.51 catch rate. Packing saves about 7% of a full run more.
- Tapper: the first-worse stop saves whatever part of a caught pass comes after its first catch, which depends on the 27,707-frame clip and can't be estimated before today's run reports. Packing saves almost nothing.

Not proposed: mixing mutants that share clips (group testing). At the measured rates it adds passes (table above). It would also make the bench's uncaught list depend on a no-masking assumption. If a later run shows a stratum below a 0.3 catch rate (Tapper's hook parameters might be one), it could be tried there only, with batches of 4 to 8 and every catch confirmed alone. The test for it would be the DK full set scored both ways, counting the mutants reported uncaught by a clean batch but caught alone.

## What I could not determine

- Tapper's catch rate: the bench is running now and has scored 1 of 20. All group-testing numbers for Tapper wait on it.
- Where a pass's time goes: there are no per-clip times in a score row. I couldn't tell how much of Tapper's 570 s is the 27,707-frame clip, or how much of Donkey Kong's fixed part (14 s or less) is single-threaded. A per-clip `seconds` field in the row would settle both.
- Whether a presentation mutant can ever change a state row. The classifier says it can't (classify.rs:10). I didn't trace `present.board` code to prove that no mapped state reads it, and the one-time check in Change 1 is the proof I'd trust.
- Whether a kind mutant ever changes a global part of the fingerprint (the `spec` hash through `Spec::across`, or the mechanic catalog), which would make its clip set the whole corpus. Bumping a number shouldn't change either (`across` reads `walk.bump` presence and launchers; the catalog reads which components exist), but I didn't check each case. Running `gp corpus score --reuse real.json --impact` per mutant reports its clip set without scoring, but it needs the bench's home, so I didn't run it.
- Whether hooks read `ext_params` through the noted `Parts` path. The packing proof inherits `--reuse`'s guarantee: if a hook reads its kind's parameters without noting the kind, `--reuse` is already wrong today, for the same clips.
- The "millions" of Tapper mutants before the cap: today's code makes 11,023, so the earlier count must have come from different code or counting. I didn't look into the old one.
