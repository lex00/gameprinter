// The interpreter preview: the model running in the browser in gp_web.wasm
// (crates/gp-web), drawn on a 2D canvas from the model's own pictures. See docs/web.md.
//
// Query parameters: `run=NAME` replays runs/NAME.frames instead of reading
// the keyboard, with `from=N` running its first N frames at once and
// `to=M` stopping at frame M (the play panel's replay of a mark,
// docs/show.md); `test=1` first runs every input in runs/index.json
// through the module and compares its hashes with the native
// interpreter's; `profile=NAME` runs the model in one of its profiles
// (docs/model.md, "Profiles"): a preset such as `normal`, a switch, or
// switches and presets joined by `+` such as `normal+no_timer`, applied to
// the bundle by the module from `profiles.toml`, instead of the model as
// written, `retro`; `control=1` hands the frame to the page that embeds this
// one (the workspace's game view, docs/inspector.md): it has no clock of
// its own and answers messages from its parent, of its own origin only:
//   {gp: "frames", text, frame, kept, place}
//                                the input to play, as a frames file; with
//                                `place`, from the place in the build before
//                                that this one took (`?place`); with
//                                `kept`, free play from power-on, which
//                                starts with the high scores this browser
//                                keeps and writes each change (docs/shell.md,
//                                "High scores")
//   {gp: "load-state", state, text, frame, draws}
//                                the input to play from a model state (the
//                                canonical state's bytes in base64): every
//                                seek back starts again from that state.
//                                `draws` ({base, lines}), when given, is
//                                the original's random draws from there
//                                (docs/formats/draws.md, `frame site value`
//                                lines; base the original's frame the
//                                state stands for), which the model takes
//                                in place of its own generator's
//   {gp: "seek", frame}          step to that model frame and draw it
//   {gp: "push", text, draws}    more input played live (a frames file):
//                                appended, then stepped to its end and
//                                drawn; `draws`, more of the original's
//                                draws (lines), first
//   {gp: "snap", frame, id}      a picture of that frame, then back
//   {gp: "profile", name}        the model in that physics profile from
//                                the same start, stepped to the same frame
//                                (`retro` is the model as written); it
//                                answers {gp: "profile", name, frame}
// It posts {gp: "loading", step} at each step of its load (the page's
// time limit runs from the last, mechanic/model-load.js), {gp: "ready"}
// once loaded, {gp: "failed", message} when its start throws,
// {gp: "at", frame, of, draws} after
// each seek (draws: how the model took the original's, or null) and
// {gp: "snap", id, url} with each picture.
//
// Played from the keyboard or a gamepad (no `run` or `control`), the page
// has the runtime shell (docs/web.md, "The shell"; docs/shell.md): the
// settings screen's Saves line, Shift+1 to 4 to save to a slot and 1 to 4
// to load it, the autosave at each level start, held Backspace or left
// trigger to rewind through a ring of states, and the bumpers for quick
// save and load once turned on; Console only turns saves and rewind off.
// F8 steps the scale (1x to 4x, then fit), F9 draw-only widescreen (off,
// 16:10, 16:9), F10 flash dimming, and 5 to 9 mute a sound channel
// (gp_present::view; none of them changes a step). F enters and leaves
// full screen (so does {gp: "fullscreen"} from the page that embeds this,
// of its own origin): the picture as large as the screen takes, in the
// middle, on black; Esc leaves it by the browser's rule. F2 pauses, F3 plays one
// frame while paused and F4 steps slow motion (1/2, 1/4), pacing only.
// `level=NAME` starts at that level (preview.json lists them), and `place=1`
// where the page around played the build before (level.js, startPlace). A slot is a
// save record naming the build that made it (gp_sim::save, the generated
// game's format), kept per game in IndexedDB (storage.js); a save of
// another build is refused. The options are kept per game in localStorage.
//
// Esc, F1 or the controller's right stick press (standard button 11) opens the
// standard settings screen (docs/settings.md) over the game: the mode
// (retro, normal or another preset) and every switch of profiles.toml, drawn
// by the module (gp_present::settings, as the generated game draws it). The
// game holds while it is open. A change starts the game again from power-on
// in the new settings, which are kept in localStorage per model
// (`gp-settings:MODEL`); `profile=` in the URL wins over them. In control
// mode the parent opens it and hands it keys with {gp: "settings", key}
// (open, up, down, left, right, choose, back), and the page answers
// {gp: "settings", open} and, on closing, {gp: "settings", open: false,
// profile, restart}: the parent keeps the setting and starts the rebuild
// again in it. Played from the keyboard, the page that embeds the preview
// (the public page's Settings button) can send {gp: "settings", key:
// "open"} too, with the same effect as pressing Esc.
//
// `art-scale=N` draws a large-art theme N screen pixels to a game pixel,
// a whole number no larger than the theme's own scale; its pictures are
// shrunk once with a lanczos filter (resample.js). The settings screen's
// Scale line picks it, and a pick is kept per game in localStorage as the
// theme is (`gp-art-scale:MODEL`). With no pick a theme is drawn at its
// own scale, or at the one its rules name (`#+ draw_scale 4` in a theme at
// 8, where 8 is then a pick for full screen). A theme's
// rooms are painted when a frame first draws them, and the last ones
// kept (docs/mechanic-page.md, "The scale", "Rooms painted when needed").
//
// `files=here` fetches the game's files from beside the page instead of
// the browser's store: the mechanic page's playable rebuild, which `gp
// mechanic start` builds and serves at /rebuild/ (module.wasm among them
// when the game has hooks).
//
// Timings and results go to window.__gp for scripts/web/measure.mjs.

import { startPlace, withLevel } from "./level.js";
import { AUTOSAVE_SLOT, BINDINGS, NES, SCREEN, QUICK_SLOTS, SHELL_SETTINGS, exportName, slotName, whenName } from "./shell-keys.js";
import { LAYOUTS, inputLine, inputRows, layoutOf, nearestButton, openControls, touchRow } from "./controls.js";
import { framesText, parseFrames } from "./frames.js";
import { openStorage } from "./storage.js";
import { ModuleHost } from "./module-host.js";
import * as themeFiles from "./theme-files.js";
import { artFiles, readArt, readPieces, roomAgainAfter } from "./theme-files.js";
import { alignTurn, firstSends } from "./board-boot.js";
import { seekDraw } from "./seek-draw.js";
import { olderModule } from "./module-age.js";
import { clearSky, letterPixels, paintFill, paintFrame, paintStage } from "./art-depth.js";

const t = (window.__gp = { marks: {}, hashes: [], results: null, error: null });
// In control mode each step of the load is told to the page around the
// frame ({gp: "loading", step}), whose time limit runs from the last one
// (mechanic/model-load.js): a load that is slow but moving isn't called
// failed, and one that stops says where.
const telling = new URLSearchParams(location.search).has("control") && parent !== window;
const mark = (n) => {
  if (n in t.marks) return;
  t.marks[n] = performance.now();
  if (telling) parent.postMessage({ gp: "loading", step: n }, location.origin);
};
mark("script");
addEventListener("error", (e) => {
  t.error ??= String(e.message);
});

const text = new TextDecoder();
const enc = new TextEncoder();
// The seed a theme's rooms pick their piece alternatives by (a painting of
// several), drawn once a page: the same pick however often the art loads.
const ROOM_SEED = [(Math.random() * 2 ** 32) >>> 0, (Math.random() * 2 ** 32) >>> 0];
const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

class Preview {
  // `host` is the module in its Worker (module-host.js).
  constructor(host) {
    this.host = host;
    this.last = new Uint8Array(0);
  }
  has(name) {
    return this.host.has(name);
  }
  // Calls an export; what it left in its output buffer is `this.last`.
  run(name, ...args) {
    const { r, out } = this.host.call(name, args);
    this.last = out;
    return r;
  }
  out() {
    return text.decode(this.last);
  }
  check(code) {
    if (code !== 0) throw new Error(this.out());
    return this.out();
  }
  // Returns the hooks' label (crate, version, code hash), empty for a model
  // without hooks. Throws when the model names a hook the module lacks.
  load(bundle) {
    this.canvas = null;
    return this.check(this.run("gp_load", bundle));
  }
  // The bundle in a profile (any set of switches), from the text of
  // profiles.toml; null from a gp_web.wasm built before switches.
  profileBundle(bundle, profiles, name) {
    if (!this.has("gp_profile_bundle")) return null;
    const [t, n] = [enc.encode(profiles), enc.encode(name)];
    const code = this.run("gp_profile_bundle", bundle, t, n);
    if (code !== 0) throw new Error(this.out());
    return this.last;
  }
  // A profile's name as it is played: a value's number out of its range
  // moved to the nearest it takes. Null from a gp_web.wasm built before it.
  profileHeld(profiles, name) {
    if (!this.has("gp_profile_held")) return null;
    return this.check(this.run("gp_profile_held", enc.encode(profiles), enc.encode(name)));
  }
  // What made the newest press, from now on (controls.js KINDS' number):
  // what the game names its buttons by. Nothing from a gp_web.wasm built
  // before it.
  inputKind(code) {
    if (this.has("gp_input_kind")) this.check(this.run("gp_input_kind", code));
  }
  // One frame: the buttons, and `analog` (frames.js) for a game that reads
  // an axis or the pointer.
  step(buttons, reset, analog = null) {
    if (!analog) return void this.check(this.run("gp_step", buttons, reset ? 1 : 0));
    const [x, y, down] = analog.pointer ?? [0, 0, false];
    const state = analog.pointer ? (down ? 2 : 1) : 0;
    this.check(this.run("gp_step_input", buttons, reset ? 1 : 0, ...(analog.axes ?? [0, 0, 0, 0, 0, 0]), state, x, y));
  }
  // The game's place `[x, y]` under a spot of the picture as it stands
  // (controls.js's `spot`), worked out by the module.
  place(spot) {
    const s = this.check(this.run("gp_place", spot.x, spot.y));
    return s ? s.split(",").map(Number) : null;
  }
  hash() {
    return hex(this.host.call("gp_hash", [], 3).out);
  }
  state() {
    return JSON.parse(this.check(this.run("gp_draw_state")));
  }
  // The canonical model state's bytes, which loadState puts back; null
  // from a gp_web.wasm built before gp_state.
  stateBytes() {
    if (!this.has("gp_state")) return null;
    if (this.run("gp_state") !== 0) throw new Error(this.out());
    return this.last;
  }
  // The game as a save record (gp_sim::save), the bytes the generated
  // game's save slots hold too; null from a gp_web.wasm built before it.
  saveRecord(profile) {
    if (!this.has("gp_save_record")) return null;
    const n = enc.encode(profile);
    if (this.run("gp_save_record", n) !== 0) throw new Error(this.out());
    return this.last;
  }
  // Loads a save record: {loaded: true}, {refused: sentence} for a save of
  // another build or game, or {profile} when it was saved in another
  // profile (nothing loaded).
  loadRecord(bytes, profile) {
    const n = enc.encode(profile);
    const code = this.run("gp_load_record", bytes, n);
    if (code === 0) return { loaded: true };
    if (code === 2) return { profile: this.out() };
    return { refused: this.out() };
  }
  // High scores (gp_present::shell::kept, docs/shell.md "High scores"):
  // the storage name the model's kept counters are kept under, or null
  // when it keeps none (or the gp_web.wasm is from before them).
  keptFile() {
    if (!this.has("gp_kept_file")) return null;
    return this.run("gp_kept_file") === 0 ? this.out() : null;
  }
  // Their values now, as the file holds them.
  keptText() {
    return this.check(this.run("gp_kept_text"));
  }
  // Puts kept values back into the game.
  keptLoad(text) {
    this.check(this.run("gp_kept_load", enc.encode(text)));
  }
  // Puts every kept counter back at its start.
  keptClear() {
    this.check(this.run("gp_kept_clear"));
  }
  // The rewind ring, the shell standard's (gp_present::shell::Ring), held
  // by the module: false from a gp_web.wasm built before it.
  ringReset(num, den) {
    if (!this.has("gp_ring_reset")) return false;
    this.check(this.run("gp_ring_reset", num, den));
    return true;
  }
  ringClear() {
    this.check(this.run("gp_ring_clear"));
  }
  ringNote() {
    this.check(this.run("gp_ring_note"));
  }
  // One step of held rewind: true when a state was put back.
  ringBack() {
    const code = this.run("gp_ring_back");
    if (code === 1) throw new Error(this.out());
    return code === 0;
  }
  // The original's random draws in place of the model's own generator
  // (gp_web::Preview::set_draws): a draws script's text and the original's
  // frame the next state loaded stands for. False from a gp_web.wasm
  // built before it.
  setDraws(script, base) {
    if (!this.has("gp_set_draws")) return false;
    this.check(this.run("gp_set_draws", enc.encode(script), base));
    return true;
  }
  // More of the original's draws, `frame site value` lines.
  addDraws(lines) {
    this.check(this.run("gp_add_draws", enc.encode(lines)));
  }
  // How the model took them: {taken, of, desync, desyncs}, or null.
  drawsReport() {
    if (!this.has("gp_draws_report")) return null;
    return JSON.parse(this.check(this.run("gp_draws_report")));
  }
  loadState(bytes) {
    if (!this.has("gp_load_state")) throw new Error("this preview's gp_web.wasm can't load a state; rebuild the run's preview");
    this.check(this.run("gp_load_state", bytes));
  }
  loadPresent(text) {
    if (this.run("gp_load_present", enc.encode(text)) === 0) return;
    const said = this.out();
    throw new Error(olderModule(said, text) ?? said);
  }
  scene() {
    return JSON.parse(this.check(this.run("gp_scene")));
  }
  // A large-art look's rules (gp_present::art; "" takes them away): the
  // art files the frames name by number, and the level pictures it builds
  // stages over.
  loadArt(text) {
    if (!this.has("gp_load_art")) throw new Error("this preview's gp_web.wasm can't draw large art; rebuild it");
    return JSON.parse(this.check(this.run("gp_load_art", enc.encode(text))));
  }
  // The regions of the stage the game's level kit names (preview.json's
  // `regions`, [[name, level picture, x, y, w, h], ...]), which a look's
  // `#+ in REGION` lines are drawn by; the module keeps them for every
  // look and every restart. False from a module built before them.
  setRegions(regions) {
    if (!this.has("gp_set_regions")) return false;
    this.check(this.run("gp_set_regions", enc.encode(JSON.stringify(regions))));
    return true;
  }
  // The look's stage over level picture `pic`, built by the module from
  // the picture's pixels (gp_present::art::stage).
  artStage(pic, w, h, rgba) {
    const b = new Uint8Array(12 + rgba.length);
    new DataView(b.buffer).setUint32(0, pic, true);
    new DataView(b.buffer).setUint32(4, w, true);
    new DataView(b.buffer).setUint32(8, h, true);
    b.set(rgba, 12);
    return JSON.parse(this.check(this.run("gp_art_stage", b)));
  }
  // One of the look's font files (its `#+ font` lines, which loadArt
  // names), given after the rules: the module writes the game's words in it
  // (gp_present::art::typeface). False from a module built before fonts.
  setFont(name, bytes) {
    if (!this.has("gp_font")) return false;
    this.check(this.run("gp_font", enc.encode(name), bytes));
    return true;
  }
  // The canvas pixels to a game pixel the page draws the look at, which
  // the letters of its frames are made for.
  setCanvas(k) {
    if (this.canvas === k || !this.has("gp_canvas")) return;
    this.check(this.run("gp_canvas", k));
    this.canvas = k;
  }
  // The picture of a letter a frame's draw names, for letterPixels.
  letter(font, ch, size) {
    if (this.run("gp_letter", font, ch, size) !== 0) throw new Error(this.out());
    return this.last;
  }
  // The pose sequences the game shows now or starts within `frames`
  // frames, each as "ENTITY NAME" (a look's `#+ play` lines name them so):
  // what the page reads the pictures of ahead (GitHub issue 448). Null
  // from a module built before it.
  artAhead(frames) {
    if (!this.has("gp_art_ahead")) return null;
    return JSON.parse(this.check(this.run("gp_art_ahead", frames)));
  }
  // A frame of the large-art look (gp_present::art::frame), or null.
  artFrame() {
    return JSON.parse(this.check(this.run("gp_art_frame")));
  }
  // A scene the look adds (gp_present::scene; docs/formats/theme.md,
  // "Scenes"): its file's text given for the name its `#+ scene` line
  // has. Back comes every art file of the look, the scene's own after
  // the ones loadArt listed. Null from a module built before scenes.
  artScene(name, body) {
    if (!this.has("gp_art_scene")) return null;
    return JSON.parse(this.check(this.run("gp_art_scene", enc.encode(name), enc.encode(body))));
  }
  // Frame `n` of a scene in artFrame's shape; null once it is over.
  sceneFrame(name, n) {
    if (!this.has("gp_art_scene_frame")) return null;
    const r = this.run("gp_art_scene_frame", enc.encode(name), n);
    return r === 2 ? null : JSON.parse(this.check(r));
  }
  // The start rules of the look's scenes (`#+ scene_when`): the look's
  // scene lines under the `gp-art 1` line, "" to take them away. From
  // then the module tests them after each step, and sceneDue says when
  // one fires: the scene's name, once, or null. False from a module built
  // before them.
  sceneRules(rules) {
    if (!this.has("gp_scene_rules")) return false;
    this.check(this.run("gp_scene_rules", enc.encode(rules)));
    return true;
  }
  sceneDue() {
    return this.run("gp_scene_due") === 0 ? this.out() : null;
  }
  // Picture and sound options (gp_present::view), as play's --picture
  // takes them. False for a module built before them.
  view(list) {
    if (!this.has("gp_view")) return false;
    const b = enc.encode(list);
    this.check(this.run("gp_view", b));
    return true;
  }
  specDigest() {
    return this.check(this.run("gp_spec_digest"));
  }
  loadSound(text) {
    const b = enc.encode(text);
    this.check(this.run("gp_load_sound", b));
  }
  // The sound requests the hooks made on the last frame, two bytes each
  // (the latch, then the byte), or null from a module built before them
  // (gp_sound_requests).
  soundRequests() {
    if (!this.has("gp_sound_requests")) return null;
    const n = this.run("gp_sound_requests");
    return n < 0 ? null : this.last.slice(0, 2 * n);
  }
  // The last frame's samples as floats, from the wasm synthesizer.
  audio() {
    const n = this.run("gp_audio");
    if (n <= 0) return null;
    const v = new Int16Array(this.last.buffer, this.last.byteOffset, n);
    const f = new Float32Array(n);
    for (let i = 0; i < n; i++) f[i] = v[i] / 32768;
    return f;
  }
  // The standard settings screen (gp_present::settings); false from a
  // module built before it.
  hasSettings() {
    return this.has("gp_settings_open");
  }
  settingsOpen(profiles, name) {
    const [t, n] = [enc.encode(profiles), enc.encode(name)];
    this.check(this.run("gp_settings_open", t, n));
  }
  // The open screen's Theme line: [id, title] pairs and the one shown.
  settingsThemes(list, current) {
    if (!this.has("gp_settings_themes") || list.length < 2) return;
    const [l, c] = [enc.encode(list.map((x) => x.join("\t")).join("\n")), enc.encode(current)];
    this.check(this.run("gp_settings_themes", l, c));
  }
  // The open screen's Scale line: the scales the look shown can be drawn
  // at, its own first, and the one drawn. Nothing from a module built
  // before the line.
  settingsScales(list, current) {
    if (!this.has("gp_settings_scales") || list.length < 2) return;
    this.check(this.run("gp_settings_scales", enc.encode(list.join(" ")), current));
  }
  // The open screen's lines for the scenes of the look shown that its
  // rules offer there: [name, title] pairs. Nothing from a module built
  // before them.
  settingsScenes(list) {
    if (!this.has("gp_settings_scenes") || !list.length) return;
    this.check(this.run("gp_settings_scenes", enc.encode(list.map((x) => x.join("\t")).join("\n"))));
  }
  // A key's number (SETTINGS_KEY): 0 nothing, 1 redraw, on a close
  // {closed, restart, profile, theme, scale, scene} (the look chosen comes
  // on a second line when the screen listed looks, the scale chosen on a
  // third when it listed scales, and a scene chosen on its line on a
  // fourth), or {slot: [what, n]} when the
  // player asked for something done with a save slot (save, load, delete,
  // download, or file to load one from a file).
  settingsKey(code) {
    return this.settingsOutcome(this.run("gp_settings_key", code));
  }
  settingsOutcome(r) {
    if (r === 4) {
      const [what, n] = this.out().split(" ");
      return { slot: [what, n === undefined ? null : Number(n)] };
    }
    if (r < 2) return r;
    const [profile, theme, scale, scene] = this.out().split("\n");
    return { closed: true, restart: r === 3, profile, theme: theme || null, scale: Number(scale) || null, scene: scene || null };
  }
  // Whether the module has the Saves line and the shell's settings on the
  // screen (2026-11-05).
  hasSaves() {
    return this.has("gp_settings_saves");
  }
  // The open screen's Console only and Quick save buttons lines, from the
  // settings' file text.
  settingsShell(text) {
    const b = enc.encode(text);
    this.check(this.run("gp_settings_shell", b));
  }
  // The shell's settings the last screen closed with, as file text, or null.
  settingsShellChosen() {
    return this.run("gp_settings_shell_chosen") === 0 ? this.out() : null;
  }
  // The open screen's Saves line: [slot, bytes or null, seconds or null]
  // for each slot, the profile played, the clock and the frame rate.
  settingsSaves(slots, profile, now, rate, files) {
    for (const [n, bytes, when] of slots) {
      const b = bytes ?? new Uint8Array(0);
      this.run("gp_settings_slot", n, b, when ?? -1);
    }
    const pr = enc.encode(profile);
    this.check(this.run("gp_settings_saves", pr, now, rate[0], rate[1], files ? 1 : 0));
  }
  // The open screen as text: a line each, the cursor's marked "> ", and
  // what is shown under the list last, after "| ". For the checks.
  settingsLines() {
    return this.has("gp_settings_lines") && this.run("gp_settings_lines") === 0 ? this.out().split("\n") : null;
  }
  // The open screen's Sound line, on or off. Nothing from a module built
  // before the line.
  settingsSound(on) {
    if (this.has("gp_settings_sound")) this.check(this.run("gp_settings_sound", on ? 1 : 0));
  }
  // The Sound line as the last screen closed, or null where it had none.
  settingsSoundChosen() {
    if (!this.has("gp_settings_sound_chosen")) return null;
    const r = this.run("gp_settings_sound_chosen");
    return r < 0 ? null : r === 1;
  }
  // Puts the open screen's Sound offset line at `ms`.
  settingsSoundOffset(ms) {
    if (this.has("gp_settings_sound_offset")) this.check(this.run("gp_settings_sound_offset", ms));
  }
  settingsSay(text) {
    const b = enc.encode(text);
    this.check(this.run("gp_settings_say", b));
  }
  // Closes the screen after a load from it: as settingsKey's close.
  settingsCloseLoaded() {
    return this.settingsOutcome(this.run("gp_settings_close_loaded"));
  }
  // Whether the last frame started a level: the shell autosaves then.
  autosaveDue() {
    return this.has("gp_autosave_due") && this.host.call("gp_autosave_due", [], 0).r === 1;
  }
  // A theme's sound for a role, from a 16-bit WAV file's bytes
  // (gp_present::sound::RolePlayer); false from a module built before it.
  soundRole(name, wav) {
    if (!this.has("gp_sound_role")) return false;
    const n = enc.encode(name);
    this.check(this.run("gp_sound_role", n, wav));
    return true;
  }
  // A further take of a role (sound/takes/<role>.<n>.wav, issue #30): each
  // start plays the role's next take. False from a module built before
  // takes, which plays the role's own file every time.
  soundRoleTake(name, take, wav) {
    if (!this.has("gp_sound_role_take")) return false;
    const n = enc.encode(name);
    this.check(this.run("gp_sound_role_take", n, take, wav));
    return true;
  }
  // Each start of a role so far, as [frame, role, take]; null from a
  // module built before takes.
  soundRoleLog() {
    if (!this.has("gp_sound_role_log") || this.run("gp_sound_role_log") !== 0) return null;
    return this.out()
      .split("\n")
      .filter(Boolean)
      .map((l) => l.split(" "))
      .map(([f, r, k]) => [Number(f), r, Number(k)]);
  }
  clearSoundRoles() {
    if (this.has("gp_sound_roles_clear")) this.run("gp_sound_roles_clear");
  }
  settingsPicture(w, h) {
    this.check(this.run("gp_settings_draw", w, h));
    return new ImageData(new Uint8ClampedArray(this.last.buffer, this.last.byteOffset, w * h * 4), w, h);
  }
  runFrames(frames) {
    const b = enc.encode(frames);
    return this.check(this.run("gp_run_frames", b));
  }
}

