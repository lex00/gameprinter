// The controls of every page that plays a game: the browser's keys and
// gamepads handed, as they read, to gp_controls.wasm (crates/gp-controls),
// which decides everything a hand can feel: which button is which, when a
// stick counts as pushed, when a lever is pulled and let go, and which
// buttons each game frame reads (docs/controls.md).
//
// This file decides nothing. It is the one caller of the module, and both
// the public page (preview.js) and the screen page (mechanic/screen.js)
// import it, so a hand is read the same way on the page a person tests on
// and on the page the public plays (the owner, 2026-11-25: "the joystick
// pour is really slow in the browser.... it was ok in testing locally";
// "this should be handled by the game not the browser").

import { BINDINGS, NES, NES2 } from "./shell-keys.js";

const mine = (a) => BINDINGS.filter((b) => b.action === a);
const keysOf = (a) => mine(a).filter((b) => !b.shift).flatMap((b) => b.keys);

/** Each layout's keys, a list of `KeyboardEvent.code`s for each of its bits
 * from bit 0 (`keys` controller 1, `keys2` controller 2), from the shell's
 * table (shell-keys.js); `taken` the keys the game has that the shell's
 * table gives an action without Shift, and `names` what each bit is.
 * - nes: A, B, Select, Start, up, down, left, right.
 * - arcade: coin, start, right, left, down, up and the button, an arcade
 *   input log's columns. 5 drops a coin and 1 starts, as MAME keys them,
 *   and the NES layout's Select and Start keys do too.
 * - lanes: A, B, Select, Start and four lanes in the bits of the NES's up,
 *   down, left and right (lane 3, 2, 1, 4). D, F, J and K are the lanes
 *   left to right, two a hand, and the arrows left, down, up and right
 *   too; the four are the game's (F is not full screen's). On a
 *   controller a lane is its direction on the d-pad or the face button
 *   on that side.
 * `id` is the layout's name here, `code` the module's number for it, and
 * `pad` a controller's button for each bit, in words. */
const PAD_WORDS = ["the bottom button", "the left or the right button", "Select", "Start", "d-pad up", "d-pad down", "d-pad left", "d-pad right"];
export const LAYOUTS = Object.freeze({
  nes: Object.freeze({ id: "nes", code: 0, arcade: false, keys: NES.map(keysOf), keys2: NES2.map(keysOf), taken: new Set(), names: null, pad: PAD_WORDS }),
  arcade: Object.freeze({
    id: "arcade",
    code: 1,
    arcade: true,
    keys: [[...keysOf("select"), "Digit5"], [...keysOf("start"), "Digit1"], keysOf("right"), keysOf("left"), keysOf("down"), keysOf("up"), keysOf("a")],
    keys2: [],
    taken: new Set(["Digit5", "Digit1"]),
    names: ["coin", "start", "right", "left", "down", "up", "button"],
    pad: ["Select", "Start", "d-pad right", "d-pad left", "d-pad down", "d-pad up", "a face button"],
  }),
  lanes: Object.freeze({
    id: "lanes",
    code: 2,
    arcade: false,
    keys: [keysOf("a"), keysOf("b"), keysOf("select"), keysOf("start"), ["KeyJ", "ArrowUp"], ["KeyF", "ArrowDown"], ["KeyD", "ArrowLeft"], ["KeyK", "ArrowRight"]],
    keys2: [],
    taken: new Set(["KeyD", "KeyF", "KeyJ", "KeyK"]),
    names: ["a", "b", "select", "start", "lane3", "lane2", "lane1", "lane4"],
    pad: ["the left shoulder button", "the right shoulder button", "Select", "Start", "d-pad up or the top button", "d-pad down or the bottom button", "d-pad left or the left button", "d-pad right or the right button"],
  }),
});
/** The layout a model's input device plays in (preview.json's `device`,
 * gp_model::Device): `arcade`, `lanes-4`, or the NES pad's. */
export const layoutOf = (device) => (device === "arcade" ? "arcade" : device === "lanes-4" ? "lanes" : "nes");

