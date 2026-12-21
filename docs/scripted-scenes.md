# Scripted scenes

A scripted scene is a stretch of a game that a script plays rather than the player: an attract demo, an instruction screen that walks a character through what to do, an intermission between rounds. Today a port models one with a hook in its game's `ext` crate, a body of Rust that writes each object's place and picture frame by frame. That hook is debt in the catalog, since its `like` names no component ([mechanics](mechanics.md), "The rule for game-specific code"), and it is the kind of hook code the package scan reads hardest: a routine that is a list of loads, stores and waits, written out as a function, keeps the routine's operands in their order, which is what the same-order signal looks for ([package scan](package-scan.md), "Transcriptions").

This page is the design of the other way: a scene is model data, found from the ROM's code by the tools, played by one general component in the model, and checked with the picture-gap detector. No game needs a hook for it. "Build order" lists the rows that build it, each with its measure. Issue 39 asked for it. Built so far: the model's `scenes` with its checks (scene-format), the scene player with the values it reads from the lift (scene-player, scene-lift-sources), `gp scene find` on an arcade romset and an iNES ROM (scene-find, scene-find-ines), `gp scene check` (scene-check) and the MCP tools (scene-mcp-tool). A start in the middle of a scene (scene-mapping) isn't built yet.

The example throughout is a made-up game, Rooftop, whose title screen runs a demo: a cat walks in from the left edge and stops under a chimney, a pigeon drops onto the chimney beside it, both hold still for a second, and the cat walks off to the right. Its addresses are made up too.

## Finding a scene

A scene is found from a clip that shows it and the code that ran in it, with the commands that exist today. Nobody reads the scene off the screen and types it in.

| Part | How it is found | What the model cites |
|---|---|---|
| The clip | A clip of the corpus or a probe's clip that plays the scene from power-on, and the frames A..B it runs in. Rooftop's demo runs from frame 600 to 960 of a clip that waits on the title | The clip and frames, in each step's evidence |
| The routine's entry | `gp code listing ROM --clips SET --only CLIP --frames A..B` lists the routines that ran in the window, with each instruction's count. The same with frames before A lists what ran before. The scene's routine is the one whose entry ran on every frame of the window and on none before it: Rooftop's $C400, with a count of 361 | `scenes.NAME.routine` |
| Its waits | A wait is a byte the routine counts down once a frame, and a branch after it that returns while the byte isn't 0. The listing gives that branch's ways: taken on every frame but the last of each wait, fell once a wait. The load that set the byte before the count started gives the wait's length: an immediate (`LDA #$3C`) or a table's row (`LDA $D210,X`) | A `wait` step, its `pc` the branch, its length the load's source |
| The object slots it writes | The state mapping's `[slots]` gives the address of each slot field (x, y, the picture byte, the flags; [state mapping](formats/state-mapping.md), "Slots"). `gp code listing ROM --clips SET --only CLIP --frames A..B --writes ADDR`, once for each, lists every instruction that wrote it in the window, with its count, its routine and where that routine was called from | A `set` step for each write inside the scene's routine |
| Where each value comes from | The instruction before each write, in the same listing. `LDA #imm` is an immediate, `LDA $D200,X` a row of a table, `LDA $0310` another slot's field, `INC` and `ADC #imm` a change of the field by an amount | The step's source, by address |
| The order | The first frame on which each write and each wait's branch ran, from the listing over the window. Two writes in one frame keep the order of their addresses along the routine's path | The order of `scenes.NAME.steps` |