// An arcade model's board art drawn in the page's own gp_board.wasm
// (crates/gp-web-board, gp_look::board): the game's module runs the game,
// and each frame this draws the board's picture from the game's canonical
// state (gp_state) and the bodies its scene shows, with the lifted files
// preview.json's `board` lists (under board/). The game's module needs
// nothing for it.
class BoardDraw {
  static async open(bytes) {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new BoardDraw(instance.exports);
  }
  constructor(x) {
    this.x = x;
    this.on = false;
    this.bundle = null;
    this.art = false;
  }
  put(bytes) {
    const p = this.x.gp_alloc(bytes.length);
    new Uint8Array(this.x.memory.buffer, p, bytes.length).set(bytes);
    return [p, bytes.length];
  }
  out() {
    return new Uint8Array(this.x.memory.buffer, this.x.gp_out_ptr(), this.x.gp_out_len());
  }
  // The board art of the model in `bundle` (the bytes the game was loaded
  // from), its presentation text and its files (a Map of name to bytes):
  // true when the model draws with it. Opened again only for another bundle.
  load(bundle, presentText, files) {
    if (bundle === this.bundle) return this.on;
    const parts = [];
    for (const [name, bytes] of files) parts.push(enc.encode(name), bytes);
    const packed = new Uint8Array(parts.reduce((n, b) => n + 4 + b.length, 0));
    const v = new DataView(packed.buffer);
    let at = 0;
    for (const b of parts) {
      v.setUint32(at, b.length, true);
      packed.set(b, at + 4);
      at += 4 + b.length;
    }
    const code = this.x.gp_board_open(...this.put(bundle), ...this.put(enc.encode(presentText)), ...this.put(packed));
    // Opened again, it holds no theme until one is loaded again.
    this.art = false;
    if (code !== 0) throw new Error(`the board art didn't load: ${text.decode(this.out())}`);
    this.on = text.decode(this.out()) === "1";
    this.bundle = bundle;
    return this.on;
  }
  // The board's picture of the frame with canonical state `state`, the
  // scene's `shown` bodies (1 drawn, 0 not), as ImageData; null on a level
  // without board art.
  frame(state, shown) {
    const code = this.x.gp_board_frame(...this.put(state), ...this.put(Uint8Array.from(shown)));
    if (code === 2) return null;
    if (code !== 0) throw new Error(text.decode(this.out()));
    return BoardDraw.image(this.out());
  }
  // A picture's bytes as ImageData: its size, its pens and its 64 colours;
  // pen 64 (left to a theme) draws nothing; the colours after the 64 are a
  // theme's own (`#+ recolor`), pens 65 and on.
  static image(b) {
    const [w, h] = [b[0] | (b[1] << 8), b[2] | (b[3] << 8)];
    const pal = 4 + w * h;
    const extra = Math.max(0, Math.floor((b.length - pal - 256) / 4));
    const colors = new Uint32Array(65 + extra);
    const rgba = (o) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) | (0xff << 24)) >>> 0;
    for (let i = 0; i < 64; i++) colors[i] = rgba(pal + i * 4);
    for (let i = 0; i < extra; i++) colors[65 + i] = rgba(pal + 256 + i * 4);
    const img = new ImageData(w, h);
    const px = new Uint32Array(img.data.buffer);
    for (let i = 0; i < w * h; i++) px[i] = colors[b[4 + i]];
    return img;
  }
  // A large-art theme's rules over the board's named pictures
  // (docs/formats/board-art.md, "Themes"), as the game module's loadArt
  // takes them: { files, stages } ("" takes them away), and `rooms`, the
  // stages the board built over its screens (`#+ room`), [pic, stage]
  // each, which a gp_board.wasm built before rooms leaves out. A gp_board.wasm
  // built before themes can't: an error, so the look isn't offered as drawn.
  loadArt(artText) {
    if (!this.x.gp_board_load_art) throw new Error("this page's gp_board.wasm can't draw a theme on an arcade game; rebuild it");
    // One seed for the page's game: a room's piece alternatives each as
    // likely, the same pick each time the art loads again.
    this.x.gp_board_room_seed?.(...ROOM_SEED);
    const code = this.x.gp_board_load_art(...this.put(enc.encode(artText)));
    if (code !== 0) throw new Error(text.decode(this.out()));
    this.art = artText.trim() !== "";
    return JSON.parse(text.decode(this.out()));
  }
  // A scene of the theme loaded, as the game module's artScene and
  // sceneFrame: null from a gp_board.wasm built before scenes.
  artScene(name, body) {
    if (!this.x.gp_board_scene) return null;
    const code = this.x.gp_board_scene(...this.put(enc.encode(name)), ...this.put(enc.encode(body)));
    if (code !== 0) throw new Error(text.decode(this.out()));
    return JSON.parse(text.decode(this.out()));
  }
  sceneFrame(name, n) {
    if (!this.x.gp_board_scene_frame) return null;
    const code = this.x.gp_board_scene_frame(...this.put(enc.encode(name)), n);
    return code === 0 ? JSON.parse(text.decode(this.out())) : null;
  }
  // The frame drawn in the theme: { image, frame }, the board's picture
  // with what the theme draws left out, and the draws (gp_art_frame's
  // shape, the picture as ["board"]); null with no theme or no board look.
  artFrame(state, shown) {
    const code = this.x.gp_board_art_frame(...this.put(state), ...this.put(Uint8Array.from(shown)));
    if (code === 2) return null;
    if (code !== 0) throw new Error(text.decode(this.out()));
    const b = this.out();
    const n = b[0] | (b[1] << 8) | (b[2] << 16) | (b[3] << 24);
    const image = BoardDraw.image(b.subarray(4, 4 + n));
    return { image, frame: JSON.parse(text.decode(b.subarray(4 + n))) };
  }
}
// An arcade game's own sound: the board's sound CPU and AY-8910s alone in
// the page's gp_arcade_play.wasm (crates/gp-arcade-play, gp_arcade::ssio),
// powered on from the person's own romset and fed, each frame, the sound
// requests the game's module made (Preview.soundRequests): what the main
// CPU writes to the board's latches. Its samples are stereo at 48 kHz.
class BoardSound {
  static RATE = 48000;
  static async open(bytes, zip, sets) {
    const module = await WebAssembly.compile(bytes);
    const imports = {};
    for (const i of WebAssembly.Module.imports(module)) {
      (imports[i.module] ??= {})[i.name] = () => {
        throw new Error(`gp_arcade_play.wasm called ${i.module}.${i.name}`);
      };
    }
    const s = new BoardSound((await WebAssembly.instantiate(module, imports)).exports);
    if (sets) s.sets(sets);
    s.load(zip);
    return s;
  }
  constructor(x) {
    this.x = x;
  }
  put(bytes) {
    const p = this.x.gp_alloc(bytes.length);
    new Uint8Array(this.x.memory.buffer, p, bytes.length).set(bytes);
    return [p, bytes.length];
  }
  error() {
    return text.decode(new Uint8Array(this.x.memory.buffer, this.x.gp_out_ptr(), this.x.gp_out_len()));
  }
  // The sets the board may load: the game's roms.toml chip rows, which the
  // page build puts in the lift's folder as sources.toml.
  sets(text) {
    const bytes = new TextEncoder().encode(text);
    if (this.x.gp_sets_load(...this.put(bytes))) throw new Error(`the board's sets didn't load: ${this.error()}`);
  }
  // The board at power-on, from the romset zip's bytes.
  load(zip) {
    if (this.x.gp_sound_load(...this.put(zip))) throw new Error(`the board's sound didn't load: ${this.error()}`);
  }
  // One frame with these requests (latch, byte pairs, as the game's module
  // gives them), each reaching the board when the game's interrupt sends it
  // (gp_sound_requests_frame, gp_arcade_play::REQUEST_AT); its samples,
  // left and right interleaved.
  frame(requests) {
    const ok = requests?.length ? this.x.gp_sound_requests_frame(...this.put(requests)) : this.x.gp_sound_requests_frame(0, 0);
    if (ok) throw new Error(this.error());
    const at = this.x.gp_sound_audio();
    if (!at) throw new Error(this.error());
    return new Float32Array(this.x.memory.buffer.slice(at, at + this.x.gp_out_len()));
  }
  // Whether a scene can play a tune on the board (a theme's `tune` line):
  // false from a gp_arcade_play.wasm built before the board could be kept
  // and put back, which plays every scene silent.
  get tunes() {
    return !!(this.x.gp_sound_keep && this.x.gp_sound_back && this.x.gp_sound_latch);
  }
  // Keeps the board, every part of it, for back(): a scene's tune plays on
  // it while the game holds (gp_sound_keep).
  keep() {
    if (this.x.gp_sound_keep()) throw new Error(this.error());
  }
  // Puts back the board keep() kept (gp_sound_back).
  back() {
    if (this.x.gp_sound_back()) throw new Error(this.error());
  }
  // The byte latch n (0 to 3) holds: the last the game wrote; null from a
  // module built before it could say.
  latch(n) {
    return this.x.gp_sound_latch ? this.x.gp_sound_latch(n) : null;
  }
  // A hash of the board's state, in hex (gp_sound_hash), for the checks;
  // null from a module built before it.
  hash() {
    if (!this.x.gp_sound_hash || this.x.gp_sound_hash()) return null;
    return this.error();
  }
}
// A frame of the board's stereo sound (left and right interleaved, at
// BoardSound.RATE) at another rate, `step` board samples to one of the
// context's, as one stream carried from frame to frame in `carry` ({at,
// l, r}: where the next sample falls from this frame's first, and the
// last frame's last sample). A browser plays a buffer at another rate
// than its context's by resampling that buffer alone, which marks every
// join: 48 kHz frames queued back to back on a 44.1 kHz context jumped by
// up to 0.59 thirty times a second, heard as a buzz (the owner,
// 2026-11-24). Linear between two samples. [left, right].
function boardToRate(f, step, carry) {
  const n = f.length / 2;
  const count = Math.max(0, Math.ceil((n - 1 - carry.at) / step));
  const out = [new Float32Array(count), new Float32Array(count)];
  let at = carry.at;
  for (let k = 0; k < count; k++, at += step) {
    const i = Math.floor(at);
    const t = at - i;
    const l0 = i < 0 ? carry.l : f[2 * i];
    const r0 = i < 0 ? carry.r : f[2 * i + 1];
    out[0][k] = l0 + (f[2 * i + 2] - l0) * t;
    out[1][k] = r0 + (f[2 * i + 3] - r0) * t;
  }
  carry.at = at - n;
  carry.l = f[2 * n - 2];
  carry.r = f[2 * n - 1];
  return out;
}
let boardSound = null;
// The romset's bytes the board's sound was powered on from, for a restart.
let boardZip = null;
let boardDraw = null;
let boardPresent = "";
const boardFiles = new Map();
// An arcade model in the board's own units (preview.json's `board_unit`)
// tells the board's drawing so once it opens.
let boardUnits = false;
const loadBoard = (bundle) => {
  const on = !!boardDraw && boardDraw.load(bundle, boardPresent, boardFiles);
  if (on && boardUnits) boardDraw.x.gp_board_units(1);
  return on;
};
// Who draws a large-art look: an arcade game's board (gp_board.wasm) when
// its art is open, else the game's module.
const artHost = (p) => (boardDraw?.on ? boardDraw : p);

// Where the game's files come from: with `files=idb:GAME` in the URL, the
// files a ROM lift stored in this browser (scripts/web/public/lift.js);
// with `files=here`, fetched from beside the page; else the installed
// game's play files (install.js). The page's own files, gp_web.wasm among
// them, are always fetched.
const HERE = new URLSearchParams(location.search).get("files") === "here";
const stored = (() => {
  if (HERE) {
    // A map's `get`, by fetch: the bytes, or undefined when the file isn't
    // there. Never from the browser's cache: the build and its themes are
    // written again under the same names (theme-files-never-stale).
    return Promise.resolve({ get: (name) => fetch(name, { cache: "no-store" }).then((r) => (r.ok ? r.arrayBuffer().then((b) => new Uint8Array(b)) : undefined)) });
  }
  const m = /^idb:(.+)$/.exec(new URLSearchParams(location.search).get("files") ?? "");
  if (m) {
    return import("./lift.js").then(async ({ loadStored }) => {
      const files = await loadStored(m[1]);
      if (!files) throw new Error(`no lifted ${m[1]} is stored in this browser; load the ROM again`);
      return files;
    });
  }
  return import("./install.js").then(async ({ playFiles }) => {
    const files = await playFiles();
    if (!files) throw new Error("this game isn't installed in this browser; open the page to install it");
    return files;
  });
})();
// The game's sets for the board's sound: its package's lift/sources.toml,
// or null.
async function boardSets() {
  if (HERE) return fetch("lift/sources.toml").then((r) => (r.ok ? r.text() : null)).catch(() => null);
  try {
    const { playFiles } = await import("./install.js");
    const b = (await playFiles())?.get("lift/sources.toml");
    return b ? new TextDecoder().decode(b) : null;
  } catch {
    return null;
  }
}
// A `blob:` URL (a downloaded theme's file, from the cache) is fetched in
// either case.
async function load(url, init) {
  if (HERE || url.startsWith("blob:")) return fetch(url, init);
  const b = await (await stored).get(url.split("?")[0]);
  return b ? new Response(b) : new Response(null, { status: 404 });
}

// A picture whose bytes are at hand (stored by the lift, or a downloaded
// theme's file, `blobs`) is decoded from them with createImageBitmap, not
// loaded from a `blob:` URL: WebKit loads each such URL through its
// network process, and a lifted ROM's hundreds of pictures (565 for
// Original Edition) asked for at once left some unanswered and the page
// held for 30 s and more (2026-11-07). Where createImageBitmap is missing,
// a URL is used.
// A theme keeps its pictures as PNG or as WebP (docs/theme-kit.md): which
// one a file is, by its first bytes.
function pictureType(b) {
  if (!ArrayBuffer.isView(b) && !(b instanceof ArrayBuffer)) return "image/png";
  const h = new Uint8Array(b.buffer ?? b, b.byteOffset ?? 0, Math.min(12, b.byteLength));
  const webp = h.length === 12 && String.fromCharCode(...h.subarray(0, 4), ...h.subarray(8)) === "RIFFWEBP";
  return webp ? "image/webp" : "image/png";
}
const blobs = new Map();
// A picture's file as it is kept, not decoded.
async function pictureBlob(src) {
  const blob = blobs.get(src);
  if (blob) return blob;
  if (src.startsWith("blob:")) return null;
  // By its name alone where the files are stored; fetched as asked.
  const b = await (await stored).get(HERE ? src : src.split("?")[0]);
  if (!b) throw new Error(`${src}: not stored`);
  return new Blob([b], { type: pictureType(b) });
}
async function image(src) {
  const blob = await pictureBlob(src);
  if (blob && typeof createImageBitmap === "function") return createImageBitmap(blob);
  const url = blob && !src.startsWith("blob:") ? URL.createObjectURL(blob) : src;
  const img = new Image();
  img.src = url;
  return img
    .decode()
    .then(() => img)
    .finally(() => url !== src && URL.revokeObjectURL(url));
}

// The runtime shell's keys and buttons, from the standard's table that
// every target reads (gp_present::shell::keys, docs/shell.md), as
// shell-keys.js has it: the ones this preview has.
const mine = (a) => BINDINGS.filter((b) => b.action === a);
const webKeys = (a) => mine(a).filter((b) => !b.shift).flatMap((b) => b.keys);
const webButtons = (a) => mine(a).flatMap((b) => b.standard);
// The game's keys and buttons are controls.js's (LAYOUTS): the NES's, an
// arcade cabinet's when the model reads one (the model's input device
// `arcade`, gp_model::Device) or the four lanes' (`lanes-4`). A layout's `taken` are the keys the game has
// that the shell's table gives an action without Shift (the game's press
// wins): on a cabinet 5, the coin, and 1, the start, so the mute keys and
// slot loads on them give way to the game.
let LAYOUT = LAYOUTS.nes;
// The game's buttons, from the keys and the gamepads: read by controls.js
// and gp_controls.wasm (docs/controls.md), as on the screen page. This
// page hands them its key events and takes each game frame's buttons at
// the frame's own time. Opened as the game loads; nothing is held before.
let controls = null;
// The key hint under the game, from the layout in use, so it can't name a
// key the game takes: a key as a person reads it ("1", "Shift+1"), the
// keys the shell's table gives a run of actions as one ("1-4", "2-4"),
// and the game's own keys that the shell gives way to ("5 coin, 1 start").
const keyName = (k) => k.replace(/^Digit/, "").replace(/^Key/, "");
const usableKeys = (action) =>
  mine(action).flatMap((b) => b.keys.filter((k) => b.shift || !LAYOUT.taken.has(k)).map((k) => `${b.shift ? "Shift+" : ""}${keyName(k)}`));
function keySpan(actions) {
  const ks = actions.flatMap(usableKeys);
  if (!ks.length) return null;
  const pre = ks[0].startsWith("Shift+") ? "Shift+" : "";
  const n = ks.map((k) => Number(k.slice(pre.length)));
  const run = ks.every((k) => k.startsWith(pre)) && n.every((v, i) => Number.isInteger(v) && (i === 0 || v === n[i - 1] + 1));
  if (run && n.length > 1) return `${pre}${n[0]}-${n.at(-1)}`;
  return ks.join(", ");
}
const takenKeys = () =>
  [...LAYOUT.taken].map((k) => {
    const bit = LAYOUT.keys.findIndex((ks) => ks.includes(k));
    return `${keyName(k)} ${LAYOUT.names?.[bit] ?? "the game's"}`;
  });
// Each shell key's action by its code, with Shift held or not.
const SHELL_KEY = new Map(
  BINDINGS.filter((b) => b.when === "play").flatMap((b) => b.keys.map((k) => [`${b.shift ? "Shift+" : ""}${k}`, b.action])),
);
const shellAction = (code, shift) => (!shift && LAYOUT.taken.has(code) ? undefined : SHELL_KEY.get(`${shift ? "Shift+" : ""}${code}`));
const down = new Set();
let resetPressed = false;
// Keys pressed since the shell last looked, for the slot and scale keys.
const pressed = [];
// The times of the newest taps on the page's own row of buttons, for the
// settings screen's calibration, which counts them as it does keys.
const tapped = [];
// Full screen, set by the shell once the game plays from the keyboard:
// `toggle` enters or leaves it, `escaped` says whether an Esc is the one
// that left it. Null in control mode and before the game is up.
let fullScreen = null;
addEventListener("keydown", (e) => {
  down.add(e.code);
  controls?.keyDown(e.code, e.timeStamp);
  if (shellAction(e.code, false) === "reset") resetPressed = true;
  // The full screen key is acted on here and not in the game's loop: a
  // browser grants full screen only while the key press is being handled.
  if (!e.repeat && fullScreen && shellAction(e.code, false) === "fullscreen") fullScreen.toggle();
  // Esc leaves full screen by the browser's own rule. Where the browser
  // also hands the page that Esc, it isn't the settings key too.
  const left = e.code === "Escape" && fullScreen?.escaped();
  if (!e.repeat && !left) pressed.push({ code: e.code, shift: e.shiftKey, t: e.timeStamp });
  e.preventDefault();
});
addEventListener("keyup", (e) => {
  down.delete(e.code);
  controls?.keyUp(e.code, e.timeStamp);
});
// The page that holds this frame presses a game key for a click or a tap
// on a button of its own ({gp: "press", code, down}, of its own origin
// only): a key of the layout in use and no other, handed to the controls
// as a key press is, at the time it arrives.
addEventListener("message", (e) => {
  const m = e.data;
  if (e.origin !== location.origin || !m || m.gp !== "press" || typeof m.code !== "string") return;
  if (![...LAYOUT.keys, ...LAYOUT.keys2].some((ks) => ks.includes(m.code))) return;
  if (m.down) controls?.keyDown(m.code);
  else controls?.keyUp(m.code);
});
// The pointer of a game that reads one, handed to the controls as it moves
// over the picture: a mouse, a pen, or a finger on the picture (the pad
// the page draws stays for the keys). One at a time: the first down is the
// pointer until it is up. A finger lifted is no pointer; a mouse is one
// while it is over the picture.
function readPointer(el) {
  el.style.touchAction = "none";
  let held = null;
  const say = (e, state) => {
    const r = el.getBoundingClientRect();
    controls?.point(e.clientX - r.left, e.clientY - r.top, r.width, r.height, state, e.timeStamp);
  };
  el.addEventListener("pointerdown", (e) => {
    if (held !== null || e.button > 0) return;
    held = e.pointerId;
    if (e.pointerType === "touch") controls?.fingerPressed();
    try { el.setPointerCapture(held); } catch { /* the pointer is gone already */ }
    window.focus();
    e.preventDefault();
    say(e, 2);
  });
  el.addEventListener("pointermove", (e) => {
    if (held === null ? e.pointerType !== "touch" : e.pointerId === held) say(e, held === null ? 1 : 2);
  });
  const up = (e) => {
    if (e.pointerId !== held) return;
    held = null;
    say(e, e.type === "pointerup" && e.pointerType !== "touch" ? 1 : 0);
  };
  el.addEventListener("pointerup", up);
  el.addEventListener("pointercancel", up);
  el.addEventListener("lostpointercapture", up);
  el.addEventListener("pointerleave", (e) => { if (held === null) say(e, 0); });
  addEventListener("blur", () => {
    held = null;
    controls?.point(0, 0, 1, 1, 0);
  });
}
// The game's own buttons on a touch screen, for a model that lays them out
// (`[input.touch]`, preview.json's `touch`; GitHub issue 457): a row along
// the bottom edge (preview.css .touch-row), drawn by this page, so every
// page that plays the game has them. Each finger is a press of its own,
// taken on `pointerdown` with the event's own time and handed to the
// controls (controls.js touchDown), so two are held at once and a tap is
// read at the moment it was made. A finger is on the button nearest it,
// so there is no dead gap between two. The row shows on a screen whose
// first pointer is a finger, from the first touch on any other, and with
// `touch=on`; never with `touch=off`. Null for a game with none.
function touchButtons(touch, onShow) {
  const buttons = touchRow(touch, LAYOUT);
  if (!buttons.length || !controls) return null;
  const row = document.createElement("div");
  row.className = "touch-row";
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", "The game's buttons");
  row.hidden = true;
  const els = buttons.map((b) => {
    const el = document.createElement("button");
    el.type = "button";
    el.tabIndex = -1;
    el.textContent = b.label;
    el.setAttribute("aria-label", b.say);
    el.dataset.button = b.button;
    row.append(el);
    return el;
  });
  const held = new Map(); // a finger's pointer to its button
  const light = () => els.forEach((el, i) => el.classList.toggle("on", [...held.values()].includes(i)));
  row.addEventListener("pointerdown", (e) => {
    if (e.button > 0) return;
    e.preventDefault();
    const i = nearestButton(els.map((el) => el.getBoundingClientRect()), e.clientX);
    if (i < 0) return;
    try { row.setPointerCapture(e.pointerId); } catch { /* the pointer is gone already */ }
    held.set(e.pointerId, i);
    controls.touchDown(buttons[i].bit, e.pointerId, e.timeStamp);
    tapped.push(e.timeStamp);
    if (tapped.length > 16) tapped.shift();
    light();
  });
  const up = (e) => {
    if (!held.delete(e.pointerId)) return;
    controls.touchUp(e.pointerId, e.timeStamp);
    light();
  };
  for (const ev of ["pointerup", "pointercancel", "lostpointercapture"]) row.addEventListener(ev, up);
  row.addEventListener("contextmenu", (e) => e.preventDefault());
  addEventListener("blur", () => {
    held.clear();
    controls.clearTouch();
    light();
  });
  document.body.append(row);
  const show = () => {
    if (!row.hidden) return;
    row.hidden = false;
    document.documentElement.classList.add("own-buttons");
    onShow();
  };
  const asked = new URLSearchParams(location.search).get("touch");
  if (asked === "on" || (asked !== "off" && matchMedia("(pointer: coarse)").matches)) show();
  else if (asked !== "off") addEventListener("pointerdown", (e) => { if (e.pointerType === "touch") show(); }, { capture: true });
  return { row, buttons, get height() { return row.hidden ? 0 : row.offsetHeight; } };
}
// The page lost the keyboard: no key is held, since a key let go while
// another window has it never says so here.
addEventListener("blur", () => {
  down.clear();
  controls?.clearKeys();
});
// The settings screen's keys (gp_web::settings_key's numbers): up, down,
// left, right, choose, back, and the settings key itself (Esc and F1 open
// it when it is closed; Esc, being "back", closes it when it is open),
// from the keyboard and from a gamepad's standard layout.
const SETTINGS_KEY = Object.fromEntries(SCREEN.flatMap((a, n) => webKeys(a).map((k) => [k, n])));
const SETTINGS_NAMES = ["up", "down", "left", "right", "choose", "back", "open"];
const SETTINGS_PAD = SCREEN.flatMap((a, n) => webButtons(a).map((b) => [b, n]));

