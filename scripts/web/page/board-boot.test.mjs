// node --test scripts/web/page/board-boot.test.mjs
//
// A sound board started beside a model loaded from a state (board-boot.js),
// on a made-up board whose sound CPU takes a request only when latch 0's
// bit 7 turns over, as the first arcade game ported does: no browser, no
// game, no ROM.
import test from "node:test";
import assert from "node:assert/strict";
import { PROBE_FRAMES, alignTurn, firstSends, latchBytes, turnBefore } from "./board-boot.js";

// The made-up board: four latches the main CPU writes, and a sound CPU
// that keeps its own copy of latch 0's bit 7. Each frame, after the
// writes, it acts on a change of that bit: latches 1 to 3 are the sounds
// asked for, 0 none, and each sound asked for writes the sound chip once.
class TurnBoard {
  latches = [0, 0, 0, 0];
  copy = 0;
  chipWrites = 0;
  frame(writes) {
    let wrote = 0;
    for (const [latch, byte] of writes) this.latches[latch] = byte;
    if ((this.latches[0] & 0x80) !== this.copy) {
      this.copy = this.latches[0] & 0x80;
      for (const s of this.latches.slice(1)) if (s) wrote += 1;
    }
    this.chipWrites += wrote;
    return wrote;
  }
  latch(n) {
    return this.latches[n];
  }
}

// A made-up game's main CPU: `turn` the byte it last wrote to latch 0 (as
// a state holds it), each send three sounds to latches 1 to 3, then latch 0
// with bit 7 turned over. `sends` says which frames send.
const game = (turn, sends = () => true) => {
  let t = turn;
  return (i, sounds = [0x11, 0x22, 0]) => {
    if (!sends(i)) return new Uint8Array(0);
    t ^= 0x80;
    return Uint8Array.from([1, sounds[0], 2, sounds[1], 3, sounds[2], 0, t]);
  };
};
const pairs = (flat) => Array.from({ length: flat.length / 2 }, (_, k) => [flat[2 * k], flat[2 * k + 1]]);

// The page's boot: the power-on's requests, which leave the board's turn
// bit at 0 (a power-on whose last two sends write 0x80 and then 0x00).
const booted = () => {
  const b = new TurnBoard();
  for (const t of [0x80, 0x00, 0x80, 0x00]) b.frame([[1, 0x05], [2, 0], [3, 0], [0, t]]);
  assert.equal(b.latch(0), 0x00);
  return b;
};

test("a level's first send whose turn bit is the booted board's is dropped without the alignment, and heard with it (issue 258)", () => {
  // The state's main CPU last wrote 0x80: its next send writes 0x00, the
  // byte the booted board already holds.
  const tune = [0x24, 0x02, 0x0c];

  const before = booted();
  assert.equal(before.frame(pairs(game(0x80)(0, tune))), 0, "the board sees no change and plays nothing: the bug");

  const after = booted();
  const sends = firstSends(game(0x80));
  assert.deepEqual(sends.slice(0, 2), [0x00, 0x80]);
  const align = alignTurn(sends, after.latch(0));
  assert.deepEqual(align, [[1, 0], [2, 0], [3, 0], [0, 0x80]]);
  assert.equal(after.frame(align), 0, "the alignment asks for no sound");
  assert.equal(after.frame(pairs(game(0x80)(0, tune))), 3, "the tune's request reaches the sound chip");
});

test("a state whose next send is already news to the booted board needs nothing", () => {
  const sends = firstSends(game(0x00));
  const b = booted();
  assert.deepEqual(alignTurn(sends, b.latch(0)), []);
  assert.equal(b.frame(pairs(game(0x00)(0))), 2);
});

test("the probe waits for the game's sends, and stops at two", () => {
  let stepped = 0;
  const from = game(0x80, (i) => i === 39 || i >= 70);
  const sends = firstSends((i) => {
    stepped += 1;
    return from(i);
  });
  assert.deepEqual(sends, [0x00, 0x80]);
  assert.equal(stepped, 71);
  // A game that sends nothing within the probe is left alone.
  assert.deepEqual(firstSends(() => null), []);
  assert.deepEqual(alignTurn(firstSends(() => new Uint8Array(0), PROBE_FRAMES), 0), []);
});

test("latch 0 that turns no single bit over is no turn bit, and is left alone", () => {
  assert.equal(turnBefore([0x00]), null);
  assert.equal(turnBefore([0x07, 0x07]), null, "a command repeated");
  assert.equal(turnBefore([0x03, 0x05]), null, "commands that differ in more than one bit");
  assert.equal(turnBefore([0x00, 0x80]), 0x80);
  assert.equal(turnBefore([0x41, 0x40]), 0x40, "a turn on bit 0");
  assert.deepEqual(alignTurn([0x03, 0x05], 0x03), []);
  assert.deepEqual(alignTurn([0x41, 0x40], 0x41), [[1, 0], [2, 0], [3, 0], [0, 0x40]]);
});

test("latchBytes reads one latch's bytes from a frame's requests in order", () => {
  assert.deepEqual(latchBytes(Uint8Array.from([1, 2, 0, 0x80, 3, 4, 0, 0])), [0x80, 0]);
  assert.deepEqual(latchBytes(Uint8Array.from([1, 2, 0, 0x80]), 1), [2]);
  assert.deepEqual(latchBytes(null), []);
});
