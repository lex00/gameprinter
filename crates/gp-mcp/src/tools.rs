//! The tools: their names, descriptions, argument schemas and what each
//! does. docs/mcp.md is the reference; the names are the roadmap's with
//! `_` for `.` (`surface.describe` is `surface_describe`), since some MCP
//! clients allow only letters, digits, `_` and `-` in a tool name.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path as FsPath;

use gp_contract::{CONTRACT_FILE, Contract, Level};
use gp_interp::{Interp, Lifted};
use gp_model::{MODEL_FILE, Model};
use gp_runtime::{InputFrame, Runtime};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::edit::{self, ContractOp, Edit};
use crate::{Config, Reply, model_check, run_gp};

/// The most frames a preview runs: ten minutes at 60 frames a second.
pub const MAX_PREVIEW_FRAMES: usize = 36_000;

/// The most frames a preview reads its paths at.
pub const MAX_SAMPLES: usize = 1_000;

/// The longest AGENTS.md `surface_describe` returns.
pub const MAX_RECIPES_BYTES: usize = 64 * 1024;

/// The most events a preview returns.
pub const MAX_EVENTS: usize = 1_000;

/// One tool as the server lists it.
pub struct ToolDef {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    /// Changes nothing.
    pub read_only: bool,
    /// May replace what's there (a working copy's model or contract).
    pub destructive: bool,
    /// Calling it twice with the same arguments does what calling it once
    /// does.
    pub idempotent: bool,
}

fn schema<T: JsonSchema>() -> Value {
    let mut v = serde_json::to_value(schemars::schema_for!(T)).expect("a schema serializes");
    if let Some(o) = v.as_object_mut() {
        o.remove("$schema");
        o.remove("title");
    }
    v
}