A write in the window to a byte the mapping names no field for (a sound request, a screen tile) is listed apart as unexplained. It is either a field the mapping is missing, a part of the scene this design doesn't play yet ("Limits"), or the game's other work going on during the scene. `gp scene find ROM --clips SET --only CLIP --frames A..B` does the whole of this table in one run and prints a draft of the steps, with the state mapping beside the clip set (`--mapping` names another). It reads an arcade romset's main Z80 or an iNES ROM's 6502 (`gp_cli`'s `scene_nes`, which runs the console as `gp code listing --writes` does and reads each instruction's address as gp-events' footprint does). It follows a stored value back through the loads before it in the frame (`ld a,n`, `ld (ix+d),n`, a load from the program's bytes or from another slot's field); a value it can't follow is drafted as the number written and listed under "to do". A wait that moves a slot on each frame is drafted with the frames it held and its `each` writes, for the person or the agent to turn into an `until`. `--routine` names the routine when more than one fits, and `--while` the rule state for the draft's `while`.

## The steps

A scene is a list of steps. A step is a wait or a write, and each cites the instruction it models by its address (`pc`). Every number a step uses comes from the person's ROM through the lift, by the address it is at, so the model holds no number of the ROM's.

```toml
[scenes.demo]
routine = "$C400"
while = "title.demo"
then = "demo.over"
code = ["code_c400"]

[scenes.demo.actors.cat]
entity = "cat"
slot = 0

[scenes.demo.actors.pigeon]
entity = "pigeon"
slot = 1

[[scenes.demo.steps]]
pc = "$C40C"
set = { actor = "cat", field = "x", from = { imm = "$C40B" } }

[[scenes.demo.steps]]
pc = "$C412"
set = { actor = "cat", field = "y", from = { table = "demo_places.y", row = 0 } }

[[scenes.demo.steps]]
pc = "$C42A"
wait = { until = { actor = "cat", field = "x", at_least = { imm = "$C427" } }, each = [{ actor = "cat", field = "x", add = { imm = "$C421" } }] }

[[scenes.demo.steps]]
pc = "$C440"
set = { actor = "pigeon", field = "x", from = { actor = "cat", field = "x" } }

[[scenes.demo.steps]]
pc = "$C452"
wait = { frames = { imm = "$C44D" } }
```

A step is one of two kinds:

| Kind | Keys | What it does |
|---|---|---|
| `set` | `actor`, `field`, and `from` (the value) or `add` (an amount added to the field) | Writes one field of one actor |
| `wait` | `frames` (a value: so many frames) or `until` (a test on an actor's field or a counter: `at_least`, `below`, `equals`, each a value), and optionally `each`, writes made on every frame of the wait | The scene does nothing more until the wait ends. A routine that moves an object a pixel a frame until it reaches a place is one wait with an `each`, as the code is one loop of an add and a compare |
| | `same_frame` (default false) | The step after the wait runs on the frame the wait ends, for a routine whose branch falls through into the next step instead of returning. The listing shows which: a fall into the next step's code, or into an RTS |

A value is one of these:

| Value | What it is |
|---|---|
| `{ imm = "$C40B" }` | The byte at that address in the ROM's code: the operand of an immediate load or compare. It is read from the scene's `code` slots, `table` slots that lift the code's span as [cycles](cycles.md) ("Costs from the ROM's code") lifts it for a walk. A code slot is a lifted table of one column or byte rows of the program, and the address is found in it as the CPU sees the program: at the address itself (an arcade board's program from 0), from $8000 (an NES PRG of 32 KB, or the bank there) or from $C000 (an NES PRG of 16 KB), the first that falls in a span. An address in no span is refused by its path when the model loads |
| `{ table = "SLOT.COLUMN", row = N }` | A row of a column of a `table` slot, as `ext_tables` names a column ([model](model.md), "Entities"). `row_from` in place of `row` takes the row from a value (an actor's field or a counter), for an indexed load |
| `{ table = "SLOT", row = N }` | Feature `scene.from_rows`: a `rows` slot read whole, its bytes in row order as a hook's flat table. `row` (or `row_from`) is the byte's place among them, and a place past the end reads 0 |
| `{ actor = "cat", field = "x" }` | Another actor's field as it is when the step runs |
| `{ counter = "round" }` | A counter of the model |
| `{ value = 0 }` | A number the ROM doesn't hold as data, such as the 0 a `STZ` or the 1 an `INC` stands for, with evidence like any fact |

The fields a step writes are an actor's `x`, `y`, `vx`, `vy`, `facing`, `shown` (drawn or not) and `word0` to `word3`, the body's words that a sprite's clips already pick pictures by (`when.word`, [model](model.md), "Presentation"). A scene that writes a picture byte writes the actor's word, and the entity's sprite has a clip for each value.

How the package scan buckets a scene: `routine` and `pc` are reference keys, `imm` is a string of addresses only (reference too), `code` and `table` name asset slots whose recipe lifts them (from the ROM), and the rest is ours. A scene written this way adds no needs-rewrite item. A scene with the ROM's numbers typed in would be needs rewrite, as a hook with them is.

Each step is a fact with evidence: `evidence."scenes.demo.steps[2]"` gives the clip, the frames and the listing's line it came from, `observed` when `gp scene find` drafted it.

## More step kinds

A routine that branches, loops, calls another routine or writes the game's own counters is a scene too. Each key here is a named feature.

| Key | Feature | What it does |
|---|---|---|
| `set` with `counter` | `scene.counters` | Writes a counter in place of an actor's field. A name with `{}` is a family (`row_{}` is `row_0`, `row_1` and so on) and `index` picks one |
| `set` with `sub`, `xor`, `and` or `or` | `scene.ops` | Combines the value with what is there, as `add` does |
| `field = "word2.b1"` | `scene.byte_field` | One byte of a word, `b0` the lowest. The word's other bytes are kept |
| `when` | `scene.branch` | The step is passed over on a frame its test fails. A wait passed over takes no frame |
| `label` and `goto = { to, when }` | `scene.branch` | The scene goes on from the labelled step when the test holds. A jump takes no frame |
| `emit` | `scene.counters` | A model event fires |
| `make` | `scene.actors` | A body of a `lazy` actor is made |
| `clear = { entity or actor, where }` | `scene.actors` | Bodies of an entity, or of one of the scene's own actors, leave at once |
| `call = { scene }` or `call = { by, cases }` | `scene.call` | A callable scene runs and the caller goes on when it ends. Its waits are counted like the caller's own. With `by` the value picks the scene from `cases`, each an address or a number |
| `wait` with `frames` and `until` | `scene.wait_either` | The wait ends on whichever comes first |
| `while_counters = [TEST, ...]` on the scene | `scene.while_counters` | The scene plays while every test holds. Each test reads a `counter` and takes `equals`, `not_equals`, `below` or `at_least`, with `bits` for a bit set (`not_equals = { value = 0 }`) or clear (`equals = { value = 0 }`). It starts on the frame they come to hold and keeps its place from frame to frame. It stops on the frame one fails, and starts again from its first step when they hold again. With `while` too, the state must hold as well |
| `div` and `rem` in a value | `scene.divide` | The whole quotient and the remainder by another value, after `times`. A divisor of 0 gives 0 |
| `timer = { list, scene, delay }` or `timer = { list, clear = true }` | `timer.list` | A call of the scene put off by `delay` frames in the timer list's first idle entry, or every entry emptied ([model](model.md), "Timer lists") |
| `sound = { ask }` or `sound = { write, latches }` | `sound.requests` | A request put in the sound queue, sent at the next frame's start, or a byte written straight to each latch on this frame ([model](model.md), "Sound requests") |
| `spawn = { entity, slots, field, at, from }` | `spawn.first_free_slot` | A body of `entity` is made in the first slot from 1 to `slots` that no live body of it holds, the slot in `field`, at actor `from`'s body plus `at` (`x` mirrored when it faces left). With every slot held it makes none ([the model](model.md), "An object table in slot order") |
| `when = { any = { entity, where } }` or `{ none = ... }` | `test.any_body` | The test holds when some live body of the entity passes every test of `where` (`any`), or when none does (`none`). Each test names a `field`, `bits`, and one of `at_least`, `below`, `equals`, `not_equals` and `near` with `within`; the values may read an actor's field. It takes no other key of a test |
| `set_where = { entity, where, field, from or add, sub, xor, and, or }` | `bodies.set_where` | Every live body of `entity` that passes every test of `where` (as `any` takes them) has `field` written, a word's byte too, combined as `set` combines. The bodies are taken in the entity's slot order, each tested and written before the next, so a test that reads an actor's field sees an earlier write ([the model](model.md), "An object table in slot order") |
| `enter = [{ when, at }, ...]` on the scene | `scene.enter` | Where a start enters a scene that keeps its place, for a game that keeps no resume address. Each way has `when`, tests on counters as `while_counters` takes them, and `at`, a step's label. The first way whose tests all hold puts the scene at that step. A way with no `when` always holds. See "Entering a scene at a start" |

A test also takes `not_equals`, `bits` (the value is masked first) and `index`. A value also takes `word` (an actor's word by number), `index`, and a sum: `signed` reads the byte as signed, then `times`, `div`, `rem`, `plus` or `minus`, then `and`.

A scene on counters takes the place of a hook that calls `run_scene` each frame and works out the place itself. The hook sets a counter and the scene does the rest:

```toml
[scenes.hop]
routine = "$C500"
while_counters = [
  { counter = "mode", equals = { value = 2 } },
  { counter = "flags", bits = 4, equals = { value = 0 } },
]

[[scenes.hop.steps]]
pc = "$C504"
set = { counter = "digit", from = { counter = "score", div = { value = 10 }, rem = { value = 10 } } }

[[scenes.hop.steps]]
pc = "$C508"
wait = { frames = { value = 8 } }
```

An actor is one body unless it says more (`scene.actors`):

| Key | What it does |
|---|---|
| `count = N` | The actor is N bodies. A step or a value names one by `index`, and `all = true` writes every one |
| `lazy = true` | No body is made when the scene starts. A `make` step makes each, and a step with no `index` means the newest |
| `bind = { where, nth, make }` | The actor is a body the level already has, found on every step and never removed by the scene. `where` keeps the bodies whose field holds a value, `nth` picks one of them, and `make` makes one when none matches. `where` may also be a list of tests as `any` takes them (feature `bodies.set_where`): `where = [{ field = "x", at_least = { value = 50 } }, { field = "x", below = { value = 70 } }]` keeps the bodies with x from 50 to 69. With `make`, each test is `equals` |
| `bind = { caller = true }` or `bind = { other = true }` | In a callable scene (feature `scene.caller_actor`): the body whose transition ran the scene with `run:`, or the body that transition's `reach` reached. Run any other way, the actor has no body and its steps write nothing. It takes no `where`, `nth` or `make` |

A scene with no `while` and no `while_counters` is callable (`scene.call`). Its actors are all bound. A `call` step runs it, a rule's action `run:SCENE` runs it at once on the frame the transition is taken, and a hook runs it with `ExtCx::run_scene`.

A scene on `while_counters` with no `while` is run the same ways, when every actor of it is bound. So a scene that a start must draw before its first step needs no callable twin. A direct run plays from step 0. A `run:` action or a hook's run stops at its first wait that holds, and a `call` counts the scene's waits as the caller's own. A direct run leaves the place the scene keeps as it was: it neither starts the scene, moves it nor stops it. The scene's own turn goes on from its place as if the run never came. `gp model check` refuses a `call` or `run:` of a scene in a `while` state, or of one with an actor of its own.

```toml
[scenes.board]
routine = "$C4C0"
while_counters = [{ counter = "mode", equals = { value = 3 } }]

[scenes.board.actors.frog]
entity = "frog"
bind = {}

[[scenes.board.steps]]
pc = "$C4C0"
set = { actor = "frog", field = "x", from = { value = 40 } }

[[scenes.board.steps]]
pc = "$C4C4"
wait = { frames = { value = 8 } }

[[rules.game.states.ready.transition]]
on = "level.started"
to = "play"
do = ["run:board"]
```

A hook reads where a scene is with `ExtCx::scene(NAME)`. It gives `None` when the model has no scene of that name. Otherwise it gives a `gp_sim::scenes::SceneState`: `Off` when the scene isn't running, `At { step, frames, called }` while it runs, and `Done` once it has played to its end and its state or tests still hold. `step` is the scene's own step from 0, and `frames` the frames its wait has held. Inside a call, `step` is the call step and `called` holds the called scene (an index into the spec's scenes) and its step. A hook that owns random draws can act at a scene's step this way, with no frames counted of its own. The world is as it stands when the hook runs, so a hook that runs before `scenes` sees where the scene ended the frame before. A callable scene keeps no place and reads `Off`.

A hook steps a scene that keeps its place in its own turn with `ExtCx::step_scene(NAME)`. The step is the one the `scenes` system would take that frame: the scene's state and tests are read, and it starts, goes on from its place or stops. It keeps its place from frame to frame as ever. The step is made among the hook's requests when the hook returns, so the systems and hooks after it see its writes that frame. The `scenes` system then passes the scene over that frame. A hook that asks after the system has stepped the scene changes nothing, so a scene steps once a frame. It returns false when the model has no scene of that name or the scene is callable.

Use it for a hook that runs before `scenes` in `model.systems` and needs the scene's writes the same frame. A hook that only reads where the scene is uses `ExtCx::scene`. A hook that needs the scene's first steps drawn at once, with no place kept, uses `ExtCx::run_scene`.

```rust
fn step(&self, cx: &mut ExtCx<'_>) {
    // The scene's writes land when this hook returns, before `scenes`.
    cx.step_scene("hop");
}
```

### Entering a scene at a start

A start in the middle of a scene that keeps its place has the scene at its first step, unless the state mapping places it ("The scene player", "A start in the middle"). A game whose RAM holds a resume address gives `place`. A game that keeps no such address works out its place from other bytes, which the model reads as counters. The scene's `enter` says where those counters put it, and the mapping's `[[scenes]]` entry leaves `place` out:

```toml
[scenes.hop]
routine = "$C500"
while_counters = [{ counter = "mode", equals = { value = 2 } }]
enter = [
  { when = [{ counter = "phase", equals = { value = 1 } }], at = "land" },
  { at = "rise" },
]
```

```toml
# The state mapping.
[[scenes]]
name = "hop"
```

The ways are read once the start's counters are loaded. The first whose tests all hold puts the scene at the step labelled `at`, with its wait not yet counted and inside no call. A scene in a `while` state is put in that state as well. When no way holds the scene is left as the base world has it, and the load notes say which. `gp model check` refuses `enter` on a callable scene, an `at` no step is labelled with, and a test that reads an actor's field.

```toml
[scenes.pour]
routine = "$C480"

[scenes.pour.actors.tap]
entity = "tap"
bind = { where = { field = "word0.b0", equals = { counter = "bar" } } }

[[scenes.pour.steps]]
pc = "$C480"
label = "again"
set = { actor = "tap", field = "word1.b0", xor = { value = 1 } }

[[scenes.pour.steps]]
pc = "$C484"
wait = { frames = { value = 4 } }

[[scenes.pour.steps]]
pc = "$C488"
goto = { to = "again", when = { counter = "pours", below = { value = 3 } } }
```

## The scene player

One core system, `scenes`, plays every scene of every model (`gp_sim::scenes`). A model with a scene lists it in `model.systems` where the original runs its scene routine among the frame's other work, so the order is stated as every other system's is; a model with none doesn't list it, and steps as it did before scenes. The system steps its scenes in name order, or in the order `model.frame_order.scenes` gives (feature `frame.order`, [model](model.md), "Frame order").

| Part | What it does |
|---|---|
| Start | A scene starts on the frame its `while` rule state (`MACHINE.STATE`) is entered, or on the frame its `while_counters` tests come to hold. Its actors appear as bodies of their entities, taking none of a level's spawn slots, and the scene is at its first step. An actor's body is of a kind of its own, a copy of its entity's that the presentation draws as the entity, so no spawn by the view or despawn moves it |
| Each frame | From the step it is at, the scene runs steps in order until it meets a wait that hasn't ended, as a routine that steps its script once a frame does. A wait is tested first: one that holds runs its `each` writes and counts the frame. A wait of `n` frames holds on `n` frames, from the frame it is reached; the step after it runs on the next frame, or on the frame the wait ends with `same_frame`. `shown = 0` takes an actor out of the picture (it waits, as a body not yet in the level does) |
| End | After the last step the scene fires its `then` event (a model event, `model.events`), so the game's rule moves on as the original's routine does when it sets the next game state. The actors stay while the `while` state holds and go when it is left |
| Freezing | A state's `stops` can name `scenes`, as any system that moves things. A scene runs on frames the world is frozen only when the model says so, with `stops` on the other systems instead |
| The actors' own systems | A body a scene drives runs no other system: the platformer systems leave it where the scene puts it. An actor with `free = true` keeps its components, for a demo in which the scene only sets where a body starts |
| A start in the middle | Feature `mapping.scenes`. The state mapping's `[[scenes]]` gives the bytes that hold the address a wait goes on from and the bytes of the frames left ([state mapping](formats/state-mapping.md), "A start in the middle of a scene"). A start whose address a wait step cites, in the scene or in one it calls, enters the scene's state and sets its step, its wait's count and its calls. An entry with no `place` enters the scene by its `enter` ways (feature `scene.enter`, "Entering a scene at a start") |
| The state | The canonical state gains each running scene's step and wait count. Its version is a hash of the layout's code, so this changes it with no one counting |
| Its record | `gp_sim::mechanic::COMPONENTS` gains `core.scene`, class `flow`. A hook a scene replaces leaves the catalog's debt, and a game whose only hooks were scenes runs in the page's own build, with no module |

The player is the interpreter's own code, so a scene plays the same in the native interpreter and in the page, and the web parity check covers it like any system.

## Checking a scene

| Check | What it catches |
|---|---|
| `gp model check` | An actor whose entity isn't in the model, a `while` state no machine has, a `while_counters` or `enter` test of a counter the model doesn't declare or of an actor's field, an `enter` way to no label or on a callable scene, a `call` or `run:` of a scene in a state or with an actor of its own, a `then` event the model doesn't declare, a field no actor has, a `table` column the slot doesn't have, a `div` or `rem` that isn't a value. With `--assets`, an `imm` address outside every span of the scene's `code` slots |
| The scene's clips in the corpus, scored exact (`gp corpus score`) | Any frame of the scene the model draws differently: the screen measure compares the whole picture |
| `gp picture GAME --run RUN --clip ID --sprites DIR` over each of the scene's clips | Per frame, the original's sprites and the model's bodies: `missing` (a sprite of the original no actor covers) and `extra` (an actor over no sprite), with the runs of frames each holds for. A scene passes when no frame of its window has either. This is what names a step's error by where it shows: an actor that walks one frame late is `extra` on one side of its path and `missing` on the other for a frame at each of its stops |
| `gp scene check ROM --clips SET --only CLIP --frames A..B --scene NAME` | Each step against the original: the frame its `pc` first ran on in the clip's window (after the step before it) beside the frame the player first ran the step on, the scene played alone from its state (each counter its `while_counters` read put at the least number that passes them), both counted from the scene's first step. A wait is held to the frame it was reached. A wait one frame long or short shows here as the step after it moving by a frame, before any picture differs; the first step that differs is named by its `pc`, and the command exits 1. The model is `model.toml` beside the clip set (`--model` names another) and its lift is made from the ROM by the game's asset map (`--assets` names a lifted folder) |
| The package scan in the gate | That the scene added no needs-rewrite item, before and after the patch as for any change ([package scan](package-scan.md), "In the gate") |

## The MCP tool

`scene_find` is read only. It runs `gp scene find --json` through the server's own gp over the game's folder in the games checkout and its `corpus.toml`, on the ROM the request names (`rom`) or the one `gp mcp --rom` gave, as `moments` and the others run theirs ([mcp](mcp.md)), and writes nothing. `scene_check` runs `gp scene check --json` the same way, with `game`, `clip`, `frames` and `scene`. The agent puts the draft into the model by hand or with `model_edit`, and runs `gp model check`.

Its request:

```json
{
  "game": "rooftop",
  "clip": "title.003",
  "frames": "600..961",
  "routine": "$C400",
  "name": "demo"
}
```

`game` and `clip` are needed. Without `frames` the whole clip is read, and without `routine` the tool picks the routine as "Finding a scene" says and gives the others it weighed in `candidates`. `name` names the scene in the draft; without it, `scene`.

Its reply:

```json
{
  "routine": "$C400",
  "frames": "600..961",
  "candidates": [{ "routine": "$C400", "ran": 361, "before": 0 }],
  "actors": [
    { "actor": "cat", "slot": 0, "entity": "cat" },
    { "actor": "pigeon", "slot": 1, "entity": "pigeon" }
  ],
  "steps": [
    { "pc": "$C40C", "frame": 600, "kind": "set", "actor": "cat", "field": "x", "from": { "imm": "$C40B" } },
    { "pc": "$C42A", "frame": 601, "kind": "wait", "until": { "actor": "cat", "field": "x", "at_least": { "imm": "$C427" } }, "ran": 96 }
  ],
  "unexplained": [
    { "pc": "$C460", "writes": "$0480", "frames": "700..701", "why": "the state mapping names no field at $0480" }
  ],
  "toml": "[scenes.demo]\nroutine = \"$C400\"\n...",
  "next": "Put the draft into model.toml, then gp model check and gp picture --sprites over the clip"
}
```

`actors` takes each slot's entity from the state mapping's `[[slots.kind]]` by the object ID the slot held when the scene began; a slot whose ID no kind lists has `entity` empty, which is the person's or the agent's to name. `steps` hold the frame each first ran on and, for a wait, the frames it held. `toml` is the same draft as the model's text. A reply never holds a value of the ROM: each value is the address it is read from.

## What the model gains

Every part is optional and a named feature, so no version bumps ([model](model.md), "Features"). The paths, with the example's names:

| Path | What it holds |
|---|---|
| `scenes` | The model's scenes by name, a new top-level table beside `rules` and `counters` |
| `scenes.demo.routine` | The routine the scene models, by address (a reference key) |
| `scenes.demo.while` | The rule state the scene plays in |
| `scenes.demo.while_counters` | The counter tests that all hold while the scene plays |
| `scenes.demo.enter` | Where a start enters the scene by its counters: each way's `when` tests and the label `at` |
| `scenes.demo.then` | The model event fired after the last step |
| `scenes.demo.code` | The `table` slots that lift the routine's code, which `imm` values are read from |
| `scenes.demo.actors.cat.entity` | The entity an actor is a body of |
| `scenes.demo.actors.cat.slot` | The original's object slot the actor is, for a start in the middle and for `gp scene find` |
| `scenes.demo.actors.cat.free` | The actor keeps its own components |
| `scenes.demo.steps[*].pc` | The instruction each step models, by address |
| `scenes.demo.steps[*].set` | A write: `actor`, `field`, and `from` or `add` |
| `scenes.demo.steps[*].wait` | A wait: `frames` or `until`, with `each` and `same_frame` |
| `scenes.demo.steps[*].wait.each` | The writes made on each frame of a wait |

The system `scenes` joins the core's systems, which `model.systems` lists. The features are `scene` (a scene with `set` and `wait.frames` steps), `scene.wait_until`, `scene.wait_each`, `scene.from_table`, `scene.from_actor`, `scene.free_actor`, `scene.while_counters`, `scene.divide` and `scene.enter`, each in `crates/gp-model/src/feature_list.rs`. The state mapping gains `[[scenes]]` (`name`, `place` and `wait`) as feature `mapping.scenes`. An entry with no `place` enters the scene by its `enter`. The evidence table gains entries keyed by the steps' paths.

## Limits

A scene here moves objects. A scene that draws text or tiles on the background (an instruction screen's words) writes no object slot; its writes are listed as unexplained until a step kind `tile` writes a cell of the level, a later row. A demo that plays the game's own physics from a script of presses is an actor with `free = true` and a step that holds an input action, which is `ExtCx::hold`'s job for a hook today: that step kind, `hold`, is a later row too. A scene that draws random numbers or reads the player's input is not a script, and stays a hook until a component says what it does.

## Build order

Each row waits on the one before it (`--waits-on`), but scene-find and scene-mcp-tool need only scene-format and can go beside scene-player. A row lands with its measure in the same patch.

| Row | What it builds | Measure |
|---|---|---|
| scene-format | Built: `scenes` in `gp_model::model` (`gp_model::scene`) with its schema, the features, and `gp model check`'s reference checks | `cargo test -p gp-model scene` (a made-up model with a scene parses, formats back the same, and is refused with an actor of no entity, a `while` of no state and a `then` of no event) and `gp self schemas --check schema` |
| scene-player | Built: the `scenes` system (`gp_sim::scenes`), the canonical state's scene runs, each actor's own kind, and the record `core.scene` | `cargo test -p gp-interp compile::scene` (on a made-up game, a scene of a set, a wait of 3 frames, a wait until with `each`, and a copy from another actor: the cat's x frame by frame is the expected list, and `then` fires on the last step's frame) |
| scene-lift-sources | Built: `imm`, `table` and `row_from` read from the lift as the interpreter compiles the model (`gp_interp::compile`'s `scene`) | `cargo test -p gp-interp compile::scene`, the scene player's test (a made-up lift's code slot and table give each value at its address, and an `imm` outside every code span is refused by its path) |
| scene-mapping | Built: the state mapping's `[[scenes]]`, so a start in the middle of a scene loads its step, wait and calls | `cargo test -p gp-interp compile::scene` (`a_start_mid_scene_loads_its_step`, `a_start_mid_call_loads_its_stack`: a made-up mapping and RAM, the start at the wait whose address the bytes hold) |
| scene-find | Built for an arcade romset: `gp scene find ROM --clips SET --only CLIP --frames A..B [--routine ADDR]`, the draft from the code the clip ran | `cargo test -p gp-cli --bin gp scene_find` (a made-up trace that waits 8 frames on a counter and writes a slot's x from an immediate and another slot's x from the first's: the draft has the set, the wait and the copy in order, each with its `pc` and source address, and parses as a model's scene; a made-up Z80 store takes its source from the load before it) |
| scene-find-ines | Built: the iNES ROM's reader for `gp scene find` and `gp scene check`, a clip's window as the 6502 ran it: calls (a `JSR` or an interrupt), returns, each branch's way and each write with where its value came from (an immediate, a row of the program, RAM, a count up or down) | `cargo test -p gp-cli --bin gp scene_nes` (made-up instructions read in order, and a made-up iNES image whose NMI calls a routine that writes an immediate: the call, the write and its source in the trace) |
| scene-mcp-tool | Built: the MCP tools `scene_find` and `scene_check` (`gp_mcp::scene_tools`) over `gp scene find --json` and `gp scene check --json` | `cargo test -p gp-mcp scene_tools` (the tools are listed with their schemas and arms in `call`, and over a stand-in gp the reply is gp's, its values addresses) |
| scene-check | Built: `gp scene check`, each step's frame in the original beside the model's | `cargo test -p gp-cli --bin gp scene_check` (a made-up scene with a wait a frame short is named by the `pc` of the step after it; the right one passes) |
| scene-first-port | In the games repo, the first game with a scene hook moves it into `scenes` and drops the hook | `gp corpus score` on that game's scene clips, every clip exact, and `gp model mechanics` on its model listing one hook fewer and no new debt; `gp picture --sprites` over the scene's clips with no frame of `missing` or `extra` |