// The settings screen over the game: opened, keyed and drawn by the
// module, which holds its state. Presentation only: it never steps or
// reads the model; a closing with new settings hands back their name.
// The person's Sound switch: the settings screen's Sound line, kept in
// this browser for every game (`gp-sound`), on at first. All the game's
// sound goes through a gain of its own on the way out (`through`), which
// the switch opens and shuts at once.
const SOUND_KEY = "gp-sound";
function soundSwitch() {
  let on = true;
  try {
    on = window.localStorage.getItem(SOUND_KEY) !== "off";
  } catch {
    // No storage: on.
  }
  const gains = new Map();
  return {
    get on() {
      return on;
    },
    set(v) {
      on = !!v;
      try {
        window.localStorage.setItem(SOUND_KEY, on ? "on" : "off");
      } catch {
        // Not kept.
      }
      for (const g of gains.values()) g.gain.value = on ? 1 : 0;
    },
    through(audio, out) {
      if (typeof audio.createGain !== "function") return out;
      let g = gains.get(out);
      if (!g) {
        g = audio.createGain();
        g.gain.value = on ? 1 : 0;
        g.connect(out);
        gains.set(out, g);
      }
      return g;
    },
  };
}

// `sound`: the Sound switch of a game that has sound, which gets the
// screen's Sound line; null for a game with none.
function settingsScreen(p, canvas, ctx, profilesText, looks, sound = null) {
  let open = false;
  const closed = (r) => {
    if (!r?.closed) return;
    open = false;
    const on = sound ? p.settingsSoundChosen() : null;
    if (on !== null && on !== sound.on) sound.set(on);
  };
  const off = document.createElement("canvas");
  const was = new Set();
  return {
    get open() {
      return open;
    },
    show(profile) {
      p.settingsOpen(profilesText, profile);
      // The look drawn as it opens: a close on another one picks it.
      this.shown = looks?.current;
      if (looks) p.settingsThemes(looks.choices(), looks.current);
      // The scales of the look drawn, when it is large art with several.
      const sc = looks?.scales?.();
      if (sc) p.settingsScales(sc.choices, sc.drawn);
      if (sound) p.settingsSound(sound.on);
      // The scenes of the look drawn that its rules give a line here.
      const scenes = looks?.scenes?.() ?? [];
      if (scenes.length) p.settingsScenes(scenes);
      // The shell's lines and the Saves line, from the page's shell.
      this.fill?.();
      open = true;
    },
    key(code) {
      const r = p.settingsKey(code);
      closed(r);
      return r;
    },
    // Closed after a load from the Saves line.
    closeLoaded() {
      const r = p.settingsCloseLoaded();
      closed(r);
      return r;
    },
    // The screen's keys pressed on any gamepad since the last look.
    padKeys() {
      const out = [];
      for (const g of navigator.getGamepads?.() ?? []) {
        if (!g || !g.connected) continue;
        for (const [b, code] of SETTINGS_PAD) {
          const id = `${g.index}:${b}`;
          const on = !!g.buttons[b]?.pressed;
          if (on && !was.has(id)) out.push(code);
          if (on) was.add(id);
          else was.delete(id);
        }
      }
      return out;
    },
    // Over what the game drew, at the canvas's size: the game's own
    // resolution, wider with widescreen.
    looks,
    draw() {
      if (!open) return;
      // In game pixels: a large-art look's canvas has several to each.
      const k = canvas.gpScale ?? 1;
      const [w, h] = [canvas.width / k, canvas.height / k];
      off.width = w;
      off.height = h;
      off.getContext("2d").putImageData(p.settingsPicture(w, h), 0, 0);
      ctx.save();
      ctx.setTransform(k, 0, 0, k, 0, 0);
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(off, 0, 0);
      ctx.restore();
    },
  };
}
const settingsStore = (model, kind = "settings") => {
  const key = `gp-${kind}:${model}`;
  return {
    get() {
      try {
        return window.localStorage.getItem(key);
      } catch {
        return null;
      }
    },
    set(v) {
      try {
        window.localStorage.setItem(key, v);
      } catch {
        // Storage blocked: the setting lasts this visit.
      }
    },
  };
};

// The buttons as they are now, read by no frame, and a gamepad's alone.
const buttons = () => controls?.now() ?? 0;
const padBits = () => controls?.padBits() ?? 0;

// The bundle in a profile: the model as written for `retro`; otherwise
// the module applies the switches to it from profiles.toml, or, from an
// older module, a preset's own bundle in profiles/.
const fetchBytes = (url, what) =>
  load(url, { cache: "no-store" }).then((r) => {
    if (!r.ok) throw new Error(`the rebuilt game has no ${what}`);
    return r.arrayBuffer().then((b) => new Uint8Array(b));
  });
let startLevel = null;
const fetchBundle = async (profile, p) => {
  const base = withLevel(await fetchBytes("bundle.json", "bundle"), startLevel);
  if (!profile || profile === "retro") return base;
  const text = await load("profiles.toml", { cache: "no-store" }).then((r) => (r.ok ? r.text() : null));
  const made = text === null ? null : p.profileBundle(base, text, profile);
  return made ?? fetchBytes(`profiles/${encodeURIComponent(profile)}.json`, `${profile} profile`);
};

// A look's manifest (gp_present::looks).
function parseLook(id, text) {
  const look = { id, title: id, original: false, own_sound: false, files: [] };
  for (const line of text.split("\n").slice(1)) {
    const [k, ...v] = line.trim().split(" ");
    if (k === "title") look.title = v.join(" ");
    else if (k === "original") look.original = true;
    else if (k === "own_sound") look.own_sound = true;
    else if (k === "art") look.art = v.join(" ");
    else if (k === "file") look.files.push(v.join(" "));
  }
  return look;
}

// The looks a build offers: the one drawn into assets/ (preview.json's
// `look`), and each one themes/index.json lists, with its look.txt read.
// `original` is listed only where the assets were lifted.
async function findLooks(cfg) {
  const own = cfg.look ?? ["original", "Original"];
  const found = [];
  if (cfg.looks) {
    const index = await load("themes/index.json").then((r) => (r.ok ? r.json() : { themes: [] })).catch(() => ({ themes: [] }));
    for (const { id, stamp } of index.themes ?? []) {
      // gp serve gives each theme its newest file's time: a file written
      // again under the same name is then a new address, never a copy the
      // browser kept (theme-files-never-stale).
      const v = stamp === undefined ? "" : `?v=${encodeURIComponent(stamp)}`;
      const text = await load(`themes/${id}/look.txt${v}`).then((r) => (r.ok ? r.text() : null)).catch(() => null);
      if (!text || !text.startsWith("gp-look 1")) continue;
      const look = parseLook(id, text);
      look.src = (f) => `themes/${id}/${f}${v}`;
      found.push(look);
    }
  }
  return {
    own,
    found,
    current: own[0],
    // [id, title] of each look.
    choices() {
      const out = [own];
      for (const l of found) {
        if ((l.original || l.id === "original") && !cfg.lifted) continue;
        if (!out.some(([id]) => id === l.id)) out.push([l.id, l.title]);
      }
      return out;
    },
  };
}

// The game's own module when it ships one (a game with hooks has to); the
// page's own interpreter, which has no game's hooks, for a game without.
let moduleSource = "page";
async function moduleBytes() {
  let bytes = await (await stored).get("module.wasm");
  if (!bytes && /^idb:/.test(new URLSearchParams(location.search).get("files") ?? "")) {
    // A lifted ROM's files are the lift's; the module is the installed game's.
    const { playFiles } = await import("./install.js");
    bytes = (await playFiles())?.get("module.wasm");
  }
  if (bytes) {
    moduleSource = "game";
    return bytes;
  }
  return fetch("gp_web.wasm").then((r) => r.arrayBuffer());
}

function showError(message) {
  const p = document.createElement("p");
  p.id = "error";
  p.setAttribute("role", "alert");
  p.textContent = message;
  p.style.cssText = "color: #fdd; background: #511; font: 16px/1.4 system-ui, sans-serif; max-width: 720px; margin: 16px auto; padding: 12px 16px; white-space: pre-wrap;";
  document.body.prepend(p);
}

const openHost = (bytes) =>
  ModuleHost.open(bytes, (message) => {
    t.error ??= message;
    t.stopped = message;
    showError(message);
  });

// A sentence for the player that is no error, above the game.
function showNote(message) {
  const p = document.createElement("p");
  p.id = "note";
  p.setAttribute("role", "status");
  p.textContent = message;
  p.style.cssText = "color: #ffd; background: #432; font: 16px/1.4 system-ui, sans-serif; max-width: 720px; margin: 16px auto; padding: 12px 16px;";
  document.body.prepend(p);
}