/// Every tool, in the order an agent uses them. A new tool is a `ToolDef`
/// here, an arm in [`call`] and its argument type; a test checks that every
/// listed tool has an arm.
pub fn list() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "orient",
            title: "What gp can do, and the game played",
            description: crate::orient::DESCRIPTION,
            input_schema: schema::<crate::orient::OrientArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "next",
            title: "Where the port stands and what's next",
            description: "Where the port of a game stands (stands, one sentence for the person), the one next step and who does it (next.who: tools, agent or person; next.how says the page's button and the command), up to two other steps (also), what runs in the background and when to look again (running), anything that costs money or makes something public (waits_for_yes), and a clue when the person seems lost (clue). text is all of it as the terminal prints it. Read from files only, the same answer as `gp progress --next` and the status line on the page; it never starts work. Works before any game exists (it asks for the game's file) and on a finished port. The person's copies (a theme they are making, a new game from a template or from nothing) have their own steps: copies lists each with where it stands and whose turn it is, and copy (a copy's name) answers for one, with steps (each step, whose turn and which is now) and the same next, also and waits_for_yes. With wait_s (at most 30) it waits for the answer to change, so a hand-off or an answer the person gives on the page reaches you: changed says whether it did. ways_in gives the calls that start an original (a game with no ROM), tune a number of a game, and ask whether gp has a thing.",
            input_schema: schema::<crate::next::NextArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "host_your_own",
            title: "Host your own registry and page",
            description: crate::host::host_description(),
            input_schema: schema::<crate::host::HostArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "registry_search",
            title: "Search templates and sources",
            description: "Search the templates (game folders holding a model and no ROM data, ready to copy) under the repo's templates/ and in the games checkout ($GP_GAMES_DIR, or a games folder at, above or beside the folder the server started in), and the sources registered in sources/*.toml by words, platform, genre (a model extension such as platformer), entity roles (boss), systems (platformer.enemies) and mechanics from the mechanic index (enemy:contact.kick, or jump.coyote for any role), or ask for the templates inspired by one (inspired_by) or most like one (like, ranked by the share of mechanics in common). Each result lists its mechanics, its inspired_by provenance and the templates that took from it. Each template says what it needs before it can be copied and played: its lifted assets, lifted from the person's own ROM of the source (found by hash in $GP_ROM_DIR or given to the server) for a ported game, or built from its authored.toml for a game made here. template_fork does that step itself when it can.",
            input_schema: schema::<crate::registry::SearchArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "template_fork",
            title: "Copy a template",
            description: "Copy a template (a game's folder: its model, the rules as text, and nothing from a ROM) into a new copy for the person, which every other tool then names. template is the folder's name or the template's id, under the repo's templates/ or in the games checkout. The whole folder is copied, subfolders too, except build output, git's files and any ROM image; the template is never changed. A copy runs on its lifted assets (art, sound and levels): when they aren't there yet, the fork makes them if it can do so here and offline (built from authored.toml for a game made here, lifted from the person's ROM when one is found), and otherwise ready is false and next says the step. notes say what else the copy can't do yet.",
            input_schema: schema::<crate::fork::ForkArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "surface_describe",
            title: "Describe a copy",
            description: "The model's header, input actions, contract rules, every fact by model path with its value, the contract level that governs it and its evidence, and the slot catalog: each asset slot's kind, role, shape (sizes and format limits), the entities that draw from it, whether the simulation reads it, its status (original, stub or replaced), provenance and the checks a replacement must pass. Also the template's change recipes (`recipes`, its AGENTS.md) and the names of its scenario tests (`scenarios`), when the copy has them.",
            input_schema: schema::<CopyArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "model_edit",
            title: "Edit the model",
            description: "Set or remove parts of the model by concrete model path. All edits apply together, the model is rewritten in canonical form and checked with gp model check; if the check fails nothing is written. Returns the change by model path.",
            input_schema: schema::<EditArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
        ToolDef {
            name: "contract_edit",
            title: "Edit the fidelity contract",
            description: "Add, replace or remove contract rules, or change the default level. The contract is rewritten in canonical form and checked; if the check fails nothing is written. Returns the facts whose level changed.",
            input_schema: schema::<ContractArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
        ToolDef {
            name: "assets_generate",
            title: "Generate an asset for a slot",
            description: "Make a tiles or palettes asset for a slot, or for one entity's sprite in it, from the slot's shape and the entity's role, then place it with assets_place's checks. Generators: stub (numbered tiles, one hue per role), shapes (a shape per role at the sprite's size; a whole sheet is stub tiles with every sprite drawn in), recolor (indices or hues turned; keeps the current content's license). Deterministic: the same seed gives the same bytes. With place false it only returns the candidate. Every candidate is reviewed by the consistency critic (critic: advise by default, enforce to hold back a failing one, off to skip): palette coherence, size and role, contrast against the level's backdrop, style against the sheet's other art. With progressive true it fills every presentation slot in order (palettes, base sheets, then sprites by role), trying tries seeds per sprite and placing the best reviewed; plan_only returns the order.",
            input_schema: schema::<crate::generate::GenerateArgs>(),
            read_only: false,
            destructive: true,
            idempotent: true,
        },
        ToolDef {
            name: "assets_place",
            title: "Place an asset in a slot",
            description: "Replace a tiles slot's image or a palettes slot's palettes in the copy, or only what one entity's sprite uses (entity): its tiles, or its one palette. An image must be an indexed PNG of the slot's or the sprite's image_size with color indices 0 to 3 (surface_describe gives both); a palette is four NES color numbers, 0 to 63. It is packed, the model is checked and every baseline of the source is run before and after: the placement is refused, and nothing written, unless the state digests are the same. The slot's status, origin, license and digest go into the copy's assets/slots.toml; replacing part of a slot records both licenses.",
            input_schema: schema::<crate::place::PlaceArgs>(),
            read_only: false,
            destructive: true,
            idempotent: true,
        },
        ToolDef {
            name: "assets_edit",
            title: "Edit an entity's sprite or a level tile's look",
            description: "Edit an entity's sprite set or palette with deterministic semantic ops. ops run in order on each frame picked (frames: base, clip0.1, state.dead or all; the reply's sprite_set lists them): recolor (pairs of color indices, swapped at once, optionally in a region), flip, mirror, shift, outline, fill, pixels, copy (another entity's sprite or tiles of the sheet), load (a PNG an external editor saved after assets_export), match_style (take another entity's outline), tween (an in-between of two frames). frames also takes a clip's name (clip0) for all its frames; frames that share tiles must agree after the ops or the edit is refused, and also_changes lists other frames a changed tile draws. pictures puts whole frames in by rows; import reads back a folder assets_export wrote that an editor saved into (with the image format's checks), recorded as uploaded from that editor. palette_ops instead change the entity's palette colors (color, swap, hue, brightness, copy_from; same_role for every palette of its role). The model must know the sprite well enough to edit, or it is refused with what's missing. Each picture keeps its size and tiles. The result is reviewed by the consistency critic, checked against the hitbox and standing edge, drawn into the recorded frames it shows in with its readability against the backgrounds there (in_context), and placed with assets_place's checks. place false makes a proposal: it waits on the person's page as a card with the sprite before and after, and only the person accepts or rejects it there (or with gp assets proposal in their terminal); read their answer with assets_history. Every edit has a seq in the copy's history: undo (newest, or seq when no later edit touched its tiles) any number of times, redo, and accept or reject (seq) of an edit you placed (place true) that the person hasn't decided. tile instead of entity edits a level tile kind (a metatile, by its asset map name such as \"stone block\", <slot>[<index>] or its tiles in hex): ops (recolor, flip, mirror, shift, outline, fill, pixels, pictures) on its 16x16 picture of four tiles, palette_ops on the background palette the level draws it in (same_role for every palette of its role); also_changes names the other tile kinds, and also_changes_sprites the sprites, that draw a changed tile or palette; in_context crops the recorded frames around cells of the kind; proposals, accept, reject, undo and redo are the same.",
            input_schema: schema::<crate::asset_edit::EditArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
        ToolDef {
            name: "assets_history",
            title: "List a copy's art edits",
            description: "A copy's sprite and palette edits by seq with their status (proposed, placed, accepted, rejected, undone) and who decided. waiting lists proposals still open; answers lists what the person answered on their page (ACCEPT, REJECT or PUT THE OLD ONE BACK on a sprite card) with the words they wrote, and reading it marks them read.",
            input_schema: schema::<crate::asset_edit::HistoryArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "assets_export",
            title: "Export a sprite for a pixel editor",
            description: "Write one entity's whole sprite set for an external pixel editor (Pixelorama by default, aseprite for Aseprite and LibreSprite, or png) by the image format config (docs/formats/image-config.md): a sheet or frame PNGs, the editor's palette file and the sidecars, in the copy's exchange/<entity>/set/, plus the sprite's own frame as one PNG and .gpl when it is a grid of tiles. Bring a save back with assets_edit import (the folder): every import and edit check runs, and the slot records it as uploaded from the editor.",
            input_schema: schema::<crate::exchange::ExportArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "sound_banks",
            title: "List the sound banks",
            description: "The sound banks there are to play captured music through: the faithful APU synthesizer (its pulse, triangle, noise and DMC voices) and every free SF2 SoundFont and SFZ file in $GP_SOUND_BANKS, $GP_HOME/sound-banks and the copy's sound/ folder, each with its licence and patches (SF2 presets by bank and program, SFZ regions by key range), and a one-second preview WAV of each patch (the first eight of a bank). Map an instrument or a role to a patch with sound_edit's remap op.",
            input_schema: schema::<crate::sound::BanksArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "sound_describe",
            title: "Describe the music and effects",
            description: "A copy's songs and sound effects, slot by slot: each song's channels and notes, its instruments with their roles (lead, bass, harmony, drums, sfx) and what each plays through now (the APU, a GM program or a bank's patch), where the notes came from (driver, log, import, edited) and how sure capture is, its tempo and loop, what the model binds it to (a level, a rule state, an event), and whether it's ready to edit (editable, with what's missing when not). Read this before sound_edit.",
            input_schema: schema::<crate::sound::DescribeArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "sound_edit",
            title: "Propose a change to the music and effects",
            description: "Change how a copy's music and effects sound with deterministic ops, run in order: remap (an instrument or a role, in one song or all, to {kind: apu}, {kind: gm, program} or {kind: bank, bank, preset or program}, with a gain), role, transpose (semitones, a song or one channel), tempo (frames per row), mute and solo (channels), gain (a channel or a role), swap (a song becomes a level's or a rule state's music). A song an op names must be ready (sound_describe's editable): otherwise it is refused with what's missing. Every result is checked against the NES's channels; nothing is clamped. By default the change is proposed, with why (one sentence for the person): nothing in the copy changes, and it waits on the person's page as a card that plays the song as it sounds now and with the change, with ACCEPT and REJECT. Their ACCEPT writes the notes to the copy's sound/<slot>.songs.json and the mapping to sound/banks.toml, or with theme to that theme's restyled-audio layer, so a theme remasters the music without touching the simulation. Hear their answer with next (wait_s; waits_for_yes, what sound) and read it with gp_run theme sound list. Returns the proposal's id and the before and after WAV clips. place false previews without keeping anything. write true writes at once and undo true puts back the last change written; both change the person's sound without their ACCEPT, so they are refused while the page is open and need confirmed_by_person when it isn't.",
            input_schema: schema::<crate::sound::EditArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
        ToolDef {
            name: "sound_preview",
            title: "Hear the game's sound in context",
            description: "Run the copy in the model interpreter on a baseline's input (or frames and holds) with its music and effects cued as the game cues them (the level's song, a rule state's song, each event's effect), played by the APU synthesizer with the copy's mix, into a WAV file. Returns the file, its length and the cues with their frames.",
            input_schema: schema::<crate::sound::PreviewArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "run_preview",
            title: "Preview a run",
            description: "Run the copy, its own hook code too, on scripted input (frames and holds: buttons a@60-70, a stick left_x=52@10-60, the pointer press=120,88@30-34) or a baseline's input, and return its events and its state at chosen paths and frames. With picture true it also returns the last frame as an image, in the copy's theme (or the one theme names) as the page shows it.",
            input_schema: schema::<PreviewArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "validate",
            title: "Validate against the original",
            description: "Check the model, then run the check gp validate picks for the copy from what its folder holds, and say which (check, with the reason in why): the fidelity contract against the original game's recorded runs in the repo's baselines/<source> when there are some (Moss Hop; each check gives its measured and expected values), and for a person's copy (a folder in no git work tree) also the check for a game changed on purpose, under changed, which then decides ok (decided_by: changed), with the contract's own result under contract (contract.says: \"differs from the original, as you changed it\" when the change shows); a port's corpus score (gp corpus score, NES or arcade, under port, every clip exact) for a port's original; and for a game changed on purpose or made new (under changed) its model well formed and every stage reached and finished (gp level verify, gp interp reach and its playthrough), with any stage no tool can search named under changed.unchecked, and its own baselines, when it has some, played as recorded (changed.baselines; after a change to play that is meant, record them again: gp_run interp baselines with write). targets (each NAME=VALUE, NAME=VALUE+-TOL or NAME=VALUE+-TOL%, like route_frames=1300+-10%) holds a changed or new game's measured difficulty numbers to what the person asked for, under difficulty: each target on each stage that measures it (have, want, ok), and a name no stage measures marked measured false with the names that are; difficulty.feel says the feel asked for in words is not measured, so ask the person for a number (a longer jump's airtime, a route's frames) rather than a word. ok is false when the check that decides fails: on a changed copy tell the person whether it still works (ok) and how far it now is from the original (contract.says and the failing checks). baselines names baselines of the original to hold the contract to instead. With scenarios true it also runs the copy's scenario tests (scenarios.toml) in parallel and returns the failing expectations under scenarios.",
            input_schema: schema::<ValidateArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "model_refine",
            title: "Refine the model from the baselines",
            description: "The refinement loop on the copy: record the source's baselines (or the named ones) with frame traces, then repeatedly validate, measure feel parameters from the recordings' tracks (walk and run speed, acceleration, jump speed and gravity, fall limit, enemy steps, periods and speeds), write each measured fact a failing check backs (with observed evidence) and each answered question, and ask the rest, until the checks pass or only questions remain. Returns the rounds (iterations), the facts written and the open questions. Needs the source ROM, so it works on a ported game's copy; a game made here has no ROM to measure (one remade from an earlier gp build: game_compare).",
            input_schema: schema::<crate::refine::RefineArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
        ToolDef {
            name: "model_questions",
            title: "Questions for the person",
            description: "The copy's open questions from model_refine: each with its candidate answers and what would settle it. answers (ID=N) choose candidate N, written into the model as a stated fact with evidence. Ask the person; don't answer for them.",
            input_schema: schema::<crate::refine::QuestionsArgs>(),
            read_only: false,
            destructive: true,
            idempotent: true,
        },
        ToolDef {
            name: "game_compare",
            title: "Compare a remake with its earlier build",
            description: "Play two gp games, a (an earlier build, the original to match) and b (the remake), on the same input through their modules, and say for each named value the first frame they part, both values there and both at the end. No ROM. Compared by default: the level, each rule's state and each counter both have by one name; map pairs names that differ (lives, score, entities.KIND for how many are there). Values only one has are listed. Input: frames with hold, an input log or a person's play (input), or a baseline of either; lead_a and lead_b put a title screen before it. Both draw at random from the same seed; seeds plays many and gives the spread. ok is true when nothing parts. To fit a number of b to a: gp_run model refine with against-game.",
            input_schema: schema::<crate::game_compare::CompareArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "build_publish",
            title: "Build for the browser",
            description: "Build the copy for the browser into a local directory that a page on this computer plays. The one target is web-preview, the interpreter preview. Writes manifest.json with the template, the model's digest, every slot's provenance from slots.toml, the licenses and each file's digest. Refused when the model check fails, a slot's files don't match their recorded digest, or any slot still holds an original asset of a commercial source. dry_run runs the checks only. With share it makes a page others can open instead: the copy published into a registry folder (gp game share, namespace and registry), put beside the page in out (gp page build) and checked (the publish check), giving link (address, the page's https address once online) and publish, the gp_run page deploy step that uploads it and asks the person first. Nothing is uploaded here.",
            input_schema: schema::<crate::publish::PublishArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "moments",
            title: "The game's moments in a recording",
            description: "The game's own moments in a recording the person watches (docs/point-and-tell.md, \"Moments in words\"), by the game (run: its folder name, no capture run needed) and the recording's name as the page gives it: each jump, landing, death, life lost, counter change and level change of the original, numbered by kind, with its frames and what the model does there on the same presses (\"jump 1 at frames 197 to 217 (3.3 s): the original goes up 24 px; the model 23.1 px, on the same frame\"). Give said with the person's words (\"refine the very first jump\", \"the second coin\") to get the moment they mean in found; for \"this jump\" give the request's frame too. To refine it, gp_run model refine with lockstep, one clip and moment (KIND:N, jump:1).",
            input_schema: schema::<crate::moments::MomentsArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "watch_start",
            title: "Watch stage 0 on a ROM",
            description: "Start a watch session (gp watch start, docs/watch.md) on an iNES ROM: stage 0 reads the ROM, runs its own start clips writing each frame's novelty (code first run, the first code in each switched bank, edges, pointer values, the places the static reader stopped that a run went past), reads again with the runs, then searches for presses that reach code no run reached, writing each clip it keeps. It runs in the background; follow it with watch_events.",
            input_schema: schema::<crate::watch::StartArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "watch_events",
            title: "Follow a watch session",
            description: "A watch session's events after a seq (pass the last_seq you have as after), optionally only some kinds (bank, stop.reached, clip.kept, fact, behaviour, watch, hook). wait_ms waits up to 30 s for new events while the session is being written, so calling it in a loop follows the session live. Each event from a run names its recipe (run) and frame, which watch_detail and watch_point take.",
            input_schema: schema::<crate::watch::EventsArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "watch_watch",
            title: "Watch addresses in a session",
            description: "Run the session's recipes again watching writes to addresses (addrs: `$F0`, `0x6F0`); each write comes back as a watch event with its value and the writing instruction (bank:pc), at most 200 per address per recipe. Follow with watch_events, kinds watch and rerun.end.",
            input_schema: schema::<crate::watch::WatchArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "watch_hook",
            title: "Hook instructions in a session",
            description: "Run the session's recipes again with instructions hooked (at: `01:8000`, `C27D`, `sub_C1FB`; on an arcade romset a main-CPU address such as `0158`): each time one is about to run it comes back as a hook event with its frame and its CPU's registers, tagged by cpu (6502: a, x, y, s, p; z80: af, bc, de, hl, ix, iy, sp), at most 200 per hook per recipe. No cycle of the run changes.",
            input_schema: schema::<crate::watch::WatchArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "watch_detail",
            title: "The instructions of a window",
            description: "Every instruction of frames A..B (or A..=B) of a recipe the session ran, as gp trace instructions prints them (L3, made by running the recipe again; never stored). The same as gp reach --detail for the same window. max_lines cuts the trace (default 200); lines and trace_hash describe the whole.",
            input_schema: schema::<crate::watch::DetailArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "watch_explore",
            title: "Search again in a session",
            description: "Start another search from the session's start clips (gp watch explore), aimed by default at the targets of the places the static reader still stops, with its own budget and seed. Its progress, kept clips and their novelty go into the same session; it ends with watch.end.",
            input_schema: schema::<crate::watch::ExploreArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "watch_point",
            title: "What is under a box of the screen",
            description: "The sprites under a box of the picture (rect: x, y, width, height) at a frame of a recipe, each with the instruction that last wrote its bytes in the sprite table the game copies to OAM, and the routine that instruction is in, with a line of words for each (\"sprite 3, written by sub_C623 (C643) at frame 600\"). The person's clicks on the page's game ask the same; view_now gives the last one.",
            input_schema: schema::<crate::watch::PointArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "view_now",
            title: "What the person's page shows",
            description: "What the watch page shows now (the recipe and frame it plays, what it focuses on) and the last point at the screen, the person's or yours, with its answer.",
            input_schema: schema::<crate::watch::ViewArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "screen_show",
            title: "Show the person something on the game's screen",
            description: "Set what the game's screen page shows (gp serve's /mechanic/GAME/screen.html: the original and the model) and read back what it shows, so the person sees what you talk about. Every part is optional and the parts left out stay as they are: clip (a clip number of the mechanic's session, mechanic defaults to the one open) at frame (from 0 at the clip's start), or live: true for live play; pictures (game for the game's own, or a theme's id); view (side, top, diff, or solo for the model alone at its own size, played from its own start) and opacity (0 to 1, for top). With no part given it only reads. It waits a few seconds for an open page to show the ask; shown is what the page shows now, with by: person when the person picked it themselves, and said puts it in words. The same as gp mechanic screen.",
            input_schema: schema::<crate::screen::ShowArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "actor_sheet",
            title: "A picture of an actor's poses",
            description: "One picture of an actor's poses for looking at once (gp theme pose sheet): for each pose its original on top and its newest candidate under it, at the game's size below, returned as an image. actor names the character (its poses when no cell is named); cells names poses; all gives a column for every candidate; banks draws the originals in each colour bank instead. No call is made.",
            input_schema: schema::<crate::picture_tools::SheetArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "actor_make",
            title: "Make an actor's poses (a paid call)",
            description: "Make a character's poses with one paid call a pose (gp theme pose make): spec holds each cell's pose sentence ({\"Y01\": {\"pose\": \"...\"}}), look_first makes the look pose first and every other pose from it, as the reference rule says. A dry run by default: it prints each pose's references, hint and credits and pays for nothing. With dry_run false it asks the person first with the cost (the policy for a paid call), and makes the calls after their yes. With clip in place of spec it draws one pose as an animated clip, its pictures cut as one from a video (gp theme pose clip): a video file or a folder of frames costs nothing, and words makes the video with one paid call. With new in place of spec it starts a new character from words (gp theme actor new), for a character with no original sprite: describe says what he is, and one paid call makes his first still, standing, with the theme, its source folder, the actor and the prompt layers made where they are not there. With moves in place of spec it makes the missing and stale clips of the actor's set of moves (gp theme actor moves make), each one paid call a move drives, after one yes to the whole cost; gp theme actor moves status, through gp_run, lists the set with each clip's state and cost. Nothing is approved: the candidates wait for the person's review.",
            input_schema: schema::<crate::picture_tools::MakeArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "picture_show",
            title: "Show one picture of a theme",
            description: "One picture of a theme (a pose: a cell of the theme's sheet, R01) as the pose workspace shows it: its record (the prompt its next call sends, the model, the references, the recipe, the picked candidate and approved), every candidate with its round, model, credits and outline score, each proposal's review and an open Request changes note (review_note), and as images the three pictures the stage draws: the original, the picked candidate (or sha256's) and that candidate as the game draws it. Reads only. pose_show is its old name.",
            input_schema: schema::<crate::picture_tools::ShowArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "pose_show",
            title: "Show one pose (picture_show's old name)",
            description: "The same as picture_show, kept for callers of the old name.",
            input_schema: schema::<crate::picture_tools::ShowArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "candidate_show",
            title: "Show one candidate of a picture",
            description: "One candidate of a picture (sha256 by its start; default the picked one, else the newest): its line (what made it, what it cost, its outline score, how gp snapped it to the theme's palette and grid), its review, and as images the picture's original, the candidate, the candidate as the game draws it, its raw output before the snap when gp snapped it, and the original's outline as a call sends it. Reads only.",
            input_schema: schema::<crate::picture_tools::CandidateArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "picture_edit",
            title: "Change one region of a picture (a paid call)",
            description: "Change one region of a pose's picture, or of an element's with element true, and keep the rest exactly (gp theme pose edit): the region is boxes in the candidate's pixels, parts of the figure, or colours of the original, words say what it should show, and gp pastes the result back through the region so no pixel outside it changes. The call sends the pose's own references with the candidate, as the reference rule says. A dry run by default: it gives the region tinted on the picture as an image and the credits, and pays for nothing. With dry_run false it asks the person first with the cost. The result is a new candidate that waits for review.",
            input_schema: schema::<crate::picture_tools::EditArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "candidate_propose",
            title: "Propose a candidate for the person's review",
            description: "Propose a candidate of a picture for the person's review, with why in a sentence: it approves nothing. The person answers Approve, Request changes (with a note) or Reject on the pending page (APPROVE, or SEND BACK with their words) or in chat, which candidate_review enters. A Request changes note goes into the next paid call's words for the picture. Gives the stage's pictures of the candidate as images; picture_show and candidate_show give the review's state.",
            input_schema: schema::<crate::picture_tools::ProposeArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "candidate_review",
            title: "Enter the person's answer to a review",
            description: "Enter what the person answered in chat about a candidate: approve (kept as their verdict, then approved with gp theme pose approve, which fits it and makes the patch for the games checkout; needs gp serve), request_changes (their note, kept as a send-back; the next paid call for the picture adds it to its words) or reject (a refuse verdict on the candidate through gp theme verdict give, with their words; no send-back, and the pending list and candidate_show show it rejected). Approve and request_changes go through gp theme pending say, the verdicts the page writes too. Enter only what the person said, in their words.",
            input_schema: schema::<crate::picture_tools::ReviewArgs>(),
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolDef {
            name: "picture_approve",
            title: "Approve one picture of a theme",
            description: "Approves a pose (a cell of the theme's sheet) with one of its candidates (sha256, default its last) in the home's run folder: writes its record, RUN/poses/CELL.toml, with that candidate picked and approved = true, and gives the pose as picture_show does. An approved pose is locked: gp theme generate makes no call for it and gp theme fit --large leaves its pictures as they are. Approve only what the person approved; candidate_review with approve also fits and lands it. pose_approve is its old name.",
            input_schema: schema::<crate::pose::PoseArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "pose_approve",
            title: "Approve one pose (picture_approve's old name)",
            description: "The same as picture_approve, kept for callers of the old name.",
            input_schema: schema::<crate::pose::PoseArgs>(),
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "search",
            title: "Search gp's docs, commands, rows and issues",
            description: crate::search::FIND_DESCRIPTION,
            input_schema: schema::<crate::search::FindArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "gp_commands",
            title: "List every gp command",
            description: crate::run::commands_description(),
            input_schema: schema::<crate::run::CommandsArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "gp_run",
            title: "Run a gp command",
            description: crate::run::run_description(),
            input_schema: schema::<crate::run::RunArgs>(),
            read_only: false,
            destructive: true,
            idempotent: false,
        },
    ]
    .into_iter()
    .chain(crate::scene_tools::list())
    .collect()
}

/// Calls a tool. `None` for a tool that doesn't exist; arguments that
/// don't fit the schema are an error reply, so the agent can correct them.
pub fn call(config: &Config, name: &str, args: Value) -> Option<Reply> {
    call_by(config, name, args, Started::Agent)
}

/// Who started a call, for its log line and the change it counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// The agent: its changes raise the count the page's "Your agent
    /// changed the game" note reads.
    Agent,
    /// A button the person pressed on the page (gp serve's serve/jobs.rs):
    /// the log line is theirs ("You checked ..."), a change refreshes the
    /// page's views quietly, and one that only reads (`reads_only`, a
    /// check whose writes are its own scratch) counts nothing.
    Page { reads_only: bool },
}

/// [`call`], started by the agent or by a button on the person's page.
pub fn call_by(config: &Config, name: &str, args: Value, started: Started) -> Option<Reply> {
    let logged_args = args.clone();
    // The call shows in the agent's log on the person's page, and the
    // page's views hear when it changed a game (crate::activity).
    let game = crate::activity::game_of(&config.home, &args);
    let args_command = args["command"].as_str().map(crate::run::clean_path);
    let by = match started {
        Started::Agent => crate::activity::By::Agent,
        Started::Page { .. } => crate::activity::By::Page,
    };
    let watch =
        what_of(name, &args).map(|w| crate::activity::start_by(&config.home, game.clone(), w, by));
    let reply = call_tool(config, name, args)?;
    if let Some(w) = watch {
        w.end(&how_it_ended(name, &reply));
    }
    // The talk and the log redraw on their own; anything else that writes
    // may leave a view stale.
    let own_redraw = args_command.as_deref().is_some_and(|c| {
        [
            "mechanic log",
            "mechanic pin",
            "mechanic problem",
            "mechanic say",
            "mechanic busy",
        ]
        .contains(&c)
    });
    if name == "gp_run" && !own_redraw && !reply.is_error && reply.json.get("writes").is_some() {
        match started {
            Started::Agent => crate::activity::bump(&config.home, game.as_deref()),
            Started::Page { reads_only: false } => {
                crate::activity::bump_page(&config.home, game.as_deref())
            }
            Started::Page { reads_only: true } => {}
        }
    }
    // A watch tool's call is logged in its session, for the person's page.
    if name.starts_with("watch_") || name == "view_now" {
        crate::watch::log_call(config, name, &logged_args, &reply);
    }
    Some(reply)
}

/// What a call is, for the person's log: its command path (gp_run) or its
/// tool's name, which crate::activity::said puts in words; none for the
/// calls an agent repeats to follow along (next, gp_commands,
/// watch_events).
fn what_of(name: &str, args: &Value) -> Option<String> {
    match name {
        "orient" | "next" | "gp_commands" | "watch_events" | "search" => None,
        "gp_run" => Some(crate::run::clean_path(args["command"].as_str()?)),
        _ => list()
            .into_iter()
            .any(|t| t.name == name)
            .then(|| name.to_owned()),
    }
}

/// How a call ended, in a few words: "done", "failed (no such game)".
fn how_it_ended(name: &str, r: &Reply) -> crate::activity::Ended {
    use crate::activity::{Ended, cut, reason};
    let j = &r.json;
    let because = |what: &str, why: Option<String>| match why {
        Some(w) => Ended::As(format!("{what} ({w})")),
        None => Ended::As(what.to_owned()),
    };
    if j["refused"]
        .as_str()
        .is_some_and(|r| r.contains("the person said no"))
    {
        return Ended::SaidNo;
    }
    if j.get("ask_id").is_some() {
        return Ended::WaitsForYes;
    }
    if let Some(why) = j["refused"].as_str() {
        return because("refused", reason(why));
    }
    if j.get("timed_out").is_some() {
        return Ended::As("stopped at its time limit".to_owned());
    }
    if name == "gp_run"
        && let Some(e) = j["error"].as_str()
    {
        return because("refused", reason(e));
    }
    if name == "gp_run" {
        let why = || {
            j["json"]["error"]
                .as_str()
                .map(|e| cut(e, 80))
                .or_else(|| reason(j["stderr"].as_str().unwrap_or("")))
        };
        return match j["exit"].as_i64() {
            Some(0) => Ended::As("done".to_owned()),
            Some(1) => Ended::As("done, a check failed".to_owned()),
            _ => because("failed", why()),
        };
    }
    if r.is_error {
        return because("failed", reason(j["error"].as_str().unwrap_or("")));
    }
    Ended::As("done".to_owned())
}

fn call_tool(config: &Config, name: &str, args: Value) -> Option<Reply> {
    fn with<T: DeserializeOwned>(args: Value, f: impl FnOnce(T) -> Result<Reply, String>) -> Reply {
        match serde_json::from_value::<T>(args) {
            Ok(a) => f(a).unwrap_or_else(Reply::error),
            Err(e) => Reply::error(format!("arguments: {e}")),
        }
    }
    // One call at a time on a working copy, held for the whole call.
    // orient takes none of its own: the run_preview it asks for the
    // picture takes the copy's, and would wait on this call for ever.
    let _lock = args
        .get("copy")
        .and_then(Value::as_str)
        .filter(|_| name != "orient")
        .filter(|c| gp_model::path::is_name(c))
        .map(crate::CopyLock::take);
    Some(match name {
        "orient" => with(args, |a| crate::orient::orient(config, a)),
        "next" => with(args, |a| crate::next::next(config, a)),
        "registry_search" => with(args, |a| crate::registry::search(config, a)),
        "host_your_own" => with(args, |a| crate::host::host(config, a)),
        "template_fork" => with(args, |a| crate::fork::fork(config, a)),
        "surface_describe" => with(args, |a| describe(config, a)),
        "model_edit" => with(args, |a| model_edit(config, a)),
        "contract_edit" => with(args, |a| contract_edit(config, a)),
        "run_preview" => with(args, |a| preview(config, a)),
        "validate" => with(args, |a| validate(config, a)),
        "assets_generate" => with(args, |a| crate::generate::generate(config, a)),
        "assets_place" => with(args, |a| crate::place::place(config, a)),
        "assets_edit" => with(args, |a| crate::asset_edit::edit(config, a)),
        "assets_history" => with(args, |a| crate::asset_edit::history(config, a)),
        "assets_export" => with(args, |a| crate::exchange::export(config, a)),
        "sound_banks" => with(args, |a| crate::sound::banks(config, a)),
        "sound_describe" => with(args, |a| crate::sound::describe(config, a)),
        "sound_edit" => with(args, |a| crate::sound::edit(config, a)),
        "sound_preview" => with(args, |a| crate::sound::preview(config, a)),
        "build_publish" => with(args, |a| crate::publish::publish(config, a)),
        "model_refine" => with(args, |a| crate::refine::refine(config, a)),
        "game_compare" => with(args, |a| crate::game_compare::compare(config, a)),
        "model_questions" => with(args, |a| crate::refine::questions(config, a)),
        "watch_start" => with(args, |a| crate::watch::start(config, a)),
        "watch_events" => with(args, |a| crate::watch::events(config, a)),
        "watch_watch" | "watch_hook" => with(args, |a| crate::watch::rerun(config, a)),
        "watch_detail" => with(args, |a| crate::watch::detail(config, a)),
        "watch_explore" => with(args, |a| crate::watch::explore(config, a)),
        "watch_point" => with(args, |a| crate::watch::point(config, a)),
        "view_now" => with(args, |a| crate::watch::view_now(config, a)),
        "screen_show" => with(args, |a| crate::screen::show(config, a)),
        "picture_show" | "pose_show" => with(args, |a| crate::picture_tools::show(config, a)),
        "candidate_show" => with(args, |a| crate::picture_tools::candidate(config, a)),
        "actor_sheet" => with(args, |a| crate::picture_tools::sheet(config, a)),
        "actor_make" => with(args, |a| crate::picture_tools::make(config, a)),
        "picture_edit" => with(args, |a| crate::picture_tools::edit(config, a)),
        "candidate_propose" => with(args, |a| crate::picture_tools::propose(config, a)),
        "candidate_review" => with(args, |a| crate::picture_tools::review(config, a)),
        "picture_approve" | "pose_approve" => with(args, |a| crate::pose::approve_tool(config, a)),

        "moments" => with(args, |a| crate::moments::moments(config, a)),
        "search" => with(args, |a| crate::search::find(config, a)),
        "gp_commands" => with(args, |a| crate::run::commands(config, a)),
        "gp_run" => with(args, |a| crate::run::run(config, a)),
        _ => return crate::scene_tools::call(config, name, args),
    })
}

fn read(path: &FsPath) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))
}