/** A pad's analog axes in the order a frame holds them
 * (gp_runtime::AXES), and the parts of the picture's size a spot is
 * counted in (gp_controls::analog::PLACE_ONE). */
export const AXES = Object.freeze(["left_x", "left_y", "right_x", "right_y", "left_trigger", "right_trigger"]);
export const PLACE_ONE = 1 << 24;

// The keys that stand in for a right stick and the triggers, by the bits
// gp_controls_set_with takes (analog::stand_in): right stick left, right,
// up, down, then each trigger. The right stick's are a second controller's
// directions, which a game that reads a right stick gives up. The left
// stick's are the game's own directions, which the module reads itself.
const STAND = ["left2", "right2", "up2", "down2"].map((a) => [keysOf(a), a.startsWith("up") || a.startsWith("down") ? "right_y" : "right_x"])
  .concat([[["KeyQ"], "left_trigger"], [["KeyE"], "right_trigger"]]);

/** What a game reads beside its buttons, for its key hint and How to play:
 * a row for each stick, trigger and pointer the model names (preview.json's
 * `input`) and each button it says the use of (`hints`), with the model's
 * own words. Each `{control, does, keys, note}`:
 * the pad's control in words, what it does, the keys that stand in for it
 * (`KeyboardEvent.code`s) and what a player without it does; a button's
 * row has `button`, its name in the layout. Empty for a
 * game of buttons that says nothing of them. */
export function inputRows(input, layout = LAYOUTS.nes, hints = null) {
  const names = layout.names ?? NES;
  // A button the model says the use of (preview.json's `hints`, by the
  // device's button): the controller's button, its keys and the words.
  const said = Object.entries(hints ?? {})
    .map(([button, does]) => [names.indexOf(button), does])
    .filter(([bit]) => bit >= 0)
    .map(([bit, does]) => ({ control: layout.pad?.[bit] ?? names[bit], does, keys: layout.keys[bit] ?? [], note: "", button: names[bit] }));
  if (!input) return said;
  const axes = input.axes ?? {};
  const rows = said;
  const dirKey = (d) => layout.keys[names.indexOf(d)]?.[0];
  for (const [side, keys] of [
    ["left", { x: ["left", "right"].map(dirKey), y: ["up", "down"].map(dirKey) }],
    ["right", { x: [STAND[0][0][0], STAND[1][0][0]], y: [STAND[2][0][0], STAND[3][0][0]] }],
  ]) {
    const [x, y] = [axes[`${side}_x`], axes[`${side}_y`]];
    if (x !== undefined && x === y) rows.push({ control: `${side} stick`, does: x, keys: [...keys.x, ...keys.y], note: "" });
    else {
      if (x !== undefined) rows.push({ control: `${side} stick across`, does: x, keys: keys.x, note: "" });
      if (y !== undefined) rows.push({ control: `${side} stick up and down`, does: y, keys: keys.y, note: "" });
    }
  }
  for (const [name, key] of [["left_trigger", "KeyQ"], ["right_trigger", "KeyE"]]) {
    if (axes[name] !== undefined) rows.push({ control: name.replace("_", " "), does: axes[name], keys: [key], note: "" });
  }
  if (input.pointer) {
    const { hint, pad } = input.pointer;
    rows.push({ control: "a press on the picture", does: hint, keys: [], note: pad ? `with a pad: ${pad}` : "needs a mouse or a finger" });
  }
  return rows;
}
const keyWord = (k) => k.replace(/^Arrow(.*)/, (_, d) => `${d.toLowerCase()} arrow`).replace(/^Key/, "");
/** A row of inputRows as a line of words. */
export function inputLine({ control, does, keys, note }) {
  const k = keys.filter(Boolean);
  const arrows = k.length === 4 && k.every((c) => c.startsWith("Arrow"));
  const or = arrows ? " or the arrows" : k.length ? ` or ${k.map(keyWord).join(", ")}` : "";
  return `${control}${or}: ${does}${note ? ` (${note})` : ""}`;
}

