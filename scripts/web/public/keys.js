// The public page's key legend and ALL KEYS list (docs/web.md, "The page's
// look"), as plain data: which rows the legend has for a game's layout and
// how a key is written on a key cap. Nothing here knows a game or its keys:
// the keys are the layout's own (page/controls.js LAYOUTS, read from the
// shell's table), handed in, so a pad game, an arcade game and a game of
// four lanes each get theirs. page.js draws what these return; keys.test.mjs checks them on
// both layouts.

// A pad's buttons by bit, for a layout that names none (controls.js: A, B,
// Select, Start, up, down, left, right).
const PAD = ["a", "b", "select", "start", "up", "down", "left", "right"];

// A key cap for a key: `text` on the cap, or `arrow` (up, right, down,
// left) for an arrow key, and `say`, the key in words for a screen reader.
// A key is a KeyboardEvent.code, or one already shortened ("X", "5").
const NAMED = {
  ArrowUp: { arrow: "up", say: "Up arrow" },
  ArrowRight: { arrow: "right", say: "Right arrow" },
  ArrowDown: { arrow: "down", say: "Down arrow" },
  ArrowLeft: { arrow: "left", say: "Left arrow" },
  ShiftLeft: { text: "L Shift", say: "Left Shift" },
  ShiftRight: { text: "R Shift", say: "Right Shift" },
  Escape: { text: "Esc", say: "Escape" },
  RB: { text: "RB", say: "right shoulder button" },
  LB: { text: "LB", say: "left shoulder button" },
};
export function capOf(key) {
  const k = String(key);
  if (NAMED[k]) return { text: "", arrow: null, ...NAMED[k] };
  const text = k.replace(/^Digit/, "").replace(/^Key/, "");
  return { text, arrow: null, say: text };
}

// The caps of a key as the player's list writes it: one key, a key with
// Shift ("Shift+1-4" is two caps) or a few keys ("X, Space").
export function capsOf(keys) {
  return String(keys)
    .split(", ")
    .map((k) => k.split("+").map(capOf));
}

// The legend's rows for a layout, in the order a player needs them: the
// coin, Start and Select, the arrows, then the buttons. Each row:
// `id` (the layout's name of the button, `move` for the arrows), `label`,
// `color` (a tube colour of arcade.css), `keys` (the keys shown: the ones
// the game takes from the shell when it has such, as a cabinet's 5 and 1,
// else the first two; for the arrows, left, up, down, right), `press` (the
// key a click on the row presses; null for the arrows, which no click
// presses), `pad` (a controller's button for it, in words, for a legend
// shown to someone playing with one) and `say` (the row in words).
const ROWS = [
  ["coin", "Coin", "yellow"],
  ["start", "Start", "green"],
  ["select", "Select", "violet"],
  ["move", "Move", "cyan"],
  ["button", "Action", "pink"],
  ["lane1", "Lane 1", "cyan"],
  ["lane2", "Lane 2", "green"],
  ["lane3", "Lane 3", "yellow"],
  ["lane4", "Lane 4", "pink"],
  ["a", "A", "pink"],
  ["b", "B", "yellow"],
];
// `hints`: what the game's model says a button does, by the layout's name
// of it (the frame's `{gp: "keys", hints}`); a row with one has those
// words for its label, a capital first.
export function legendOf(layout, hints = null) {
  const names = layout?.names ?? PAD;
  const said = (id, label) => {
    const h = hints?.[id];
    return typeof h === "string" && h ? `${h.charAt(0).toUpperCase()}${h.slice(1)}` : label;
  };
  const keysOf = (n) => layout?.keys?.[names.indexOf(n)] ?? [];
  const rows = [];
  for (const [id, plain, color] of ROWS) {
    const label = said(id, plain);
    if (id === "move") {
      const keys = ["left", "up", "down", "right"].map((d) => keysOf(d)[0]).filter(Boolean);
      if (keys.length) rows.push({ id, label, color, keys, press: null, pad: "d-pad or left stick", say: `${label}, ${keys.map((k) => capOf(k).say).join(", ")}` });
      continue;
    }
    const all = keysOf(id);
    if (!all.length) continue;
    const own = all.filter((k) => layout.taken?.has(k));
    const keys = (own.length ? own : all).slice(0, 2);
    rows.push({ id, label, color, keys, press: keys[0], pad: layout.pad?.[names.indexOf(id)] ?? "", say: `${label}, key ${keys.map((k) => capOf(k).say).join(" or ")}` });
  }
  return rows;
}

// The game's own keys as a group of the ALL KEYS list, every key of each
// button: what the page shows before a game plays (the player's own list,
// with the saves and the rest, replaces it once one does).
export function playGroup(layout) {
  const names = layout?.names ?? PAD;
  const title = (n) => (n === "button" ? "Action" : n.charAt(0).toUpperCase() + n.slice(1).replace(/^ane(\d)$/, "ane $1"));
  return { name: "Play", rows: names.map((n, i) => ({ name: title(n), keys: (layout?.keys?.[i] ?? []).join(", "), how: "" })).filter((r) => r.keys) };
}

// The touch pad (GitHub issue 189; docs/web.md, "Phones"): on a touch
// screen with no keyboard the page draws a pad and buttons that press the
// game's own keys, as the legend's rows do. `dirs` the key each direction
// presses (up, down, left, right), `buttons` each button the legend's rows
// press (the coin, Start, Select, the game's buttons) with its key.
export function touchPadOf(layout, hints = null) {
  const names = layout?.names ?? PAD;
  const keyOf = (n) => (layout?.keys?.[names.indexOf(n)] ?? [])[0] ?? null;
  const dirs = {};
  for (const d of ["up", "down", "left", "right"]) {
    const k = keyOf(d);
    if (k) dirs[d] = k;
  }
  const buttons = legendOf(layout, hints)
    .filter((r) => r.press)
    .map((r) => ({ id: r.id, label: r.label, color: r.color, code: r.press }));
  return { dirs, buttons };
}

// The directions a touch holds on the pad, eight ways: `dx` and `dy` from
// the pad's middle (y down), `r` its radius. Nothing near the middle (the
// `dead` part of the radius), so a thumb resting there holds no direction.
export function padDirs(dx, dy, r, dead = 0.25) {
  if (Math.hypot(dx, dy) < r * dead) return [];
  const a = (Math.atan2(dy, dx) * 180) / Math.PI;
  const out = [];
  if (a < -22.5 && a > -157.5) out.push("up");
  if (a > 22.5 && a < 157.5) out.push("down");
  if (a > 112.5 || a < -112.5) out.push("left");
  if (a > -67.5 && a < 67.5) out.push("right");
  return out;
}

// Whether the device is touch only: it has touch, and nothing that points
// finely (a mouse, a trackpad, a pen). `mq(query)` answers a media query.
export function touchOnly(mq, maxTouchPoints = 0) {
  return (maxTouchPoints > 0 || mq("(any-pointer: coarse)")) && !mq("(any-pointer: fine)");
}

// What a touch-only visitor is told before a game plays.
export const TOUCH_NOTICE =
  "This game is played with a keyboard or a controller. On this touch screen the pad and the buttons under the game stand in for them, pressing the same keys; a controller paired with this device works too.";