async function main() {
  const q = new URLSearchParams(location.search);
  const [gameModule, cfg, presentText, profilesText] = await Promise.all([
    moduleBytes(),
    load("preview.json").then((r) => r.json()),
    load("assets/present.txt").then((r) => r.text()),
    load("profiles.toml", { cache: "no-store" }).then((r) => (r.ok ? r.text() : 'format = "0.2.0"\n')).catch(() => 'format = "0.2.0"\n'),
  ]);
  // The setting kept for keyboard play; scripted runs, tests and control
  // mode play what the URL says, retro without it.
  const store = settingsStore(cfg.model ?? cfg.title);
  const kept = q.has("profile") || q.has("test") || q.has("run") || q.has("control") ? null : store.get();
  let profile = q.get("profile") ?? kept ?? "retro";
  mark("instantiated");
  const wanted = q.get("level");
  if (wanted !== null && !q.has("test")) {
    // A level the model hasn't is refused with the ones it has, not played as the first.
    if (cfg.levels && !cfg.levels.includes(wanted)) throw new Error(`no level \`${wanted}\`; this model has ${cfg.levels.join(", ")}`);
    startLevel = wanted;
  }
  // An arcade cabinet's controls, or the four lanes', when the model
  // reads them.
  LAYOUT = LAYOUTS[layoutOf(cfg.device)];
  // A page that steps this model itself (control mode) reads the controls
  // and hands each frame its buttons; here the game's loop takes them.
  if (!q.has("control")) {
    controls = await openControls("gp_controls.wasm", LAYOUT.id);
    controls.declare(cfg.input);
    controls.start();
  }
  const host = await openHost(gameModule);
  mark("opened");
  host.frameLimit = (10000 * cfg.frame_rate[1]) / cfg.frame_rate[0];
  // Which module runs, and each frame's times, for the checks.
  t.module = moduleSource;
  t.timing = host.timing;
  const p = new Preview(host);
  // `place`: the page around this frame played a build before this one and
  // hands over where it was (mechanic/journeys/tabs.js), as `placeNow`
  // below gave it. The bytes are of that page's realm: copied into this one.
  const given = q.has("place") && parent !== window ? parent.__gpPlace ?? null : null;
  const place = given?.record ? { start: given.start ?? null, record: new Uint8Array(given.record) } : null;
  const began = await startPlace(p, place, startLevel, profile, (level) => {
    startLevel = level;
    return fetchBundle(profile, p);
  });
  startLevel = began.level;
  // For the page around: whether the place was kept, and why not.
  t.place = began;
  let bundle;
  try {
    bundle = await fetchBundle(profile, p);
  } catch (e) {
    // A kept setting this model no longer has: retro.
    if (kept === null) throw e;
    profile = "retro";
    bundle = await fetchBundle(profile, p);
  }
  // A link whose value is out of its range plays at the nearest number
  // the range takes, and the page says so (docs/settings.md).
  if (q.has("profile")) {
    const held = p.profileHeld(profilesText, profile);
    if (held !== null && held !== profile) {
      showNote(`This link asked for ${profile}, which is out of range. It plays as ${held}.`);
      profile = held;
    }
  }
  mark("bundle");

  if (q.has("test")) {
    const names = await (await fetch("runs/index.json")).json();
    const results = [];
    for (const name of names) {
      const [frames, want] = await Promise.all(
        [`runs/${name}.frames`, `runs/${name}.hashes`].map((u) => fetch(u).then((r) => r.text())),
      );
      p.load(bundle);
      const t0 = performance.now();
      const got = p.runFrames(frames);
      const ms = performance.now() - t0;
      const a = got.trim().split("\n");
      const b = want.trim().split("\n");
      const first = a.findIndex((h, i) => h !== b[i]);
      results.push({ name, frames: b.length - 1, agrees: first < 0 && a.length === b.length, first, ms });
    }
    t.results = results;
    t.specDigest = p.specDigest();
    mark("tested");
  }

  // The hooks the module runs the model with, for the checks.
  t.hooks = p.load(bundle);
  // The game's regions, given once: the module keeps them.
  t.regions = cfg.regions?.length ? p.setRegions(cfg.regions) : null;
  // The frame, the level and the bodies being played, for the checks.
  t.state = () => p.state();
  // Where the game is, for a new build to start in (`place` above): the
  // level this one was started at and the game as a save.
  t.placeNow = () => ({ start: startLevel, level: p.state().level, record: p.saveRecord(profile)?.slice() ?? null });
  // What the frame draws (the module's scene, gp_web::Preview::scene), for
  // the page check's layer order: the bodies against the HUD.
  t.scene = () => p.scene();
  p.loadPresent(presentText);
  // An arcade model's board art: its lifted files (preview.json's
  // `board`, under board/) and the page's gp_board.wasm, which draws each
  // frame's stage and sprites as the board draws them.
  if (cfg.board?.length) {
    for (const f of cfg.board) {
      const r = await load(`board/${f}`);
      if (!r.ok) throw new Error(`board/${f}: this build hasn't got it`);
      boardFiles.set(f, new Uint8Array(await r.arrayBuffer()));
    }
    boardPresent = presentText;
    boardUnits = !!cfg.board_unit;
    boardDraw = await BoardDraw.open(await fetch("gp_board.wasm").then((r) => r.arrayBuffer()));
    mark("board");
  }
  t.board = loadBoard(bundle);
  // The model's sound (docs/sound.md): played by the same synthesizer as
  // the Bevy build, through WebAudio once a key is pressed.
  // preview.json says whether there is one; a page built before it asks.
  const soundText = cfg.sound === false ? null : await load("assets/sound.json").then((r) => (r.ok ? r.text() : null)).catch(() => null);
  // An arcade game whose module makes sound requests sounds through the
  // board's own sound CPU (BoardSound), from the romset the page around
  // the frame keeps (page.js `__gpRom`). Without either it plays silent,
  // as before, and says why in the log.
  if (cfg.device === "arcade" && p.has("gp_sound_requests")) {
    try {
      const zip = parent !== window && typeof parent.__gpRom === "function" ? await parent.__gpRom() : null;
      if (zip) boardZip = new Uint8Array(zip);
      // The sets the board knows are the game's chip rows, its package's
      // play/lift/sources.toml: beside the frame with files=here, else in
      // the installed package (a ROM game's own store holds what was lifted).
      const sets = zip ? await boardSets() : null;
      if (zip) boardSound = await BoardSound.open(await fetch("gp_arcade_play.wasm").then((r) => {
        if (!r.ok) throw new Error(`gp_arcade_play.wasm: ${r.status}`);
        return r.arrayBuffer();
      }), boardZip, sets);
      else console.info("gp: the arcade game plays silent: the page around it keeps no romset");
    } catch (e) {
      boardSound = null;
      console.warn(`gp: the arcade game plays silent: ${e.message ?? e}`);
    }
    mark("board-sound");
  }
  t.boardSound = !!boardSound;
  // The game has sound to play: the model's own or the board's.
  const hasSound = !!soundText || !!boardSound;
  let audio = null;
  let audioAt = 0;
  let audioAsked = 0;
  // A browser runs a context once the person has acted on the page: Chrome
  // once this frame or the page around it has had a click or a key (the
  // ROM's Load button is one), Safari only when it is made or resumed
  // during one. The context was made on a key or a click in this frame
  // only, so a game played with a gamepad, whose buttons are no gesture to
  // a browser, had no sound until a key or a click (check-page.mjs,
  // 2026-11-05: 0 frames of sound from Start with a gamepad under Chrome's
  // rule). It is now made as the game loads when the page
  // has had a gesture, resumed on every gesture in this frame, and the
  // embedding page resumes it on its own.
  //
  // In Safari a context made in this frame as it loads stays held even
  // after the click that loaded it (the user, 2026-11-05: a gamepad player
  // heard nothing until a key). So a page that offers one (the public
  // page, page.js `__gpAudio`) keeps the context: it makes or resumes it
  // in its own clicks, such as the click on "Load your own ROM", and the
  // context outlives this frame. `shared(make)` is that context, made when
  // `make` is set; null when the page offers none.
  const shared = (make) => {
    try {
      return parent !== window && typeof parent.__gpAudio === "function" ? parent.__gpAudio(make) : undefined;
    } catch {
      return undefined;
    }
  };
  const sound = () => {
    if (!audio && hasSound) audio = shared(false) ?? null;
    return audio;
  };
  const unlock = () => {
    if (!hasSound) return;
    audioAsked = performance.now();
    try {
      const s = shared(true);
      if (s !== undefined) {
        audio = s;
        return;
      }
      if (!audio) audio = new AudioContext({ sampleRate: 44100 });
      if (audio.state !== "running") audio.resume().catch(() => {});
    } catch {
      // A browser with no audio output: the game plays on in silence.
    }
  };
  t.unlockAudio = unlock;
  t.audioState = () => sound()?.state ?? "none";
  // Where the sound goes: the speakers, or the way to them the page around
  // offers for the context it keeps (the screen page's, which it records
  // a video's sound from: GitHub issue 257). Asked for each piece, since a
  // frame loaded again keeps the page around's context.
  const heard = soundSwitch();
  t.soundHeard = () => heard.on;
  const speakers = (audio) => {
    let out = audio.destination;
    try {
      const o = parent !== window && typeof parent.__gpAudioOut === "function" ? parent.__gpAudioOut(audio) : null;
      if (o) out = o;
    } catch {
      // Not the server's page around: the speakers.
    }
    // The person's Sound switch is on the way there.
    return heard.through(audio, out);
  };
  if (soundText) p.loadSound(soundText);
  if (hasSound) {
    for (const e of ["keydown", "keyup", "pointerdown", "pointerup", "mousedown", "click", "touchend"]) addEventListener(e, unlock, true);
    const acted = (w) => {
      try {
        return !!w.navigator.userActivation?.hasBeenActive;
      } catch {
        return false;
      }
    };
    if (!sound() && (acted(window) || (parent !== window && acted(parent)))) unlock();
  }
  // The board's sound runs every frame the game steps, heard or not, so
  // the sound CPU is where the game is when the sound starts. Its samples
  // are queued as the model's are, two channels at 48 kHz.
  let boardFrames = 0;
  let boardHeard = 0;
  // The stream's place between two frames of the board's sound
  // (boardToRate); null when the next heard frame starts it again.
  let boardCarry = null;
  t.boardSoundFrames = () => ({ frames: boardFrames, heard: boardHeard });
  // For the checks: a hash of the game's sound board's state (null with
  // none), and the tune the scene playing plays on it: the board frames
  // run for it and the latch writes it began with.
  t.boardSoundHash = () => boardSound?.hash() ?? null;
  t.sceneTune = () => (sceneTune ? { frames: sceneTune.frames, writes: sceneTuneWrites } : null);
  t.lastTune = null;
  // `heard` unset steps the board without queueing its sound (slow motion).
  // `from` is the model whose requests the board takes (the one played).
  const playBoard = (heard = true, from = p) => {
    let f;
    try {
      f = boardSound.frame(from.soundRequests());
    } catch (e) {
      console.warn(`gp: the board's sound stopped: ${e.message ?? e}`);
      boardSound = null;
      return;
    }
    boardFrames += 1;
    if (!heard) {
      boardCarry = null;
      return;
    }
    if (queueBoard(f)) boardHeard += 1;
  };
  // Queues a frame of the board's samples to be heard after the ones
  // queued before: the buffer source, or null when nothing is queued (no
  // context running, or the queue already a quarter of a second ahead).
  const queueBoard = (f) => {
    const audio = sound();
    if (!audio || !f.length || audio.state !== "running") {
      boardCarry = null;
      return null;
    }
    const now = audio.currentTime;
    const rate = audio.sampleRate;
    // A start after a pause (the first frame, or one the queue ran dry
    // before): on one of the context's own samples, and the stream begins
    // again from this frame's first sample.
    if (audioAt < now + 0.05) {
      audioAt = Math.ceil((now + 0.05) * rate) / rate;
      boardCarry = null;
    }
    if (audioAt > now + 0.25) {
      boardCarry = null;
      return null;
    }
    // The buffer is at the context's rate, made here as one stream
    // (boardToRate), so the browser resamples nothing and no join shows.
    boardCarry ??= { at: 0, l: f[0], r: f[1] };
    const [left, right] = boardToRate(f, BoardSound.RATE / rate, boardCarry);
    const n = left.length;
    if (!n) return null;
    const b = audio.createBuffer(2, n, rate);
    b.copyToChannel(left, 0);
    b.copyToChannel(right, 1);
    const src = audio.createBufferSource();
    src.buffer = b;
    src.connect(speakers(audio));
    src.start(audioAt);
    audioAt += n / rate;
    return src;
  };
  // How far ahead of the context's clock a frame is queued at most. A
  // sound is heard that long after the game's frame it was made on, so a
  // song that follows its counter (a sound role with `follows`) lags the
  // picture it is danced to by as much. At 0.25 s the lead of a song of
  // three minutes crept from 0.07 s in its first ten seconds to 0.23 s in
  // its last, the context's clock running 0.09% slow of the game's, and
  // stayed there (check-page.mjs, 2026-12-30, GitHub issue 449). A game
  // with such a role queues at most 0.12 s ahead: the 0.05 s a frame
  // starts at and the four frames a late browser frame catches up.
  const follows = !!soundText && /^role .* follows$/m.test(JSON.parse(soundText).cues ?? "");
  const ahead = follows ? 0.12 : 0.25;
  const play = () => {
    const f = p.audio();
    const audio = sound();
    if (!audio || !f) return;
    // A context the browser hasn't started yet (until its output starts,
    // or until a gesture it takes) has a clock that stands still. A frame
    // queued then waits, and every later frame behind it, so the sound
    // trailed the game by as long as the context waited: held 4 s, every
    // sound came 4.02 s late for the rest of the game (check-page.mjs,
    // 2026-11-04). Its frames are dropped instead, and the sound starts
    // with the game's next frame once it runs.
    if (audio.state !== "running") return;
    const now = audio.currentTime;
    audioAt = Math.max(audioAt, now + 0.05);
    // At most `ahead` s ahead: a frame further on is dropped, so the lead
    // can't grow after a slow stretch either.
    if (audioAt > now + ahead) return;
    const b = audio.createBuffer(1, f.length, 44100);
    b.copyToChannel(f, 0);
    const src = audio.createBufferSource();
    src.buffer = b;
    src.connect(speakers(audio));
    src.start(audioAt);
    audioAt += f.length / 44100;
  };
  // The sound of a model the page around it steps (control mode): each
  // step of the watched model sounds through `frame`, heard or not, so the
  // board's sound CPU is where the game is; `restart` powers the board on
  // again when the model starts again; `wake` makes or resumes the context
  // once the page around the frame has had a key or a click, since those
  // never reach this frame. `boots` says the sound is a board's, which
  // must hear the game's power-on before it sounds: `frame`'s `from` is
  // then the model whose requests it takes. Null for a game with no sound.
  const steppedSound = hasSound
    ? {
        get boots() {
          return !!boardSound;
        },
        frame(heard, from = p) {
          if (boardSound) playBoard(heard, from);
          else if (heard) play();
        },
        // The byte the board's latch n holds, or null (no board, or one
        // that can't say).
        latch(n) {
          return boardSound ? boardSound.latch(n) : null;
        },
        // One frame of the board with these [latch, byte] writes, nothing
        // heard (board-boot.js's alignTurn after a boot).
        send(writes) {
          if (!boardSound || !writes.length) return;
          try {
            boardSound.frame(Uint8Array.from(writes.flat()));
          } catch (e) {
            console.warn(`gp: the board's sound stopped: ${e.message ?? e}`);
            boardSound = null;
          }
        },
        restart() {
          // A model's own sound is forgotten when its bundle is loaded
          // again: given again, as a restart in free play does.
          // And the look's sound per role with it, which the bundle's load
          // forgets too (GitHub issue 486: a theme's song was silent on
          // the screen page, whose every start loads the bundle again).
          if (boardSound) boardSound.load(boardZip);
          else if (soundText) {
            p.loadSound(soundText);
            giveRoles();
          }
          audioAt = 0;
        },
        wake() {
          if (sound()?.state === "running" || performance.now() - audioAsked < 500) return;
          let acted = false;
          try {
            acted = !!navigator.userActivation?.hasBeenActive || (parent !== window && !!parent.navigator.userActivation?.hasBeenActive);
          } catch {
            acted = false;
          }
          if (acted) unlock();
        },
      }
    : null;
  mark("model-loaded");
  // Every picture the presentation names, by number (gp_present).
  const pics = await Promise.all(cfg.pictures.map((f) => image(`assets/${f}`)));
  mark("pictures");
  const ownPics = pics.slice();
  // Themes found beside the bundle (docs/formats/theme.md, "Themes found
  // at run time"): themes/index.json lists looks, each a folder of the
  // files of assets/ it changes and look.txt. The settings screen lists
  // them; a change draws the next frame in it, with no restart.
  const looks = await findLooks(cfg);
  mark("looks");
  const lookStore = settingsStore(cfg.model ?? cfg.title, "theme");
  let lookPresent = presentText;
  // A large-art look's rules text and its art files (gp_present::art),
  // or null: the module says what to paint, and the page only paints it.
  let lookArt = null;
  // The art files by number: each picture read, or nothing yet for a
  // room's piece, which is read when a room that draws it is first
  // painted (`artLazy` holds where from).
  let artPics = [];
  let artLazy = [];
  // The scenes the look drawn adds (docs/formats/theme.md, "Scenes"):
  // { name, title, body, pics } each, `body` its file's text, which the
  // module is given again whenever it loads the rules again, and `pics`
  // the numbers of the art files that are its own.
  let lookScenes = [];
  // Counts the looks drawn: what was asked for under an earlier look is
  // dropped when it comes.
  let artGen = 0;
  // By level picture: the look's built stage (`st`), its painted canvas
  // once it has been needed, and the pixels it was built from (a restart
  // builds it again in the new module).
  let artStages = new Map();
  // The scale and the filter (resample.js). A build made before the file
  // has none: the theme is drawn at its own scale, as before.
  const scaler = await import("./resample.js").catch(() => null);
  // A theme's scenes (scene-play.js). A build made before the file plays
  // none, and the settings screen has no line for one.
  const scenePlayer = await import("./scene-play.js").catch(() => null);
  // Where scenes play (scene-play.js's PAGE_MODES): in keyboard and
  // gamepad play, and in control mode while the page around says the
  // person plays the model alone (the screen page's MODEL ONLY). None
  // plays, starts by itself or has a line on the settings screen in test
  // and `run=`. A build of scene-play.js before the table: keyboard and
  // gamepad play alone, as it was.
  const pageMode = scenePlayer?.pageMode ? scenePlayer.pageMode(q) : q.has("test") ? "test" : q.has("run") ? "run" : q.has("control") ? "control" : "play";
  const scenesPlay = !!scenePlayer && (scenePlayer.scenesPlayIn ? scenePlayer.scenesPlayIn(pageMode) : pageMode === "play");
  // Whether the module is given the look's start rules now: in control
  // mode only once the page around asks (controlScenes).
  let scenesLive = scenePlayer?.scenesStart ? scenePlayer.scenesStart(pageMode) : pageMode === "play";
  // The level picture's pixels, read once.
  const pixelsOf = (img) => {
    const c = new OffscreenCanvas(img.width, img.height).getContext("2d", { willReadFrequently: true });
    c.drawImage(img, 0, 0);
    return c.getImageData(0, 0, img.width, img.height).data;
  };
  // Drawn again once a picture asked for has come: the game's loop draws
  // every frame anyway, and a page held at a frame (control mode) would
  // else show the frame without it.
  let drawnLast = null;
  let againAsked = false;
  const again = () => {
    if (againAsked || !q.has("control")) return;
    againAsked = true;
    requestAnimationFrame(() => {
      againAsked = false;
      if (!drawnLast) return;
      draw(drawnLast);
      if (drawnLast === p) st?.draw();
    });
  };
  // A room's piece a frame draws by itself (over the room, under a body):
  // read once, behind the game.
  const artWait = new Set();
  // The look's sequences whose pictures are read apart (theme-files.js
  // clipPlan; GitHub issue 448), by "ENTITY NAME": its pictures' numbers,
  // what they hold decoded, the frames it was last drawn on and last said
  // to be coming, and whether it is `out`, `reading`, `held` or `short`
  // (read with some missing). `clipOf` is each picture's sequence.
  let clips = new Map();
  let clipOf = [];
  let clipAt = [];
  let clipTick = 0;
  let clipBytes = 0;
  let clipShown = 0;
  let clipLine = Promise.resolve();
  // For the checks: how many sequences were read and let go, how many
  // were first asked for by a frame that drew one (`late`: it was shown
  // without its picture until the read came), how many draws showed the
  // picture before the one asked for (`stale`: it was not decoded yet),
  // and the most held: `most` in the files' bytes, `mostShown` decoded.
  const clipLog = { read: 0, dropped: 0, late: 0, stale: 0, most: 0, mostShown: 0 };
  t.clips = () => ({
    of: clips.size,
    held: [...clips.values()].filter((c) => c.state === "held" || c.state === "short").map((c) => c.key),
    bytes: clipBytes,
    shown: clipShown,
    ...clipLog,
  });
  const sleepMs = (ms) => new Promise((r) => setTimeout(r, ms));
  // A sequence's picture `k`, decoded, let go.
  const shutPicture = (c, k) => {
    const i = c.pics[k];
    const img = artPics[i];
    c.open.delete(k);
    if (!img) return;
    for (const copy of shrunk.get(img)?.values() ?? []) if (copy !== img) copy.close?.();
    clipShown -= img.width * img.height * 4;
    img.close?.();
    artPics[i] = undefined;
  };
  // A held sequence is its pictures' files as they are kept; decoded are
  // only the picture a frame draws and the few after it
  // (theme-files.js, `clipWindow`), each let go once it is behind. Held
  // decoded, two turns of nine actors were 570 MB, and a browser gave the
  // memory of thousands of small pictures let go back slowly (GitHub
  // issue 448). `k` is the picture a frame asks for; what comes back is
  // done when those are decoded.
  const clipWindow = (c, k) => {
    c.at = k;
    const gen = artGen;
    const want = themeFiles.clipWindow(c.pics.length, k, c.shown);
    for (const o of [...c.open]) if (!want.includes(o)) shutPicture(c, o);
    return Promise.all(
      want.map((o) => {
        const i = c.pics[o];
        if (c.open.has(o) || !c.data[o]) return null;
        c.open.add(o);
        const img = typeof createImageBitmap === "function" ? createImageBitmap(c.data[o]) : image(artLazy[i]);
        return img.then(
          (img) => {
            if (gen !== artGen || !c.open.has(o) || artPics[i]) return img.close?.();
            artPics[i] = img;
            clipShown += img.width * img.height * 4;
            clipLog.mostShown = Math.max(clipLog.mostShown, clipShown);
            if (o === c.at) again();
          },
          (e) => {
            c.open.delete(o);
            console.warn(`sequence ${c.key}: picture ${o + 1} not decoded: ${e.message}`);
          },
        );
      }),
    );
  };
  // A sequence's picture for a frame that draws it: the picture where it
  // is decoded, else the one it showed last, so a decode that is behind
  // holds a picture and never blinks; none while the sequence is read.
  const clipPicture = (c, n) => {
    c.used = clipTick;
    if (c.state === "out" || c.state === "reading") {
      needArt(n);
      return null;
    }
    const k = clipAt[n];
    if (k !== c.at) clipWindow(c, k);
    if (artPics[n]) {
      c.shown = k;
      return artPics[n];
    }
    clipLog.stale += 1;
    return artPics[c.pics[c.shown]] ?? null;
  };
  const dropClip = (c) => {
    for (const o of [...c.open]) shutPicture(c, o);
    clipBytes -= c.bytes;
    c.bytes = 0;
    c.data = [];
    c.at = -1;
    c.shown = -1;
    c.state = "out";
    clipLog.dropped += 1;
  };
  // Reads a sequence's files, unless they are held or being read. One a
  // frame draws now is read at once; one that is coming waits its turn
  // behind the others that are, so a turn's clips don't all ask at once.
  const readClip = (c, now) => {
    if (c.state !== "out") return c.reading ?? Promise.resolve();
    c.state = "reading";
    const gen = artGen;
    const pieces = () => readPieces(c.pics, async (i) => (await pictureBlob(artLazy[i])) ?? (await fetch(artLazy[i])).blob(), sleepMs);
    // From its pack where the look has one: one request for them all. A
    // pack that can't be read, or lacks a picture, is said once and the
    // pictures are read one by one.
    const packed = async () => {
      try {
        const r = await load(c.pack);
        if (r.ok === false) throw new Error(`status ${r.status}`);
        // The pack stays one file, as the browser keeps it; a picture is
        // a part of it, read when it is decoded. Only its list is read here.
        const pack = await r.blob();
        let index = null;
        for (let n = themeFiles.PACK_LIST_BYTES; !index; n *= 2) {
          index = themeFiles.packIndex(new Uint8Array(await pack.slice(0, n).arrayBuffer()));
          if (!index && n >= pack.size) throw new Error("not a pack");
        }
        if (index.end > pack.size) throw new Error("a pack cut short");
        const got = new Map();
        for (const [k, i] of c.pics.entries()) {
          const at = index.places.get(c.files[k]);
          if (!at) throw new Error(`${c.files[k]} is not in it`);
          got.set(i, pack.slice(at[0], at[1], /\.webp$/i.test(c.files[k]) ? "image/webp" : "image/png"));
        }
        return { got, missing: new Map() };
      } catch (e) {
        // A theme installed by itself comes without its packs (its
        // pictures are all here): that is not worth a word.
        if (e.message !== "status 404") console.warn(`sequence ${c.key}: its pack not read (${e.message}); its pictures are read one by one`);
        c.pack = null;
        return pieces();
      }
    };
    const read = () => (gen !== artGen ? null : c.pack ? packed() : pieces());
    const got = now ? read() : (clipLine = clipLine.then(read, read));
    c.reading = Promise.resolve(got).then((r) => {
      c.reading = null;
      if (gen !== artGen || !r) return;
      for (const [k, i] of c.pics.entries()) {
        const b = r.got.get(i);
        if (!b) continue;
        c.data[k] = b;
        c.bytes += b.size;
        clipBytes += b.size;
      }
      clipLog.read += 1;
      c.late = false;
      c.state = r.missing.size ? "short" : "held";
      // One read short is asked for again after a while, as a room's
      // pieces are (issue 232).
      if (r.missing.size) {
        console.warn(`sequence ${c.key}: ${r.missing.size} pictures not read`);
        setTimeout(() => gen === artGen && c.state === "short" && dropClip(c), roomAgainAfter(1));
      }
      const held = [...clips.values()].filter((x) => x.state === "held" || x.state === "short");
      for (const x of themeFiles.clipsToDrop(held, clipTick, themeFiles.CLIPS_KEPT_BYTES)) dropClip(x);
      clipLog.most = Math.max(clipLog.most, clipBytes);
      again();
      // Its first pictures, ready for the frame that starts it.
      return clipWindow(c, Math.max(c.at, 0));
    });
    return c.reading;
  };
  // The sequences the game says are shown now or soon, read ahead. One
  // that is neither drawn nor coming keeps its files and no picture.
  const clipsAhead = (now = false, frames = themeFiles.CLIPS_AHEAD_FRAMES) => {
    for (const c of clips.values()) {
      if (!c.open.size || clipTick - Math.max(c.used, c.ahead) < themeFiles.CLIPS_KEEP_FRAMES) continue;
      for (const o of [...c.open]) shutPicture(c, o);
      c.at = -1;
      c.shown = -1;
    }
    const all = [];
    for (const key of p.artAhead?.(frames) ?? []) {
      const c = clips.get(key);
      if (!c) continue;
      c.ahead = clipTick;
      all.push(readClip(c, now));
    }
    return all;
  };
  const needArt = (i) => {
    const c = clipOf[i];
    if (c) {
      if (!c.late) clipLog.late += 1;
      c.late = true;
      readClip(c, true);
      return;
    }
    if (artPics[i] || !artLazy[i] || artWait.has(i)) return;
    artWait.add(i);
    const gen = artGen;
    image(artLazy[i]).then(
      (img) => {
        if (gen !== artGen) {
          img.close?.();
          return;
        }
        artPics[i] = img;
        artWait.delete(i);
        again();
      },
      (e) => {
        console.warn(`art picture ${i} not read: ${e.message}`);
        // Asked for again the next time a frame draws it, after a while
        // (issue 232: one failed read kept it out until a reload).
        setTimeout(() => artWait.delete(i), roomAgainAfter(1));
      },
    );
  };
  // Rooms are painted when first needed (GitHub issue 228): a room's
  // pieces are decoded, painted into its canvas and let go again, and the
  // canvases of the last ROOMS_KEPT rooms drawn are kept. Before, every
  // piece of the theme was decoded and every room painted as the look
  // loaded.
  const ROOMS_KEPT = 3;
  // 64 million pixels, 256 MB of canvases: every room of a theme at
  // `stage 2` (1024 by 960 each), four at `stage 8` (4096 by 3840).
  const ROOMS_PIXELS = 64e6;
  const ROOM_HOLD_MS = 500;
  let roomHeld = null;
  let roomTick = 0;
  let roomNow = null;
  let aheadDue = false;
  // For the checks: each room painted, with the time its pieces took to
  // decode and its canvas to paint, and the rooms let go.
  const roomLog = [];
  t.rooms = () => ({
    kept: [...artStages].filter(([, s]) => s.canvas).map(([pic]) => pic),
    making: [...artStages].filter(([, s]) => s.making).map(([pic]) => pic),
    short: [...artStages].filter(([, s]) => s.canvas && s.short).map(([pic]) => pic),
    of: artStages.size,
    log: roomLog.slice(),
  });
  const dropStage = (s) => {
    if (!s.canvas) return;
    s.canvas.width = 0;
    s.canvas.height = 0;
    s.canvas = null;
    s.short = 0;
  };
  // A room painted with pieces missing (`s.short`) is shown, since the
  // room without them beats an empty screen, and painted again once its
  // wait is up (`s.againAt`, theme-files.js roomAgainAfter) the next time
  // it is needed, its pieces asked for again (GitHub issue 232: an open
  // tab cut off from its pieces for a moment kept those rooms empty until
  // a reload).
  const makeStage = (pic, s) => {
    if (s.making || (s.canvas && !(s.short && performance.now() >= s.againAt))) return;
    const gen = artGen;
    const t0 = performance.now();
    s.making = (async () => {
      const want = new Set(s.st.draws.filter((d) => d[0][0] !== "backdrop").map((d) => d[0][1]));
      const lazy = [...want].filter((i) => !artPics[i] && artLazy[i]);
      const { got: own, missing } = await readPieces(lazy, (i) => image(artLazy[i]), (ms) => new Promise((r) => setTimeout(r, ms)));
      for (const [i, e] of missing) console.warn(`room piece ${i} not read: ${e?.message ?? e}`);
      const t1 = performance.now();
      if (gen === artGen) {
        const art = [];
        for (const i of want) art[i] = artPics[i] ?? own.get(i);
        // A room painted again: its last canvas goes once the new one is
        // there, so the room is never shown empty between the two.
        const before = s.canvas;
        s.canvas = paintStage(s.st, art);
        if (before && before !== s.canvas) {
          before.width = 0;
          before.height = 0;
        }
        s.short = missing.size > 0 ? (s.short ?? 0) + 1 : 0;
        if (s.short) s.againAt = performance.now() + roomAgainAfter(s.short);
        roomLog.push({ pic, pieces: own.size, missing: missing.size, decode_ms: Math.round(t1 - t0), paint_ms: Math.round(performance.now() - t1), at: Math.round(t1) });
      }
      for (const b of own.values()) b.close?.();
      s.making = null;
      if (gen !== artGen) return;
      // The last ROOMS_KEPT rooms drawn stay, and older ones too while
      // all the canvases together are under ROOMS_PIXELS.
      const kept = [...artStages.values()].filter((x) => x.canvas).sort((a, b) => b.used - a.used);
      let pixels = 0;
      kept.forEach((x, i) => {
        pixels += x.canvas.width * x.canvas.height;
        if (i >= ROOMS_KEPT && pixels > ROOMS_PIXELS) dropStage(x);
      });
      again();
    })();
  };
  // Which room followed which, as this browser saw the game go, by theme:
  // the room likely next is painted ahead of the change. Until a room has
  // been left once, the next the theme lists is taken.
  const roomsStore = settingsStore(cfg.model ?? cfg.title, "rooms");
  let roomsAfter = {};
  try {
    roomsAfter = JSON.parse(roomsStore.get() ?? "{}") ?? {};
  } catch {
    roomsAfter = {};
  }
  const roomAhead = (pic) => {
    const pics = [...artStages.keys()];
    const learned = roomsAfter[looks.current]?.[pic];
    const next = artStages.has(learned) ? learned : pics[(pics.indexOf(pic) + 1) % pics.length];
    const s = next === pic ? null : artStages.get(next);
    if (!s) return;
    s.used = Math.max(s.used ?? 0, roomTick - 0.5);
    makeStage(next, s);
  };
  // A stage's canvas for a frame, null while it is being painted, or
  // undefined for a picture the look has no stage of.
  // `first`: the frame's first stage, the room the game is in.
  const stageFor = (pic, first) => {
    const s = artStages.get(pic);
    if (!s) return undefined;
    s.used = ++roomTick;
    makeStage(pic, s);
    if (first && pic !== roomNow) {
      // A seek in control mode jumps from room to room: nothing learned.
      if (roomNow !== null && !q.has("control") && (roomsAfter[looks.current] ??= {})[roomNow] !== pic) {
        roomsAfter[looks.current][roomNow] = pic;
        roomsStore.set(JSON.stringify(roomsAfter));
      }
      roomNow = pic;
      aheadDue = true;
    }
    // The room likely next only once this one is painted: asked for
    // together, the two rooms' pieces were fetched side by side and the
    // room on screen came later for it (0.9 s where alone it took 0.2 s
    // on the screen page, 2026-12-07).
    if (first && aheadDue && s.canvas) {
      aheadDue = false;
      roomAhead(pic);
    }
    return s.canvas;
  };

  // The scale a large-art look is drawn at (GitHub issue 228): the one
  // asked for with `art-scale=N` in the address, picked on the settings
  // screen's Scale line or kept from an earlier visit, a whole number up
  // to the theme's own; with none asked for, the one the theme's rules
  // name (`#+ draw_scale N`, a frame's `draw`), else the theme's own. The
  // canvas is the board's size times
  // it. Each picture is shrunk once to the size it is drawn at, with a
  // lanczos filter in a Worker, and the copy is what is drawn after: the
  // canvas never smooths a picture 4 or 8 to 1 on every draw. Until its
  // copy has come a picture is drawn from the whole one.
  const artScaleStore = settingsStore(cfg.model ?? cfg.title, "art-scale");
  let artAsked = q.get("art-scale") ?? artScaleStore.get();
  // The theme's own scale and the one drawn, as the last frame had them.
  let artScale = null;
  const tellScale = (own, drawn) => {
    artScale = { own, drawn, choices: scaler ? scaler.scalesFor(own) : [own] };
    t.artScale = artScale;
  };
  // Sets the scale asked for ("" or 0: none, the default) and keeps it.
  const setArtScale = (k) => {
    artAsked = Number(k) >= 1 ? String(Number(k)) : "";
    artScaleStore.set(artAsked);
    again();
  };
  t.setArtScale = setArtScale;
  // By picture, the copies shrunk from it, by size ("WxH"): the copy, or
  // the picture itself while its copy is made or when it can't be.
  const shrunk = new WeakMap();
  let shrinker = null;
  let shrinkId = 0;
  const shrinking = new Map();
  t.shrinks = { made: 0, ms: 0, waiting: () => shrinking.size };
  const lanczosOff = (data, sw, sh, dw, dh) =>
    new Promise((ok, no) => {
      if (shrinker === null) {
        try {
          shrinker = new Worker(new URL("./resample.js", import.meta.url), { type: "module" });
          shrinker.onmessage = (e) => {
            const job = shrinking.get(e.data.id);
            shrinking.delete(e.data.id);
            if (e.data.error) job?.[1](new Error(e.data.error));
            else job?.[0](e.data.data);
          };
          shrinker.onerror = () => {
            // No Worker of a module here: what waits isn't shrunk, and
            // the rest is filtered on this thread.
            shrinker = false;
            for (const [, [, fail]] of shrinking) fail(new Error("the filter's Worker didn't start"));
            shrinking.clear();
          };
        } catch {
          shrinker = false;
        }
      }
      if (!shrinker) {
        try {
          ok(scaler.lanczos({ data, width: sw, height: sh }, dw, dh).data);
        } catch (e) {
          no(e);
        }
        return;
      }
      const id = ++shrinkId;
      shrinking.set(id, [ok, no]);
      shrinker.postMessage({ id, data, width: sw, height: sh, dw, dh }, [data.buffer]);
    });
  const small = (img, tw, th) => {
    if (!scaler || tw < 1 || th < 1 || tw > img.width || th > img.height || (tw === img.width && th === img.height)) return img;
    let by = shrunk.get(img);
    if (!by) shrunk.set(img, (by = new Map()));
    const key = `${tw}x${th}`;
    const got = by.get(key);
    if (got) return got;
    by.set(key, img);
    const t0 = performance.now();
    lanczosOff(pixelsOf(img), img.width, img.height, tw, th)
      .then((data) => {
        const out = new ImageData(data, tw, th);
        if (typeof createImageBitmap === "function") return createImageBitmap(out);
        const c = document.createElement("canvas");
        c.width = tw;
        c.height = th;
        c.getContext("2d").putImageData(out, 0, 0);
        return c;
      })
      .then(
        (copy) => {
          by.set(key, copy);
          t.shrinks.made += 1;
          t.shrinks.ms += performance.now() - t0;
          again();
        },
        (e) => console.warn(`a picture not shrunk to ${key}: ${e.message}`),
      );
    return img;
  };
  // Every sprite of the look shrunk ahead of its first draw, a few at a
  // time, when the scale drawn is under the theme's: a picture made at
  // the theme's scale is drawn at this share of its size.
  let warmed = "";
  const warm = (own, k) => {
    const key = `${artGen}:${own}:${k}`;
    if (warmed === key) return;
    warmed = key;
    if (k >= own) return;
    const list = artPics.filter(Boolean);
    let at = 0;
    const some = () => {
      if (warmed !== key) return;
      const until = performance.now() + 4;
      while (at < list.length && performance.now() < until) {
        const img = list[at++];
        if ((img.width * k) % own === 0 && (img.height * k) % own === 0) small(img, (img.width * k) / own, (img.height * k) / own);
      }
      if (at < list.length) setTimeout(some, 16);
    };
    some();
  };
  const tinted = new Map();
  // The look's sound per role, or the build's own role files: every file
  // read, then handed to the module at once, and only by the newest call.
  // A role's further takes (sound/takes/<role>.<n>.wav, issue #30) follow
  // its own file, each start playing the next; a role the model hasn't
  // got is passed over, so the look's other sounds still play.
  let rolesAsked = 0;
  // The roles' files as last read, kept to give the module again when it
  // forgets them (a bundle loaded again: `steppedSound.restart`).
  let rolesGot = [];
  const giveRoles = () => {
    p.clearSoundRoles();
    for (const [r, b, k] of rolesGot) {
      if (!b) continue;
      try {
        if (k === 1) p.soundRole(r, new Uint8Array(b));
        else p.soundRoleTake(r, k, new Uint8Array(b));
      } catch (e) {
        console.warn(`sound ${r}${k > 1 ? ` take ${k}` : ""} not played: ${e.message}`);
      }
    }
  };
  const applyRoles = async (look) => {
    if (!soundText) return;
    const ask = ++rolesAsked;
    const roles = look
      ? look.own_sound
        ? []
        : look.files.filter((f) => /^sound\/roles\/.+\.wav$/.test(f)).map((f) => [f.slice(12, -4), look.src(f), 1])
      : (JSON.parse(soundText).roles ?? []).map((r) => [r, `assets/sound/roles/${r}.wav`, 1]);
    if (look && !look.own_sound) {
      for (const f of look.files) {
        const m = /^sound\/takes\/([a-z0-9_]+)\.([1-9][0-9]*)\.wav$/.exec(f);
        if (m && Number(m[2]) >= 2) roles.push([m[1], look.src(f), Number(m[2])]);
      }
    }
    const got = await Promise.all(roles.map(([r, url, k]) => load(url).then((x) => (x.ok ? x.arrayBuffer() : null)).then((b) => [r, b, k])));
    if (ask !== rolesAsked) return;
    rolesGot = got;
    giveRoles();
  };
  t.soundRoleLog = () => p.soundRoleLog();
  // Looks reach the module one at a time and the newest pick wins: each apply
  // reads every file it needs first, drops out if a newer pick came in
  // meanwhile, and only then hands the look to the module and the page in
  // one go, with no wait between. Before (2026-11-14), the module took a
  // look's rules before its pictures were read, so a second pick (or a
  // restart) in that wait cleared them ("Theme not changed: no large-art
  // look loaded"), and an older pick that finished last drew its pictures
  // over the newer one's rules while the settings screen named it.
  let lookAsked = 0;
  // The look's scenes given to the module again, after it loaded the
  // look's rules again (a restart, a look put back): the same texts in
  // the same order, so their pictures keep their numbers.
  // The look's font files, [{ name, bytes }], and the scales its page may
  // pick from, [the look's own, the one its rules name]; none for a look
  // with no `#+ font` line. The module forgets them with its rules, so they
  // are given again with the scenes.
  let lookFonts = { files: [], scales: null };
  const giveFonts = ({ files } = lookFonts) => {
    const host = artHost(p);
    for (const f of files) {
      try {
        host.setFont?.(f.name, f.bytes);
      } catch (e) {
        console.warn(`font ${f.name} not read: ${e.message}`);
      }
    }
  };
  // A frame of the look, its letters made for the scale it is drawn at.
  const artFrameOf = (pl) => {
    const s = lookFonts.scales;
    if (s) pl.setCanvas(scaler ? scaler.pickScale(s[0], artAsked, s[1]) : s[0]);
    return pl.artFrame();
  };
  const giveScenes = () => {
    giveFonts();
    for (const s of lookScenes) {
      try {
        artHost(p).artScene(s.name, s.body);
      } catch (e) {
        console.warn(`scene ${s.name} not read: ${e.message}`);
      }
    }
  };
  // The scene playing, if one is: { name, frame, owed, since, mask }.
  let scenePlay = null;
  // The tune the scene playing plays on the game's sound board (its
  // `tune` line; scene-play.js tunePlayer), and the writes it began with,
  // or null. The board is kept as the scene starts and put back as it
  // ends, so the game's sound goes on from where it was.
  let sceneTune = null;
  let sceneTuneWrites = null;
  // For the checks: the board's and the game's state hashes as the last
  // tune started and as it ended, the board put back (t.lastTune).
  let tuneAt = null;
  // The game's lifted files, from the bundle, once a tune reads its rows.
  let liftedFiles = null;
  function liftedRows(name) {
    if (!liftedFiles) {
      try {
        liftedFiles = JSON.parse(typeof bundle === "string" ? bundle : text.decode(bundle))?.assets?.files ?? {};
      } catch {
        liftedFiles = {};
      }
    }
    return scenePlayer.rowsOf(liftedFiles[`${name}.toml`]);
  }
  // A scene starts its tune, if it has one and the game's board can play
  // it; otherwise it plays silent, as before, and says why in the console.
  function tuneStart(s) {
    tuneStop();
    if (!s.tune || !scenePlayer.tunePlayer) return;
    if (!boardSound?.tunes) {
      console.info(`gp: scene ${s.name} plays silent: ${boardSound ? "this gp_arcade_play.wasm can't put the board back" : "the game sounds on no arcade board here"}`);
      return;
    }
    try {
      const writes = scenePlayer.tuneWrites(s.tune, liftedRows, (n) => boardSound.latch(n));
      const board = {
        keep: () => boardSound.keep(),
        back: () => boardSound.back(),
        frame: (w) => boardSound.frame(w.length ? Uint8Array.from(w.flat()) : null),
      };
      // The board's sound starts again as one stream from the scene's
      // first frame.
      boardCarry = null;
      const kept = { board: boardSound.hash(), game: p.hash() };
      sceneTune = scenePlayer.tunePlayer(board, writes, queueBoard);
      sceneTuneWrites = writes;
      tuneAt = kept;
    } catch (e) {
      console.warn(`gp: scene ${s.name} plays silent: ${e.message ?? e}`);
    }
  }
  // The scene's tune stops: what is still to be heard of it is stopped and
  // the board put back, and the game's own sound starts again from its
  // next frame.
  function tuneStop() {
    if (!sceneTune) return;
    const frames = sceneTune.frames;
    const back = sceneTune.end();
    if (!back) console.warn("gp: the game's sound board wasn't put back after a scene");
    t.lastTune = { frames, writes: sceneTuneWrites, back, kept: tuneAt, after: { board: boardSound?.hash() ?? null, game: p.hash() } };
    sceneTune = null;
    sceneTuneWrites = null;
    audioAt = 0;
    boardCarry = null;
  }
  // Whether the game's module holds start rules of the look's scenes, so
  // the loop asks it after each step whether one fired.
  let sceneStarts = false;
  // The start rules (`#+ scene_when`) of the scenes the page read, given
  // to the game's module with their `#+ scene` lines, where they start
  // (`scenesLive`: keyboard and gamepad play, and control mode while the
  // page around asks); elsewhere the module is given none and tests none.
  // A look with none takes the last look's away. The module keeps them
  // through a restart in new settings.
  const giveSceneRules = () => {
    sceneStarts = false;
    if (!scenesPlay) return;
    const names = new Set(lookScenes.map((x) => x.name));
    const lines = (lookArt ?? "").split("\n").map((l) => l.trim().split(/\s+/)).filter((w) => w[0] === "#+" && (w[1] === "scene" || w[1] === "scene_when") && names.has(w[2]));
    const starts = scenesLive && lines.some((w) => w[1] === "scene_when");
    try {
      sceneStarts = p.sceneRules(starts ? `gp-art 1\n${lines.map((w) => w.join(" ")).join("\n")}\n` : "") && starts;
    } catch (e) {
      console.warn(`scene start rules not read: ${e.message}`);
    }
  };
  // True once the look is drawn, false when a newer pick took its place.
  const applyLook = async (id) => {
    const ask = ++lookAsked;
    if (id === looks.current) return true;
    const look = looks.found.find((l) => l.id === id && id !== looks.own[0]) ?? null;
    const next = [];
    for (let i = 0; i < pics.length; i++) {
      const f = cfg.pictures[i];
      next[i] = look?.files.includes(f) ? await image(look.src(f)) : ownPics[i];
    }
    // Through load(), as the pictures go through image(): a look of a
    // build lifted from the visitor's ROM is in IndexedDB, not on the
    // server (fetched, the page's 404 was read as the look's present text,
    // and choosing Paper on the settings screen in ROM mode failed with
    // "present text doesn't start with `gp-present 15`", 2026-11-04).
    const text = look?.files.includes("present.txt") ? await load(look.src("present.txt")).then((r) => r.text()) : presentText;
    const artText = look?.art ? await load(look.src(look.art)).then((r) => r.text()) : null;
    // The art files: each picture the rules name that the look holds
    // (some names are the build's own pictures), read before the module
    // says which of them it numbers. Names in comment lines aren't asked
    // for (theme-files.js).
    const named = artFiles(artText);
    // A room's pieces (`stage_piece NAME FILE W H`) aren't read here: a
    // room that draws one reads it when the room is first painted.
    const pieces = new Set();
    for (const l of artText?.split("\n") ?? []) {
      const w = l.trim().split(/\s+/);
      if (w[0] === "stage_piece" && named.has(w[2])) pieces.add(w[2]);
    }
    // Each asked for again when it fails, as a room's pieces are: one
    // picture answered 404 for a moment (gp serve staging the copy again)
    // left the whole theme undrawn, `FILE: not in the look` (issue 232).
    // Only where the files are fetched from beside the page, and never a
    // name of the build's own pictures (theme-files.js readArt).
    // A look of thousands of pictures reads its sequences' apart, a
    // sequence when it is shown (theme-files.js clipPlan).
    const plan = themeFiles.clipPlan?.(artText) ?? { clips: new Map() };
    const apart = new Set([...plan.clips.values()].flat());
    const { got: art } = await readArt(
      [...named].filter((f) => !pieces.has(f) && !apart.has(f)),
      { again: HERE, own: new Set(cfg.pictures) },
      (f) => image(look.src(f)),
      (ms) => new Promise((r) => setTimeout(r, ms)),
    );
    // The scenes the rules name (`#+ scene NAME FILE`): each one's file,
    // read now so the module can be given it with the rules. One that
    // isn't in the look is left out, and so is its line on the settings
    // screen.
    const sceneBodies = new Map();
    for (const l of artText?.split("\n") ?? []) {
      const w = l.trim().split(/\s+/);
      if (w[0] !== "#+" || w[1] !== "scene" || w.length < 4 || sceneBodies.has(w[2])) continue;
      const body = await load(look.src(w[3])).then((r) => (r.ok === false ? null : r.text()), () => null);
      if (body?.startsWith("gp-scene")) sceneBodies.set(w[2], body);
    }
    // The font files the rules name (`#+ font NAME FILE`), read as the
    // scenes are. One that can't be read is said in the console, and what
    // it would write is drawn as in a look with no font.
    const fontBytes = [];
    for (const l of artText?.split("\n") ?? []) {
      const w = l.trim().split(/\s+/);
      if (w[0] !== "#+" || w[1] !== "font" || w.length !== 4) continue;
      const got = await load(look.src(w[3])).then((r) => (r.ok === false ? null : r.arrayBuffer()), () => null);
      if (got) fontBytes.push({ name: w[2], bytes: new Uint8Array(got) });
      else console.warn(`font ${w[2]} not read: ${w[3]}`);
    }
    if (ask !== lookAsked) return false;
    let nextFonts = { files: [], scales: null };
    let nextArt = [];
    let nextLazy = [];
    let nextScenes = [];
    const nextClips = new Map();
    const nextClipOf = [];
    const nextClipAt = [];
    const nextStages = new Map();
    try {
      p.loadPresent(text);
      // An arcade game's large art is the board's to draw: open it first
      // if it isn't yet (a page in control mode loads its bundle later),
      // so the module's own reader never gets the board's rules.
      if (artText && boardDraw && !boardDraw.on) loadBoard(bundle);
      if (artText) {
        const { files, stages, rooms, scenes, scales, skies } = artHost(p).loadArt(artText);
        nextFonts = { files: fontBytes, scales: scales ?? null };
        giveFonts(nextFonts);
        const missing = files.find((f) => !art.has(f) && !pieces.has(f) && !apart.has(f));
        if (missing) throw new Error(`${missing}: not in the look`);
        nextArt = files.map((f) => art.get(f));
        nextLazy = files.map((f) => (art.has(f) ? null : look.src(f)));
        const numbered = new Map(files.map((f, i) => [f, i]));
        for (const [key, of] of plan.clips) {
          const has = of.filter((f) => numbered.has(f));
          const pack = plan.packs?.get(key);
          const c = { key, files: has, pics: has.map((f) => numbered.get(f)), pack: pack ? look.src(pack) : null, data: [], open: new Set(), at: -1, shown: -1, bytes: 0, used: -1e9, ahead: -1e9, state: "out", reading: null };
          if (c.pics.length === 0) continue;
          nextClips.set(key, c);
          for (const [k, i] of c.pics.entries()) {
            nextClipOf[i] = c;
            nextClipAt[i] = k;
          }
        }
        // Each scene whose file was read, given to the module: its own
        // pictures are numbered after the look's and read when the scene
        // is first played. A scene the module can't read is left out and
        // said in the console; the look is drawn without it.
        for (const [name, , title] of scenes ?? []) {
          const body = sceneBodies.get(name);
          if (body === undefined) continue;
          try {
            const all = artHost(p).artScene(name, body);
            if (!all) continue;
            const pics = [];
            for (let i = nextArt.length; i < all.length; i++) {
              nextArt[i] = art.get(all[i]);
              nextLazy[i] = art.has(all[i]) ? null : look.src(all[i]);
              pics.push(i);
            }
            nextScenes.push({ name, title, body, pics, tune: scenePlayer?.sceneTune?.(body) ?? null });
          } catch (e) {
            console.warn(`scene ${name} not read: ${e.message}`);
          }
        }
        // Built over the build's own level pictures (lifted from the
        // player's ROM for a ROM build): the look holds no layout.
        for (const pic of stages) {
          const img = ownPics[pic];
          const rgba = pixelsOf(img);
          const st = p.artStage(pic, img.width, img.height, rgba);
          nextStages.set(pic, { st, canvas: null, rgba, w: img.width, h: img.height });
        }
        // The levels whose sky the look has clear: this look's own copies.
        for (const [pic, color, boxes] of skies ?? []) {
          const { width, height } = next[pic];
          const px = new ImageData(new Uint8ClampedArray(pixelsOf(next[pic])), width, height);
          clearSky(px, color, boxes);
          const c = new OffscreenCanvas(width, height);
          c.getContext("2d").putImageData(px, 0, 0);
          next[pic] = c;
        }
        // An arcade game's rooms, built by gp_board.wasm from the
        // screens in the player's lift: painted the same way, and built
        // again by the board whenever it loads the rules.
        for (const [pic, st] of rooms ?? []) nextStages.set(pic, { st, canvas: null });
      } else if (lookArt) {
        artHost(p).loadArt("");
      }
    } catch (err) {
      // A look that fails leaves the one before whole, in the module too.
      if (artText) artHost(p).loadArt("");
      p.loadPresent(lookPresent);
      if (lookArt) {
        artHost(p).loadArt(lookArt);
        giveScenes();
        for (const [pic, st] of artStages) if (st.rgba) p.artStage(pic, st.w, st.h, st.rgba);
      }
      throw err;
    }
    // Kept only once the module takes it: a restart in new settings loads
    // the model afresh and then this text, so a look that failed here made
    // every later restart fail with no presentation, and the game froze
    // (Normal back to Retro after choosing Paper in ROM mode, 2026-11-04).
    lookPresent = text;
    lookArt = artText;
    for (const s of artStages.values()) dropStage(s);
    artGen += 1;
    artWait.clear();
    artPics = nextArt;
    artLazy = nextLazy;
    clips = nextClips;
    clipOf = nextClipOf;
    clipAt = nextClipAt;
    clipBytes = 0;
    clipShown = 0;
    clipLine = Promise.resolve();
    lookScenes = nextScenes;
    lookFonts = nextFonts;
    scenePlay = null;
    tuneStop();
    t.scene = null;
    giveSceneRules();
    artStages = nextStages;
    roomNow = null;
    artScale = null;
    t.artScale = null;
    // The pieces no room paints are a frame's own to draw (over a room,
    // under a body): read now, behind the game.
    const inRooms = new Set();
    for (const s of nextStages.values()) for (const d of s.st.draws) if (d[0][0] !== "backdrop") inRooms.add(d[0][1]);
    nextLazy.forEach((src, i) => src && !inRooms.has(i) && !clipOf[i] && needArt(i));
    // The sequences shown first (those on now, not the ones to come) are
    // read before the look is: a short wait, and never longer than
    // CLIPS_FIRST_WAIT_MS.
    if (clips.size) await Promise.race([Promise.all(clipsAhead(true, 0)), sleepMs(themeFiles.CLIPS_FIRST_WAIT_MS)]);
    pics.splice(0, pics.length, ...next);
    looks.current = look ? look.id : looks.own[0];
    t.theme = looks.current;
    tinted.clear();
    await applyRoles(look);
    return true;
  };
  looks.apply = applyLook;
  // For the settings screen's Scale line: the scales of the look drawn
  // (null for the game's own pictures, or before a frame of it), and a
  // pick, kept as its number: the theme's own too, since a theme whose
  // rules name a smaller scale is drawn at that when nothing is kept.
  looks.scales = () => (lookArt && scaler ? artScale : null);
  looks.scale = (k) => setArtScale(k);
  // For the settings screen: the scenes of the look drawn that its rules
  // give a line there, [name, title] each: none where no scene plays.
  looks.scenes = () => (scenesPlay ? lookScenes.filter((x) => x.title).map((x) => [x.name, x.title]) : []);
  // The ids the settings screen's theme line offers, for the page check.
  t.looks = () => looks.choices().map(([id]) => id);
  await applyRoles(null);
  mark("roles");
  // `own-look` (the public page, when a person's ROM starts) opens in the
  // build's own look whatever look was kept from an earlier visit: a kept
  // Paper over a ROM's game looks like the paper version, as if the ROM
  // never loaded (2026-11-07). The settings screen still changes it.
  // The address's theme first, then the one the player kept, then the one
  // the game names for its page to open in (preview.json's `opens`).
  const wantLook = q.get("theme") ?? (q.has("test") || q.has("run") || q.has("own-look") ? null : (lookStore.get() ?? cfg.opens));
  if (wantLook && looks.choices().some(([id]) => id === wantLook)) {
    try {
      await applyLook(wantLook);
    } catch (e) {
      // A kept theme that is no longer downloaded and can't be fetched.
      console.warn(`theme ${wantLook} not drawn (${boardDraw ? (boardDraw.on ? "by the board" : "the board not open") : "no board"}): ${e.message}`);
    }
    mark("theme");
  }
  t.theme = looks.current;
  const theme = cfg.theme ?? {};
  const overlay = theme.overlay ? await image(`assets/${theme.overlay}`) : null;
  mark("assets-loaded");

  const canvas = document.getElementById("game");
  if (controls && cfg.input?.pointer) readPointer(canvas);
  // The game's own buttons on a touch screen; the picture is sized again
  // when they show, to keep clear of them.
  const ownButtons = touchButtons(cfg.touch, () => canvas.dispatchEvent(new Event("gp-resize")));
  // The buttons the row has and the ones held now, for the checks.
  t.touchRow = () => (ownButtons ? { shown: !ownButtons.row.hidden, buttons: ownButtons.buttons.map((b) => b.button), held: controls.touchBits() } : null);
  const [vl, vt, vw, vh] = cfg.visible;
  canvas.width = vw;
  canvas.height = vh;
  // The pixels' shape: the page shows the canvas at the window's size.
  canvas.style.width = `${cfg.window[0]}px`;
  canvas.style.height = `${cfg.window[1]}px`;
  canvas.style.imageRendering = "pixelated";
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  const script = q.get("run") ? parseFrames(await (await fetch(`runs/${q.get("run")}.frames`)).text()) : null;

  // A white mask in a color, made once per mask and color (emptied when
  // the look changes).
  const tint = (pic, [r, g, b]) => {
    const key = `${pic}:${r},${g},${b}`;
    let c = tinted.get(key);
    if (!c) {
      const m = pics[pic];
      c = document.createElement("canvas");
      c.width = m.width;
      c.height = m.height;
      const x = c.getContext("2d");
      x.fillStyle = `rgb(${r},${g},${b})`;
      x.fillRect(0, 0, m.width, m.height);
      x.globalCompositeOperation = "destination-in";
      x.drawImage(m, 0, 0);
      tinted.set(key, c);
    }
    return c;
  };
  const put = (img, x, y, fx, fy) => {
    if (!fx && !fy) {
      ctx.drawImage(img, x, y);
      return;
    }
    ctx.save();
    ctx.translate(x + (fx ? img.width : 0), y + (fy ? img.height : 0));
    ctx.scale(fx ? -1 : 1, fy ? -1 : 1);
    ctx.drawImage(img, 0, 0);
    ctx.restore();
  };

  // A letter of the look's fonts at a size in a color, made once and kept:
  // thrown away together when there are LETTERS, since a line on a body
  // that comes nearer is a new size on every frame.
  const LETTERS = 2048;
  const letters = new Map();
  const letter = ([, font, ch, size, color]) => {
    const key = `${artGen}:${font}:${ch}:${size}:${color}`;
    let c = letters.get(key);
    if (!c) {
      if (letters.size >= LETTERS) letters.clear();
      const { w, h, rgba } = letterPixels(p.letter(font, ch, size), color);
      c = document.createElement("canvas");
      c.width = w;
      c.height = h;
      c.getContext("2d").putImageData(new ImageData(rgba, w, h), 0, 0);
      letters.set(key, c);
    }
    return c;
  };

  // A large-art look's frame: every picture in order, placed by the module
  // in sixteenths of a game pixel, on a canvas `scale` pixels to each.
  // `board` is an arcade game's board picture (ImageData), painted where
  // the draws hold ["board"].
  const boardCanvas = document.createElement("canvas");
  const drawArt = (a, board = null) => {
    // The smaller scale asked for, else the one the theme's rules name
    // (`a.draw`), else the theme's own.
    const k = scaler ? scaler.pickScale(a.scale, artAsked, a.draw) : a.scale;
    if (artScale?.own !== a.scale || artScale.drawn !== k) tellScale(a.scale, k);
    warm(a.scale, k);
    // The frame's rooms. One still being painted (a room the page didn't
    // paint ahead) holds the picture before for up to ROOM_HOLD_MS, so
    // the bodies are never shown for a few frames with no room under them.
    const rooms = new Map();
    for (const [src] of a.draws) if (src[0] === "stage" && !rooms.has(src[1])) rooms.set(src[1], stageFor(src[1], rooms.size === 0));
    if ([...rooms.values()].some((c) => c === null)) {
      roomHeld ??= performance.now();
      if (performance.now() - roomHeld < ROOM_HOLD_MS) return;
    } else {
      roomHeld = null;
    }
    // The sequences that are coming, asked of the game now and then.
    clipTick += 1;
    if (clips.size && clipTick % themeFiles.CLIPS_ASK_EVERY === 0) clipsAhead();
    const [W, H] = [a.size[0] * k, a.size[1] * k];
    if (canvas.width !== W || canvas.height !== H) {
      canvas.width = W;
      canvas.height = H;
      canvas.gpScale = k;
      canvas.dispatchEvent(new Event("gp-resize"));
    }
    canvas.style.imageRendering = "auto";
    // The draws in their order are art-depth.js's, which `gp theme look
    // painters` paints by too.
    paintFrame(ctx, a, k, {
      art: (n) => {
        const c = clipOf[n];
        return c ? clipPicture(c, n) : (artPics[n] ?? (needArt(n), null));
      },
      own: (n) => pics[n],
      tint,
      letter,
      stage: (n) => rooms.get(n),
      small,
      board: () => {
        if (!board) return null;
        if (boardCanvas.width !== board.width || boardCanvas.height !== board.height) {
          boardCanvas.width = board.width;
          boardCanvas.height = board.height;
        }
        boardCanvas.getContext("2d").putImageData(board, 0, 0);
        return boardCanvas;
      },
    });
  };

  const draw = (pl = p) => {
    drawnLast = pl;
    const a = lookArt && pl === p ? artFrameOf(pl) : null;
    if (a) {
      drawArt(a);
      return;
    }
    // An arcade model's level with board art: the board's own picture,
    // of the game's state and the bodies its scene shows, in the theme
    // when one is loaded (its pictures over the board's, by name). The
    // theme's particles and overlay go over it, in the game's units.
    const bs = boardDraw?.on ? pl.scene() : null;
    const shown = bs?.bodies.map((b) => (b ? 1 : 0));
    const ba = bs && boardDraw.art && pl === p ? boardDraw.artFrame(pl.stateBytes(), shown) : null;
    const bi = bs && !ba ? boardDraw.frame(pl.stateBytes(), shown) : null;
    if (ba || bi) {
      if (ba) {
        drawArt(ba.frame, ba.image);
      } else {
        if (canvas.gpScale) {
          canvas.gpScale = undefined;
          canvas.style.imageRendering = "pixelated";
        }
        if (canvas.width !== bi.width || canvas.height !== bi.height) {
          canvas.width = bi.width;
          canvas.height = bi.height;
          canvas.dispatchEvent(new Event("gp-resize"));
        }
        ctx.putImageData(bi, 0, 0);
      }
      if (bs.particles || overlay) {
        const [cx, cy] = bs.camera;
        ctx.setTransform(canvas.width / cfg.view[0], 0, 0, canvas.height / cfg.view[1], 0, 0);
        extras(bs, bs.window ? [bs.window.x - cx, bs.window.y - cy] : [0, 0], [0, 0, cfg.view[0], cfg.view[1]]);
        ctx.setTransform(1, 0, 0, 1, 0, 0);
      }
      return;
    }
    if (canvas.gpScale) {
      canvas.gpScale = undefined;
      canvas.height = vh;
      canvas.style.imageRendering = "pixelated";
    }
    const s = pl.scene();
    const [cx, cy] = s.camera;
    // The window drawn: the game's view, or wider with widescreen
    // (gp_present::view). A module built before it draws the view.
    const win = s.window ?? { x: cx + vl, y: cy + vt, w: vw, h: vh, view_x: 0, wall: 0, hud: [cx, cy] };
    if (canvas.width !== win.w || canvas.height !== vh) {
      canvas.width = win.w;
      canvas.height = vh;
      ctx.imageSmoothingEnabled = false;
      canvas.dispatchEvent(new Event("gp-resize"));
    }
    // World pixels to canvas pixels: the window's corner.
    const ox = -win.x;
    const oy = -win.y;
    // The HUD's screen pixels to canvas pixels.
    const hx = win.hud[0] - win.x;
    const hy = win.hud[1] - win.y;
    ctx.fillStyle = `rgb(${s.clear.join(",")})`;
    ctx.fillRect(0, 0, win.w, vh);
    // An arcade model in the board's own units (preview.json's
    // `board_unit`): its world is drawn that many screen pixels to a unit,
    // its HUD as it is. Any other draws at 1.
    const u = cfg.board_unit ?? 1;
    const inUnits = (on) => u !== 1 && ctx.setTransform(on ? u : 1, 0, 0, on ? u : 1, 0, 0);
    inUnits(true);
    // Bodies behind the level first, so it covers them where it draws.
    const body = (b, i) => {
      if (!b) return;
      const [pic, x, y, fx, fy] = b;
      ctx.globalAlpha = (s.alpha?.[i] ?? 255) / 255;
      // The parts the console's sprite limit drops (gp_present::view::
      // sprite_cuts), from the picture's top left on the screen: drawn
      // through a clip of the picture's box less them.
      const cut = s.cut?.[i] ?? [];
      if (cut.length === 0) {
        put(pics[pic], x + ox, y + oy, fx, fy);
        return;
      }
      ctx.save();
      ctx.beginPath();
      ctx.rect(x + ox, y + oy, pics[pic].width, pics[pic].height);
      for (const [cx0, cy0, cw, ch] of cut) ctx.rect(x + ox + cx0, y + oy + cy0, cw, ch);
      ctx.clip("evenodd");
      put(pics[pic], x + ox, y + oy, fx, fy);
      ctx.restore();
    };
    // Each pass paints its bodies in the module's `order` (gp_present's
    // Scene::paint_order: the console's sprite table, the earlier sprite
    // on top), as the native picture and the Bevy build do. In body order
    // the points a barrel jump scores were painted over the barrel the
    // original draws over them (the user, 2026-11-08: "a score floating
    // off a barrel" looked like a ghost). A module built before it gives
    // none: body order.
    const order = s.order ?? s.bodies.map((_, i) => i);
    const pass = (want) => order.forEach((i) => want(i) && body(s.bodies[i], i));
    pass((i) => s.behind?.[i]);
    ctx.globalAlpha = 1;
    if (s.level !== null) ctx.drawImage(pics[s.level], ox, oy);
    for (const [pic, color] of s.tints) ctx.drawImage(tint(pic, color), ox, oy);
    // The cells the game changed (a coin taken, a block used), over the
    // level and its tints. A module built before them has none.
    for (const [pic, x, y, fx, fy] of s.cells ?? []) put(pics[pic], x + ox, y + oy, fx, fy);
    // The HUD's background part (its layer and the fields in background
    // palettes): the console's background, so the bodies go over it, as
    // the hero goes over the status row on the NES. A module built before
    // hud_sprites draws the whole HUD over the bodies, as it did.
    const hudBg = s.hud_sprites === undefined ? 0 : s.hud.length - s.hud_sprites;
    const hud = (from, to) =>
      s.hud.slice(from, to).forEach(([pic, x, y, fx, fy], j) => {
        put(pics[pic], x + hx, y + hy, fx, fy);
        // The layer's cycling colors go over it, under the fields.
        if (from + j === 0) for (const [m, color] of s.hud_tints) ctx.drawImage(tint(m, color), hx, hy);
      });
    inUnits(false);
    hud(0, hudBg);
    inUnits(true);
    // Then the rest, and last the bodies in front of every other.
    pass((i) => !s.behind?.[i] && !s.front?.[i]);
    pass((i) => !s.behind?.[i] && s.front?.[i]);
    for (const [pic, x, y, fx, fy, a] of s.ghosts ?? []) {
      ctx.globalAlpha = a / 255;
      put(pics[pic], x + ox, y + oy, fx, fy);
    }
    ctx.globalAlpha = 1;
    inUnits(false);
    if (win.wall > 0) {
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(0, 0, win.wall, vh);
    }
    // The HUD's sprites over the bodies.
    hud(hudBg, s.hud.length);
    // Stretched across the window: the overlay is the view's size.
    if (s.particles || overlay) extras(s, [0, 0], [-vl, -vt, win.w + cfg.view[0] - vw, cfg.view[1]]);
  };
  // The theme's particles and overlay, over the picture. The particles are
  // draws of the scene's list, placed in the window by the module
  // (gp_present::particles), whose corner is at `at` of the canvas's units;
  // `box` is the overlay's.
  const extras = (s, at, box) => {
    if (s.particles) {
      ctx.save();
      ctx.translate(...at);
      for (const d of s.particles) paintFill(ctx, d, 1);
      ctx.restore();
    }
    if (overlay) ctx.drawImage(overlay, ...box);
  };

  t.spot = (fx, fy, slop) => spotAt(p, pics, cfg, fx, fy, slop);
  // Point and tell on the screen page (GitHub issue 211): what is under a
  // box of the picture, `[x, y, w, h]` as fractions of the canvas. The
  // bodies spotAt finds at the box's middle, its half diagonal as the slop,
  // each with its picture's file and, with a large-art look, the art file
  // drawn over it the most; and every art file drawn in the box, topmost
  // first.
  t.under = (box) => {
    const [fx, fy, fw, fh] = box.map((n) => Math.max(0, Math.min(1, Number(n) || 0)));
    const s = p.scene();
    const ww = s.window?.w ?? cfg.visible[2];
    const slop = Math.hypot(fw * ww, fh * cfg.visible[3]) / 2 / (cfg.board_unit ?? 1);
    const spot = spotAt(p, pics, cfg, fx + fw / 2, fy + fh / 2, slop);
    const art = lookArt ? artUnder(artFrameOf(p), [fx, fy, fw, fh]) : [];
    const hits = spot.hits.map((h) => ({ ...h, picture: cfg.pictures[s.bodies[h.body]?.[0]] ?? null, art: mostOver(art, h.box) }));
    return { ...spot, hits, art };
  };

  const st = p.hasSettings() ? settingsScreen(p, canvas, ctx, profilesText, looks, hasSound ? heard : null) : null;
  // For the checks: the screen as text, and the state hash now.
  t.settingsLines = () => (st?.open ? p.settingsLines() : null);
  t.hashNow = () => p.hash();
  // The game's name its saves are kept under, and the digest its older
  // keys named.
  t.game = cfg.model ?? cfg.title;
  t.cfgDigest = cfg.spec_digest ?? null;
  // For the checks: whether the screen is open, and the setting played.
  Object.defineProperty(t, "settingsOpen", { get: () => !!st?.open, enumerable: true });
  Object.defineProperty(t, "profile", { get: () => profile, enumerable: true });

  // A scene of the look drawn, as both ways of playing run it (the loop
  // below, and control mode's controlScenes). `start`: the scene `name`
  // plays from now, the game's buttons `held` ending nothing until let
  // go; `byRule`, started by its `#+ scene_when` rule, with the player's
  // hands still on the game, so no key or button ends it for its first
  // SCENE_CALM_MS (a build of scene-play.js without it: none). The look's
  // entry for it, or null when the look has no such scene. `frame`: one
  // frame of the browser, painted in the game's place ("draw" or "wait",
  // the game's picture held) or "end". `stop`: it is over; the buttons
  // held since it started, to keep from the game until let go.
  const sceneTick = (1000 * cfg.frame_rate[1]) / cfg.frame_rate[0];
  const sceneAt = {
    start(name, held, byRule) {
      const s = scenesPlay ? lookScenes.find((x) => x.name === name) : null;
      if (!s) return null;
      // Its own pictures, read behind the game's picture.
      s.pics.forEach(needArt);
      scenePlay = scenePlayer.startScene(name, s.pics, performance.now(), held, byRule ? (scenePlayer.SCENE_CALM_MS ?? 0) : 0);
      t.scene = name;
      tuneStart(s);
      return s;
    },
    frame(now, dt, keys, held) {
      // A look drawn since (applyLook) ended it.
      if (!scenePlay) return "end";
      const step = scenePlayer.stepScene(scenePlay, { now, dt, tick: sceneTick, keys, held, ready: (i) => !!artPics[i] || !artLazy[i] });
      const a = step === "draw" ? artHost(p).sceneFrame(scenePlay.name, scenePlay.frame) : null;
      if (step === "end" || (step === "draw" && !a)) return "end";
      if (a) {
        drawArt(a);
        // The tune's board runs a frame for each frame of the scene.
        sceneTune?.step(scenePlay.frame);
      } else draw();
      return step;
    },
    stop() {
      const held = scenePlay?.mask ?? 0;
      scenePlay = null;
      tuneStop();
      t.scene = null;
      return held;
    },
  };

  if (q.has("control")) {
    // A second model for still pictures, so asking for one never moves the
    // one being watched (seeking back starts a model over from power-on).
    const stills = new Preview(await openHost(gameModule));
    mark("stills");
    // The look drawn now, read when the control's models start again: its
    // present text, large art and stages live in this function.
    // `scenes` gives the look's scenes to the module that draws its art
    // again, which a board opened again forgets.
    const lookNow = () => ({ present: lookPresent, art: lookArt, stages: artStages, scenes: giveScenes });
    // The look's scenes for the watched model, while the page around asks
    // (the screen page's MODEL ONLY): started by their rules after its
    // steps and painted on this canvas, which that page copies to its own.
    const scenes = scenePlayer?.controlScenes && scenesPlay
      ? scenePlayer.controlScenes({
          rules: (on) => {
            scenesLive = on;
            giveSceneRules();
          },
          due: () => (sceneStarts ? p.sceneDue() : null),
          start: (name, held, byRule) => !!sceneAt.start(name, held, byRule),
          frame: (now, dt, keys, held) => sceneAt.frame(now, dt, keys, held),
          stop: () => sceneAt.stop(),
          tell: (m) => parent.postMessage(m, location.origin),
        })
      : null;
    control(p, stills, bundle, lookNow, canvas, draw, profile, st, cfg.regions, t.game, steppedSound, began.kept ? place.record : null, scenes);
    placeInView(canvas, cfg.visible, cfg.view);
    return;
  }

  // Fixed timestep at the model's frame rate; the clock decides when a
  // frame runs, never what it does.
  const tick = (1000 * cfg.frame_rate[1]) / cfg.frame_rate[0];
  // The place handed over, put back now that the look and sound are read.
  if (began.kept) p.loadRecord(place.record, profile);
  t.hashes.push(p.hash());
  let last = performance.now();
  let acc = 0;
  let frame = 0;
  // The page's side of the shell: another mode for a save's load, and the
  // screen closed after one.
  // Finding the sound offset by ear (docs/controls.md, "The sound
  // offset"): fourteen clicks 600 ms apart on the sound's own clock, and
  // the controls count the presses against them on the page's. The clicks
  // are this screen's own, not the game's sound.
  let cal = null;
  const calibrate = () => {
    const a = sound();
    if (!a || a.state !== "running" || !controls) return "No sound yet: press a key, then choose this again";
    const [lead, period, clicks] = [1000, 600, 14];
    const at = a.currentTime + lead / 1000;
    const nodes = [];
    for (let i = 0; i < clicks; i++) {
      const o = a.createOscillator();
      const g = a.createGain();
      o.frequency.value = 1000;
      g.gain.value = 0.25;
      o.connect(g).connect(speakers(a));
      o.start(at + (i * period) / 1000);
      o.stop(at + (i * period) / 1000 + 0.03);
      nodes.push(o);
    }
    tapped.length = 0;
    controls.calibrate(performance.now() + lead, period);
    cal = { nodes, until: performance.now() + lead + clicks * period };
    return null;
  };
  // One frame of it, the screen's keys its presses: Esc ends it.
  const calibrating = (pads) => {
    const keys = pressed.splice(0);
    const stop = (m) => {
      for (const o of cal.nodes) {
        try {
          o.stop();
        } catch {
          // Ended already.
        }
      }
      cal = null;
      p.settingsSay(m);
    };
    if (openAsked || [...keys.map((e) => SETTINGS_KEY[e.code]), ...pads].some((c) => c >= 5)) {
      openAsked = false;
      return stop("Sound offset not changed");
    }
    let n = 0;
    for (const e of keys) n = controls.calibratePress(e.t);
    for (const at of tapped.splice(0)) n = controls.calibratePress(at);
    for (let i = 0; i < pads.length; i++) n = controls.calibratePress(performance.now());
    const ms = controls.calibrated();
    if (ms !== null) {
      p.settingsSoundOffset(ms);
      stop(`Sound offset ${ms} ms, from your eight presses. Left and right change it`);
    } else if (performance.now() > cal.until) stop("Sound offset not changed: the clicks ended before eight presses");
    else if (n) p.settingsSay(`Press any key or button on each click you hear: ${n} of 8`);
  };
  t.calibrating = () => !!cal;
  // What the browser says its sound output takes, in ms: null where it
  // says nothing (docs/controls.md).
  const latencyMs = () => {
    const a = sound();
    if (!a || (typeof a.outputLatency !== "number" && typeof a.baseLatency !== "number")) return null;
    return Math.round(((a.outputLatency || 0) + (a.baseLatency || 0)) * 1000);
  };
  let offsetDue = hasSound;
  const shellHost = {
    hasSound,
    // The controls keep it inside its range; the game's sound plays a
    // song that follows its counter that far ahead.
    soundOffset: (ms) => {
      const kept = controls?.soundOffset(ms) ?? 0;
      if (p.has("gp_sound_offset")) p.run("gp_sound_offset", kept);
      return kept;
    },
    calibrate,
    restartIn: (name) => restartIn(name, true),
    screenOpen: () => !!st?.open,
    closeLoaded: () => {
      const r = st?.closeLoaded();
      if (r?.closed) onClosed(r, true);
    },
  };
  const sh = script ? null : shell(p, cfg, canvas, () => profile, shellHost);
  if (st && sh) st.fill = () => sh.fillScreen();
  // Buttons held as the settings screen closed, kept from the game until
  // let go, so the Enter that closed it isn't Start.
  let mask = 0;
  let restarting = false;
  // For the checks: a restart in new settings under way (the loop holds).
  Object.defineProperty(t, "restarting", { get: () => restarting, enumerable: true });
  // The game again from power-on in a new setting: the switches change the
  // model before it runs.
  // `quiet` for a load's own restart: the load says what happened. True
  // when the game runs in `name`.
  const restartIn = async (name, quiet = false) => {
    restarting = true;
    let ok = true;
    try {
      bundle = await fetchBundle(name, p);
      profile = name;
      t.hooks = p.load(bundle);
      p.loadPresent(lookPresent);
      loadBoard(bundle);
      // The game starts again from power-on, and so does its board's sound.
      if (boardSound) boardSound.load(boardZip);
      if (lookArt) {
        artHost(p).loadArt(lookArt);
        giveScenes();
        for (const [pic, st] of artStages) if (st.rgba) p.artStage(pic, st.w, st.h, st.rgba);
      }
      if (soundText) {
        p.loadSound(soundText);
        await applyRoles(looks.found.find((l) => l.id === looks.current && l.id !== looks.own[0]) ?? null);
      }
      frame = 0;
      sh?.poweredOn();
      t.hashes = [p.hash()];
      sh?.restarted(quiet ? null : `Settings: ${name}. The game starts again from power-on`);
    } catch (e) {
      ok = false;
      sh?.restarted(`Settings not applied: ${e?.message ?? e}`);
    }
    restarting = false;
    return ok;
  };
  // Esc, F1 or the right stick's press opens the settings screen (so does
  // the embedding page's message); while it is open the game holds and the
  // keys are the screen's.
  let openAsked = false;
  if (!script) {
    addEventListener("message", (e) => {
      const m = e.data;
      if (e.origin === location.origin && m && m.gp === "settings" && m.key === "open") openAsked = true;
    });
  }
  const settingsFrame = () => {
    if (!st || script) return false;
    const pads = st.padKeys();
    if (!st.open) {
      const i = pressed.findIndex((e) => webKeys("settings").includes(e.code));
      if (i < 0 && !pads.includes(6) && !openAsked) return false;
      if (i >= 0) pressed.splice(i, 1);
      openAsked = false;
      st.show(profile);
      sh?.say("Settings: arrows move, Enter toggles, Esc closes");
      return true;
    }
    if (cal) {
      calibrating(pads);
      return true;
    }
    const codes = pressed.splice(0).map((e) => SETTINGS_KEY[e.code]).filter((c) => c !== undefined);
    // The page's Settings button pressed again closes the screen, as the
    // settings key does; before, the ask waited and opened the screen
    // again as soon as Esc closed it.
    if (openAsked) codes.push(6);
    openAsked = false;
    for (const c of [...codes, ...pads]) {
      const r = st.key(c);
      // A save slot asked for on the Saves line: done by the shell, the
      // screen staying open (a load closes it).
      if (r?.slot) {
        void sh?.slotAsked(r.slot);
        continue;
      }
      if (!r?.closed) continue;
      onClosed(r);
      break;
    }
    return st.open;
  };
  // The screen closed. After a load (`loaded`) the game runs in the save's
  // mode for this play, so the mode kept stays as it was and isn't played.
  function onClosed(r, loaded = false) {
    store.set(r.profile);
    if (r.theme && r.theme !== st.shown) {
      const title = looks.choices().find(([id]) => id === r.theme)?.[1] ?? r.theme;
      applyLook(r.theme).then(
        (drawn) => {
          if (!drawn) return;
          lookStore.set(r.theme);
          sh?.say(`Theme: ${title}`);
        },
        (e) => sh?.say(`Theme not changed: ${e.message}`),
      );
    }
    // The Scale line's pick: drawn from the next frame, and kept.
    if (r.scale && !(r.theme && r.theme !== st.shown) && r.scale !== artScale?.drawn) {
      looks.scale(r.scale);
      sh?.say(`Scale ${r.scale}x`);
    }
    sh?.screenClosed();
    mask = buttons();
    if (loaded) return;
    // The same switches under another name (an empty normal) play on.
    // A scene chosen on its line plays once the game is as the screen
    // left it: after the restart, when the switches changed too.
    if (r.restart) void restartIn(r.profile).then(() => r.scene && startScene(r.scene));
    else {
      profile = r.profile;
      if (r.scene) startScene(r.scene);
    }
  }
  // A scene of the look drawn starts (docs/mechanic-page.md, "A theme's
  // scene"): from its line on the settings screen or by its start rule,
  // for keyboard and gamepad play only. The game holds as it does under
  // the settings screen: no step, no time owed, and the same game frame
  // when the scene is over. False when the look has no such scene.
  // `byRule`: started by its `#+ scene_when` rule, with the player's
  // hands still on the game, so no key or button ends it for its first
  // SCENE_CALM_MS (a build of scene-play.js without it: none).
  const startScene = (name, byRule = false) => {
    const s = sceneAt.start(name, buttons(), byRule);
    if (!s) return false;
    if (s.title) sh?.say(`${s.title}: any button goes back to the game`);
    return true;
  };
  const endScene = () => {
    const held = sceneAt.stop();
    // The keys pressed for it aren't the screen's or the shell's. The
    // game's button that ended it is the game's, as it is pressed: a coin
    // or a start pressed during credits the attract mode played counts
    // as it would in the attract. A button held since the scene started,
    // or pressed in its calm, stays kept from the game until let go.
    pressed.splice(0);
    mask = buttons() & held;
  };
  // One frame of the browser while a scene plays: true when the scene
  // was painted, or the game's picture held for it, in the game's place.
  const sceneFrame = (now, dt) => {
    if (!scenePlay) return false;
    const keys = pressed.splice(0).length + (st?.padKeys().length ?? 0);
    if (sceneAt.frame(now, dt, keys, buttons()) === "end") {
      endScene();
      return false;
    }
    return true;
  };
  // For the checks: the scene playing, by name, and a scene started.
  t.scene = null;
  t.playScene = (name) => startScene(name);
  const end = script && q.has("to") ? Math.min(script.length, Number(q.get("to"))) : script?.length ?? 0;
  if (script && q.has("from")) {
    const from = Math.min(end, Number(q.get("from")));
    for (; frame < from; frame++) {
      const [b, r, n] = script[frame];
      p.step(b, r, n);
    }
  }
  const inputs = [];
  // The frames as played are kept for a game that reads a stick, a
  // pointer or its own buttons on a touch screen.
  const keeps = cfg.input || cfg.touch;
  // What made the newest press, as the game was last told: the keys.
  let kindNow = 0;
  t.inputKind = () => controls?.kind() ?? "keys";
  if (keeps) t.playedText = () => framesText(inputs);
  let held = false;
  let soundNoteAt = 0;
  // A gamepad player whose sound the browser still holds (no click or key
  // has started it: Safari takes neither a gamepad's buttons nor, in a
  // page that keeps no context, the click that loaded the game) is asked
  // once, over the game and before it steps, for the one click or key
  // that starts the sound. Never shown while the sound runs.
  let prompt = null;
  let prompted = false;
  const askForSound = () => {
    prompted = true;
    prompt = document.createElement("div");
    prompt.id = "sound-prompt";
    prompt.textContent = "Click or press a key to play with sound";
    Object.assign(prompt.style, {
      position: "fixed", inset: "0", display: "flex", alignItems: "center", justifyContent: "center",
      background: "rgba(0, 0, 0, 0.6)", color: "#fff", font: "bold 22px system-ui, sans-serif", cursor: "pointer", zIndex: 5,
    });
    document.body.append(prompt);
    t.soundPrompt = true;
    const done = (e) => {
      // `unlock` has run already (it listens first), so this only takes
      // the key or click away from the game.
      e.preventDefault();
      e.stopPropagation();
      prompt.remove();
      prompt = null;
      t.soundPrompt = false;
      for (const k of ["keydown", "pointerdown"]) removeEventListener(k, done, true);
    };
    for (const k of ["keydown", "pointerdown"]) addEventListener(k, done, true);
  };
  const loop = (now) => {
    // A late browser frame catches up at most four game frames.
    const dt = now - last;
    acc = Math.min(acc + dt, tick * 4 * (sh ? sh.slow() : 1));
    last = now;
    if (!restarting && sceneFrame(now, dt)) {
      // A scene plays: the game holds as it does under the settings
      // screen, and the scene's frame is on the canvas in its place.
      acc = 0;
      requestAnimationFrame(loop);
      return;
    }
    if (restarting || sh?.waiting() || settingsFrame() || prompt) {
      // The game holds while the screen is open: no step, no time owed.
      // It holds at power-on too until the high scores kept are read.
      acc = 0;
      // A press made while the game holds is not the game's.
      if (cfg.input && controls) controls.takeInput(now, performance.now());
      draw();
      st?.draw();
      requestAnimationFrame(loop);
      return;
    }
    // Slow motion stretches the step (1, 2 or 4 times); what a step does is the same.
    const slow = sh ? sh.slow() : 1;
    while (acc >= tick * slow) {
      acc -= tick * slow;
      if (script) {
        if (frame >= end) break;
        const [b, r, n] = script[frame];
        p.step(b, r, n);
      } else if (sh && (held = sh.before())) {
        // The shell put a state back (a rewind or a load), or frame advance
        // is holding the tick: no step.
        if (held === "back") t.hashes.push(p.hash());
        continue;
      } else {
        // The frame's own time: the present less what is still owed.
        const [b, axes, spot] = controls.takeInput(now - acc, performance.now());
        // The sound offset's first value, two seconds into the sound.
        if (offsetDue && sound()?.state === "running" && performance.now() - audioAsked > 2000) offsetDue = !sh?.firstOffset(latencyMs());
        // What made the newest press, for the names the game gives its
        // buttons and the page its legend: never a part of the frame.
        if (controls.kindCode() !== kindNow) {
          kindNow = controls.kindCode();
          p.inputKind(kindNow);
          if (parent !== window) parent.postMessage({ gp: "kind", kind: controls.kind() }, location.origin);
        }
        // Half a second after the sound was last asked for, so a context
        // still starting isn't taken for one held.
        if (!prompted && hasSound && padBits() && sound()?.state !== "running" && performance.now() - audioAsked > 500) {
          askForSound();
          break;
        }
        // Played from a gamepad while the browser holds the sound: say
        // what starts it, as no button of a gamepad can.
        if (hasSound && padBits() && sound()?.state !== "running" && performance.now() > soundNoteAt) {
          soundNoteAt = performance.now() + 5000;
          sh?.say("Sound starts once you press a key or click the game (a browser rule)");
        }
        mask &= b;
        // The pointer's place is worked out once, here, on the picture the
        // person sees; the whole numbers are the frame's input.
        const at = spot && p.place(spot);
        const analog = axes || at ? { axes, pointer: at && [...at, spot.down] } : null;
        p.step(b & ~mask, resetPressed, analog);
        // The frames as they were played, for the checks: a frames file
        // `run=` plays again.
        if (keeps) inputs.push([b & ~mask, resetPressed, analog]);
        resetPressed = false;
      }
      frame += 1;
      if (boardSound) playBoard(slow === 1);
      else if (slow === 1) play();
      t.hashes.push(p.hash());
      sh?.after();
      // A scene's start rule fired on this frame: the scene plays from
      // the next frame of the browser, and no further game frame runs.
      if (sceneStarts) {
        const due = p.sceneDue();
        if (due && startScene(due, true)) {
          acc = 0;
          break;
        }
      }
    }
    draw();
    if (!("first-frame" in t.marks)) requestAnimationFrame(() => mark("first-frame"));
    requestAnimationFrame(loop);
  };
  draw();
  requestAnimationFrame(loop);
}