fn write(path: &FsPath, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("writing {}: {e}", path.display()))
}

/// The copy's model and its text: `model.toml` and its parts, joined.
pub fn load_model(dir: &FsPath) -> Result<(String, Model), String> {
    gp_model::parts::read_both(dir).map_err(|e| e.to_string())
}

/// The version of the copy's model: its files' text, joined.
fn model_version(dir: &FsPath) -> String {
    gp_model::parts::read_text(dir).map_or_else(
        |_| "none".to_owned(),
        |t| crate::base::version(t.as_bytes()),
    )
}

fn load_contract(dir: &FsPath) -> Result<Option<(String, Contract)>, String> {
    let path = dir.join(CONTRACT_FILE);
    if !path.exists() {
        return Ok(None);
    }
    let text = read(&path)?;
    let c = Contract::parse(&text).map_err(|e| format!("{CONTRACT_FILE}: {e}"))?;
    Ok(Some((text, c)))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyArgs {
    /// The copy's name, from template_fork.
    pub copy: String,
}

fn describe(config: &Config, a: CopyArgs) -> Result<Reply, String> {
    let dir = config.existing_copy(&a.copy)?;
    let (_, model) = load_model(&dir)?;
    let contract = load_contract(&dir)?.map(|(_, c)| c);
    let bound = contract.as_ref().map(|c| c.bind(&model));
    let tree = model.to_tree();
    let evidence: BTreeMap<_, _> = gp_model::validate::evidence_for(&model)
        .into_iter()
        .collect();
    let mut by_level: BTreeMap<&str, usize> = BTreeMap::new();
    let facts: Vec<Value> = gp_model::facts(&tree)
        .into_iter()
        .map(|(path, value)| {
            let mut fact = json!({
                "path": gp_model::path::display(&path),
                "value": value,
            });
            if let Some(b) = &bound {
                let r = b.resolve(&path, None);
                *by_level.entry(r.level.name()).or_insert(0) += 1;
                fact["level"] = json!(r.level.name());
                if !r.tolerance.is_empty() {
                    fact["tolerance"] = json!(r.tolerance);
                }
                if let Some(i) = r.rule {
                    fact["rule"] = json!(i);
                }
            }
            if let Some(Some(key)) = evidence.get(&path)
                && let Some(e) = model.evidence.get(key)
            {
                fact["evidence"] = json!({
                    "key": key,
                    "source": e.source.name(),
                    "confidence": e.confidence,
                });
            }
            fact
        })
        .collect();
    // The slot catalog: the shape needs the asset map, from the copy's
    // own assets or the lifted ones, and the status their slots.toml.
    let assets = config.assets_of(&dir, model.model.source.as_deref());
    let map = assets
        .as_ref()
        .and_then(|a| fs::read_to_string(a.join("assets.toml")).ok())
        .and_then(|t| crate::catalog::Map::parse(&t).ok());
    let state = match &assets {
        Some(a) => crate::catalog::State::read(a)?,
        None => None,
    };
    let slots = crate::catalog::records(
        &model,
        contract.as_ref(),
        map.as_ref().map(crate::catalog::Map::as_ref),
        state.as_ref(),
        assets.as_deref(),
    );
    let contract_json = contract.as_ref().map(|c| {
        json!({
            "default": c.contract.default,
            "description": c.contract.description,
            "rules": c.rules.iter().enumerate().map(|(i, r)| {
                let mut v = serde_json::to_value(r).expect("a rule serializes");
                v["index"] = json!(i);
                v
            }).collect::<Vec<_>>(),
            "facts_by_level": by_level,
        })
    });
    // The template's change recipes and scenario tests, as the template
    // wrote them (AGENTS.md and scenarios.toml, copied into each fork).
    let recipes = fs::read_to_string(dir.join("AGENTS.md"))
        .ok()
        .filter(|t| t.len() <= MAX_RECIPES_BYTES);
    let scenarios: Vec<Value> = fs::read_to_string(dir.join("scenarios.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("scenarios").and_then(toml::Value::as_table).cloned())
        .map(|t| {
            t.iter()
                .map(|(name, s)| {
                    json!({
                        "name": name,
                        "description": s.get("description").and_then(toml::Value::as_str),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // The version of each file a write starts from (crate::base).
    let versions = json!({
        MODEL_FILE: model_version(&dir),
        CONTRACT_FILE: crate::base::version_of(&dir.join(CONTRACT_FILE)),
    });
    Ok(Reply::ok(json!({
        "copy": a.copy,
        "versions": versions,
        "recipes": recipes,
        "scenarios": scenarios,
        "model": {
            "name": model.model.name,
            "title": model.model.title,
            "source": model.model.source,
            "schema": model.model.schema,
            "extensions": model.model.extensions,
            "view": model.model.view,
            "systems": model.model.systems,
            "start_level": model.model.start_level,
        },
        "input": tree.get("input"),
        "entities": model.entities.keys().collect::<Vec<_>>(),
        "levels": model.levels.keys().collect::<Vec<_>>(),
        "rules": model.rules.keys().collect::<Vec<_>>(),
        "counters": model.counters.keys().collect::<Vec<_>>(),
        "slots": slots,
        "contract": contract_json,
        "facts": facts,
    })))
}

/// Evidence to record for every edited path.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceArg {
    /// `inferred` for an agent's own choice; `stated` when a person asked
    /// for this value (then give a ref).
    pub source: String,
    /// How sure, in percent.
    pub confidence: u8,
    /// Why the value is what it is.
    #[serde(default)]
    pub note: Option<String>,
    /// What supports it, each `{ "at": "..." }`.
    #[serde(default)]
    pub refs: Vec<Value>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditArgs {
    pub copy: String,
    /// The version of model.toml the edit starts from (`versions` of
    /// surface_describe, or `version` of the last write's reply). When the
    /// file has moved since, the edit is refused with both versions named
    /// and nothing written: read it again and retry.
    #[serde(default)]
    pub base: Option<String>,
    /// The edits, applied in order and written together or not at all.
    pub edits: Vec<Edit>,
    /// Without it, an edited fact keeps the evidence that covered it.
    #[serde(default)]
    pub evidence: Option<EvidenceArg>,
}

fn model_edit(config: &Config, a: EditArgs) -> Result<Reply, String> {
    let dir = config.existing_copy(&a.copy)?;
    let (old_text, old) = load_model(&dir)?;
    if a.edits.is_empty() {
        return Err("no edits".into());
    }
    if let Err(r) = crate::base::check(MODEL_FILE, a.base.as_deref(), old_text.as_bytes()) {
        return Ok(Reply::refused(r));
    }
    let mut tree = old.to_tree();
    for e in &a.edits {
        edit::apply(&mut tree, e)?;
    }
    // A removed part takes the evidence entries that named only it along.
    let dropped = edit::drop_dangling_evidence(&old.to_tree(), &mut tree);
    if let Some(ev) = &a.evidence {
        let mut entry = toml::Table::new();
        entry.insert("source".into(), toml::Value::String(ev.source.clone()));
        entry.insert(
            "confidence".into(),
            toml::Value::Integer(ev.confidence.into()),
        );
        if !ev.refs.is_empty() {
            entry.insert(
                "refs".into(),
                edit::to_toml(&Value::Array(ev.refs.clone()))?,
            );
        }
        if let Some(n) = &ev.note {
            entry.insert("note".into(), toml::Value::String(n.clone()));
        }
        let table = tree
            .as_table_mut()
            .expect("a model is a table")
            .entry("evidence")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        for e in a.edits.iter().filter(|e| !e.remove) {
            let key = gp_model::Path::parse(&e.path)
                .map_err(|err| err.to_string())?
                .to_string();
            table
                .as_table_mut()
                .ok_or("the evidence isn't a table")?
                .insert(key, toml::Value::Table(entry.clone()));
        }
    }
    let text = toml::to_string(&tree).map_err(|e| e.to_string())?;
    let new = match Model::parse(&text) {
        Ok(m) => m,
        Err(e) => {
            return Ok(refused(json!([
                { "file": MODEL_FILE, "path": "", "message": e.to_string() }
            ])));
        }
    };
    let changes = gp_model::diff::diff(&old.to_tree(), &new.to_tree());
    let text = new.to_toml();
    let checked = write_checked(
        config,
        &dir,
        MODEL_FILE,
        &old_text,
        &text,
        new.model.source.as_deref(),
    )?;
    Ok(match checked {
        Written::Yes => Reply::ok(json!({
            "ok": true,
            "written": true,
            "changes": changes,
            "evidence_dropped": dropped,
            "version": model_version(&dir),
        })),
        Written::Refused(problems) => refused(problems),
        Written::Moved(r) => Reply::refused(r),
    })
}

/// An edit gp model check refused: nothing was written.
fn refused(problems: Value) -> Reply {
    Reply::refused(json!({ "ok": false, "written": false, "problems": problems }))
}

/// How a checked write ended.
enum Written {
    Yes,
    /// gp model check refused it, with its problems; the old text is back.
    Refused(Value),
    /// The file moved underneath (crate::base): nothing written, or the
    /// other writer's text left as it is.
    Moved(Value),
}

/// Writes `new` to `dir/file`, when it still holds `old` (the text the
/// write started from), and runs gp model check. On failure the old text
/// goes back and the problems are returned; it goes back only over this
/// write's own text, so a writer that wrote meanwhile keeps its change.
/// The model's `file` is all its files (gp_model::parts): `new` lands in
/// the files its layout gives, and the old files go back as they were.
fn write_checked(
    config: &Config,
    dir: &FsPath,
    file: &str,
    old: &str,
    new: &str,
    source: Option<&str>,
) -> Result<Written, String> {
    let path = dir.join(file);
    let is_model = file == MODEL_FILE;
    let unmoved = |read: &str| -> Result<(), Value> {
        if !is_model {
            return crate::base::unmoved(file, &path, read.as_bytes());
        }
        let now = model_version(dir);
        let base = crate::base::version(read.as_bytes());
        if now == base {
            Ok(())
        } else {
            Err(crate::base::moved(file, &base, &now))
        }
    };
    if let Err(r) = unmoved(old) {
        return Ok(Written::Moved(r));
    }
    let before = if is_model {
        Some(gp_model::parts::Files::read(dir).map_err(|e| e.to_string())?)
    } else {
        None
    };
    match &before {
        Some(_) => gp_model::parts::write_text(dir, new).map_err(|e| e.to_string())?,
        None => write(&path, new)?,
    }
    // A model in parts holds `new` split, so its joined text is what moved
    // is measured against.
    let written = if is_model {
        gp_model::parts::read_text(dir).map_err(|e| e.to_string())?
    } else {
        new.to_owned()
    };
    let result = model_check(config, dir, source);
    let put_back = || -> Result<Option<Value>, String> {
        match unmoved(&written) {
            Ok(()) => match &before {
                Some(files) => files.write(dir).map_err(|e| e.to_string()).map(|()| None),
                None => write(&path, old).map(|()| None),
            },
            Err(r) => Ok(Some(r)),
        }
    };
    match result {
        Ok((true, _)) => Ok(Written::Yes),
        Ok((false, report)) => Ok(match put_back()? {
            None => Written::Refused(report["problems"].clone()),
            Some(r) => Written::Moved(r),
        }),
        Err(e) => {
            put_back()?;
            Err(e)
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractArgs {
    pub copy: String,
    /// The version of contract.toml the change starts from, as for
    /// model_edit's `base`: refused, naming both, when it moved since.
    #[serde(default)]
    pub base: Option<String>,
    /// Operations, applied in order and written together or not at all.
    pub ops: Vec<ContractOp>,
}

fn levels(model: &Model, c: &Contract) -> BTreeMap<String, Level> {
    let b = c.bind(model);
    gp_model::facts(&model.to_tree())
        .into_iter()
        .map(|(p, _)| (gp_model::path::display(&p), b.resolve(&p, None).level))
        .collect()
}

fn contract_edit(config: &Config, a: ContractArgs) -> Result<Reply, String> {
    let dir = config.existing_copy(&a.copy)?;
    let (_, model) = load_model(&dir)?;
    let Some((old_text, old)) = load_contract(&dir)? else {
        return Err(format!("the copy has no {CONTRACT_FILE}"));
    };
    if let Err(r) = crate::base::check(CONTRACT_FILE, a.base.as_deref(), old_text.as_bytes()) {
        return Ok(Reply::refused(r));
    }
    let mut new = old.clone();
    edit::apply_contract(&mut new, &a.ops)?;
    // Round trip, so what's written is what the parser reads.
    let new = Contract::parse(&new.to_toml()).map_err(|e| e.to_string())?;
    let before = levels(&model, &old);
    let after = levels(&model, &new);
    let changed: Vec<Value> = after
        .iter()
        .filter(|(p, l)| before.get(*p) != Some(l))
        .map(|(p, l)| json!({ "path": p, "old": before.get(p), "new": l }))
        .collect();
    let text = new.to_toml();
    let checked = write_checked(
        config,
        &dir,
        CONTRACT_FILE,
        &old_text,
        &text,
        model.model.source.as_deref(),
    )?;
    match checked {
        Written::Yes => {}
        Written::Refused(problems) => return Ok(refused(problems)),
        Written::Moved(r) => return Ok(Reply::refused(r)),
    }
    Ok(Reply::ok(json!({
        "ok": true,
        "written": true,
        "version": crate::base::version(text.as_bytes()),
        "rules": new.rules.iter().enumerate().map(|(i, r)| {
            let mut v = serde_json::to_value(r).expect("a rule serializes");
            v["index"] = json!(i);
            v
        }).collect::<Vec<_>>(),
        "default": new.contract.default,
        "levels_changed": changed,
    })))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewArgs {
    pub copy: String,
    /// How many frames to run, when there's no baseline (default 60).
    #[serde(default)]
    pub frames: Option<usize>,
    /// What is held, as in baselines: `a@60-70` holds A from frame 60 to
    /// 70, `right+b@10-` holds Right and B from frame 10 to the end,
    /// `left_x=52@10-60` holds a stick's axis (-127 to 127; a trigger 0 to
    /// 127), `press=120,88@30-34` presses the pointer at a place of the
    /// screen and `point=120,88@30-34` holds it there unpressed. Frames
    /// count from 0.
    #[serde(default)]
    pub holds: Vec<String>,
    /// Instead of frames and holds, the input of a baseline, by name:
    /// `jump-height` is the copy's own baselines/jump-height.toml, played
    /// from the level it names, else its source's in the repo
    /// (baselines/<source>/jump-height.toml).
    #[serde(default)]
    pub baseline: Option<String>,
    /// State paths to read, such as `entities.player[0].y` or
    /// `counters.deaths`; `*` is every value. Default: the counters, the
    /// rules' states, the level and the player, with a note of what is left
    /// out.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Frames to read the paths at, besides the last.
    #[serde(default)]
    pub at: Vec<u64>,
    /// Return a picture of the last frame, as the page shows the game: in
    /// the copy's theme when it has one.
    #[serde(default)]
    pub picture: bool,
    /// With picture: the theme to draw it in, by its folder's name in the
    /// copy's themes/, or `original` for the game's own pictures. Default:
    /// its first large-art theme by name, else its own pictures.
    #[serde(default)]
    pub theme: Option<String>,
}

/// The file of the baseline `name` a copy plays: its own
/// (`<copy>/baselines/`), else one recorded on its source's ROM
/// (`baselines/<source>/`), else the template's it was made from.
fn baseline_file(
    config: &Config,
    model: &Model,
    copy: &str,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    if !crate::is_source_name(name) {
        return Err(format!("`{name}` isn't a baseline name"));
    }
    let mut dirs = Vec::new();
    if !copy.is_empty() {
        dirs.push(config.existing_copy(copy)?.join(gp_interp::baseline::DIR));
    }
    if let Some(source) = model
        .model
        .source
        .as_deref()
        .filter(|s| crate::is_source_name(s))
    {
        dirs.push(config.repo.join("baselines").join(source));
        dirs.push(crate::model_baselines_dir(config, source));
    }
    let files: Vec<_> = dirs
        .iter()
        .map(|d| d.join(format!("{name}.toml")))
        .collect();
    files.iter().find(|f| f.is_file()).cloned().ok_or_else(|| {
        let looked: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        format!("no baseline `{name}`: looked for {}", looked.join(", "))
    })
}

/// The frames a run plays ([`played`]), from the model's start level.
pub fn input(config: &Config, model: &Model, a: &PreviewArgs) -> Result<Vec<InputFrame>, String> {
    Ok(played(config, model, a)?.0)
}

/// The frames a run plays, and the level it starts in when its baseline is
/// a game's own, which names one.
pub fn played(
    config: &Config,
    model: &Model,
    a: &PreviewArgs,
) -> Result<(Vec<InputFrame>, Option<String>), String> {
    let (log, level) = match &a.baseline {
        Some(name) => {
            if a.frames.is_some() || !a.holds.is_empty() {
                return Err("give a baseline, or frames and holds, not both".into());
            }
            let file = baseline_file(config, model, &a.copy, name)?;
            gp_interp::baseline::read_input(&file)?
        }
        None => {
            if a.frames.unwrap_or(0) > MAX_PREVIEW_FRAMES {
                return Err(format!(
                    "a preview runs at most {MAX_PREVIEW_FRAMES} frames"
                ));
            }
            let holds: Vec<&str> = a.holds.iter().map(String::as_str).collect();
            let log = gp_evidence::input_log::generate(a.frames.unwrap_or(60), &holds)
                .map_err(|e| e.to_string())?;
            (log, None)
        }
    };
    if log.frames.len() > MAX_PREVIEW_FRAMES {
        return Err(format!(
            "{} frames is more than a preview runs ({MAX_PREVIEW_FRAMES})",
            log.frames.len()
        ));
    }
    Ok((log.frames.iter().map(InputFrame::from).collect(), level))
}

/// A runtime value as JSON: integers and flags as themselves, fixed-point
/// as an exact decimal string, as the model writes fractions.
pub fn value_json(v: &gp_runtime::Value) -> Value {
    use gp_runtime::Value as V;
    match v {
        V::Int(i) => json!(i),
        V::Fixed(raw) => json!(gp_sim::Fx::from_raw(*raw).to_string()),
        V::Flag(b) => json!(b),
        V::Text(t) => json!(t),
        V::Entity(e) => json!(e),
        V::Vec2(x, y) => json!([x, y]),
    }
}

pub fn read_paths(rt: &Interp, paths: &[String]) -> Result<Value, String> {
    let mut out = serde_json::Map::new();
    if paths.is_empty() {
        for (p, v) in gp_interp::state::leaves(rt.spec(), rt.world()) {
            out.insert(gp_model::path::display(&p), value_json(&v));
        }
    } else {
        for p in paths {
            for e in rt.query(p).map_err(|e| format!("`{p}`: {e}"))? {
                out.insert(e.path, value_json(&e.value));
            }
        }
    }
    Ok(Value::Object(out))
}

fn preview(config: &Config, a: PreviewArgs) -> Result<Reply, String> {
    let dir = config.existing_copy(&a.copy)?;
    let (_, mut model) = load_model(&dir)?;
    let (frames, level) = played(config, &model, &a)?;
    if let Some(l) = &level {
        model = gp_interp::baseline::at_level(&model, l)?;
    }
    let assets = crate::fork::ready_assets(config, &dir, model.model.source.as_deref())?;
    let lifted = Lifted::read_dir(&assets, &model)
        .map_err(|e| format!("{e} ({})", crate::fork::how_made(&dir)))?;
    crate::preview::check_theme(&dir, a.theme.as_deref())?;
    let (mut rt, not_run) = crate::preview::Run::open(config, &dir, &model, lifted)?;
    let mut at = a.at.clone();
    at.sort_unstable();
    at.dedup();
    if at.len() > MAX_SAMPLES {
        return Err(format!("at most {MAX_SAMPLES} frames in `at`"));
    }
    if let Some(past) = at.iter().find(|f| **f > frames.len() as u64) {
        return Err(format!(
            "frame {past} in `at` is past the run's {} frames",
            frames.len()
        ));
    }
    let mut events = Vec::new();
    let mut dropped = 0usize;
    let mut samples = Vec::new();
    // What draws the last frame, when asked: it steps with the world,
    // reading it only.
    let theme = a.theme.as_deref();
    let mut drawing = a
        .picture
        .then(|| crate::preview::Drawing::open(&dir, &model, rt.spec(), &assets, theme));
    if at.first() == Some(&0) && !frames.is_empty() {
        samples.push(json!({ "frame": 0, "state": rt.read(&a.paths)? }));
    }
    for f in &frames {
        let fired = rt.step(f)?;
        if let Some(Ok(d)) = drawing.as_mut() {
            d.step(&rt, &fired)?;
        }
        for e in fired {
            if e.kind == gp_interp::runtime::FRAME_KIND {
                continue;
            }
            if events.len() < MAX_EVENTS {
                events.push(json!({ "frame": e.frame, "kind": e.kind, "entity": e.entity }));
            } else {
                dropped += 1;
            }
        }
        let n = rt.frame();
        if at.binary_search(&n).is_ok() && n != frames.len() as u64 {
            samples.push(json!({ "frame": n, "state": rt.read(&a.paths)? }));
        }
    }
    samples.push(json!({ "frame": rt.frame(), "state": rt.read(&a.paths)? }));
    let mut out = json!({
        "frames": frames.len(),
        "state_hash": format!("{:016x}", rt.state_hash()),
        "events": events,
        "samples": samples,
    });
    if dropped > 0 {
        out["events_dropped"] = json!(dropped);
    }
    if a.paths.is_empty()
        && let Some(note) = rt.left_out()?
    {
        out["state_note"] = json!(note);
    }
    if let Some(n) = &not_run {
        out["not_run"] = crate::preview::not_run_json(n);
    }
    match drawing {
        Some(Ok(mut d)) => {
            if frames.is_empty() {
                d.step(&rt, &[])?;
            }
            let png = d.frame(&rt)?;
            out["picture_theme"] = json!(d.look);
            if !d.notes.is_empty() {
                out["picture_note"] = json!(d.notes.join("; "));
            }
            out["picture"] = json!({"frame": rt.frame(), "width": png.1[0], "height": png.1[1]});
            return Ok(Reply::ok(out).with_image(
                format!(
                    "frame {} of the run, drawn in {}",
                    rt.frame(),
                    if d.look == "original" {
                        "the game's own pictures".to_owned()
                    } else {
                        format!("the theme {}", d.look)
                    }
                ),
                png.0,
            ));
        }
        Some(Err(e)) => {
            out["picture"] = json!(null);
            out["picture_note"] = json!(format!("no picture: {e}"));
        }
        None => {}
    }
    Ok(Reply::ok(out))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValidateArgs {
    pub copy: String,
    /// Baselines of the model's source to validate against, by name.
    /// Default: the check gp validate picks for the copy (all of
    /// baselines/<source>/ when the repo has them).
    #[serde(default)]
    pub baselines: Vec<String>,
    /// Also run the copy's scenario tests (scenarios.toml, the template's
    /// plus any recorded) in parallel, and return them under `scenarios`.
    #[serde(default)]
    pub scenarios: bool,
    /// With `scenarios`: only these, by name.
    #[serde(default)]
    pub scenario_names: Vec<String>,
    /// Difficulty targets for a changed or new game, each NAME=VALUE,
    /// NAME=VALUE+-TOL or NAME=VALUE+-TOL% (gp validate --target), such as
    /// route_frames=1300+-10%. Names: what gp level measure prints
    /// (route_frames, jump_window_median, throw_to_drum_median, ...),
    /// run_frames, difficulty_bits, and the jump's airtime, rise,
    /// walk_distance and run_distance.
    #[serde(default)]
    pub targets: Vec<String>,
}

fn validate(config: &Config, a: ValidateArgs) -> Result<Reply, String> {
    let dir = config.existing_copy(&a.copy)?;
    let (_, model) = load_model(&dir)?;
    let source = model.model.source.as_deref();
    let (ok, report) = model_check(config, &dir, source)?;
    if !ok {
        return Ok(Reply::ok(json!({
            "ok": false,
            "stage": "model check",
            "problems": report["problems"],
        })));
    }
    // Baselines named: the contract against those. Else gp validate picks
    // the check that fits the copy and says which (issue #7): the contract
    // against the repo's baselines/<source> when there are some (Moss
    // Hop), a port's corpus score, or the check for a game changed on
    // purpose or made new.
    let against: Vec<std::path::PathBuf> = if a.baselines.is_empty() {
        Vec::new()
    } else {
        let source = source
            .ok_or("the model names no source, so it has no baselines of an original to name")?;
        let base = config.repo.join("baselines").join(source);
        a.baselines
            .iter()
            .map(|b| {
                if crate::is_source_name(b) {
                    Ok(base.join(format!("{b}.toml")))
                } else {
                    Err(format!("`{b}` isn't a baseline name"))
                }
            })
            .collect::<Result<_, _>>()?
    };
    let mut args: Vec<&std::ffi::OsStr> = vec![
        "validate".as_ref(),
        dir.as_os_str(),
        "--runtime".as_ref(),
        "interp".as_ref(),
    ];
    if !against.is_empty() {
        args.push("--against".as_ref());
        args.extend(against.iter().map(|p| p.as_os_str()));
    }
    if let Some(r) = &config.rom {
        args.push("--rom".as_ref());
        args.push(r.as_os_str());
    }
    let assets = config.assets_of(&dir, source);
    if let Some(a) = &assets {
        args.push("--assets".as_ref());
        args.push(a.as_os_str());
    }
    if !a.targets.is_empty() && !against.is_empty() {
        return Err(
            "targets are held by the check for a changed game; leave out baselines to run it"
                .into(),
        );
    }
    for t in &a.targets {
        args.push("--target".as_ref());
        args.push(t.as_ref());
    }
    let (_, v) = run_gp(config, &args)?;
    let unchecked: BTreeMap<String, usize> = v["unchecked"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(l, f)| (l.clone(), f.as_array().map_or(0, Vec::len)))
                .collect()
        })
        .unwrap_or_default();
    let failing: Vec<&Value> = v["checks"]
        .as_array()
        .map(|c| c.iter().filter(|c| c["status"] == "fail").collect())
        .unwrap_or_default();
    let scenarios = if a.scenarios {
        let req = crate::scenario::Request {
            copy: a.copy.clone(),
            template: false,
            names: a.scenario_names.clone(),
            jobs: None,
        };
        Some(match crate::scenario::run_all(config, &dir, &req) {
            // Failing checks only: the passing ones are noise to an agent.
            Ok(mut r) => {
                if let Some(rs) = r["results"].as_array_mut() {
                    for x in rs.iter_mut() {
                        if let Some(cs) = x["checks"].as_array_mut() {
                            cs.retain(|c| c["ok"] != true);
                        }
                    }
                }
                r
            }
            Err(e) => json!({ "ok": false, "error": e }),
        })
    } else {
        None
    };
    Ok(Reply::ok(json!({
        "scenarios": scenarios,
        "ok": v["ok"],
        "stage": "validate",
        "check": v["check"],
        "also": v["also"],
        "why": v["why"],
        "decided_by": v["decided_by"],
        "contract": v["contract"],
        "changed": v["changed"],
        "port": v["port"],
        "difficulty": if v["changed"]["difficulty"].is_null() { v["difficulty"].clone() } else { v["changed"]["difficulty"].clone() },
        "passed": v["passed"],
        "failed": v["failed"],
        "unexercised": v["unexercised"],
        "failing": failing,
        "checks": v["checks"],
        "unchecked_facts": unchecked,
        "recordings": v["recordings"].as_array().map(|r| r.iter().map(|r| r["name"].clone()).collect::<Vec<_>>()),
        "subject": v["subject"],
        "original": v["original"],
    })))
}