/** What made the newest press, by the module's number (gp_controls_kind;
 * gp_sim::input::Kind): the keyboard, a gamepad or a finger. A game names
 * its buttons by it, and so does a page's legend. */
export const KINDS = Object.freeze(["keys", "pad", "touch"]);

/** The buttons a page draws on a touch screen for a game that lays them
 * out (preview.json's `touch`, the model's `[input.touch]`): for each, the
 * layout's bit it presses, what is written on it and its words. One whose
 * button the layout hasn't is left out. */
export function touchRow(touch, layout = LAYOUTS.nes) {
  const names = layout.names ?? NES;
  return (touch?.layout === "row" ? touch.buttons ?? [] : [])
    .map((b) => ({ bit: names.indexOf(b.button), button: b.button, label: b.label ?? "", say: b.say ?? b.action ?? b.button }))
    .filter((b) => b.bit >= 0);
}
/** Which button of a row a finger at `x` is on: the nearest by its middle,
 * so a finger between two is on one of them. `boxes` each button's
 * `{left, right}`. -1 for an empty row. */
export function nearestButton(boxes, x) {
  let best = -1;
  boxes.forEach((b, i) => {
    const d = Math.abs(x - (b.left + b.right) / 2);
    if (best < 0 || d < Math.abs(x - (boxes[best].left + boxes[best].right) / 2)) best = i;
  });
  return best;
}

/** The timing's settings a person may change, with the module's defaults
 * (crates/gp-controls, Options) and how often the gamepad is polled. */
export const DEFAULTS = Object.freeze({ leadMs: 8, assistMs: 0, pollMs: 4, stickTravel: 6 });

const stamp = (t) => {
  const now = performance.now();
  return Number.isFinite(t) && t > 0 ? Math.min(t, now) : now;
};

let compiled = null;

/** Opens the controls on the module at `url` (gp_controls.wasm), in layout
 * `layout` ("nes", "arcade" or "lanes").
 *
 * The page tells it the keys (`keyDown`, `keyUp`, `clearKeys`: the game's
 * keys are picked out by the layout, any other key is ignored) and calls
 * `start()` once; from then the gamepads are polled every `pollMs`. Each
 * game frame takes its buttons with `take(t, now)`: `t` the frame's own
 * time and `now` the present, both from `performance.now()`. */
export async function openControls(url, layout = "nes", options = {}) {
  compiled ??= WebAssembly.compileStreaming
    ? WebAssembly.compileStreaming(fetch(url)).catch(async () => WebAssembly.compile(await (await fetch(url)).arrayBuffer()))
    : fetch(url).then((r) => r.arrayBuffer()).then((b) => WebAssembly.compile(b));
  const x = (await WebAssembly.instantiate(await compiled, {})).exports;
  return new Controls(x, layout, options);
}

export class Controls {
  constructor(x, layout, options) {
    this.x = x;
    this.down = new Set();
    this.timer = 0;
    this.opts = { ...DEFAULTS };
    this.bits = 0;
    this.input = null;
    // Each finger on one of the page's own buttons: its pointer to the
    // button's bit.
    this.fingers = new Map();
    this.setLayout(layout);
    this.setOptions(options);
  }

  /** Starts over in a layout: "nes", "arcade" or "lanes". */
  setLayout(name) {
    this.layout = LAYOUTS[name] ?? LAYOUTS.nes;
    this.fingers?.clear();
    this.x.gp_controls_layout(this.layout.code);
    this.poll();
  }

  /** What the game reads beside its buttons (preview.json's `input`), null
   * for none: takeInput gives those and no other, and the keys that stand
   * in for one it reads are that one's alone. */
  declare(input) {
    this.input = input ?? null;
    this.poll();
  }
  reads(axis) { return this.input?.axes?.[axis] !== undefined; }