// The shell's settings file (gp_present::shell::Settings::parse): a line
// not there is the default, so Keep high scores is on unless turned off.
function parseShellSettings(s) {
  // The sound offset in ms, -50 to 400: null until it is first set.
  const ms = /^sound_offset\s*=\s*(-?\d+)\s*$/m.exec(s);
  return {
    sound_offset: ms ? Math.min(400, Math.max(-50, Number(ms[1]))) : null,
    console_only: /^console_only\s*=\s*true\s*$/m.test(s),
    quick_buttons: /^quick_buttons\s*=\s*true\s*$/m.test(s),
    keep_scores: !/^keep_scores\s*=\s*false\s*$/m.test(s),
  };
}

// The runtime shell for keyboard and gamepad play (docs/shell.md): slots,
// the autosave, rewind and the preview's own options, on the standard's
// shared parts. A slot holds a save record (gp_save_record) with a stamp of
// when it was saved beside it, kept by the shell's storage (storage.js, the
// WIT's interface over IndexedDB) under the standard's names (slotName,
// whenName), and is put back with gp_load_record; the rewind ring is the
// module's (gp_ring_*). The settings screen's Saves line lists the slots
// (gp_settings_saves) and hands back what the player asked of one, which
// `slotAsked` does here. A load or a rewind steps on exactly as the game
// would have from there; nothing here changes what a step does.
//
// `host` is the page's: `restartIn(name)` starts the game again from
// power-on in another mode, and `closeLoaded()` closes the settings screen
// after a load from it.
// "What is this?" on the public page (scripts/web/public/what-is-this.js):
// what the model draws at a spot of the game's picture, given as fractions
// of the canvas (0 at its left or top, 1 at its right or bottom), from the
// module's scene and state of the frame shown. Every way of drawing (the
// pixel look, a large-art look, an arcade board's picture) covers the
// scene's window with the canvas, so a fraction is a place in the window.
// `slop` is how far in game pixels a body's picture may be from the spot
// and still count, for a finger. It answers the spot in the world's pixels
// and in the HUD's, and each body drawn there, nearest and then topmost
// first: its kind, its place and facing from the state, and its picture's
// box in the same fractions, for the page to draw around it.
function spotAt(p, pics, cfg, fx, fy, slop = 0) {
  const s = p.scene();
  const st = p.state();
  const [vl, vt, vw, vh] = cfg.visible;
  const [cx, cy] = s.camera;
  const win = s.window ?? { x: cx + vl, y: cy + vt, w: vw, h: vh, hud: [cx, cy] };
  // The pixel look's canvas is the window's width by the view's height,
  // its world drawn `u` screen pixels to a unit and its HUD at 1.
  const u = cfg.board_unit ?? 1;
  const [px, py] = [fx * win.w, fy * vh];
  const [wx, wy] = [px / u + win.x, py / u + win.y];
  const layer = (i) => (s.behind?.[i] ? 0 : s.front?.[i] ? 2 : 1);
  const order = s.order ?? s.bodies.map((_, i) => i);
  const hits = [];
  order.forEach((i, at) => {
    const d = s.bodies[i];
    const b = st.bodies[i];
    const img = d && pics[d[0]];
    if (!b || !img) return;
    const [, x, y] = d;
    const [w, h] = [img.width, img.height];
    const off = Math.hypot(Math.max(x - wx, 0, wx - (x + w)), Math.max(y - wy, 0, wy - (y + h)));
    if (off > slop) return;
    const [kind, bx, by, left, alive] = b;
    hits.push({
      body: i,
      kind,
      x: bx,
      y: by,
      facing: left ? "left" : "right",
      alive,
      off,
      top: layer(i) * 1e6 + at,
      box: [((x - win.x) * u) / win.w, ((y - win.y) * u) / vh, (w * u) / win.w, (h * u) / vh],
    });
  });
  hits.sort((a, b) => a.off - b.off || b.top - a.top);
  return { frame: st.frame, level: st.level, camera: st.camera, world: [Math.floor(wx), Math.floor(wy)], hud: [Math.floor(px - (win.hud[0] - win.x)), Math.floor(py - (win.hud[1] - win.y))], hits };
}

