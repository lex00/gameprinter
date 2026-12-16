// A sound board started beside a model loaded from a state (preview.js's
// bootSound), kept in here so it runs under Node (board-boot.test.mjs) and
// in the page.
//
// Some boards' sound CPUs take a request only when a bit of latch 0 turns
// over: the main CPU flips that bit with each send, and the sound CPU keeps
// its own copy of it. The page boots the board with the still model's
// power-on, which leaves that bit as the power-on leaves it, while the
// state loaded holds the main CPU's side as the play before it left it.
// When the two agreed, the game's first send after the load looked like no
// change to the board and was dropped, and with it the tune a level's start
// asks for: the level played with its effects and no music (GitHub issue
// 258). The page learns the bit from the model itself: the bytes the game's
// first sends from the state write to latch 0.

// How many frames of the model from the state are stepped, at most, to see
// its first two sends to latch 0.
export const PROBE_FRAMES = 300;

// The bytes a frame's requests (latch, byte pairs in a row, as the game's
// module gives them, or null) write to latch `latch`, in order.
export function latchBytes(requests, latch = 0) {
  const out = [];
  for (let i = 0; i + 1 < (requests?.length ?? 0); i += 2) if (requests[i] === latch) out.push(requests[i + 1]);
  return out;
}

// The byte latch 0 held before the first of `sends`, the bytes the game
// writes there from the state on, when they turn one bit over from each
// send to the next: the first with that bit turned back. Null when they
// don't (fewer than two, the same byte twice, or more than one bit
// changed): then latch 0 is no turn bit the page can see.
export function turnBefore(sends) {
  if (sends.length < 2) return null;
  const bit = (sends[0] ^ sends[1]) & 0xff;
  if (!bit || bit & (bit - 1)) return null;
  return sends[0] ^ bit;
}

// The bytes a model's first sends from the loaded state write to latch 0,
// two at least when it makes them within `frames`: `step(i)` steps it its
// frame `i` and returns that frame's requests.
export function firstSends(step, frames = PROBE_FRAMES) {
  const sends = [];
  for (let i = 0; i < frames && sends.length < 2; i++) sends.push(...latchBytes(step(i)));
  return sends;
}

// The requests that put the board where the game's next send is news to
// it, or [] when it already is or the game shows no turn bit. `sends` is
// firstSends's; `held` the byte the board's latch 0 holds after its boot
// (null when the board can't say). Latches 1 to 3 get 0, no request,
// before latch 0, in the order the game writes them.
export function alignTurn(sends, held) {
  const before = turnBefore(sends);
  if (before === null || held === before) return [];
  return [
    [1, 0],
    [2, 0],
    [3, 0],
    [0, before],
  ];
}