  /** New settings: leadMs, assistMs, stickTravel (the module keeps each
   * inside its range, and `opts` has them as it keeps them) and pollMs.
   * One left out, or not a number, stays as it was. */
  setOptions(o = {}) {
    const num = (v, d) => (Number.isFinite(Number(v)) && v !== null && v !== "" ? Number(v) : d);
    const want = {
      leadMs: num(o.leadMs, this.opts.leadMs),
      assistMs: num(o.assistMs, this.opts.assistMs),
      stickTravel: num(o.stickTravel, this.opts.stickTravel),
    };
    this.x.gp_controls_options(want.leadMs, want.assistMs, want.stickTravel);
    const kept = (i, v) => (this.x.gp_controls_option ? this.x.gp_controls_option(i) : v);
    this.opts = {
      leadMs: kept(0, want.leadMs),
      assistMs: kept(1, want.assistMs),
      stickTravel: kept(2, want.stickTravel),
      pollMs: Math.min(16, Math.max(1, num(o.pollMs, this.opts.pollMs))),
    };
    if (this.timer) this.start();
  }

  /** The newest press let go: `{ms, frames}`, the ms it was held (whole)
   * and the frames that read it; null before the first. */
  lastPress() {
    const ms = this.x.gp_controls_last_ms?.() ?? -1;
    return ms < 0 ? null : { ms: Math.round(ms), frames: this.x.gp_controls_last_frames() >>> 0 };
  }

  /** The keyboard's buttons in the layout's bits: controller 1 in the low
   * byte, 2 in the next. */
  keyBits() {
    let bits = 0;
    this.layout.keys.forEach((ks, bit) => { if (ks.some((k) => this.down.has(k))) bits |= 1 << bit; });
    const stick = new Set(STAND.slice(0, 4).filter(([, axis]) => this.reads(axis)).flatMap(([ks]) => ks));
    this.layout.keys2.forEach((ks, bit) => { if (ks.some((k) => this.down.has(k) && !stick.has(k))) bits |= 1 << (bit + 8); });
    return bits;
  }

  /** The keys held that stand in for a right stick and the triggers. */
  standBits() {
    let bits = 0;
    STAND.forEach(([ks, axis], bit) => { if (this.reads(axis) && ks.some((k) => this.down.has(k))) bits |= 1 << bit; });
    return bits;
  }

  /** Hands the module the gamepads as they read now and the keys, at time
   * `t`. The buttons they give. */
  poll(t = performance.now()) {
    for (const g of globalThis.navigator?.getGamepads?.() ?? []) {
      if (!g || !g.connected) continue;
      let buttons = 0;
      for (let i = 0; i < 32 && i < g.buttons.length; i++) if (g.buttons[i]?.pressed) buttons |= 1 << i;
      const a = (i) => (typeof g.axes[i] === "number" ? g.axes[i] : NaN);
      const pull = (i) => g.buttons[i]?.value ?? (g.buttons[i]?.pressed ? 1 : 0);
      this.x.gp_controls_triggers?.(pull(6), pull(7));
      this.x.gp_controls_pad(g.index, buttons >>> 0, a(0), a(1), a(2), a(3));
    }
    const keys = this.keyBits() >>> 0;
    this.bits = (this.x.gp_controls_set_with ? this.x.gp_controls_set_with(keys, this.standBits(), t) : this.x.gp_controls_set(keys, t)) >>> 0;
    return this.bits;
  }

  /** A key went down or up, at the event's own time: never later than now
   * (an event made in the page around a frame carries that page's clock,
   * which started earlier), and now when it gives no time. */
  keyDown(code, t) { this.down.add(code); this.poll(stamp(t)); }
  keyUp(code, t) { this.down.delete(code); this.poll(stamp(t)); }
  /** Every key is up: the page lost the keyboard. */
  clearKeys(t = performance.now()) { this.down.clear(); this.poll(t); }