// The art files a large-art look's frame (Preview::artFrame) draws in a
// box of fractions of the canvas, topmost first, each with its box in the
// same fractions. The frame's places are sixteenths of a game pixel from
// the window's corner, and the canvas covers the window.
function artUnder(a, [fx, fy, fw, fh]) {
  if (!a) return [];
  const [W, H] = a.size;
  const [bx, by, bw, bh] = [fx * W * 16, fy * H * 16, fw * W * 16, fh * H * 16];
  const out = [];
  for (const [src, x, y, w, h] of a.draws) {
    if (src[0] !== "art" && src[0] !== "part") continue;
    if (x < bx + bw && x + w > bx && y < by + bh && y + h > by) out.push({ file: src[1], box: [x / 16 / W, y / 16 / H, w / 16 / W, h / 16 / H] });
  }
  return out.reverse();
}

// The file of the art drawn over a box the most, or null.
function mostOver(art, [x, y, w, h]) {
  let best = null;
  let most = 0;
  for (const a of art) {
    const [ax, ay, aw, ah] = a.box;
    const o = Math.max(0, Math.min(x + w, ax + aw) - Math.max(x, ax)) * Math.max(0, Math.min(y + h, ay + ah) - Math.max(y, ay));
    if (o > most) [best, most] = [a.file, o];
  }
  return best;
}

function shell(p, cfg, canvas, profileNow, host) {
  const ls = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();
  const lsGet = (k) => {
    try {
      return ls?.getItem(k) ?? null;
    } catch {
      return null;
    }
  };
  const lsSet = (k, v) => {
    try {
      ls?.setItem(k, v);
    } catch {
      // Storage full or blocked: the setting just isn't kept.
    }
  };
  const lsDel = (k) => {
    try {
      ls?.removeItem(k);
    } catch {
      // Blocked: nothing was kept there.
    }
  };
  const game = cfg.model ?? cfg.title;
  // The preview's own options (scale, widescreen, flash dimming, mute) are
  // kept by the game, so a page update keeps them (2026-11-05). Before,
  // they were kept by the build's digest, `gp-shell:<digest>:`, and every
  // update lost them: such a key is read once, moved and removed.
  const oldKey = (k) => `gp-shell:${cfg.spec_digest ?? cfg.title}:${k}`;
  const key = (k) => `gp-view:${game}:${k}`;
  const get = (k) => {
    const v = lsGet(key(k));
    if (v !== null) return v;
    const old = lsGet(oldKey(k));
    if (old !== null) {
      lsSet(key(k), old);
      lsDel(oldKey(k));
    }
    return old;
  };
  const set = (k, v) => lsSet(key(k), v);
  const b64 = (bytes) => btoa(Array.from(bytes, (c) => String.fromCharCode(c)).join(""));
  const unb64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  // A save record from a profile and a state (gp_sim::save, version 2), for
  // a slot kept before records: "GPSV", the version, then the model's name,
  // the digest and the profile, each a u16 length and UTF-8, then the state.
  const record = (digest, profile, state) => {
    const parts = [game, digest, profile].map((x) => enc.encode(x));
    const out = new Uint8Array(8 + parts.reduce((n, x) => n + 2 + x.length, 0) + state.length);
    const v = new DataView(out.buffer);
    out.set(enc.encode("GPSV"), 0);
    v.setUint32(4, 2, true);
    let at = 8;
    for (const x of parts) {
      v.setUint16(at, x.length, true);
      out.set(x, at + 2);
      at += 2 + x.length;
    }
    out.set(state, at);
    return out;
  };
  // The shell's own settings (gp_present::shell::Settings), as their file
  // holds them: Console only, the quick save buttons, and Keep high scores
  // (on unless the file turns it off).
  const parseShell = parseShellSettings;
  const shellText = (s) =>
    `console_only = ${s.console_only}\nquick_buttons = ${s.quick_buttons}\nkeep_scores = ${s.keep_scores}\n` + (s.sound_offset === null ? "" : `sound_offset = ${s.sound_offset}\n`);
  let settings = parseShell("");
  // The sound offset (docs/controls.md, "The sound offset"): this
  // device's, handed to the game's sound, which plays a song that follows
  // its counter that far ahead. `offsetKept` once the file has one.
  let offsetKept = false;
  const applyOffset = () => host.soundOffset?.(settings.sound_offset ?? 0);
  // Each binding's need of those settings, from the table.
  const needs = new Map(BINDINGS.map((b) => [b.action, b.needs]));
  const allowed = (act) => {
    const n = needs.get(act) ?? "always";
    if (n === "not-console-only") return !settings.console_only;
    if (n === "quick-buttons") return settings.quick_buttons && !settings.console_only;
    return true;
  };
  // The slots and their stamps by storage name, read once the storage
  // opens; a save is kept here at once and written behind.
  const kept = new Map();
  let files = null;
  let writes = Promise.resolve();
  // High scores (gp_present::shell::kept, docs/shell.md "High scores"):
  // the storage name of the model's kept counters (null when it keeps
  // none), and their values as last read or written. The game starts with
  // them before its first frame, each change is written, and a state put
  // back (a load, a rewind) gets them back, so none takes a score away.
  let keptName = p.keptFile();
  let scores = null;
  let ready = false;
  const powerOn = () => {
    if (!keptName) return;
    if (settings.keep_scores && scores !== null) p.keptLoad(scores);
    scores = p.keptText();
  };
  const scoresBack = () => {
    if (keptName && settings.keep_scores && scores !== null) p.keptLoad(scores);
  };
  const keepScores = () => {
    if (!keptName || !settings.keep_scores) return;
    const now = p.keptText();
    if (now === scores) return;
    scores = now;
    void keep(keptName, enc.encode(now)).catch((e) => say(`High scores not kept: ${e?.message ?? e}`));
  };
  t.scores = () => (keptName ? p.keptText() : null);
  const opened = openStorage(game)
    .then(async (s) => {
      // Slots kept in localStorage before the shell's storage are moved
      // into it, and their keys removed: a record by game (`gp-save:`,
      // 2026-11-04 to 2026-11-05), or the state and profile as JSON by
      // the build's digest (`gp-shell:`, before 2026-11-04), which becomes
      // a record when it is of this page's build and of the mode played.
      let moved = 0;
      for (let n = 1; n <= QUICK_SLOTS; n++) {
        const byGame = `gp-save:${game}:slot${n}`;
        const rec = lsGet(byGame);
        const json = cfg.spec_digest ? lsGet(oldKey(`slot${n}`)) : null;
        let bytes = rec ? unb64(rec) : null;
        if (!bytes && json) {
          const { profile: was, state } = JSON.parse(json);
          if (was === profileNow()) bytes = record(p.specDigest(), was, unb64(state));
        }
        if (!bytes) continue;
        // A slot already in the storage was saved later: it stays.
        if ((await s.read(slotName(n))) === null) {
          await s.write(slotName(n), bytes);
          moved++;
        }
        if (rec) lsDel(byGame);
        if (json) lsDel(oldKey(`slot${n}`));
      }
      t.movedSlots = moved;
      for (const name of await s.list("saves/")) {
        if (!kept.has(name)) kept.set(name, await s.read(name));
      }
      const shellFile = await s.read(SHELL_SETTINGS);
      if (shellFile) settings = parseShell(text.decode(shellFile));
      offsetKept = settings.sound_offset !== null;
      applyOffset();
      // The high scores this browser keeps, read with Keep high scores on
      // only (off, nothing is read or written).
      if (keptName && settings.keep_scores) {
        const b = await s.read(keptName);
        if (b) scores = text.decode(b);
      }
      files = s;
      return s;
    })
    .catch(() => null)
    .finally(() => {
      // The game starts with them, before its first frame: the loop holds
      // until the storage is read (`waiting`).
      powerOn();
      ready = true;
    });
  const keep = (name, bytes) =>
    (writes = writes
      .then(() => opened)
      .then((s) => {
        if (!s) throw new Error("this browser keeps no files for the page");
        return bytes === null ? s.delete(name) : s.write(name, bytes);
      }));
  const slotBytes = (n) => kept.get(slotName(n)) ?? null;
  const stamp = (n) => {
    const w = kept.get(whenName(n));
    return w ? Number(text.decode(w)) : null;
  };
  const rate = cfg.frame_rate[0] / cfg.frame_rate[1];
  const can = p.stateBytes() !== null && p.ringReset(cfg.frame_rate[0], cfg.frame_rate[1]);
  // Slots need a module that writes save records (2026-11-04); rewind
  // needs the module's ring (2026-11-05).
  const canSave = can && p.saveRecord(profileNow()) !== null;
  // The line under the picture (preview.css draws it). A page that holds
  // this frame and shows the keys itself opens it with `keys=page` (the
  // public page: its legend and its ALL KEYS button): the line then holds
  // only what was just said, in larger letters, and the page is told the
  // layout the game plays in ({gp: "keys", layout}).
  const pageKeys = parent !== window && new URLSearchParams(location.search).get("keys") === "page";
  document.documentElement.classList.toggle("held", pageKeys);
  const bar = document.createElement("div");
  bar.className = "key-hint";
  canvas.after(bar);
  const canView = p.view("");
  const slots = [1, 2, 3, 4];
  const saveKeys = keySpan(slots.map((n) => `save-${n}`));
  const loadKeys = keySpan(slots.map((n) => `load-${n}`));
  const muteKeys = keySpan(["pulse1", "pulse2", "triangle", "noise", "dmc"].map((c) => `mute-${c}`));
  const gameKeys = takenKeys();
  const fullKey = keySpan(["fullscreen"]);
  const analogRows = inputRows(cfg.input, LAYOUT, cfg.hints);
  const analogLines = analogRows.map(inputLine);
  const help = () =>
    (analogLines.length ? `${analogLines.join(", ")}, ` : "") +
    (gameKeys.length ? `${gameKeys.join(", ")}, ` : "") +
    (!can
      ? "F8 scale (this gp_web.wasm has no gp_state; rebuild it for saves and rewind)"
      : settings.console_only
        ? "Console only: no saves or rewind, F8 scale"
        : `${canSave ? [saveKeys && `${saveKeys} save`, loadKeys && `${loadKeys} load`].filter(Boolean).map((x) => `${x}, `).join("") : ""}hold Backspace to rewind, F8 scale${settings.quick_buttons && canSave ? ", RB quick save, LB quick load" : ""}`) +
    (canView ? `, F9 widescreen, F10 dim flashes${muteKeys ? `, ${muteKeys} mute a channel` : ""}` : "") +
    (fullKey ? `, ${fullKey} full screen` : "") +
    ", F2 pause, F3 one frame, F4 slow motion" +
    (p.hasSettings() ? ", Esc settings" : "");
  // The hint, for the checks.
  t.keyHint = help;
  // The same keys as a list, for a page that shows them itself (the public
  // page's ALL KEYS): groups of rows, each a name, its keys (the game's own
  // as their codes, the shell's as the hint writes them) and a word on how
  // (`how`: hold, or controller). A group may end in a note.
  const row = (name, keys, how = "") => ({ name, keys, how });
  const buttonName = (n) => (n === "button" ? "Action" : n.charAt(0).toUpperCase() + n.slice(1).replace(/^ane(\d)$/, "ane $1"));
  t.keys = () => {
    const names = LAYOUT.names ?? NES;
    // A button the model says the use of has its words after its name.
    const said = (n) => (cfg.hints?.[n] ? `${buttonName(n)}: ${cfg.hints[n]}` : buttonName(n));
    const play = LAYOUT.keys.map((ks, bit) => row(said(names[bit] ?? `button ${bit + 1}`), ks.join(", "))).filter((r) => r.keys);
    for (const r of analogRows) if (r.keys.length && !r.button) play.push(row(`${buttonName(r.control)}: ${r.does}`, r.keys.join(", ")));
    if (p.hasSettings()) play.push(row("Settings", "Escape"));
    const saves = [];
    if (can && !settings.console_only) {
      if (canSave && saveKeys) saves.push(row("Save to a slot", saveKeys));
      if (canSave && loadKeys) saves.push(row("Load a slot", loadKeys));
      saves.push(row("Rewind", "Backspace", "hold"));
      if (settings.quick_buttons && canSave) saves.push(row("Quick save", "RB", "controller"), row("Quick load", "LB", "controller"));
    }
    const picture = [row("Scale", "F8")];
    if (canView) {
      picture.push(row("Widescreen", "F9"), row("Dim flashes", "F10"));
      if (muteKeys) picture.push(row("Mute a channel", muteKeys));
    }
    if (fullKey) picture.push(row("Full screen", fullKey));
    return [
      { name: "Play", rows: play },
      { name: "Saves", rows: saves, note: !can ? "This game's build has no saves or rewind." : settings.console_only ? "Console only is on: no saves or rewind." : "" },
      { name: "Picture and sound", rows: picture },
      { name: "Time", rows: [row("Pause", "F2"), row("One frame", "F3"), row("Slow motion", "F4")] },
    ];
  };
  const rowButtons = touchRow(cfg.touch, LAYOUT).map((b) => b.button);
  if (pageKeys) parent.postMessage({ gp: "keys", layout: LAYOUT.id, ...(cfg.hints ? { hints: cfg.hints } : {}), ...(rowButtons.length ? { touch: rowButtons } : {}), ...(analogLines.length ? { input: analogLines } : {}) }, location.origin);
  // Picture and sound options, kept per game.
  const wides = ["off", "16:10", "16:9"];
  const channels = ["pulse1", "pulse2", "triangle", "noise", "dmc"];
  let wide = wides.includes(get("wide")) ? get("wide") : "off";
  let dim = get("dim") === "1";
  const muted = new Set((get("mute") ?? "").split("+").filter((c) => channels.includes(c)));
  const applyView = () => {
    if (!canView) return;
    p.view(`wide=${wide},dim=${dim ? "on" : "off"},mute=${[...muted].join("+")}`);
  };
  applyView();
  // Practice tools that only change the pace (docs/generator.md, "Practice
  // tools"): F2 holds the tick, F3 lets one through while held, F4 steps
  // the speed through full, 1/2 and 1/4. Hitboxes and level select's menu
  // are not here (level select is the page's `level=` parameter).
  const speeds = [1, 2, 4];
  let speed = 1;
  let halted = false;
  let advance = 0;
  let note = "";
  let noteUntil = 0;
  const say = (m) => {
    note = m;
    noteUntil = performance.now() + 2500;
  };
  // The page that embeds this holds the game while its "what is this?" is
  // asked ({gp: "hold", on}, of its own origin only), as F2 does.
  addEventListener("message", (e) => {
    const m = e.data;
    if (e.origin !== location.origin || !m || m.gp !== "hold") return;
    halted = !!m.on;
    say(halted ? "Paused" : "Playing");
  });
  // Full screen (the standard Fullscreen API). In the public page's frame
  // (a frame of this page's own site) the frame itself is what fills the
  // screen, asked of the page that holds it: a press in here and a click on
  // that page's button both count there as the person's own act, which a
  // browser wants before it grants full screen. Opened alone, or in a frame
  // of another site, this page's own document is asked, and such a frame
  // needs allow="fullscreen".
  const fullEl = window.frameElement ?? document.documentElement;
  const fullDoc = fullEl.ownerDocument;
  const isFull = () => fullDoc.fullscreenElement === fullEl;
  let leftFullAt = -Infinity;
  const show = () => {
    // In full screen the line is laid over the picture's foot, so it holds
    // what was just said and nothing else; the same on a page that shows
    // the keys itself.
    bar.textContent = note && performance.now() < noteUntil ? note : isFull() || pageKeys ? "" : help();
  };
  const frameOf = (bytes) => Number(new DataView(bytes.buffer, bytes.byteOffset).getBigUint64(8, true));
  const time = (f) => {
    const s = Math.floor(f / rate);
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  };
  const modeTitle = (m) => (m.includes("+") ? "Custom" : m.charAt(0).toUpperCase() + m.slice(1).replace(/[_=]/g, " "));
  const label = (n) => (n === AUTOSAVE_SLOT ? "Resume" : `slot ${n}`);
  // Scale: whole multiples of the window's size, then fit the page.
  const scales = [1, 2, 3, 4, "fit"];
  // A kept scale wins; else the page's `scale=` (the public page asks for
  // fit), else 1x.
  const asked = get("scale") ?? new URLSearchParams(location.search).get("scale");
  // With the game's own buttons on a touch screen, fit: a phone is
  // narrower than the picture at 1x.
  let scale = scales.includes(asked) ? asked : Number(asked) || (document.querySelector(".touch-row:not([hidden])") ? "fit" : 1);
  const applyScale = () => {
    // The window's width follows the canvas's, wider with widescreen.
    const [w, h] = [Math.round((cfg.window[0] * canvas.width) / (canvas.gpScale ?? 1) / cfg.visible[2]), cfg.window[1]];
    let k = scale;
    // The game's own buttons on a touch screen keep their row.
    const row = document.querySelector(".touch-row:not([hidden])")?.offsetHeight ?? 0;
    if (scale === "fit") k = Math.min((innerWidth - 16) / w, (innerHeight - 40 - row) / h);
    // Full screen: as large as the screen takes, whatever F8 is at, with no
    // room kept for the line under the picture.
    if (isFull()) k = Math.min(innerWidth / w, (innerHeight - row) / h);
    canvas.style.width = `${Math.floor(w * k)}px`;
    canvas.style.height = `${Math.floor(h * k)}px`;
  };
  addEventListener("resize", applyScale);
  canvas.addEventListener("gp-resize", applyScale);
  applyScale();
  const fullName = fullKey ? `${fullKey} or Esc` : "Esc";
  const toggleFull = () => {
    if (isFull()) {
      fullDoc.exitFullscreen().catch(() => {});
      return;
    }
    if (typeof fullEl.requestFullscreen !== "function" || fullDoc.fullscreenEnabled === false) {
      say("Full screen isn't available here: this browser, or the page this game is framed in, doesn't allow it");
      return;
    }
    Promise.resolve(fullEl.requestFullscreen({ navigationUI: "hide" })).catch((e) => say(`Full screen was refused: ${e?.message ?? e}`));
  };
  // The page's `full` class centres the picture on black (preview.css).
  const fullChanged = () => {
    const on = isFull();
    // Something else on the holding page changed: nothing of this game's.
    if (on === document.documentElement.classList.contains("full")) return;
    if (!on) leftFullAt = performance.now();
    document.documentElement.classList.toggle("full", on);
    applyScale();
    // The keys stay the game's.
    window.focus();
    say(on ? `Full screen: ${fullName} leaves it` : "Left full screen");
  };
  fullDoc.addEventListener("fullscreenchange", fullChanged);
  fullScreen = {
    toggle: toggleFull,
    // An Esc pressed in full screen, or just after it ended (the page is
    // told of the end a moment after it), left it.
    escaped: () => isFull() || document.documentElement.classList.contains("full") || performance.now() - leftFullAt < 300,
  };
  // The page that embeds this has a Full screen button ({gp: "fullscreen"},
  // of its own origin only), as its Settings button has its message.
  addEventListener("message", (e) => {
    if (e.origin === location.origin && e.data && e.data.gp === "fullscreen") toggleFull();
  });
  t.fullScreen = isFull;
  show();
  // The slot the quick save buttons use: the last one saved or loaded.
  let lastSlot = 1;
  let persistAsked = false;
  // Saves the game into slot n (0 is the autosave, written quietly) with
  // the time it was saved. The player's first save asks the browser to
  // keep the saves for good (navigator.storage.persist()).
  const save = (n) => {
    const bytes = p.saveRecord(profileNow());
    const now = enc.encode(String(Math.floor(Date.now() / 1000)));
    kept.set(slotName(n), bytes);
    kept.set(whenName(n), now);
    void keep(slotName(n), bytes)
      .then(() => keep(whenName(n), now))
      .catch((e) => say(`${n === AUTOSAVE_SLOT ? "Autosave" : `Slot ${n}`} not kept: ${e?.message ?? e}`));
    if (n === AUTOSAVE_SLOT) return;
    lastSlot = n;
    if (!persistAsked) {
      persistAsked = true;
      t.persistAsked = true;
      void opened.then((s) => s?.persist()).then((v) => (t.persisted = !!v));
    }
    say(`Saved to slot ${n} at ${time(frameOf(p.stateBytes()))}`);
  };
  // Loads a save record; in another mode the game is started again in that
  // mode for this play first (the kept setting stays). Returns what was
  // said: null when it loaded.
  const loadBytes = async (bytes, what) => {
    let got = p.loadRecord(bytes, profileNow());
    let inMode = "";
    if (got.profile !== undefined) {
      const was = got.profile;
      if (!(await host.restartIn(was))) return `${what} is in ${modeTitle(was)}, which this game can't start in`;
      got = p.loadRecord(bytes, profileNow());
      inMode = `, in ${modeTitle(was)}`;
    }
    if (got.refused !== undefined) return got.refused;
    if (got.profile !== undefined) return `${what} is in ${modeTitle(got.profile)}`;
    p.ringClear();
    scoresBack();
    say(`Loaded ${what}${inMode}, ${time(frameOf(p.stateBytes()))}`);
    return null;
  };
  // Loads slot n from a quick key; true when a state was put back now.
  const load = (n) => {
    const slot = slotBytes(n);
    if (!slot) {
      say(files || n > QUICK_SLOTS ? `Slot ${n} is empty` : `Slot ${n} is empty (the saves are still being read)`);
      return false;
    }
    lastSlot = n;
    const got = p.loadRecord(slot, profileNow());
    if (got.profile !== undefined) {
      void loadBytes(slot, `slot ${n}`).then((m) => m && say(m));
      return false;
    }
    if (got.refused !== undefined) {
      say(got.refused);
      return false;
    }
    p.ringClear();
    say(`Loaded slot ${n}, ${time(frameOf(p.stateBytes()))}`);
    return true;
  };
  // The quick save buttons and rewind's trigger on any gamepad: pressed
  // since the last look, and held.
  const padWas = new Set();
  const padActions = () => {
    const out = [];
    let rewind = false;
    const quick = [
      ["quick-save", BINDINGS.find((b) => b.action === "quick-save")?.standard ?? []],
      ["quick-load", BINDINGS.find((b) => b.action === "quick-load")?.standard ?? []],
    ];
    // A trigger the game reads is the game's: Backspace rewinds.
    const theirs = new Set([cfg.input?.axes?.left_trigger !== undefined && 6, cfg.input?.axes?.right_trigger !== undefined && 7]);
    const rw = BINDINGS.filter((b) => b.action === "rewind").flatMap((b) => b.standard).filter((i) => !theirs.has(i));
    for (const g of navigator.getGamepads?.() ?? []) {
      if (!g || !g.connected) continue;
      if (rw.some((i) => g.buttons[i]?.pressed)) rewind = true;
      for (const [act, ix] of quick) {
        for (const i of ix) {
          const id = `${g.index}:${i}`;
          const on = !!g.buttons[i]?.pressed;
          if (on && !padWas.has(id)) out.push(act);
          if (on) padWas.add(id);
          else padWas.delete(id);
        }
      }
    }
    return { out, rewind };
  };
  t.shellSettings = () => ({ ...settings });
  // What the page's checks set the offset to, as the screen's close does.
  t.soundOffset = (ms) => {
    settings = parseShell(shellText({ ...settings, sound_offset: ms }));
    offsetKept = true;
    applyOffset();
    return settings.sound_offset;
  };
  t.lastSlot = () => lastSlot;
  return {
    say,
    // The storage, once open, for the page's checks.
    storage: () => opened,
    // Every write handed to the storage, done.
    written: () => writes,
    // The game started again from power-on in new settings: the ring is
    // of the old game, and the module's options went with it.
    restarted(m) {
      if (can) p.ringReset(cfg.frame_rate[0], cfg.frame_rate[1]);
      applyView();
      if (m) say(m);
      show();
    },
    // The settings screen's shell lines and Saves line, as it opens.
    // The sound offset's first value, once the sound runs: what the
    // browser says its output takes (`ms`, null where it doesn't say),
    // unless one is kept already.
    firstOffset(ms) {
      if (!ready) return false;
      if (offsetKept) return true;
      offsetKept = true;
      settings = parseShell(shellText({ ...settings, sound_offset: ms ?? 0 }));
      void keep(SHELL_SETTINGS, enc.encode(shellText(settings))).catch(() => {});
      applyOffset();
      return true;
    },
    fillScreen() {
      if (!p.hasSaves()) return;
      // A game with sound lists the offset, at 0 until it is first set.
      if (host.hasSound && settings.sound_offset === null) settings = { ...settings, sound_offset: 0 };
      p.settingsShell(shellText(settings));
      if (!canSave) return;
      const slots = [];
      for (let n = AUTOSAVE_SLOT; n <= QUICK_SLOTS; n++) slots.push([n, slotBytes(n), stamp(n)]);
      p.settingsSaves(slots, profileNow(), Math.floor(Date.now() / 1000), cfg.frame_rate, !!files);
    },
    // The screen closed: the shell's settings chosen on it are kept.
    screenClosed() {
      const chosen = p.hasSaves() ? p.settingsShellChosen() : null;
      if (chosen === null || chosen === shellText(settings)) return;
      const was = settings;
      settings = parseShell(chosen);
      void keep(SHELL_SETTINGS, enc.encode(chosen)).catch(() => {});
      if (settings.sound_offset !== was.sound_offset) {
        offsetKept = true;
        applyOffset();
        say(`Sound offset ${settings.sound_offset} ms`);
      } else if (settings.console_only !== was.console_only) say(settings.console_only ? "Console only: saves, loads and rewind are off" : "Saves, loads and rewind are on again");
      else if (settings.keep_scores !== was.keep_scores) say(settings.keep_scores ? "High scores are kept in this browser" : "High scores aren't kept: nothing is written");
      else say(settings.quick_buttons ? "Quick save buttons on: RB saves, LB loads" : "Quick save buttons off");
      show();
    },
    // What the player asked of a slot on the settings screen: [what, n].
    async slotAsked([what, n]) {
      const tell = (m) => {
        if (host.screenOpen()) p.settingsSay(m);
        else say(m);
      };
      const refresh = () => {
        if (host.screenOpen()) this.fillScreen();
      };
      try {
        if (what === "calibrate") {
          // Find the sound offset by ear: the page plays the clicks and
          // counts the presses (`calibrate` in main).
          const refused = host.calibrate?.() ?? "This page plays no sound";
          tell(refused ?? "Press any key or button on each click you hear: 0 of 8");
        } else if (what === "scores") {
          // Clear high scores: out of the storage, and the game's back at
          // their starts.
          if (!keptName) return tell("This game keeps no high scores");
          p.keptClear();
          scores = p.keptText();
          await keep(keptName, null);
          tell("High scores cleared");
        } else if (what === "save") {
          save(n);
          refresh();
          tell(`Saved to slot ${n}`);
        } else if (what === "delete") {
          kept.delete(slotName(n));
          kept.delete(whenName(n));
          if (lastSlot === n) lastSlot = 1;
          await keep(slotName(n), null);
          await keep(whenName(n), null);
          refresh();
          tell(`${n === AUTOSAVE_SLOT ? "Resume" : `Slot ${n}`} deleted`);
        } else if (what === "download") {
          await writes;
          const s = await opened;
          if (!s || !slotBytes(n)) throw new Error(`slot ${n} is empty`);
          const file = exportName(game, n);
          await s.export(slotName(n), file);
          t.downloaded = file;
          tell(`${n === AUTOSAVE_SLOT ? "Resume" : `Slot ${n}`} downloaded as ${file}`);
        } else if (what === "load" || what === "file") {
          let bytes = what === "load" ? slotBytes(n) : null;
          let name = what === "load" ? label(n) : null;
          if (what === "file") {
            const s = await opened;
            const picked = s ? await s.import() : null;
            if (!picked) return tell("No file chosen");
            bytes = picked.bytes;
            name = picked.fileName;
          }
          if (!bytes) return tell(`${name} is empty`);
          const refused = await loadBytes(bytes, name);
          if (refused) return tell(refused);
          if (what === "load" && n !== AUTOSAVE_SLOT) lastSlot = n;
          host.closeLoaded();
        }
      } catch (e) {
        tell(`Not done: ${e?.message ?? e}`);
      }
    },
    // Before a step: the keys, then rewind. True when a state was put
    // back, so this tick doesn't step.
    before() {
      let back = false;
      const pads = padActions();
      const acts = pressed.splice(0).map(({ code, shift }) => shellAction(code, shift) ?? shellAction(code, false));
      for (const act of [...acts, ...pads.out]) {
        // A key with Shift held does what it does alone unless the table
        // gives Shift+key its own action (Shift+1 saves).
        if (!act || !allowed(act)) continue;
        if (act === "scale") {
          scale = scales[(scales.indexOf(scale) + 1) % scales.length];
          set("scale", String(scale));
          applyScale();
          say(`Scale ${scale === "fit" ? "fit" : `${scale}x`}`);
        }
        if (act === "widescreen" && canView) {
          wide = wides[(wides.indexOf(wide) + 1) % wides.length];
          set("wide", wide);
          applyView();
          say(`Widescreen ${wide}`);
        }
        if (act === "dim-flashes" && canView) {
          dim = !dim;
          set("dim", dim ? "1" : "0");
          applyView();
          say(`Flash dimming ${dim ? "on" : "off"}`);
        }
        if (act === "pause") {
          halted = !halted;
          say(halted ? "Paused, F3 plays one frame" : "Playing");
        }
        if (act === "frame" && halted) advance += 1;
        if (act === "slow") {
          speed = speeds[(speeds.indexOf(speed) + 1) % speeds.length];
          say(speed === 1 ? "Full speed" : `Slow motion, 1/${speed}`);
        }
        const ch = /^mute-(.+)$/.exec(act)?.[1];
        if (ch && channels.includes(ch) && canView) {
          if (muted.has(ch)) muted.delete(ch);
          else muted.add(ch);
          set("mute", [...muted].join("+"));
          applyView();
          say(`${ch} ${muted.has(ch) ? "muted" : "on"}`);
        }
        if (!canSave) continue;
        if (act === "quick-save") save(lastSlot);
        if (act === "quick-load" && load(lastSlot)) back = true;
        const [, what, n] = /^(save|load)-(\d+)$/.exec(act) ?? [];
        if (what === "save") save(Number(n));
        else if (what === "load" && load(Number(n))) back = true;
      }
      const rewinding = allowed("rewind") && (webKeys("rewind").some((k) => down.has(k)) || pads.rewind);
      if (!back && can && rewinding && p.ringBack()) back = true;
      show();
      if (back) {
        scoresBack();
        return "back";
      }
      if (halted) {
        if (advance === 0) return "hold";
        advance -= 1;
      }
      return false;
    },
    slow: () => speed,
    // After a step: keep the state for rewinding, and the autosave at each
    // level start (gp_present::shell::autosaves), into slot 0, "Resume".
    after() {
      if (can) p.ringNote();
      if (canSave && !settings.console_only && p.autosaveDue()) save(AUTOSAVE_SLOT);
      keepScores();
    },
    // Until the storage is read, the game holds at power-on, so it starts
    // with the high scores kept.
    waiting: () => !!keptName && !ready,
    // The game powered on again (a restart in new settings): the kept
    // high scores are put back before its first frame.
    poweredOn() {
      keptName = p.keptFile();
      powerOn();
    },
  };
}