  /** A finger went down on one of the page's own buttons, the layout's
   * bit `bit`, or came off it, at the event's own time: `id` the
   * pointer's. Each finger is a press of its own, so two buttons are held
   * at once, and one held by two fingers stays down until both are off. */
  touchDown(bit, id, t) { this.fingers.set(id, bit); this.touched(t); }
  touchUp(id, t) { if (this.fingers.delete(id)) this.touched(t); }
  /** No finger is on a button: the page lost them. */
  clearTouch(t) { if (this.fingers.size) { this.fingers.clear(); this.touched(t); } }
  touchBits() {
    let bits = 0;
    for (const bit of this.fingers.values()) bits |= 1 << bit;
    return bits >>> 0;
  }
  touched(t) {
    if (this.x.gp_controls_touch) this.bits = this.x.gp_controls_touch(this.touchBits(), stamp(t)) >>> 0;
  }

  /** The sound offset in ms (docs/controls.md, "The sound offset"): how
   * long after a frame is played the person hears it. The module keeps it
   * inside -50 to 400 and gives back what it kept; the page hands that
   * to the game's sound (gp_sound_offset). */
  soundOffset(ms) {
    this.x.gp_controls_offset?.(Number(ms) || 0);
    return this.x.gp_controls_option?.(3) ?? 0;
  }
  /** Finding the offset by ear: a click every `period` ms from `first`,
   * on the clock the presses are timed on. `calibratePress(t)` counts a
   * press and says how many there are; `calibrated()` is the offset
   * proposed after the eighth, in ms, and null before. */
  calibrate(first, period) { this.x.gp_controls_calibrate?.(first, period); }
  calibratePress(t) { return this.x.gp_controls_calibrate_press?.(t) ?? 0; }
  calibrated() {
    const ms = this.x.gp_controls_calibrated?.() ?? NaN;
    return Number.isFinite(ms) ? ms : null;
  }

  /** What made the newest press, as the module's number (KINDS): 0 the
   * keys, and before any press. */
  kindCode() { return this.x.gp_controls_kind?.() ?? 0; }
  kind() { return KINDS[this.kindCode()] ?? "keys"; }
  /** A finger pressed something of the page that is no button of the
   * layout (the picture): the newest press is a touch. */
  fingerPressed() { this.x.gp_controls_touched?.(); }

  /** Polls the gamepads from now on. */
  start() {
    clearInterval(this.timer);
    this.timer = setInterval(() => this.poll(), this.opts.pollMs);
  }
  stop() { clearInterval(this.timer); this.timer = 0; }

  /** The buttons the game frame at time `t` reads, at `now`. */
  take(t, now = performance.now()) {
    this.poll(now);
    return this.x.gp_controls_take(t, now) >>> 0;
  }

  /** The pointer, a mouse or a finger, at time `t`: `state` 0 gone, 1 over
   * the picture, 2 pressed, at `x`, `y` from the picture's corner on the
   * page, where it is `w` by `h`. */
  point(x, y, w, h, state, t) { this.x.gp_controls_pointer?.(x, y, w, h, state, stamp(t)); }

  /** `take`, with what the game reads beside its buttons: `[buttons,
   * axes, spot]`, `axes` in AXES' order (null at rest) and `spot` the
   * pointer's `{x, y, down}` in PLACE_ONEths of the picture (null with
   * none on it). */
  takeInput(t, now = performance.now()) {
    const b = this.take(t, now);
    if (!this.input) return [b, null, null];
    const axes = AXES.map((a, i) => (this.reads(a) ? this.x.gp_controls_axis(i) : 0));
    const state = this.input.pointer ? this.x.gp_controls_spot(0) : 0;
    const spot = state ? { x: this.x.gp_controls_spot(1) >>> 0, y: this.x.gp_controls_spot(2) >>> 0, down: state === 2 } : null;
    return [b, axes.some((v) => v) ? axes : null, spot];
  }

  /** The buttons as they are now, read by no frame. */
  now() { return this.poll(); }

  /** The buttons a gamepad alone holds now: those no key and no finger
   * holds. */
  padBits() { return (this.poll() & ~this.keyBits() & ~this.touchBits()) >>> 0; }
}