// The embedded mode: the parent says which frame to show. Seeking back
// starts the model over from power-on, so a frame is always the same
// steps from the same start.
// The page that embeds this compares it with the original's whole frame
// (the view, 256 by 240 on the NES), so the visible part sits where it is
// in the view and the rows outside it stay black: drawn over the original,
// the two line up pixel for pixel.
function placeInView(canvas, visible, view) {
  const [vl, vt, vw, vh] = visible;
  const [w, h] = view;
  if (vl === 0 && vt === 0 && vw === w && vh === h) return;
  document.documentElement.style.height = "100%";
  Object.assign(document.body.style, { position: "relative", height: "100%", overflow: "hidden" });
  Object.assign(canvas.style, {
    position: "absolute",
    margin: "0",
    left: `${(vl / w) * 100}%`,
    top: `${(vt / h) * 100}%`,
    width: `${(vw / w) * 100}%`,
    height: `${(vh / h) * 100}%`,
  });
}

// `scenes`: the look's scenes for the watched model (scene-play.js's
// controlScenes), or null where none plays. `place`: the record of the build
// before that this one takes (startPlace), which free play asked for with
// `{gp: "frames", place: true}` starts from.
function control(p, stills, bundle, lookNow, canvas, drawGame, profile, st, regions, game, sound, place = null, scenes = null) {
  // The watched model's sound (main's `steppedSound`): on by default, and
  // the page around the frame turns it off and on ({gp: "sound", on}).
  let soundOn = true;
  // Steps at most this many frames on are heard: a clip played at the
  // game's speed and live play come a frame or a few at a time. A seek
  // further on, or back, steps the board with nothing heard.
  const HEARD_STEPS = 4;
  // The settings screen over the picture while the parent has it open.
  const draw = (pl = p) => {
    drawGame(pl);
    if (pl === p) st?.draw();
  };
  canvas.style.width = "100%";
  canvas.style.height = "auto";
  document.body.style.background = "#000";
  let steps = [];
  // The state the steps start from: power-on, or one loaded (the
  // original's, translated), so frame n is always n steps from it.
  let start = null;
  // Whether free play starts from `place`, not from power-on.
  let placed = false;
  // The original's random draws from that start ({base, lines}), given to
  // the model at every start again, so a seek back takes the same ones.
  let draws = null;
  // A model and the frame it's at: the one watched, and the one stills are taken on.
  const watched = { p, at: 0 };
  const still = { p: stills, at: 0 };
  // High scores (docs/shell.md, "High scores"): free play from power-on,
  // `{gp: "frames", kept: true}`, starts with the ones this browser keeps
  // for the game, and each change the watched model makes is written. The
  // values read are given at every start again, so a seek back plays the
  // same steps from the same start. A clip ({gp: "load-state"}, or frames
  // without `kept`) never reads or writes them.
  const keptName = p.keptFile();
  let keptP = null;
  let keptStart = null;
  let keptOut = null;
  let keptWritten = null;
  const openKept = () =>
    (keptP ??= openStorage(game)
      .then(async (s) => {
        const sf = await s.read(SHELL_SETTINGS);
        if (!parseShellSettings(sf ? text.decode(sf) : "").keep_scores) return { s, on: false, text: null };
        const b = await s.read(keptName);
        return { s, on: true, text: b ? text.decode(b) : null };
      })
      .catch(() => null));
  const writeKept = () => {
    if (!keptOut?.on) return;
    const now = watched.p.keptText();
    if (now === keptWritten) return;
    keptWritten = now;
    void keptOut.s.write(keptName, enc.encode(now)).catch(() => {});
  };
  const reset = (m) => {
    m.p.load(bundle);
    // The game's regions, which the module keeps from load to load.
    if (m.p !== p && regions?.length && !m.regionsGiven) m.regionsGiven = m.p.setRegions(regions);
    const look = lookNow();
    m.p.loadPresent(look.present);
    loadBoard(bundle);
    // The board opened again forgets the look's art: given it again, as a
    // restart does. (Until 2026-11-18 this read main's lookArt, which
    // isn't in scope here, so every start of a model in control mode threw.)
    if (look.art) {
      artHost(m.p).loadArt(look.art);
      // The scenes too, as a restart gives them: an arcade game's board,
      // which both models share, forgets them with each loadArt, and one
      // a rule starts then has no frame and ends at once (the screen page,
      // 2026-12-08: the credits for one frame, after the stills model's
      // start loaded the board's art again).
      look.scenes?.();
      for (const [pic, s] of look.stages) if (s.rgba) m.p.artStage(pic, s.w, s.h, s.rgba);
    }
    // A gp_web.wasm built before draws takes none: the model rolls its own.
    if (draws && start && !m.p.setDraws(`gp-draws 0\n${draws.lines.join("")}`, draws.base)) draws = null;
    if (start) m.p.loadState(start);
    else if (placed) m.p.loadRecord(place, profile);
    else if (keptStart !== null) m.p.keptLoad(keptStart);
    m.at = 0;
    // Nothing drawn of it since (seek-draw.js).
    m.drawn = null;
    // The watched model starts again, and so does its board's sound.
    if (m === watched && sound) {
      sound.restart();
      if (start && sound.boots) bootSound();
    }
  };
  // A board's sound CPU does nothing until it has had the commands the
  // game sends as it powers on (the screen page's live play and its clips
  // start from a state past them: the board, never told to start, gave
  // only silence). So before a model that starts from a loaded state, the
  // still model plays the power-on with no button held and the board
  // hears its requests, with nothing heard; the still model then starts
  // again where the watched one does. The power-on leaves the board's turn
  // bit on latch 0 as it leaves it, not as the play before the state did:
  // the still model first steps from the state to see the bytes its first
  // sends write to latch 0, and after the boot the board is given the one
  // before them, so the game's first send is news to it (board-boot.js,
  // GitHub issue 258: a level's tune dropped, its effects heard).
  const BOOT_FRAMES = 240;
  const bootSound = () => {
    const from = start;
    reset(still);
    const sends = firstSends((i) => {
      const [b, r, n] = steps[i] ?? [0, 0];
      still.p.step(b, r, n);
      return still.p.soundRequests();
    });
    start = null;
    try {
      reset(still);
      for (let i = 0; i < BOOT_FRAMES; i++) {
        still.p.step(0, 0);
        sound.frame(false, still.p);
      }
      sound.send(alignTurn(sends, sound.latch(0)));
    } finally {
      start = from;
    }
    reset(still);
  };
  const clampFrame = (n) => Math.max(0, Math.min(Number(n) || 0, steps.length));
  const heardTo = (m, to) => m === watched && soundOn && to > m.at && to - m.at <= HEARD_STEPS;
  // `live`: frames the page around pushed as the person plays, after
  // which a scene's start rule is asked (never on a seek or a replay).
  // `heard`: whether the steps are heard, when a seek steps in two goes.
  const step = (m, n, live = false, heard = null) => {
    const to = clampFrame(n);
    if (to < m.at) reset(m);
    heard ??= heardTo(m, to);
    if (heard) sound?.wake();
    while (m.at < to) {
      const [b, r, n] = steps[m.at];
      m.p.step(b, r, n);
      m.at += 1;
      if (m !== watched) continue;
      sound?.frame(heard);
      // A scene's start rule fired on this frame: it plays, and the game
      // holds there. Frames pushed after it are the presses of a person
      // the scene now has: dropped, as the play page's loop drops them.
      if (live && scenes?.stepped(b)) {
        steps.length = m.at;
        break;
      }
      // A rule that fires on a replay (a seek, a model loaded again)
      // starts nothing.
      if (!live) scenes?.passed();
    }
  };
  // A jump draws the frame before the one it shows first, as playing
  // through does: an arcade board's sprites are drawn from the frame
  // drawn before (seek-draw.js, GitHub issue 276).
  const seek = (n, live = false) => {
    const to = clampFrame(n);
    const heard = heardTo(watched, to);
    seekDraw(watched, to, {
      stepTo: (f) => step(watched, f, live, heard),
      draw: () => draw(watched.p),
      // A scene started paints itself from the page around's next frame.
      stop: () => !!scenes?.playing,
    });
  };
  const tell = (m) => parent.postMessage(m, location.origin);
  // Messages that came while the kept high scores were read, handled in
  // order once they are.
  let held = null;
  const receive = (m) => {
    if (held) {
      held.push(m);
      return;
    }
    if (m.gp === "frames" && m.kept && keptName) {
      // Free play from power-on: the kept high scores are read first.
      held = [];
      void openKept().then((k) => {
        keptOut = k;
        keptStart = k?.on ? k.text : null;
        const after = held;
        held = null;
        handle(m, true);
        for (const x of after) receive(x);
      });
      return;
    }
    handle(m, false);
  };
  addEventListener("message", (e) => {
    const m = e.data;
    if (e.origin !== location.origin || !m || typeof m !== "object" || typeof m.gp !== "string") return;
    receive(m);
  });
  // `free`: this is free play's start, the kept high scores read.
  function handle(m, free) {
    try {
      if (m.gp === "frames" || m.gp === "load-state") {
        if (!free) {
          keptOut = null;
          keptStart = null;
        }
        placed = !!(m.gp === "frames" && m.place && place);
        start = m.gp === "load-state" ? Uint8Array.from(atob(m.state), (c) => c.charCodeAt(0)) : null;
        // Scenes start by their rules only in free play the page around
        // asked them for (the person playing the model alone).
        scenes?.started(m);
        draws = start && m.draws ? { base: Number(m.draws.base) || 0, lines: [String(m.draws.lines ?? "")] } : null;
        steps = parseFrames(m.text);
        reset(watched);
        reset(still);
        keptWritten = keptOut?.on ? watched.p.keptText() : null;
        seek(m.frame ?? 0);
        writeKept();
      } else if (m.gp === "seek") {
        seek(m.frame);
      } else if (m.gp === "push") {
        // The game holds while a scene plays.
        if (scenes?.playing) return;
        if (draws && m.draws) {
          // Into both models' scripts as they stand: the still one takes
          // them when it steps that far, as the watched one does now.
          draws.lines.push(String(m.draws));
          for (const x of [watched, still]) x.p.addDraws(String(m.draws));
        }
        for (const x of parseFrames(m.text)) steps.push(x);
        seek(steps.length, true);
        writeKept();
      } else if (m.gp === "bundle" || m.gp === "profile") {
        // The model changed (the refinement loop wrote new numbers into
        // the run's bundle), or another physics profile was chosen: load
        // it and show the same frame again, the same steps from the same
        // start.
        const next = m.gp === "profile" ? String(m.name ?? "retro") : profile;
        fetchBundle(next, watched.p)
          .then((b) => {
            bundle = b;
            profile = next;
            const at = watched.at;
            reset(watched);
            reset(still);
            seek(at);
            tell(m.gp === "profile" ? { gp: "profile", name: profile, frame: watched.at } : { gp: "bundle", frame: watched.at });
          })
          .catch((err) => tell({ gp: "error", message: String(err) }));
        return;
      } else if (m.gp === "theme") {
        // The parent picks a look: drawn from the next frame, no restart.
        st?.looks?.apply(String(m.id)).then(() => {
          draw(watched.p);
          tell({ gp: "theme", id: st.looks.current });
        });
        return;
      } else if (m.gp === "settings") {
        // The parent opens the screen and hands it keys; on a close it
        // keeps the setting and starts the rebuild again in it.
        if (!st) throw new Error("this preview's gp_web.wasm has no settings screen; rebuild it");
        const code = SETTINGS_NAMES.indexOf(String(m.key));
        if (code < 0) return;
        if (!st.open) {
          if (code !== 6) return;
          st.show(typeof m.profile === "string" ? m.profile : profile);
          tell({ gp: "settings", open: true });
        } else {
          const r = st.key(code);
          if (r?.closed) {
            if (r.theme && r.theme !== st.shown) void st.looks?.apply(r.theme);
            else if (r.scale) st.looks?.scale?.(r.scale);
            tell({ gp: "settings", open: false, profile: r.profile, restart: r.restart, theme: r.theme, scale: r.scale });
            // A scene chosen on its line plays now; one with new switches
            // too waits for the model the page around starts again.
            if (r.scene && !r.restart && scenes?.chosen(r.scene)) return;
          }
        }
        draw(watched.p);
        return;
      } else if (m.gp === "scene-frame") {
        // One frame the page around drew while a scene plays: painted on
        // the canvas it copies.
        scenes?.frame(m, performance.now());
        return;
      } else if (m.gp === "under") {
        // What is under a box the person pointed at on the page around
        // (point and tell, GitHub issue 211), at the frame shown, in the
        // look shown.
        tell({ gp: "under", id: m.id, at: watched.at, look: st?.looks?.current ?? null, ...(t.under?.(m.box ?? [0, 0, 0, 0]) ?? { hits: [], art: [] }) });
        return;
      } else if (m.gp === "played") {
        // The frames the watched model played from its start, for the page
        // around to keep (a report from play, a video of it): a frames file
        // `run=` plays again. A scene's dropped presses are not in it. Null
        // for a game that went on from `place`, which `run=` can't.
        tell({ gp: "played", id: m.id, text: placed ? null : framesText(steps.slice(0, watched.at)), kept: !placed && keptStart !== null, from: start ? "state" : placed ? "place" : "power-on" });
        return;
      } else if (m.gp === "sound") {
        // The parent turns the watched model's sound off or on; the board
        // is stepped all the same, so turned on it is where the game is.
        soundOn = m.on !== false;
        return;
      } else if (m.gp === "snap") {
        step(still, m.frame);
        draw(still.p);
        const url = canvas.toDataURL();
        draw(watched.p);
        tell({ gp: "snap", id: m.id, url });
        return;
      } else return;
      tell({ gp: "at", frame: watched.at, of: steps.length, draws: draws ? watched.p.drawsReport() : null, block: watched.p.state().block ?? null });
    } catch (err) {
      t.error = String(err?.stack ?? err);
      tell({ gp: "error", message: String(err) });
    }
  }
  draw();
  mark("first-frame");
  // `layout`: the game's input device as controls.js names it, so the
  // page around reads its keys and gamepad the way the game does.
  tell({ gp: "ready", layout: LAYOUT.id });
}

main().catch((e) => {
  t.error = String(e?.stack ?? e);
  console.error(e);
  // On the page too, so a refused model (one naming ext hooks this module
  // has no crate for) never looks like a game that just does less.
  showError(`The preview didn't start: ${e?.message ?? e}`);
  // In control mode the page that embeds it waits for ready: told why at
  // once, it says so, where before it waited 30 s and said only that the
  // model didn't load.
  if (new URLSearchParams(location.search).has("control") && parent !== window) {
    parent.postMessage({ gp: "failed", message: String(e?.message ?? e) }, location.origin);
  }
});
